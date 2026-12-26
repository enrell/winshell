//! Os recados entre a barra e o programa do histórico. São mensagens de janela com números: nenhum texto copiado passa por aqui, e
//! quem mandar uma de fora consegue, no máximo, abrir ou fechar o painel.
//! `unsafe` aqui: achar a janela do outro e pôr uma mensagem na fila dela.
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

pub const PROGRAMA: &str = "winshell-copias.exe";
/// A janela oculta de cada lado.
pub const COPIAS: PCWSTR = w!("WinshellCopias");
pub const BARRA: PCWSTR = w!("WinshellBarra");

// Da barra para o histórico
/// Abre o painel, ou fecha se já estiver aberto. `lParam`: a janela em que você estava.
pub const ALTERNAR: u32 = WM_APP + 1;
/// A barra acabou de abrir e quer saber como estão as coisas.
pub const OI: u32 = WM_APP + 2;

// Do histórico para a barra
/// `wParam`: um `Estado`.
pub const ESTADO: u32 = WM_APP + 42;
/// Mais uma cópia guardada.
pub const NOVA: u32 = WM_APP + 43;

/// O que a barra precisa saber.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estado {
    /// O painel está à vista.
    pub aberto: bool,
    /// O histórico não está guardando: em uso por outro programa, sem chave ou com erro.
    pub parado: bool,
    /// O programa está de saída.
    pub saindo: bool,
}
impl Estado {
    pub fn numero(self) -> usize {
        self.aberto as usize | (self.parado as usize) << 1 | (self.saindo as usize) << 2
    }
    pub fn de(n: usize) -> Estado {
        Estado { aberto: n & 1 != 0, parado: n & 2 != 0, saindo: n & 4 != 0 }
    }
}

pub fn achar(quem: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowW(quem, None) }.ok().filter(|h| !h.is_invalid())
}
/// `false`: o outro lado não está aberto.
pub fn mandar(a: PCWSTR, m: u32, w: usize, l: isize) -> bool {
    achar(a).is_some_and(|h| unsafe { PostMessageW(Some(h), m, WPARAM(w), LPARAM(l)) }.is_ok())
}
/// A janela é do programa do histórico: para a barra, é como se fosse dela.
pub fn e_do_historico(h: HWND) -> bool {
    let dono = |h| {
        let mut p = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
        p
    };
    achar(COPIAS).is_some_and(|c| dono(c) == dono(h))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn ida_e_volta() {
        for n in 0..8 {
            assert_eq!(Estado::de(n).numero(), n);
        }
        assert_eq!(Estado::de(0), Estado::default());
    }
}
