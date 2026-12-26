//! O mouse andou: avisa a janela central, no máximo vinte e cinco vezes por segundo. Não se lê para onde nem com que botão; quem pergunta
//! onde o ponteiro está é a central, e só ela decide se o foco muda. Existe só enquanto a escolha está ligada.
//! `unsafe` aqui: uma janela só de mensagens, em linha própria, que o Windows avisa sem que nada passe por nós antes de chegar aos programas.
use std::time::{Duration, Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::{Input::*, WindowsAndMessaging::*},
    },
};

pub const ANDOU: u32 = WM_APP + 11;
const PASSO: Duration = Duration::from_millis(40);

/// Solto, a linha acaba e o Windows para de avisar.
pub struct Ponteiro(u32);
impl Ponteiro {
    pub fn seguir(central: isize) -> Option<Ponteiro> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("ponteiro".into())
            .stack_size(128 * 1024)
            .spawn(move || unsafe {
                let mut m = MSG::default();
                // Cria a fila de mensagens antes de contar quem somos: o pedido de acabar não pode se perder.
                let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
                let h = janela();
                let _ = tx.send(h.is_some().then(|| GetCurrentThreadId()));
                if let Some(h) = h {
                    ouvir(h, central);
                }
            })
            .ok()?;
        rx.recv().ok().flatten().map(Ponteiro)
    }
}
impl Drop for Ponteiro {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
fn mouse(marcas: RAWINPUTDEVICE_FLAGS, h: HWND) -> bool {
    let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: marcas, hwndTarget: h };
    unsafe { RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32) }.is_ok()
}
unsafe fn janela() -> Option<HWND> {
    let inst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
    let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None).ok()?;
    if mouse(RIDEV_INPUTSINK, h) {
        return Some(h);
    }
    let _ = DestroyWindow(h);
    None
}
unsafe fn ouvir(h: HWND, central: isize) {
    let mut m = MSG::default();
    let mut ultimo: Option<Instant> = None;
    let mut marcado = false;
    let avisar = || {
        let _ = PostMessageW(Some(HWND(central as _)), ANDOU, WPARAM(0), LPARAM(0));
    };
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        match m.message {
            WM_INPUT if !marcado => match ultimo.map(|t| t.elapsed()).filter(|t| *t < PASSO) {
                None => {
                    ultimo = Some(Instant::now());
                    avisar();
                }
                // O fim do movimento também conta: olha de novo quando o prazo acabar.
                Some(t) => marcado = SetTimer(Some(h), 1, (PASSO - t).as_millis() as u32 + 1, None) != 0,
            },
            WM_TIMER => {
                let _ = KillTimer(Some(h), 1);
                (marcado, ultimo) = (false, Some(Instant::now()));
                avisar();
            }
            _ => {}
        }
        DispatchMessageW(&m);
    }
    mouse(RIDEV_REMOVE, HWND::default());
    let _ = DestroyWindow(h);
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Liga e desliga várias vezes seguidas, como quem mexe nos Ajustes.
    #[test]
    fn liga_e_solta() {
        for _ in 0..5 {
            let p = Ponteiro::seguir(0);
            drop(p);
        }
    }
}
