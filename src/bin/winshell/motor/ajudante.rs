//! A ponta do winshell que fala com o ajudante de administrador (`winshell-janelas`), o único que move janelas de administrador.
//! Ele só é ligado quando existe uma. Sem ele, ou enquanto não responde, essas janelas ficam fora da faixa, como antes.
//! `unsafe` aqui: o modo do canal e o aviso para a janela central.
use std::{
    io::Write,
    os::windows::io::AsRawHandle,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::*, System::Pipes::*, UI::WindowsAndMessaging::*};
use winshell::{
    canal::{chamar, Lado},
    maos::{Recado, NOME},
};

/// O ajudante respondeu: agora dá para arrumar as janelas de administrador.
pub const LIGOU: u32 = WM_APP + 9;

enum Estado {
    Nada,
    Ligando,
    Pronto(std::fs::File),
    Falhou(Instant),
}
static ESTADO: Mutex<Estado> = Mutex::new(Estado::Nada);

fn estado() -> std::sync::MutexGuard<'static, Estado> {
    ESTADO.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn pronto() -> bool {
    matches!(*estado(), Estado::Pronto(_))
}
/// Liga, se ainda não estiver ligado. Depois de uma falha, só tenta de novo daí a um minuto.
pub fn pedir(central: isize) {
    let mut e = estado();
    match &*e {
        Estado::Ligando | Estado::Pronto(_) => return,
        Estado::Falhou(q) if q.elapsed() < Duration::from_secs(60) => return,
        _ => {}
    }
    *e = Estado::Ligando;
    drop(e);
    std::thread::spawn(move || {
        let f = ligar();
        let deu = f.is_some();
        *estado() = f.map_or_else(|| Estado::Falhou(Instant::now()), Estado::Pronto);
        if deu {
            unsafe {
                let _ = PostMessageW(Some(HWND(central as _)), LIGOU, WPARAM(0), LPARAM(0));
            }
        }
    });
}
/// Sem ninguém no canal, ele sai sozinho.
pub fn largar() {
    let mut e = estado();
    if matches!(*e, Estado::Pronto(_)) {
        *e = Estado::Nada;
    }
}
/// Não espera: com o canal cheio, este passo se perde e o próximo o corrige.
pub fn mandar(r: Recado) {
    let mut e = estado();
    if let Estado::Pronto(f) = &mut *e {
        if f.write(&r.escrever()).is_err() {
            *e = Estado::Falhou(Instant::now());
        }
    }
}
fn ligar() -> Option<std::fs::File> {
    let f = chamar(NOME, Lado::SoOuve)?;
    let modo = PIPE_READMODE_BYTE | PIPE_NOWAIT;
    let _ = unsafe { SetNamedPipeHandleState(HANDLE(f.as_raw_handle()), Some(&modo), None, None) };
    Some(f)
}
