//! A barra do Explorer: esconder enquanto a nossa está de pé e devolver sempre, até se o winshell cair.
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
use winshell::tela::Preferencias;

fn todas(classe: PCWSTR) -> Vec<HWND> {
    let mut v = vec![];
    let mut h = None;
    unsafe {
        while let Ok(x) = FindWindowExW(None, h, classe, None) {
            if x.is_invalid() {
                break;
            }
            v.push(x);
            h = Some(x);
        }
    }
    v
}
/// A do Explorer, nunca a nossa nem a de outro winshell: só ela tem os filhos da bandeja.
pub fn barra() -> Option<HWND> {
    todas(w!("Shell_TrayWnd")).into_iter().find(|h| unsafe {
        let mut p = 0;
        GetWindowThreadProcessId(*h, Some(&mut p));
        p != std::process::id() && FindWindowExW(Some(*h), None, w!("TrayNotifyWnd"), None).is_ok_and(|f| !f.is_invalid())
    })
}
fn dados(h: HWND, v: isize) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, lParam: LPARAM(v), ..Default::default() }
}
fn mostrar(ver: bool) {
    for h in barra().into_iter().chain(todas(w!("Shell_SecondaryTrayWnd"))) {
        unsafe {
            if IsWindowVisible(h).as_bool() != ver {
                let _ = ShowWindow(h, if ver { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }
}
/// O modo de antes fica guardado: vale até depois de uma queda de energia com a barra escondida.
pub fn esconder() {
    unsafe {
        if let Some(h) = barra() {
            if let Some(p) = Preferencias::abrir("Shell") {
                if p.numero("BarraNativa").is_none() {
                    p.gravar_numero("BarraNativa", SHAppBarMessage(ABM_GETSTATE, &mut dados(h, 0)) as u32);
                }
            }
            if SHAppBarMessage(ABM_GETSTATE, &mut dados(h, 0)) as u32 & ABS_AUTOHIDE == 0 {
                SHAppBarMessage(ABM_SETSTATE, &mut dados(h, ABS_AUTOHIDE as isize));
            }
        }
        mostrar(false);
    }
}
/// O Explorer às vezes volta a mostrar a barra dele sozinho.
pub fn manter_escondida() {
    mostrar(false);
}
pub fn devolver() {
    unsafe {
        let p = Preferencias::abrir("Shell");
        if let (Some(h), Some(v)) = (barra(), p.as_ref().and_then(|p| p.numero("BarraNativa"))) {
            SHAppBarMessage(ABM_SETSTATE, &mut dados(h, v as isize));
        }
        if let Some(p) = p {
            p.apagar("BarraNativa");
        }
        mostrar(true);
    }
}
/// Processo separado que só espera o winshell acabar, por bem ou por mal, e devolve a barra.
pub fn guardar(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, INFINITE);
            let _ = CloseHandle(h);
        }
        if FindWindowW(super::sistema::CLASSE, None).is_err() {
            super::mover::resgatar();
            devolver();
        }
    }
}
