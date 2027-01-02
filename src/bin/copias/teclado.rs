//! Ouve só o que cola: Ctrl+V, Ctrl+Shift+V e Shift+Insert. É assim que o porteiro sabe que foi você quem pediu.
//! `unsafe` aqui: um gancho de teclado em linha própria, que nunca espera por nada.
use std::cell::Cell;
use windows::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount, Threading::*},
    UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winshell::copias::porteiro::{self, MARCA};

/// De quanto em quanto tempo se olha se o Windows não tirou o gancho, em milissegundos.
const CONFERE: u32 = 60_000;
/// Sem ser chamado por este tempo, com você usando o PC, ele pode ter sido tirado.
const CALADO: u32 = 30_000;
/// Recado para a própria linha: ponha um gancho novo.
const REFAZER: u32 = WM_APP + 1;
// Quando o gancho foi chamado pela última vez.
thread_local!(static CHAMADO: Cell<u32> = const { Cell::new(0) });

/// Está na hora de pôr um gancho novo no lugar deste? O Windows tira em silêncio o que demora a responder, e não há como perguntar se ele ainda está lá.
/// `calado` e `entrada`: há quanto tempo ele não é chamado, e há quanto tempo o PC não recebe nada, nem do mouse.
fn renovar(pedido: bool, calado: u32, entrada: u32) -> bool {
    pedido || calado >= CALADO && entrada.saturating_add(1000) < calado
}
fn sem_entrada(agora: u32) -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut i) }.as_bool() {
        agora.wrapping_sub(i.dwTime)
    } else {
        u32::MAX
    }
}

unsafe extern "system" fn gancho(c: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if c == HC_ACTION as i32 {
        CHAMADO.set(GetTickCount());
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let baixa = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
        if k.dwExtraInfo != MARCA {
            let desce = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            porteiro::mexeu(k.vkCode as u16, desce);
            if desce && porteiro::tecla(k.vkCode as u16, baixa(VK_CONTROL), baixa(VK_MENU), baixa(VK_SHIFT), baixa(VK_LWIN) || baixa(VK_RWIN)) {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, c, w, l)
}
/// Voltar do bloqueio, da suspensão ou de um pedido de administrador é trocar de tela: é quando o gancho mais se perde.
unsafe extern "system" fn trocou_de_tela(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let _ = PostThreadMessageW(GetCurrentThreadId(), REFAZER, WPARAM(0), LPARAM(0));
}
unsafe fn prender() -> Option<HHOOK> {
    CHAMADO.set(GetTickCount());
    SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), GetModuleHandleW(None).ok().map(|m| m.into()), 0).ok()
}
pub fn vigiar() {
    let _ = std::thread::Builder::new().name("teclado".into()).spawn(|| unsafe {
        // Com o PC cheio, quem demora a responder perde o gancho: esta linha, que quase não trabalha, passa na frente.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        SetWinEventHook(EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH, None, Some(trocou_de_tela), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut g = prender();
        // Se não prendeu, tenta de novo logo.
        let prazo = |g: &Option<HHOOK>| if g.is_some() { CONFERE } else { 1000 };
        let mut relogio = SetTimer(None, 0, prazo(&g), None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if !matches!(m.message, REFAZER | WM_TIMER) {
                continue;
            }
            let agora = GetTickCount();
            if g.is_none() || renovar(m.message == REFAZER, agora.wrapping_sub(CHAMADO.get()), sem_entrada(agora)) {
                // O velho sai antes: nunca há dois nossos.
                if let Some(g) = g.take() {
                    let _ = UnhookWindowsHookEx(g);
                }
                g = prender();
            }
            relogio = SetTimer(None, relogio, prazo(&g), None);
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn o_gancho_perdido_volta() {
        assert!(renovar(true, 0, 0), "voltou do bloqueio");
        // Você mexe no PC e ele não fica sabendo.
        assert!(renovar(false, CONFERE, 200) && renovar(false, u32::MAX, 0));
        // Ninguém usa o PC, ou ele acabou de ser chamado.
        assert!(!renovar(false, CONFERE, CONFERE) && !renovar(false, CONFERE, CONFERE - 16) && !renovar(false, CONFERE, u32::MAX));
        assert!(!renovar(false, 10, 10) && !renovar(false, CALADO - 1, 0));
    }
}
