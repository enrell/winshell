//! A barra do Explorer e o encaixe de janelas do Windows: fora de cena enquanto o winshell está de pé, e devolvidos sempre, até se ele cair.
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
// O encaixe do Windows ---------------------------------------------------------------------------------------------------------
/// O conjunto todo, que inclui soltar uma janela maximizada arrastando o título; encaixar ao arrastar até a borda; e esticar ao puxar uma
/// borda até o topo.
const ENCAIXE: [(SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_ACTION); 3] =
    [(SPI_GETWINARRANGING, SPI_SETWINARRANGING), (SPI_GETDOCKMOVING, SPI_SETDOCKMOVING), (SPI_GETSNAPSIZING, SPI_SETSNAPSIZING)];
fn ligado(i: usize) -> bool {
    let mut b = BOOL::default();
    unsafe { SystemParametersInfoW(ENCAIXE[i].0, 0, Some(&mut b as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok() && b.as_bool()
}
/// Vale só nesta sessão, sem gravar a escolha: ao reiniciar o PC tudo volta sozinho, mesmo que nada mais aconteça.
fn ligar(i: usize, sim: bool) {
    if ligado(i) != sim {
        unsafe {
            let _ = SystemParametersInfoW(ENCAIXE[i].1, sim as u32, Some(sim as usize as _), SPIF_SENDCHANGE);
        }
    }
}
/// O aviso que o próprio winshell causa ao mudar o encaixe: não é preciso refazer nada por causa dele.
pub fn aviso_do_encaixe(w: usize) -> bool {
    ENCAIXE.iter().any(|x| x.1 .0 as usize == w)
}
/// Quem encaixa janelas passa a ser o winshell. `arruma`: ele cuida de todas, e nada do Windows fica. Com elas soltas, arrastar uma janela
/// maximizada ainda a solta, porque isso é do Windows e não tem substituto.
pub fn dispensar_encaixe(arruma: bool) {
    let Some(p) = Preferencias::abrir("Shell") else { return };
    // Quem já tinha algo desligado continua com aquilo desligado depois.
    let era = p.numero("EncaixeNativo").unwrap_or_else(|| {
        let v = (0..3).fold(0, |v, i| v | (ligado(i) as u32) << i);
        p.gravar_numero("EncaixeNativo", v);
        v
    });
    ligar(0, !arruma && era & 1 != 0);
    ligar(1, false);
    ligar(2, false);
}
fn devolver_encaixe(p: &Preferencias) {
    if let Some(era) = p.numero("EncaixeNativo") {
        (0..3).for_each(|i| ligar(i, era >> i & 1 != 0));
        p.apagar("EncaixeNativo");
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
            devolver_encaixe(&p);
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

#[cfg(test)]
mod testes {
    use super::*;
    /// Mexe na sessão por um instante e devolve: só roda se pedido.
    #[test]
    #[ignore]
    fn encaixe_sai_e_volta() {
        for i in 0..3 {
            let era = ligado(i);
            ligar(i, !era);
            let mudou = ligado(i) != era;
            ligar(i, era);
            assert!(mudou && ligado(i) == era, "{i}");
        }
    }
}
