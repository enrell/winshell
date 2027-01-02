//! winshell-janelas: a única parte do winshell que roda como administrador sem perguntar a cada vez. O Windows não deixa um
//! programa comum mover janelas de administrador; este move, a pedido do winshell, e não sabe fazer mais nada.
//!
//! - Quem liga é uma tarefa do Windows, criada na instalação, só quando existe uma janela dessas. Sai junto com o winshell.
//! - Só atende o `winshell.exe` da mesma pasta (`Program Files`, que um programa comum não altera), da mesma conta e sessão.
//! - Só aceita os quatro recados de `winshell::maos`. Não recebe texto, caminho nem comando, não abre nada e não lê teclado.
//! - Se o winshell cair, traz de volta para a tela as janelas que tinha movido.
//!
//! `unsafe` aqui: o canal, a conferência de quem fala e os pedidos ao Windows sobre janelas, que podem sumir a qualquer momento.
#![windows_subsystem = "windows"]
use std::collections::{HashMap, HashSet};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::FileSystem::ReadFile,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};
use winshell::{
    canal::{atender, Lado},
    maos::*,
};

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if let Err(e) = trabalhar() {
        std::process::exit(e.code().0);
    }
}
fn trabalhar() -> Result<()> {
    unsafe {
        let canal = atender(NOME, &["winshell.exe"], Lado::SoOuve)?;
        let mut antes: HashMap<i64, WINDOWPLACEMENT> = HashMap::new();
        let mut contornadas: HashSet<i64> = HashSet::new();
        loop {
            // Um a mais: um recado grande demais não passa por certo.
            let (mut b, mut n) = ([0u8; TAMANHO + 1], 0);
            match ReadFile(canal, Some(&mut b), Some(&mut n), None) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_MORE_DATA.to_hresult() => continue,
                Err(_) => break,
            }
            if let Some(r) = Recado::ler(&b[..n as usize]) {
                lembrar_contorno(r, &mut contornadas);
                fazer(r, &mut antes);
            }
        }
        for h in contornadas {
            contornar(HWND(h as _), DWMWA_COLOR_DEFAULT);
        }
        for (h, p) in antes {
            trazer(HWND(h as _), p);
        }
        let _ = CloseHandle(canal);
        Ok(())
    }
}

/// Uma janela comum, das que mudam de tamanho. Diálogos e pedaços de janela ficam de fora.
unsafe fn comum(h: HWND) -> bool {
    let e = GetWindowLongPtrW(h, GWL_STYLE) as u32;
    IsWindow(Some(h)).as_bool()
        && IsWindowVisible(h).as_bool()
        && e & WS_CHILD.0 == 0
        && e & WS_THICKFRAME.0 != 0
        && !GetWindow(h, GW_OWNER).is_ok_and(|d| !d.is_invalid())
}
unsafe fn fazer(r: Recado, antes: &mut HashMap<i64, WINDOWPLACEMENT>) {
    let h = HWND(r.janela() as _);
    if !comum(h) {
        antes.remove(&r.janela());
        return;
    }
    if !matches!(r, Recado::Contornar { .. }) && !antes.contains_key(&r.janela()) {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if GetWindowPlacement(h, &mut p).is_ok() {
            antes.insert(r.janela(), p);
        }
    }
    match r {
        Recado::Por { r, so_lugar, .. } => {
            let f = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS | if so_lugar { SWP_NOSIZE } else { SET_WINDOW_POS_FLAGS(0) };
            let _ = SetWindowPos(h, None, r.x, r.y, r.l, r.a, f);
        }
        Recado::Restaurar { .. } => {
            let _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
        Recado::Devolver { r, como, .. } => {
            let mostrar = match como {
                Como::Normal => SW_SHOWNOACTIVATE,
                Como::Minimizada => SW_SHOWMINNOACTIVE,
                Como::Maximizada => SW_SHOWMAXIMIZED,
            };
            let p = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                flags: WPF_ASYNCWINDOWPLACEMENT,
                showCmd: mostrar.0 as u32,
                ptMinPosition: POINT { x: -1, y: -1 },
                ptMaxPosition: POINT { x: -1, y: -1 },
                rcNormalPosition: RECT { left: r.x, top: r.y, right: r.x + r.l, bottom: r.y + r.a },
            };
            let _ = SetWindowPlacement(h, &p);
            antes.remove(&(h.0 as i64));
        }
        Recado::Contornar { cor, .. } => contornar(h, cor),
    }
}
unsafe fn contornar(h: HWND, cor: u32) {
    let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &cor as *const _ as _, 4);
}
/// As que estão com a cor do winshell. Se ele cair, ninguém mais pediria para tirá-la.
fn lembrar_contorno(r: Recado, l: &mut HashSet<i64>) {
    match r {
        Recado::Contornar { h, cor: DWMWA_COLOR_DEFAULT } => drop(l.remove(&h)),
        Recado::Contornar { h, .. } => drop(l.insert(h)),
        _ => {}
    }
}
/// Dá para ver um pedaço dela, com o título, e puxá-la?
fn a_vista(r: RECT, t: RECT) -> bool {
    r.right.min(t.right) - r.left.max(t.left) >= 160 && r.bottom.min(t.bottom) - r.top.max(t.top) >= 80 && r.top >= t.top - 20
}
/// O winshell acabou sem devolver esta: se ela não está à vista, volta para onde estava.
unsafe fn trazer(h: HWND, mut p: WINDOWPLACEMENT) {
    let mut r = RECT::default();
    if !comum(h) || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
        return;
    }
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let m = MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
    if m.is_invalid() || !GetMonitorInfoW(m, &mut i).as_bool() || !a_vista(r, i.rcMonitor) {
        p.flags = WPF_ASYNCWINDOWPLACEMENT;
        if p.showCmd != SW_SHOWMAXIMIZED.0 as u32 {
            p.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        }
        let _ = SetWindowPlacement(h, &p);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn lembra_quem_esta_com_contorno() {
        let mut l = HashSet::new();
        for (h, cor) in [(1, 0x00FF8800), (2, 0), (1, 0x00FF8800), (2, DWMWA_COLOR_DEFAULT), (3, DWMWA_COLOR_DEFAULT)] {
            lembrar_contorno(Recado::Contornar { h, cor }, &mut l);
        }
        lembrar_contorno(Recado::Restaurar { h: 1 }, &mut l);
        assert_eq!(l, HashSet::from([1]));
    }
    #[test]
    fn so_traz_a_que_nao_se_alcanca() {
        let t = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        let r = |x, y| RECT { left: x, top: y, right: x + 900, bottom: y + 700 };
        for (x, y) in [(-1900, 30), (-160, 1000), (-1920 - 740, -20)] {
            assert!(a_vista(r(x, y), t), "{x},{y}");
        }
        // Só uma beirada, o título acima da tela, ou no monitor do lado.
        for (x, y) in [(-159, 30), (-1900, 1001), (-1900, -21), (-1920 - 741, 30), (30, 30)] {
            assert!(!a_vista(r(x, y), t), "{x},{y}");
        }
    }
}
