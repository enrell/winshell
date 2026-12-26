//! Fica de olho em uma pasta e conta o que mudou, já com os dados novos: a janela não toca no disco.
//! `unsafe` aqui: leitura assíncrona de avisos. O espaço da leitura vive até ela terminar ou ser cancelada.
use super::itens::largo;
use super::{fundo::*, listar};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Threading::*, IO::*},
};

struct Evento(HANDLE);
// SAFETY: um evento do Windows pode ser usado de qualquer linha.
unsafe impl Send for Evento {}
unsafe impl Sync for Evento {}
impl Drop for Evento {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// Para de vigiar quando some.
pub struct Vigia(Arc<Evento>);
impl Drop for Vigia {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
    }
}

pub fn vigiar(pasta: PathBuf, carga: u32, canal: Canal) -> Option<Vigia> {
    let fim = Arc::new(Evento(unsafe { CreateEventW(None, true, false, None).ok()? }));
    let f = fim.clone();
    std::thread::Builder::new().name("vigia".into()).spawn(move || laco(pasta, carga, canal, f)).ok()?;
    Some(Vigia(fim))
}
fn laco(pasta: PathBuf, carga: u32, canal: Canal, fim: Arc<Evento>) {
    unsafe {
        let quem = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let Ok(h) = CreateFileW(&largo(&pasta), FILE_LIST_DIRECTORY.0, quem, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None)
        else {
            return;
        };
        let Ok(chegou) = CreateEventW(None, true, false, None) else {
            let _ = CloseHandle(h);
            return;
        };
        let chegou = Evento(chegou);
        // Alinhado a 8 bytes, como o Windows pede. 32 KB: mais que isso falha em algumas pastas de rede.
        let mut b = vec![0u64; 4096];
        let o_que = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_ATTRIBUTES
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let mut mudou: HashSet<String> = HashSet::new();
        let mut tudo = false;
        let mut desde: Option<Instant> = None;
        'fora: loop {
            let mut ov = OVERLAPPED { hEvent: chegou.0, ..Default::default() };
            let _ = ResetEvent(chegou.0);
            if ReadDirectoryChangesW(h, b.as_mut_ptr() as _, (b.len() * 8) as u32, false, o_que, None, Some(&mut ov), None).is_err() {
                canal.mandar(Novidade::Refazer(carga));
                break;
            }
            loop {
                // Junta as mudanças por um instante: copiar mil arquivos não refaz a tela mil vezes.
                let espera = desde.map_or(INFINITE, |d| 120u32.saturating_sub(d.elapsed().as_millis() as u32));
                let r = WaitForMultipleObjects(&[fim.0, chegou.0], false, espera);
                if r == WAIT_OBJECT_0 {
                    let _ = CancelIoEx(h, Some(&ov));
                    let mut n = 0;
                    let _ = GetOverlappedResult(h, &ov, &mut n, true);
                    break 'fora;
                }
                if r == WAIT_TIMEOUT {
                    desde = None;
                    let ok = if tudo || mudou.len() > 400 {
                        canal.mandar(Novidade::Refazer(carga))
                    } else {
                        canal.mandar(Novidade::Mudou(carga, mudou.iter().map(|n| (n.clone(), listar::um(&pasta.join(n)))).collect()))
                    };
                    mudou.clear();
                    tudo = false;
                    if !ok {
                        let _ = SetEvent(fim.0);
                    }
                    continue;
                }
                let mut n = 0;
                if GetOverlappedResult(h, &ov, &mut n, false).is_err() {
                    // A pasta foi apagada ou o disco saiu: a nova leitura conta o que houve.
                    std::thread::sleep(Duration::from_millis(150));
                    canal.mandar(Novidade::Refazer(carga));
                    break 'fora;
                }
                if n == 0 {
                    tudo = true;
                } else {
                    nomes(std::slice::from_raw_parts(b.as_ptr() as *const u8, n as usize), &mut mudou);
                }
                desde.get_or_insert_with(Instant::now);
                break;
            }
        }
        let _ = CloseHandle(h);
    }
}
/// Tira os nomes da resposta do Windows: registros em sequência, cada um com a distância até o próximo.
fn nomes(b: &[u8], v: &mut HashSet<String>) {
    let n32 = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let mut i = 0;
    while let (Some(prox), Some(t)) = (n32(i), n32(i + 8)) {
        if let Some(x) = b.get(i + 12..i + 12 + t) {
            let u: Vec<u16> = x.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            v.insert(String::from_utf16_lossy(&u));
        }
        if prox == 0 {
            break;
        }
        i += prox;
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc::channel;
    use winshell::ui::Punho;
    #[test]
    fn conta_o_que_mudou() {
        let d = std::env::temp_dir().join(format!("winshell-vigia-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("some.txt"), "x").unwrap();
        let (tx, rx) = channel();
        let v = vigiar(d.clone(), 7, Canal { tx, av: Punho { h: Default::default() }.avisador() }).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        std::fs::write(d.join("ação.txt"), "abc").unwrap();
        std::fs::remove_file(d.join("some.txt")).unwrap();
        let mut m = std::collections::HashMap::new();
        while m.len() < 2 {
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                Novidade::Mudou(7, l) => m.extend(l),
                _ => panic!(),
            }
        }
        assert_eq!(m["ação.txt"].as_ref().unwrap().tam, 3);
        assert!(m["some.txt"].is_none());
        drop(v);
        while rx.recv_timeout(Duration::from_secs(5)).is_ok() {}
        std::fs::remove_dir_all(&d).unwrap();
    }
}
