//! Nome e caminho dos programas, como as pessoas os conhecem.
//! `unsafe` aqui: leitura do processo e da versão gravada no executável, com tamanhos dados pelo próprio Windows.
use windows::{
    core::*,
    Win32::{Foundation::CloseHandle, Storage::FileSystem::*, System::Threading::*},
};

/// Caminho completo do programa de um processo; vazio se a conta não pode ver.
pub fn caminho(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = vec![0u16; 32768];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        if r.is_ok() {
            String::from_utf16_lossy(&b[..n as usize])
        } else {
            String::new()
        }
    }
}
/// Descrição gravada no executável ("Firefox"). Arquivos na rede não são abertos.
pub fn descricao(c: &str) -> String {
    unsafe {
        if winshell::comando::de_rede(c) || !c.get(1..3).is_some_and(|x| x == ":\\") || GetDriveTypeW(&HSTRING::from(&c[..3])) == 4 {
            return String::new();
        }
        let f = HSTRING::from(c);
        let n = GetFileVersionInfoSizeW(&f, None);
        if n == 0 {
            return String::new();
        }
        let mut b = vec![0u8; n as usize];
        if GetFileVersionInfoW(&f, None, n, b.as_mut_ptr() as _).is_err() {
            return String::new();
        }
        let ler = |s: &str| {
            let mut p = std::ptr::null_mut();
            let mut t = 0;
            (VerQueryValueW(b.as_ptr() as _, &HSTRING::from(s), &mut p, &mut t).as_bool() && !p.is_null()).then_some((p, t as usize))
        };
        let Some((p, 4..)) = ler(r"\VarFileInfo\Translation") else { return String::new() };
        let l = std::slice::from_raw_parts(p as *const u16, 2);
        let campo = |k: &str| {
            ler(&format!(r"\StringFileInfo\{:04x}{:04x}\{k}", l[0], l[1]))
                .map(|(p, t)| String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, t)).trim_end_matches('\0').trim().to_string())
                .unwrap_or_default()
        };
        let d = campo("FileDescription");
        if d.is_empty() {
            campo("ProductName")
        } else {
            d
        }
    }
}
/// O melhor nome para mostrar: a descrição ou, sem ela, o nome do arquivo.
pub fn nome_do_programa(c: &str) -> String {
    if c.is_empty() {
        return String::new();
    }
    let d = descricao(c);
    if (2..=60).contains(&d.chars().count()) {
        return d;
    }
    sem_extensao(winshell::comando::nome_do_arquivo(c))
}
pub fn sem_extensao(n: &str) -> String {
    n.rsplit_once('.').filter(|x| x.1.len() <= 4 && !x.0.is_empty()).map_or(n, |x| x.0).to_string()
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn nomes() {
        assert_eq!(sem_extensao("firefox.exe"), "firefox");
        assert_eq!(sem_extensao(".x"), ".x");
        assert_eq!(sem_extensao("a.b.lnk"), "a.b");
        assert_eq!(nome_do_programa(""), "");
        assert_eq!(descricao(r"\\servidor\x.exe"), "");
        assert_eq!(nome_do_programa(r"C:\nao existe\Meu Programa.exe"), "Meu Programa");
    }
}
