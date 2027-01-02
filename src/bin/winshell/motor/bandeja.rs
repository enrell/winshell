//! Ícones da bandeja. Os programas procuram a janela `Shell_TrayWnd`; a nossa recebe primeiro e repassa tudo à do Explorer,
//! que continua completa: se o winshell sair, nenhum ícone se perde. Ela vive em linha própria: com o Explorer ocupado, repassar pode levar
//! segundos, e quem espera é o programa que chamou, não a barra.
use super::nativa;
use std::{
    rc::Rc,
    sync::{
        atomic::{AtomicIsize, Ordering::Relaxed},
        mpsc::channel,
        Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, Registry::*, Threading::*},
        UI::{Input::KeyboardAndMouse::GetDoubleClickTime, Shell::*, WindowsAndMessaging::*},
    },
};
use winshell::ui::{imagem, Pixels};

/// Chegaram ícones: a central lê com `chegaram`.
pub const CHEGARAM: u32 = WM_APP + 5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icone {
    pub dono: isize,
    pub id: u32,
    pub guid: Option<[u8; 16]>,
    pub aviso: u32,
    pub imagem: Option<Rc<Pixels>>,
    pub dica: String,
    pub oculto: bool,
    pub versao: u32,
    /// O programa e o número do ícone nele: continua igual depois de reiniciar o PC.
    pub chave: String,
}
#[derive(Debug, PartialEq)]
enum Pedido {
    Por(Mudanca),
    Tirar,
    Versao(u32),
}
#[derive(Debug, Default, PartialEq)]
struct Mudanca {
    aviso: Option<u32>,
    /// `Some(None)`: ficou sem imagem.
    imagem: Option<Option<Pixels>>,
    dica: Option<String>,
    oculto: Option<bool>,
    novo: bool,
}
/// O pedido de um programa, com a imagem já copiada.
pub struct Lido {
    dono: isize,
    id: u32,
    guid: Option<[u8; 16]>,
    pedido: Pedido,
}

/// Formato do `Shell_NotifyIcon` por dentro: assinatura, ação e a estrutura com ponteiros de 32 bits. Versões antigas são mais curtas.
fn ler(b: &[u8]) -> Option<Lido> {
    let n = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if n(0)? != 0x34753423 {
        return None;
    }
    let (acao, dono, id, marcas) = (n(4)?, n(12)? as i32 as isize, n(16)?, n(20)?);
    let guid = if marcas & 0x20 != 0 { b.get(944..960).and_then(|g| g.try_into().ok()) } else { None };
    let pedido = match acao {
        0 | 1 => Pedido::Por(Mudanca {
            novo: acao == 0,
            aviso: if marcas & 1 != 0 { n(24) } else { None },
            imagem: n(28).filter(|_| marcas & 2 != 0).and_then(|i| if i == 0 { Some(None) } else { copiar(i as i32 as isize).map(Some) }),
            dica: if marcas & 4 != 0 {
                b.get(32..288.min(b.len())).map(|t| {
                    String::from_utf16_lossy(&t.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>())
                })
            } else {
                None
            },
            oculto: if marcas & 8 != 0 && n(292)? & 1 != 0 { Some(n(288)? & 1 != 0) } else { None },
        }),
        2 => Pedido::Tirar,
        4 => Pedido::Versao(n(808)?),
        _ => return None,
    };
    Some(Lido { dono, id, guid, pedido })
}
/// Na hora: o programa pode apagar o ícone dele logo depois de avisar.
fn copiar(h: isize) -> Option<Pixels> {
    unsafe { CopyIcon(HICON(h as _)) }.ok().and_then(|c| imagem::de_hicon(c, true).ok())
}
/// As mensagens de um clique, na forma que a versão do programa dono espera: `w` e `l` de cada uma.
fn do_clique(x: &Icone, direito: bool, duplo: bool, p: POINT) -> Vec<(usize, isize)> {
    let desce = match (direito, duplo) {
        (false, false) => WM_LBUTTONDOWN,
        (false, true) => WM_LBUTTONDBLCLK,
        (true, false) => WM_RBUTTONDOWN,
        (true, true) => WM_RBUTTONDBLCLK,
    };
    let mut l = vec![desce, if direito { WM_RBUTTONUP } else { WM_LBUTTONUP }];
    if x.versao >= 3 {
        l.push(if direito { WM_CONTEXTMENU } else { NIN_SELECT });
    }
    let um = |m: u32| {
        if x.versao >= 4 {
            ((p.x as u16 as usize) | (p.y as u16 as usize) << 16, (m & 0xFFFF | x.id << 16) as isize)
        } else {
            (x.id as usize, m as isize)
        }
    };
    l.into_iter().map(um).collect()
}

#[derive(Default)]
pub struct Bandeja {
    pub icones: Vec<Icone>,
    ultimo: Option<(usize, bool, Instant)>,
}
impl Bandeja {
    /// Devolve se algo mudou na tela. Os de quem acabou sem avisar saem junto.
    pub fn receber(&mut self, l: Vec<Lido>) -> bool {
        let mudou = l.into_iter().fold(false, |m, l| self.um(l) | m);
        self.limpar() | mudou
    }
    fn um(&mut self, l: Lido) -> bool {
        let i = self.icones.iter().position(|x| if l.guid.is_some() { x.guid == l.guid } else { x.dono == l.dono && x.id == l.id });
        match (l.pedido, i) {
            (Pedido::Por(m), i) => {
                let i = match i {
                    Some(i) => i,
                    None if m.novo => {
                        self.icones.push(Icone { dono: l.dono, id: l.id, guid: l.guid, chave: chave(l.dono, l.id, &l.guid), ..Default::default() });
                        self.icones.len() - 1
                    }
                    None => return false,
                };
                let x = &mut self.icones[i];
                let antes = x.clone();
                x.dono = l.dono;
                x.id = l.id;
                if let Some(a) = m.aviso {
                    x.aviso = a;
                }
                if let Some(d) = m.dica {
                    x.dica = d;
                }
                if let Some(o) = m.oculto {
                    x.oculto = o;
                }
                if let Some(i) = m.imagem {
                    x.imagem = i.map(Rc::new);
                }
                *x != antes
            }
            (Pedido::Tirar, Some(i)) => {
                self.icones.remove(i);
                true
            }
            (Pedido::Versao(v), Some(i)) => {
                self.icones[i].versao = v;
                false
            }
            _ => false,
        }
    }
    /// Programas encerrados à força não avisam: o ícone sai quando a janela dona some.
    pub fn limpar(&mut self) -> bool {
        let n = self.icones.len();
        self.icones.retain(|i| unsafe { IsWindow(Some(HWND(i.dono as _))).as_bool() });
        n != self.icones.len()
    }
    /// Repassa o clique ao programa dono, na forma que a versão dele espera.
    pub fn clicar(&mut self, i: usize, direito: bool, p: POINT) {
        unsafe {
            let Some(x) = self.icones.get(i).cloned() else { return };
            let h = HWND(x.dono as _);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let duplo = self.ultimo.is_some_and(|(j, d, t)| j == i && d == direito && t.elapsed().as_millis() < GetDoubleClickTime() as u128);
            self.ultimo = if duplo { None } else { Some((i, direito, Instant::now())) };
            for (w, l) in do_clique(&x, direito, duplo, p) {
                let _ = PostMessageW(Some(h), x.aviso, WPARAM(w), LPARAM(l));
            }
        }
    }
}
/// Programa dono da janela, para saber de quem é o ícone.
pub fn processo(h: isize) -> u32 {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(HWND(h as _), Some(&mut p));
    }
    p
}
fn executavel(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]).to_lowercase())
    }
}
fn chave(dono: isize, id: u32, g: &Option<[u8; 16]>) -> String {
    let exe = executavel(processo(dono)).unwrap_or_default();
    match g {
        Some(g) => format!("{exe}|{}", g.iter().map(|b| format!("{b:02x}")).collect::<String>()),
        None => format!("{exe}|{id}"),
    }
}

// A nossa Shell_TrayWnd -------------------------------------------------------------------------------------------------------
/// O que a linha dela já recebeu e a barra ainda não leu.
static FILA: Mutex<Vec<Lido>> = Mutex::new(vec![]);
static CENTRAL: AtomicIsize = AtomicIsize::new(0);

fn fila() -> MutexGuard<'static, Vec<Lido>> {
    FILA.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn chegaram() -> Vec<Lido> {
    std::mem::take(&mut *fila())
}
/// A barra de verdade. Nos testes, uma de mentira.
fn explorer() -> Option<HWND> {
    #[cfg(test)]
    if let h @ 1.. = testes::EXPLORER.load(Relaxed) {
        return Some(HWND(h as _));
    }
    nativa::barra()
}
unsafe extern "system" fn ouvir(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // Qualquer programa pode mandar isto à barra do Windows; a nossa só sai com o winshell.
        WM_CLOSE => LRESULT(0),
        WM_COPYDATA | WM_COMMAND | WM_USER.. => repassar(m, w, l),
        _ => DefWindowProcW(h, m, w, l),
    }
}
/// Guarda o que é ícone e passa tudo adiante.
unsafe fn repassar(m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_COPYDATA && l.0 != 0 {
        let c = &*(l.0 as *const COPYDATASTRUCT);
        if c.dwData == 1 && !c.lpData.is_null() {
            if let Some(i) = ler(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize)) {
                fila().push(i);
                let _ = PostMessageW(Some(HWND(CENTRAL.load(Relaxed) as _)), CHEGARAM, WPARAM(0), LPARAM(0));
            }
        }
    }
    let Some(real) = explorer() else { return LRESULT((m == WM_COPYDATA) as isize) };
    let mut r = 0;
    SendMessageTimeoutW(real, m, w, l, SMTO_ABORTIFHUNG, 2000, Some(&mut r));
    LRESULT(r as isize)
}
pub fn criar(central: HWND) -> Result<HWND> {
    nascer(w!("Shell_TrayWnd"), central)
}
/// Só volta quando a janela já existe.
fn nascer(classe: PCWSTR, central: HWND) -> Result<HWND> {
    CENTRAL.store(central.0 as isize, Relaxed);
    let (tx, rx) = channel();
    let classe = classe.0 as usize;
    std::thread::Builder::new().name("bandeja".into()).spawn(move || unsafe {
        let c = PCWSTR(classe as _);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ouvir), lpszClassName: c, ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, c, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None);
        let _ = tx.send(h.clone().map(|h| h.0 as isize));
        let Ok(h) = h else { return };
        let mut g = MSG::default();
        while GetMessageW(&mut g, None, 0, 0).0 > 0 {
            DispatchMessageW(&g);
        }
        let _ = DestroyWindow(h);
    })?;
    rx.recv().unwrap_or_else(|_| Err(E_FAIL.into())).map(|h| HWND(h as _))
}
/// Só a linha dela pode desfazê-la. Espera: a do Explorer precisa ser a única antes de voltar à tela.
pub fn fechar(h: HWND) {
    let linha = unsafe { GetWindowThreadProcessId(h, None) };
    let quando = Instant::now();
    unsafe {
        let _ = PostThreadMessageW(linha, WM_QUIT, WPARAM(0), LPARAM(0));
        while IsWindow(Some(h)).as_bool() && quando.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
/// Faz algo com a do Explorer na frente por um instante. Um pedido de espaço na tela feito por este programa se perde se passar pela
/// nossa: o Windows responde que sim e não muda nada.
pub fn com_a_do_explorer(h: HWND, f: impl FnOnce()) {
    // Uma reserva pode acontecer no meio da abertura do Skydive. Respeita quem já estava à frente.
    let voltar = !h.is_invalid() && na_frente(h);
    if voltar {
        ceder(h);
    }
    f();
    if voltar {
        manter_na_frente(h);
    }
}
/// ITaskbarList::HrInit precisa encontrar a Shell_TrayWnd do Explorer, mesmo escondida.
/// Repassar mensagens não basta: o Windows escolhe a janela antes de mandar qualquer uma.
pub fn ceder(h: HWND) -> bool {
    let Some(real) = nativa::barra().filter(|_| !h.is_invalid()) else { return false };
    unsafe { SetWindowPos(h, Some(real), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).is_ok() }
}

pub fn abre_skydive(alvo: &str) -> bool {
    alvo.eq_ignore_ascii_case(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!Skydive")
        || alvo.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("openai-skydive-taskbar.exe"))
}

/// Também pode nascer pelo ChatGPT. Só consulta o executável para as classes usadas na abertura.
pub fn janela_skydive(h: HWND) -> Option<u32> {
    let mut b = [0u16; 80];
    let n = unsafe { GetClassNameW(h, &mut b) } as usize;
    if n < 23 {
        return None;
    }
    let classe = String::from_utf16_lossy(&b[..n]);
    if !classe.starts_with("OpenAI.Skydive.Taskbar.") && classe != "WinUIDesktopWin32WindowClass" {
        return None;
    }
    let pid = processo(h.0 as isize);
    executavel(pid)?.ends_with(r"\skydive\skydive.exe").then_some(pid)
}
/// É a nossa que os programas acham?
pub fn na_frente(h: HWND) -> bool {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok_and(|x| x == h)
}
/// Os programas acham a primeira da pilha; esta precisa continuar acima da do Explorer. Devolve se ela tinha ficado para trás.
pub fn manter_na_frente(h: HWND) -> bool {
    let atras = !na_frente(h);
    if atras {
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    atras
}
/// Pede a todos os programas que mandem seus ícones de novo, como quando o Explorer reinicia.
pub fn pedir_icones() {
    unsafe {
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
    }
}

/// Programas que você mandou o Windows deixar sempre à vista na bandeja dele. Serve de ponto de partida para a nossa.
pub fn promovidos() -> Vec<String> {
    unsafe {
        let mut v = vec![];
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Control Panel\\NotifyIconSettings"), None, KEY_READ, &mut k).is_err() {
            return v;
        }
        for i in 0..500 {
            let mut n = [0u16; 64];
            let mut t = n.len() as u32;
            if RegEnumKeyExW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut t, None, None, None, None).is_err() {
                break;
            }
            let sub = PCWSTR(n.as_ptr());
            let (mut sim, mut s) = (0u32, 4u32);
            if RegGetValueW(k, sub, w!("IsPromoted"), RRF_RT_REG_DWORD, None, Some(&mut sim as *mut _ as _), Some(&mut s)).is_err() || sim == 0 {
                continue;
            }
            let mut b = [0u16; 520];
            let mut s = size_of_val(&b) as u32;
            if RegGetValueW(k, sub, w!("ExecutablePath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut s)).is_ok() {
                let c = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
                if let Some(p) = caminho_inteiro(&c) {
                    v.push(p.to_lowercase());
                }
            }
        }
        let _ = RegCloseKey(k);
        v
    }
}
/// O Windows guarda pastas conhecidas pelo código delas: `{6D80…}\\Notepad++\\notepad++.exe`.
fn caminho_inteiro(c: &str) -> Option<String> {
    let Some(r) = c.strip_prefix('{') else { return Some(c.into()) };
    let (g, resto) = r.split_once('}')?;
    let g = GUID::try_from(g).ok()?;
    Some(format!("{}{resto}", super::apps::pasta(&g)?.display()))
}

#[cfg(test)]
mod testes {
    use super::*;
    pub static EXPLORER: AtomicIsize = AtomicIsize::new(0);
    /// Com o Explorer ocupado, quem espera é o programa que chamou: a barra já tem o ícone, com a imagem, e pode até sair.
    #[test]
    fn explorer_ocupado_nao_para_a_barra() {
        use std::sync::atomic::AtomicBool;
        static LIVRE: AtomicBool = AtomicBool::new(false);
        static ANTES: AtomicBool = AtomicBool::new(false);
        unsafe extern "system" fn ocupado(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_COPYDATA {
                ANTES.store(!fila().is_empty(), Relaxed);
                while !LIVRE.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                return LRESULT(7);
            }
            DefWindowProcW(h, m, w, l)
        }
        unsafe fn janela(classe: PCWSTR, f: WNDPROC) -> isize {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: f, lpszClassName: classe, ..Default::default() });
            CreateWindowExW(WS_EX_NOACTIVATE, classe, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap().0 as isize
        }
        unsafe {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(janela(w!("WinshellTesteExplorer"), Some(ocupado)));
                let mut g = MSG::default();
                while GetMessageW(&mut g, None, 0, 0).0 > 0 {
                    DispatchMessageW(&g);
                }
            });
            EXPLORER.store(rx.recv().unwrap(), Relaxed);
            let central = HWND(janela(w!("WinshellTesteCentral"), Some(ocupado)) as _);
            let h = nascer(w!("WinshellTesteNossaBandeja"), central).unwrap();
            assert_ne!(GetWindowThreadProcessId(h, None), GetCurrentThreadId());
            let (nossa, dono) = (h.0 as isize, central.0 as isize);
            let mandar = move || {
                let i = CreateIcon(None, 16, 16, 1, 32, [0u8; 32].as_ptr(), [0xFFu8; 1024].as_ptr()).unwrap();
                let mut p = pacote(0, 5, 2 | 4, "olá");
                p[12..16].copy_from_slice(&(dono as u32).to_le_bytes());
                p[28..32].copy_from_slice(&(i.0 as usize as u32).to_le_bytes());
                let c = COPYDATASTRUCT { dwData: 1, cbData: p.len() as u32, lpData: p.as_ptr() as _ };
                let r = SendMessageW(HWND(nossa as _), WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize)));
                let _ = DestroyIcon(i);
                r.0
            };
            let programa = std::thread::spawn(mandar);
            let mut g = MSG::default();
            assert!(GetMessageW(&mut g, Some(central), CHEGARAM, CHEGARAM).as_bool());
            LIVRE.store(true, Relaxed);
            assert_eq!(programa.join().unwrap(), 7);
            assert!(ANTES.load(Relaxed), "a barra só soube depois do Explorer");
            let mut b = Bandeja::default();
            assert!(b.receber(chegaram()));
            let i = b.icones[0].imagem.clone().expect("sem imagem");
            assert!((i.l, i.a) == (16, 16) && i.dados.iter().all(|x| *x == 0xFF));
            // Ninguém de fora a fecha; nós, sim, até no meio de um pedido.
            SendMessageW(h, WM_CLOSE, None, None);
            assert!(IsWindow(Some(h)).as_bool());
            LIVRE.store(false, Relaxed);
            let programa = std::thread::spawn(mandar);
            assert!(GetMessageW(&mut g, Some(central), CHEGARAM, CHEGARAM).as_bool());
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(20));
                LIVRE.store(true, Relaxed);
            });
            fechar(h);
            assert!(!IsWindow(Some(h)).as_bool());
            let _ = programa.join();
            let _ = PostMessageW(Some(HWND(EXPLORER.swap(0, Relaxed) as _)), WM_QUIT, WPARAM(0), LPARAM(0));
            let _ = DestroyWindow(central);
        }
    }
    #[test]
    fn o_clique_chega_como_cada_versao_espera() {
        let x = |versao| Icone { id: 9, versao, ..Default::default() };
        let p = POINT { x: -5, y: 300 };
        let (l, r) = ((WM_LBUTTONDOWN as isize, WM_LBUTTONUP as isize), (WM_RBUTTONDOWN as isize, WM_RBUTTONUP as isize));
        assert_eq!(do_clique(&x(0), false, false, p), [(9, l.0), (9, l.1)]);
        assert_eq!(do_clique(&x(0), false, true, p), [(9, WM_LBUTTONDBLCLK as isize), (9, l.1)]);
        assert_eq!(do_clique(&x(3), true, false, p), [(9, r.0), (9, r.1), (9, WM_CONTEXTMENU as isize)]);
        // Na versão 4 vão juntos o ponto, que pode ser negativo com um monitor à esquerda, e o número do ícone.
        for (w, m) in do_clique(&x(4), false, false, p) {
            assert_eq!(((w & 0xFFFF) as u16 as i16, (w >> 16) as u16 as i16, m >> 16), (-5, 300, 9));
        }
        assert_eq!(do_clique(&x(4), false, false, p).last().unwrap().1 & 0xFFFF, NIN_SELECT as isize);
    }
    /// Quem foi encerrado à força não avisa: o ícone dele sai assim que chega qualquer outro recado.
    #[test]
    fn o_de_quem_acabou_sai_com_o_proximo() {
        let viva = unsafe { GetDesktopWindow() }.0 as isize;
        let mut b = Bandeja { icones: vec![Icone { dono: 77, id: 1, ..Default::default() }, Icone { dono: viva, id: 2, ..Default::default() }], ..Default::default() };
        assert!(b.receber(vec![ler(&pacote(1, 8, 4, "de outro")).unwrap()]));
        assert_eq!(b.icones.iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
        assert!(!b.receber(vec![]));
    }
    fn por(b: &mut Bandeja, p: &[u8]) -> bool {
        ler(p).is_some_and(|l| b.um(l))
    }
    #[test]
    fn entrada_do_skydive() {
        assert!(abre_skydive(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!Skydive"));
        assert!(abre_skydive(r"SHELL:APPSFOLDER\openai.codex_2p2nqsd0c76g0!skydive"));
        assert!(abre_skydive(r"C:\Apps\openai-skydive-taskbar.exe"));
        assert!(!abre_skydive(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App"));
        assert!(!abre_skydive(r"shell:AppsFolder\Outro!Skydive"));
        assert!(!abre_skydive(r"C:\Apps\outro-openai-skydive-taskbar.exe"));
    }
    fn pacote(acao: u32, id: u32, marcas: u32, dica: &str) -> Vec<u8> {
        let mut b = vec![0u8; 964];
        let mut p = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        p(0, 0x34753423);
        p(4, acao);
        p(8, 956);
        p(12, 77);
        p(16, id);
        p(20, marcas);
        p(24, 1025);
        p(288, 1);
        p(292, 1);
        p(808, 4);
        for (i, c) in dica.encode_utf16().enumerate() {
            b[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        b
    }
    #[test]
    fn poe_muda_e_tira() {
        let mut b = Bandeja::default();
        assert!(!por(&mut b, &pacote(1, 5, 4, "antes de existir")));
        assert!(por(&mut b, &pacote(0, 5, 5, "olá")));
        assert_eq!((b.icones[0].dono, b.icones[0].aviso, b.icones[0].dica.as_str(), b.icones[0].oculto), (77, 1025, "olá", false));
        assert!(!por(&mut b, &pacote(1, 5, 4, "olá")));
        por(&mut b, &pacote(4, 5, 0, ""));
        assert_eq!(b.icones[0].versao, 4);
        assert!(por(&mut b, &pacote(1, 5, 8, "")));
        assert!(b.icones[0].oculto);
        assert!(!por(&mut b, &pacote(2, 6, 0, "")));
        assert!(por(&mut b, &pacote(2, 5, 0, "")));
        assert!(b.icones.is_empty());
    }
    #[test]
    fn ignora_o_que_nao_entende() {
        let mut b = Bandeja::default();
        // As estruturas antigas são mais curtas, e um programa pode mandar qualquer coisa: cada corte possível, com cada ação.
        for n in 0..964 {
            for acao in 0..6 {
                por(&mut b, &pacote(acao, 1, 0x2D, "x")[..n]);
            }
        }
        por(&mut b, &[0xFF; 964]);
        assert!(b.icones.len() <= 1);
        // A mais antiga acaba na dica, que tem 64 letras: serve do mesmo jeito.
        let (mut b, longa) = (Bandeja::default(), "é".repeat(200));
        assert!(por(&mut b, &pacote(0, 3, 5, &longa[..126])[..160]));
        assert_eq!((b.icones[0].aviso, b.icones[0].dica.chars().count()), (1025, 63));
        // Sem o fim marcado, a dica para onde a estrutura acaba.
        assert!(por(&mut b, &pacote(1, 3, 4, &longa[..254])[..161]));
        assert_eq!(b.icones[0].dica.chars().count(), 64);
    }
    #[test]
    fn guid_vence_a_janela() {
        let mut b = Bandeja::default();
        let mut p = pacote(0, 1, 0x24, "a");
        p[944] = 9;
        por(&mut b, &p);
        p[12] = 99;
        por(&mut b, &p);
        assert_eq!(b.icones.len(), 1);
        assert_eq!(b.icones[0].dono, 99);
    }
}
