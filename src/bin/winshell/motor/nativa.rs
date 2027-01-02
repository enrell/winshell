//! A barra do Explorer e o encaixe de janelas do Windows: fora de cena enquanto o winshell está de pé, e devolvidos sempre, até se ele cair.
//! O `winshell-guarda` usa este mesmo arquivo: aqui nada depende do resto do motor.
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
use winshell::{copias::recado::BARRA, tela::Preferencias};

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
/// Só pede: com o Explorer ocupado, esperar por ele pararia a nossa barra.
fn mostrar(ver: bool) {
    for h in barra().into_iter().chain(todas(w!("Shell_SecondaryTrayWnd"))) {
        unsafe {
            if IsWindowVisible(h).as_bool() != ver {
                let _ = ShowWindowAsync(h, if ver { SW_SHOWNA } else { SW_HIDE });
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
/// Devolve se nada ficou por fazer.
pub fn devolver() -> bool {
    let p = Preferencias::abrir("Shell");
    let deu = p.as_ref().is_none_or(|p| {
        devolver_modo(p, |era| unsafe {
            let h = barra()?;
            SHAppBarMessage(ABM_SETSTATE, &mut dados(h, era as isize));
            Some(SHAppBarMessage(ABM_GETSTATE, &mut dados(h, 0)) as u32)
        })
    });
    if let Some(p) = p {
        devolver_encaixe(&p);
    }
    mostrar(true);
    deu
}
/// `pedir` põe a barra do Explorer neste modo e diz em qual ela ficou; `None`: ele não está aberto. O modo de antes só é esquecido depois que voltou:
/// senão, com o Explorer reiniciando bem nessa hora, a barra dele passaria a se esconder sozinha para sempre.
fn devolver_modo(p: &Preferencias, pedir: impl FnOnce(u32) -> Option<u32>) -> bool {
    let Some(era) = p.numero("BarraNativa") else { return true };
    let deu = pedir(era).is_some_and(|a| (a ^ era) & ABS_AUTOHIDE == 0);
    if deu {
        p.apagar("BarraNativa");
    }
    deu
}
/// Espera pelo Explorer, que pode ter caído junto. Se ele não volta, a próxima vez que o winshell sair termina o serviço.
pub fn devolver_esperando() {
    for _ in 0..120 {
        if de_pe() || devolver() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
/// Há uma barra nossa aberta?
fn de_pe() -> bool {
    unsafe { FindWindowW(BARRA, None) }.is_ok()
}
/// Abre quem devolve tudo se este programa acabar de qualquer jeito. Fora da instalação ele pode não estar na pasta: aí outra cópia deste faz as vezes dele.
pub fn chamar_guarda() {
    let (Ok(eu), pid) = (std::env::current_exe(), std::process::id().to_string()) else { return };
    if std::process::Command::new(eu.with_file_name("winshell-guarda.exe")).arg(&pid).spawn().is_err() {
        let _ = std::process::Command::new(eu).args(["--guarda", &pid]).spawn();
    }
}
/// Espera a barra acabar, por bem ou por mal. Devolve se não há outra no lugar dela.
pub fn esperar(pid: u32) -> bool {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, INFINITE);
            let _ = CloseHandle(h);
        }
    }
    !de_pe()
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn o_modo_de_antes_so_e_esquecido_depois_de_voltar() {
        winshell::tela::preferencias_de_teste();
        let p = Preferencias::abrir("Nativa").unwrap();
        for era in [0, ABS_AUTOHIDE, ABS_ALWAYSONTOP] {
            p.gravar_numero("BarraNativa", era);
            // O Explorer não está aberto, ou está e não obedeceu.
            assert!(!devolver_modo(&p, |_| None) && !devolver_modo(&p, |v| Some(v ^ ABS_AUTOHIDE)));
            assert_eq!(p.numero("BarraNativa"), Some(era));
            // O Windows não conta mais que ela está sempre por cima.
            assert!(devolver_modo(&p, |v| Some(v & ABS_AUTOHIDE)));
            assert_eq!(p.numero("BarraNativa"), None);
        }
        // Nada a devolver: nem se pergunta.
        assert!(devolver_modo(&p, |_| unreachable!()));
    }
    /// Só o aviso que nós mesmos causamos é deixado de lado: cores, tema, área livre e o resto têm de refazer a barra.
    #[test]
    fn so_cala_o_aviso_que_e_nosso() {
        for (le, grava) in ENCAIXE {
            assert!(aviso_do_encaixe(grava.0 as usize) && !aviso_do_encaixe(le.0 as usize), "{grava:?}");
        }
        for outro in [0, SPI_SETWORKAREA.0, SPI_SETNONCLIENTMETRICS.0, SPI_SETHIGHCONTRAST.0, SPI_SETCLIENTAREAANIMATION.0, SPI_SETDESKWALLPAPER.0] {
            assert!(!aviso_do_encaixe(outro as usize), "{outro}");
        }
    }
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
