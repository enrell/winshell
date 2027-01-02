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

/// `C` é o canal com ele.
enum Estado<C> {
    Nada,
    /// `false`: nesse meio tempo ninguém mais precisa dele, e ele sai assim que responder.
    Ligando(bool),
    Pronto(C),
    Falhou(Instant),
}
impl<C> Estado<C> {
    /// Devolve se é preciso ligar agora.
    fn pedir(&mut self) -> bool {
        match self {
            Estado::Ligando(quer) => *quer = true,
            Estado::Pronto(_) => {}
            Estado::Falhou(q) if q.elapsed() < Duration::from_secs(60) => {}
            _ => {
                *self = Estado::Ligando(true);
                return true;
            }
        }
        false
    }
    fn largar(&mut self) {
        match self {
            Estado::Ligando(quer) => *quer = false,
            Estado::Pronto(_) => *self = Estado::Nada,
            _ => {}
        }
    }
    /// Ele respondeu, ou não. Devolve se ficou ligado.
    fn respondeu(&mut self, c: Option<C>) -> bool {
        let quer = matches!(self, Estado::Ligando(true));
        *self = match c {
            Some(c) if quer => Estado::Pronto(c),
            Some(_) => Estado::Nada,
            None => Estado::Falhou(Instant::now()),
        };
        matches!(self, Estado::Pronto(_))
    }
}
static ESTADO: Mutex<Estado<std::fs::File>> = Mutex::new(Estado::Nada);

fn estado() -> std::sync::MutexGuard<'static, Estado<std::fs::File>> {
    ESTADO.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn pronto() -> bool {
    matches!(*estado(), Estado::Pronto(_))
}
/// Liga, se ainda não estiver ligado. Depois de uma falha, só tenta de novo daí a um minuto.
pub fn pedir(central: isize) {
    if !estado().pedir() {
        return;
    }
    std::thread::spawn(move || {
        let f = ligar();
        if estado().respondeu(f) {
            unsafe {
                let _ = PostMessageW(Some(HWND(central as _)), LIGOU, WPARAM(0), LPARAM(0));
            }
        }
    });
}
/// Sem ninguém no canal, ele sai sozinho.
pub fn largar() {
    estado().largar();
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

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn so_fica_se_ainda_precisam_dele() {
        let mut e = Estado::Nada;
        assert!(e.pedir() && !e.pedir());
        // A janela de administrador fechou enquanto ele ligava.
        e.largar();
        assert!(!e.respondeu(Some(())) && matches!(e, Estado::Nada));
        // Fechou, e outra abriu.
        assert!(e.pedir());
        e.largar();
        assert!(!e.pedir() && e.respondeu(Some(())));
        e.largar();
        assert!(matches!(e, Estado::Nada));
        // Não ligou: não insiste a cada janela que abre, mas daqui a pouco tenta outra vez.
        assert!(e.pedir() && !e.respondeu(None) && !e.pedir());
        e.largar();
        assert!(!e.pedir());
        e = Estado::Falhou(Instant::now().checked_sub(Duration::from_secs(61)).unwrap());
        assert!(e.pedir());
    }
    /// Pedidos ao acaso: nunca há dois ligando, e ele só está ligado enquanto o último pedido foi de ficar.
    #[test]
    fn ao_acaso() {
        let (mut e, mut s, mut quer, mut ligando) = (Estado::Nada, 9u32, false, 0);
        for _ in 0..20_000 {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            match (s >> 16) % 5 {
                0 | 1 => {
                    quer = true;
                    ligando += e.pedir() as i32;
                }
                2 => {
                    quer = false;
                    e.largar();
                }
                _ if ligando > 0 => {
                    ligando -= 1;
                    assert_eq!(e.respondeu(Some(())), quer);
                }
                _ => {}
            }
            assert!(ligando <= 1 && (quer || !matches!(e, Estado::Pronto(_))));
            assert!(!quer || ligando == 1 || matches!(e, Estado::Pronto(_)), "precisam dele e ninguém o ligou");
        }
    }
}
