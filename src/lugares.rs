//! Onde as janelas ficam: o monitor principal, as contas entre pixels lógicos e os da tela, o recorte e o espaço reservado.
//! `unsafe` aqui: consultas e ordens simples do Windows sobre janelas nossas, com estruturas que vivem durante a chamada.
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use crate::ui::{ret, Punho, Ret};

/// O monitor em que a barra está.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tela {
    pub monitor: isize,
    pub r: RECT,
    pub dpi: u32,
}
impl Tela {
    pub fn principal() -> Tela {
        unsafe {
            let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            // Entre um monitor sair e outro entrar pode não haver nenhum: vale um tamanho qualquer até o próximo aviso.
            if !GetMonitorInfoW(m, &mut i).as_bool() || i.rcMonitor.right <= i.rcMonitor.left {
                i.rcMonitor = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
            }
            Tela { monitor: m.0 as isize, r: i.rcMonitor, dpi: x.max(48) }
        }
    }
    pub fn escala(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
    pub fn tamanho(&self) -> (f32, f32) {
        let e = self.escala();
        ((self.r.right - self.r.left) as f32 / e, (self.r.bottom - self.r.top) as f32 / e)
    }
    /// Do monitor, em pixels lógicos, para a tela.
    pub fn na_tela(&self, r: Ret) -> RECT {
        let c = caber(r, self.escala());
        RECT { left: self.r.left + c.left, top: self.r.top + c.top, right: self.r.left + c.right, bottom: self.r.top + c.bottom }
    }
    /// Onde a janela começa no monitor, em pixels lógicos.
    pub fn origem(&self, j: RECT) -> (f32, f32) {
        let e = self.escala();
        ((j.left - self.r.left) as f32 / e, (j.top - self.r.top) as f32 / e)
    }
}
/// Arredonda para fora: nada do desenho fica de fora do recorte.
pub fn caber(r: Ret, e: f32) -> RECT {
    let f = |v: f32| (v * e + 0.01).floor() as i32;
    let c = |v: f32| (v * e - 0.01).ceil() as i32;
    RECT { left: f(r.x), top: f(r.y), right: c(r.direita()), bottom: c(r.base()) }
}

/// Fora deste retângulo a janela não existe: nem desenho, nem mouse.
pub fn recortar(p: Punho, r: RECT) {
    if p.existe() {
        unsafe {
            let g = CreateRectRgn(r.left, r.top, r.right, r.bottom);
            if SetWindowRgn(p.h, Some(g), true) == 0 {
                let _ = DeleteObject(g.into());
            }
        }
    }
}
/// Traz para cima de tudo sem tomar o teclado de ninguém.
pub fn mostrar_em_cima(h: HWND, sim: bool) {
    unsafe {
        let _ = SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | if sim { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
        );
    }
}
/// A janela nasce com a escala do sistema, que pode não ser a do monitor: quando difere, o aviso de mudança de escala a acerta.
pub fn por(p: Punho, r: RECT, dpi: u32, sabe: u32) {
    if dpi == sabe {
        p.por(r);
    } else if p.existe() {
        unsafe {
            SendMessageW(p.h, WM_DPICHANGED, Some(WPARAM((dpi | dpi << 16) as usize)), Some(LPARAM(&r as *const RECT as isize)));
        }
    }
}

/// Traz a nossa janela, ou outra, para a frente. O Windows só obedece a quem recebeu a última entrada: um movimento vazio do mouse, de zero pixels, resolve.
pub fn por_na_frente(h: HWND) {
    unsafe {
        if GetForegroundWindow() == h {
            return;
        }
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
        if !SetForegroundWindow(h).as_bool() {
            let frente = GetForegroundWindow();
            // Ligados, os dois programas andam juntos: o da frente, se travou, travaria este.
            if !responde(frente) {
                return;
            }
            let eu = GetCurrentThreadId();
            let outro = GetWindowThreadProcessId(frente, None);
            let _ = AttachThreadInput(eu, outro, true);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(eu, outro, false);
        }
    }
}
/// Aberta como administrador: não obedece a um programa que não é.
pub fn de_administrador(h: isize) -> bool {
    let nada = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | SWP_NOSENDCHANGING;
    unsafe { SetWindowPos(HWND(h as _), None, 0, 0, 0, 0, nada) }.is_err_and(|e| e.code() == E_ACCESSDENIED)
}
/// Uma das ordens do menu do título: `SC_RESTORE`, `SC_MINIMIZE` ou `SC_CLOSE`. Uma janela de administrador recusa qualquer outro pedido de um programa
/// que não é; estas o Windows deixa passar, e a barra dele também depende disso.
pub fn pedir(h: isize, ordem: u32, administrador: bool) {
    unsafe {
        let h = HWND(h as _);
        let _ = match ordem {
            _ if administrador => PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(ordem as usize), LPARAM(0)),
            SC_CLOSE => PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)),
            SC_MINIMIZE => ShowWindowAsync(h, SW_MINIMIZE).ok(),
            _ => ShowWindowAsync(h, SW_RESTORE).ok(),
        };
    }
}
/// Responde agora? O Windows só dá uma janela como parada depois de 5 segundos.
fn responde(h: HWND) -> bool {
    unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None) }.0 != 0
}

/// Mensagem que o Windows manda sobre o espaço reservado.
pub const APPBAR: u32 = WM_APP + 4;
/// De que lado da tela fica o espaço reservado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lado {
    Topo,
    Baixo,
}
fn dados(h: HWND, r: RECT, l: Lado) -> APPBARDATA {
    let lado = if l == Lado::Topo { ABE_TOP } else { ABE_BOTTOM };
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, uCallbackMessage: APPBAR, uEdge: lado, rc: r, ..Default::default() }
}
/// Reserva um lado da tela: janelas maximizadas não entram nele.
pub fn reservar(h: HWND, r: RECT, l: Lado) {
    unsafe {
        let mut d = dados(h, r, l);
        SHAppBarMessage(ABM_NEW, &mut d);
        SHAppBarMessage(ABM_SETPOS, &mut d);
    }
}
/// As janelas respeitam mesmo o espaço?
pub fn reservada(r: RECT, l: Lado) -> bool {
    unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // Sem monitor não há o que conferir.
        !GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTOPRIMARY), &mut i).as_bool() || if l == Lado::Topo { i.rcWork.top >= r.bottom } else { i.rcWork.bottom <= r.top }
    }
}
pub fn liberar(h: HWND) {
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut dados(h, RECT::default(), Lado::Topo));
    }
}

/// Uma faixa de `alto` no topo do monitor.
pub fn no_topo((l, _): (f32, f32), alto: f32) -> Ret {
    ret(0.0, 0.0, l, alto)
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Quem parou há menos de 5 segundos ainda não é marcado pelo Windows, mas já travaria quem se ligasse a ele.
    #[test]
    fn sabe_na_hora_quem_nao_responde() {
        use std::sync::mpsc::channel;
        let (tx, rx) = channel();
        let (acordar, dormindo) = channel::<()>();
        let programa = std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(WS_EX_NOACTIVATE, windows::core::w!("STATIC"), None, WS_POPUP, -20000, 0, 10, 10, None, None, None, None).unwrap();
            tx.send(h.0 as isize).unwrap();
            let mut g = MSG::default();
            while GetMessageW(&mut g, None, 0, 0).as_bool() {
                if g.message == WM_APP {
                    tx.send(0).unwrap();
                    dormindo.recv().unwrap();
                }
            }
            let _ = DestroyWindow(h);
        });
        let h = HWND(rx.recv().unwrap() as _);
        // Num PC ocupado a resposta pode demorar; só não pode nunca vir.
        let volta = || (0..100).any(|_| responde(h));
        assert!(volta());
        unsafe { PostMessageW(Some(h), WM_APP, WPARAM(0), LPARAM(0)) }.unwrap();
        rx.recv().unwrap();
        assert!(!responde(h) && !unsafe { IsHungAppWindow(h) }.as_bool());
        acordar.send(()).unwrap();
        assert!(volta());
        unsafe { PostMessageW(Some(h), WM_QUIT, WPARAM(0), LPARAM(0)) }.unwrap();
        programa.join().unwrap();
        // Uma que já fechou, ou nenhuma na frente.
        assert!(!responde(h) && !responde(HWND::default()));
    }
    #[test]
    fn contas_com_escala() {
        let t = Tela { monitor: 0, r: RECT { left: -1920, top: 100, right: 0, bottom: 1180 }, dpi: 144 };
        assert_eq!(t.tamanho(), (1280.0, 720.0));
        let j = t.na_tela(no_topo(t.tamanho(), 44.0));
        assert_eq!((j.left, j.top, j.right, j.bottom), (-1920, 100, 0, 166));
        assert_eq!(t.origem(j), (0.0, 0.0));
        let c = caber(ret(10.2, 3.0, 100.0, 7.4), 1.0);
        assert_eq!((c.left, c.top, c.right, c.bottom), (10, 3, 111, 11));
        let c = caber(ret(10.0, 3.0, 100.0, 7.0), 1.0);
        assert_eq!((c.left, c.top, c.right, c.bottom), (10, 3, 110, 10));
    }
    #[test]
    fn sempre_ha_um_monitor() {
        let t = Tela::principal();
        assert!(t.tamanho().0 > 0.0 && t.dpi >= 48);
    }
}
