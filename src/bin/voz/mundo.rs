//! Tudo o que a `Central` toca fora dela: relógios, microfone, motor, teclado e a janela da faixa. Passa por uma porta só para os testes
//! porem um mundo de mentira no lugar e provarem a ordem das coisas sem abrir nada.
//! `unsafe` aqui: os relógios da janela oculta e o Esc.
use crate::{
    central::Faixa,
    digitar,
    microfone::{Microfone, Som},
    servidor::{Noticia, Servidor},
};
use windows::{
    core::Result,
    Win32::{
        Foundation::HWND,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use winshell::{
    atalhos::Combo,
    ui::{self, Opcoes, Punho},
    voz::{Situacao, Voz},
};

/// O número do Esc entre os atalhos da janela.
const ESC: i32 = 1;

pub trait Mundo {
    /// Toca uma vez, daqui a tantos milissegundos. `None`: não toca mais.
    fn relogio(&self, h: HWND, qual: usize, ms: Option<u32>);
    /// O modelo está no PC.
    fn pronto(&self, v: &Voz) -> bool;
    fn motor(&self, so_processador: bool, avisar: Box<dyn Fn(Noticia) + Send>) -> Option<Servidor>;
    /// O motor parou com a placa de vídeo no comando.
    fn placa_falhou(&self);
    fn microfone(&self, aparelho: Option<String>, entrega: Box<dyn FnMut(Som) + Send>) -> Microfone;
    /// Nenhuma tecla de atalho está apertada.
    fn livre(&self) -> bool;
    fn segurando(&self, c: Combo) -> bool;
    /// Toma o Esc para a janela, ou o devolve.
    fn esc(&self, h: HWND, sim: bool);
    fn tem_onde(&self) -> bool;
    fn escrever(&self, t: &str) -> bool;
    fn copiar(&self, t: &str) -> bool;
    fn janela(&self, op: Opcoes, f: Faixa) -> Result<Punho>;
}

/// O de verdade.
pub struct Windows;
impl Mundo for Windows {
    fn relogio(&self, h: HWND, qual: usize, ms: Option<u32>) {
        unsafe {
            match ms {
                Some(ms) => {
                    SetTimer(Some(h), qual, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(h), qual);
                }
            }
        }
    }
    fn pronto(&self, v: &Voz) -> bool {
        v.pronto()
    }
    fn motor(&self, so_processador: bool, avisar: Box<dyn Fn(Noticia) + Send>) -> Option<Servidor> {
        Servidor::abrir(so_processador, avisar).ok()
    }
    fn placa_falhou(&self) {
        if Situacao::ler().placa.is_some() {
            Situacao::marcar_falha();
        }
    }
    fn microfone(&self, aparelho: Option<String>, entrega: Box<dyn FnMut(Som) + Send>) -> Microfone {
        Microfone::abrir(aparelho, entrega)
    }
    fn livre(&self) -> bool {
        digitar::livre()
    }
    fn segurando(&self, c: Combo) -> bool {
        digitar::segurando(c)
    }
    fn esc(&self, h: HWND, sim: bool) {
        unsafe {
            // Se outro programa já o tomou, resta tocar de novo e apagar.
            let _ = if sim { RegisterHotKey(Some(h), ESC, MOD_NOREPEAT, VK_ESCAPE.0 as u32) } else { UnregisterHotKey(Some(h), ESC) };
        }
    }
    fn tem_onde(&self) -> bool {
        digitar::tem_onde()
    }
    fn escrever(&self, t: &str) -> bool {
        digitar::escrever(t)
    }
    fn copiar(&self, t: &str) -> bool {
        digitar::copiar(t)
    }
    fn janela(&self, op: Opcoes, f: Faixa) -> Result<Punho> {
        ui::abrir(op, f)
    }
}
