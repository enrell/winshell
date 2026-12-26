//! winshell-sensores: lê a temperatura do processador e dos HDs antigos, que o Windows só entrega a um administrador, e conta ao
//! `winshell-tarefas` ou à barra. Roda só com a tela Monitor ou o painel de uso abertos, e sai quando eles fecham.
//!
//! - Não recebe nada: o canal só vai daqui para lá.
//! - Não traz driver. Usa o PawnIO, se você o tiver instalado, com o módulo `IntelMSR.bin`, que o próprio driver confere.
//!   O módulo também sabe escrever; aqui só existe a chamada de ler, em dois registradores de temperatura.
//! - Sem PawnIO, ou com processador que não é Intel, conta só os discos.
//!
//! `unsafe` aqui: a biblioteca do PawnIO e a escrita no canal.
#![windows_subsystem = "windows"]
use std::{
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Storage::FileSystem::WriteFile,
        System::{Com::CoTaskMemFree, LibraryLoader::*},
        UI::Shell::*,
    },
};
use winshell::{
    canal::{atender, Lado},
    processos::calor::{escrever, Medida, Sensores, LEITOR},
};

fn main() {
    let Ok(canal) = atender(LEITOR, &["winshell-tarefas.exe", "winshell.exe"], Lado::SoFala) else { std::process::exit(5) };
    let cpu = Intel::abrir();
    let discos = Sensores::so_discos();
    let (mut lidos, mut quando) = (vec![], None::<Instant>);
    loop {
        // Um HD esquenta devagar, e perguntar toda hora não deixaria ele descansar.
        if quando.is_none_or(|q| q.elapsed() > Duration::from_secs(30)) {
            quando = Some(Instant::now());
            lidos = discos.dos_discos();
        }
        let mut l: Vec<Medida> = cpu.as_ref().and_then(Intel::ler).into_iter().collect();
        l.extend(lidos.iter().copied());
        let mut n = 0;
        // Ninguém mais do outro lado: acabou.
        if unsafe { WriteFile(canal, Some(&escrever(&l)), Some(&mut n), None) }.is_err() {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

type Abrir = unsafe extern "system" fn(*mut HANDLE) -> HRESULT;
type Carregar = unsafe extern "system" fn(HANDLE, *const u8, usize) -> HRESULT;
type Executar = unsafe extern "system" fn(HANDLE, PCSTR, *const u64, usize, *mut u64, usize, *mut usize) -> HRESULT;
struct Intel {
    h: HANDLE,
    executar: Executar,
    /// A temperatura em que o processador começa a se frear sozinho.
    teto: f64,
}
const ALVO: u64 = 0x1A2;
const ESTADO: u64 = 0x1B1;
impl Intel {
    fn abrir() -> Option<Intel> {
        let modulo = std::fs::read(std::env::current_exe().ok()?.with_file_name("IntelMSR.bin")).ok()?;
        unsafe {
            // A pasta vem do Windows, e não de uma variável que um programa comum possa trocar.
            let p = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KNOWN_FOLDER_FLAG(0), None).ok()?;
            let pasta = PathBuf::from(std::ffi::OsString::from_wide(p.as_wide()));
            CoTaskMemFree(Some(p.0 as _));
            let dll = HSTRING::from(pasta.join("PawnIO").join("PawnIOLib.dll").as_path());
            let m = LoadLibraryExW(&dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let abrir = std::mem::transmute::<unsafe extern "system" fn() -> isize, Abrir>(GetProcAddress(m, s!("pawnio_open"))?);
            let carregar = std::mem::transmute::<unsafe extern "system" fn() -> isize, Carregar>(GetProcAddress(m, s!("pawnio_load"))?);
            let executar = std::mem::transmute::<unsafe extern "system" fn() -> isize, Executar>(GetProcAddress(m, s!("pawnio_execute"))?);
            let mut h = HANDLE::default();
            abrir(&mut h).ok().ok()?;
            carregar(h, modulo.as_ptr(), modulo.len()).ok().ok()?;
            let mut i = Intel { h, executar, teto: 0.0 };
            i.teto = teto(i.registrador(ALVO)?)?;
            Some(i)
        }
    }
    fn registrador(&self, qual: u64) -> Option<u64> {
        let (mut v, mut n) = (0, 0);
        unsafe { (self.executar)(self.h, s!("ioctl_read_msr"), &qual, 1, &mut v, 1, &mut n) }.ok().ok()?;
        (n == 1).then_some(v)
    }
    fn ler(&self) -> Option<Medida> {
        Some(Medida { disco: None, graus: graus(self.registrador(ESTADO)?, self.teto)?, limite: Some(self.teto) })
    }
}
/// O teto fica nos bits 16 a 23.
fn teto(v: u64) -> Option<f64> {
    Some((v >> 16 & 0xFF) as f64).filter(|t| (60.0..=125.0).contains(t))
}
/// Os bits 16 a 22 dizem quantos graus faltam para o teto. Tudo zero é um registrador que não responde.
fn graus(v: u64, teto: f64) -> Option<f64> {
    (v != 0).then(|| teto - (v >> 16 & 0x7F) as f64)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn contas_da_intel() {
        assert_eq!(teto(100 << 16 | 0xFF), Some(100.0));
        assert_eq!(teto(0), None);
        assert_eq!(graus(1 << 31 | 58 << 16, 100.0), Some(42.0));
        assert_eq!(graus(0, 100.0), None);
    }
}
