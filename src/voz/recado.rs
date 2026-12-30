//! Os recados da barra para o programa de voz. São mensagens de janela sem texto nenhum: quem mandar uma de fora consegue, no máximo,
//! começar ou parar um ditado, que aparece na tela.
//! `unsafe` aqui: achar a janela do outro e pôr uma mensagem na fila dela.
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

pub const PROGRAMA: &str = "winshell-voz.exe";
/// A janela oculta dele. A das compilações de teste é outra: uma não manda na que você usa.
pub const VOZ: PCWSTR = if cfg!(debug_assertions) { w!("WinshellVozTeste") } else { w!("WinshellVoz") };

/// As teclas desceram.
pub const COMECAR: u32 = WM_APP + 1;
/// As teclas subiram: escreve o que ouviu.
pub const TERMINAR: u32 = WM_APP + 2;
/// Esc: joga fora.
pub const DESISTIR: u32 = WM_APP + 3;
/// Está aí?
pub const OI: u32 = WM_APP + 4;
/// Um toque: começa ou, se já está ouvindo, escreve o que ouviu. Quem sabe qual dos dois é ele, que pode ter parado por conta própria.
pub const ALTERNAR: u32 = WM_APP + 5;

/// `false`: ele não está aberto.
pub fn mandar(m: u32) -> bool {
    unsafe { FindWindowW(VOZ, None).ok().filter(|h| !h.is_invalid()).is_some_and(|h| PostMessageW(Some(h), m, WPARAM(0), LPARAM(0)).is_ok()) }
}
/// A mensagem que avisa a barra e o programa de voz de que algo mudou nos Ajustes.
pub fn aviso() -> u32 {
    thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.voz")) });
    M.with(|m| *m)
}
pub fn avisar() {
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), aviso(), WPARAM(0), LPARAM(0));
    }
}
