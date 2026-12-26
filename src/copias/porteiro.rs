//! O porteiro. Quando um programa copia, guarda os dados na memória, esvazia a área de transferência do Windows e deixa só a promessa
//! de entregá-los (renderização adiada). A cada pedido, confere qual programa está lendo. Roda em linha própria, para que um programa
//! travado não trave a barra.
//!
//! Quem recebe: o programa em que você está, quem pede logo depois de você colar ou clicar, e os permitidos. Quem lê sozinho em segundo
//! plano é barrado.
//!
//! Limites conhecidos, medidos em `examples/copias.rs`: entre o Ctrl+C e a tomada o conteúdo está aberto; depois de uma entrega, também,
//! até ser recolhido; e um programa permitido pode ser usado por outro. O Windows não oferece meio de fechar essas brechas. As esperas
//! abaixo são folgadas de propósito: mexer na área de transferência enquanto um programa copia ou cola o faz falhar.
//!
//! `unsafe` aqui: mensagens, memória global e área de transferência, sempre na linha da janela do porteiro.
use super::{
    item::Copia,
    permissoes::{nome, Permissoes, Regra},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::Relaxed},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, SystemInformation::GetTickCount64, Threading::*},
        UI::{
            Input::{KeyboardAndMouse::*, *},
            WindowsAndMessaging::*,
        },
    },
};

pub enum Evento {
    Copiado {
        copia: Copia,
        origem: String,
    },
    /// `None`: o programa leu sem se identificar.
    Barrado(Option<String>),
    /// O que você escolheu já está na área de transferência.
    Pronto,
}
const ORDEM: u32 = WM_APP + 1;
/// Pedido de colagem vindo do teclado. wParam 1: sem formatação; 0: com a formatação de volta.
pub const COLAR: u32 = WM_APP + 3;
const CAPTURAR: usize = 1;
const REARMAR: usize = 2;
const EXPIRAR: usize = 3;
const FORMATAR: usize = 4;

/// Verdadeiro enquanto só o texto está sendo oferecido.
static SO_TEXTO: AtomicBool = AtomicBool::new(false);
static JANELA: AtomicIsize = AtomicIsize::new(0);
/// As teclas que o próprio winshell envia levam esta marca, para o gancho do teclado não as tomar por suas.
pub const MARCA: usize = 0x77736C6C;

/// O que fica entre um aviso de cópia privada (senhas) e ela sumir.
const EXPIRA_MS: u32 = 30_000;
/// Sossego exigido depois de uma cópia antes de tomá-la. Muitos programas copiam em etapas.
const ESPERA_COPIA_MS: u32 = 250;
/// Quanto os dados ficam à mão depois de entregues; quem cola costuma ler várias vezes.
const RECOLHER_MS: u32 = 1500;
/// Por quanto tempo um Ctrl+V ou clique autoriza a leitura que vem depois dele.
const GESTO_MS: u64 = 1500;
/// Logo depois de você colar, o porteiro não mexe em nada.
const COLANDO_MS: u64 = 700;
const LEITURAS_MONITOR: u32 = 2;
/// Interpretadores leem por comando, então estar em foco não basta: precisam de gesto ou permissão.
const SHELLS: [&str; 9] =
    ["powershell.exe", "pwsh.exe", "cmd.exe", "bash.exe", "sh.exe", "cat.exe", "wsl.exe", "cscript.exe", "wscript.exe"];
/// Terminais já colam só texto com Ctrl+Shift+V, e Ctrl+V neles é outra coisa.
const TERMINAIS: [&str; 12] = [
    "accela.exe",
    "windowsterminal.exe",
    "conhost.exe",
    "openconsole.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "mintty.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "kitty.exe",
    "wsl.exe",
];
/// Conteúdo do Office que só cola direito com o programa de origem no comando.
const OFFICE: [&str; 4] = ["Embed Source", "Embedded Object", "Link Source", "Biff12"];
/// Formatos OLE só funcionam enquanto o programa de origem é o dono.
const OLE: [&str; 11] = [
    "DataObject",
    "Ole Private Data",
    "Embed Source",
    "Embedded Object",
    "Link Source",
    "Object Descriptor",
    "Link Source Descriptor",
    "ObjectLink",
    "OwnerLink",
    "Native",
    "FileContents",
];
const ARQUIVOS: [&str; 4] = ["#15", "FileGroupDescriptorW", "FileGroupDescriptor", "Shell IDList Array"];

static GESTO: AtomicU64 = AtomicU64::new(0);
/// Você colou (Ctrl+V, Shift+Insert) ou clicou.
pub fn gesto() {
    GESTO.store(unsafe { GetTickCount64() }, Relaxed);
}
fn desde_gesto() -> u64 {
    unsafe { GetTickCount64() }.saturating_sub(GESTO.load(Relaxed))
}

// Teclado -------------------------------------------------------------------------------------------------------------------
fn apertada(v: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(v.0 as i32) < 0 }
}
/// Código sem função: evita que Ctrl+Shift sozinho troque o idioma do teclado.
const NADA: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Ctrl+V. Com `sem_shift`, solta o Shift que você ainda segura e o aperta de novo no fim.
pub fn enviar_colar(sem_shift: bool) {
    let shifts: Vec<VIRTUAL_KEY> = [VK_LSHIFT, VK_RSHIFT].into_iter().filter(|s| sem_shift && apertada(*s)).collect();
    let ctrl = apertada(VK_CONTROL);
    // (tecla, soltar?)
    let mut t = vec![];
    let toque = |t: &mut Vec<_>| t.extend([(NADA, false), (NADA, true)]);
    if !shifts.is_empty() {
        toque(&mut t);
        t.extend(shifts.iter().map(|s| (*s, true)));
    }
    if !ctrl {
        t.push((VK_CONTROL, false));
    }
    t.extend([(VK_V, false), (VK_V, true)]);
    if !ctrl {
        t.push((VK_CONTROL, true));
    }
    if !shifts.is_empty() {
        t.extend(shifts.iter().map(|s| (*s, false)));
        toque(&mut t);
    }
    let v: Vec<INPUT> = t
        .into_iter()
        .map(|(vk, solta)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, dwFlags: if solta { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: MARCA, ..Default::default() },
            },
        })
        .collect();
    // De uma vez, sem que outra entrada se misture.
    gesto();
    unsafe {
        SendInput(&v, size_of::<INPUT>() as i32);
    }
}
/// O gancho do teclado da barra pergunta aqui a cada V ou Insert que desce. `true`: a tecla é nossa e não deve chegar ao programa.
/// Nada do que é digitado é guardado.
pub fn tecla(vk: u16, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
    let h = JANELA.load(Relaxed);
    if h == 0 || win {
        return false;
    }
    let (v, insert) = (vk == VK_V.0, vk == VK_INSERT.0);
    if (v && ctrl) || (insert && shift) {
        gesto();
    }
    if !v || !ctrl || alt {
        return false;
    }
    let sem_formato = shift;
    // Ctrl+V logo depois de Ctrl+Shift+V: a formatação precisa voltar antes.
    if (sem_formato && terminal_em_foco()) || (!sem_formato && !SO_TEXTO.load(Relaxed)) {
        return false;
    }
    unsafe { PostMessageW(Some(HWND(h as _)), COLAR, WPARAM(sem_formato as usize), LPARAM(0)) }.is_ok()
}
fn terminal_em_foco() -> bool {
    unsafe { exe_da_janela(GetForegroundWindow()) }.is_some_and(|(_, e)| TERMINAIS.contains(&nome(&e).to_lowercase().as_str()))
}
/// Marca cada clique. Usa entrada bruta, que não atrasa o mouse como um gancho atrasaria.
unsafe extern "system" fn cliques(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_INPUT {
        let mut r = RAWINPUT::default();
        let mut n = size_of::<RAWINPUT>() as u32;
        let lido = GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some(&mut r as *mut _ as _), &mut n, size_of::<RAWINPUTHEADER>() as u32);
        // Os dez primeiros bits são os botões descendo e subindo.
        if lido != u32::MAX && r.header.dwType == RIM_TYPEMOUSE.0 && r.data.mouse.Anonymous.Anonymous.usButtonFlags & 0x3FF != 0 {
            gesto();
        }
    }
    DefWindowProcW(h, m, w, l)
}
unsafe fn janela_muda(classe: PCWSTR, f: WNDPROC) -> Result<HWND> {
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: f, hInstance: inst, lpszClassName: classe, ..Default::default() });
    CreateWindowExW(WINDOW_EX_STYLE(0), classe, None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None)
}
unsafe fn atender() {
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        DispatchMessageW(&m);
    }
}
fn ouvir_cliques() {
    unsafe {
        let Ok(h) = janela_muda(w!("WinshellCliques"), Some(cliques)) else { return };
        let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h };
        if RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32).is_ok() {
            atender();
        }
    }
}

// Porteiro ------------------------------------------------------------------------------------------------------------------
struct Atual {
    formatos: Vec<(u32, Vec<u8>)>,
    origem: String,
    lidos: HashMap<(String, u32), u32>,
}
struct Porteiro {
    h: HWND,
    atual: Option<Atual>,
    permissoes: Arc<Mutex<Permissoes>>,
    avisar: Box<dyn Fn(Evento)>,
    ordens: Receiver<Copia>,
    tentativas: u32,
    /// Quando os dados foram prometidos pela última vez.
    prometido: Cell<u64>,
    /// Entregas seguidas sem nenhum gesto seu.
    sozinhas: u32,
}
thread_local!(static P: RefCell<Option<Porteiro>> = const { RefCell::new(None) });

pub struct Controle {
    h: isize,
    tx: Sender<Copia>,
}
impl Controle {
    /// Põe um item do histórico na área de transferência. Um `Evento::Pronto` confirma.
    pub fn por(&self, c: Copia) {
        let _ = self.tx.send(c);
        unsafe {
            let _ = PostMessageW(Some(HWND(self.h as _)), ORDEM, WPARAM(0), LPARAM(0));
        }
    }
}
/// Assume a área de transferência. Vale até o programa acabar; chame uma vez só.
pub fn iniciar(permissoes: Arc<Mutex<Permissoes>>, avisar: impl Fn(Evento) + Send + 'static) -> Option<Controle> {
    let (tx, ordens) = channel();
    let (th, rh) = channel();
    std::thread::Builder::new()
        .name("porteiro".into())
        .spawn(move || unsafe {
            let Ok(h) = janela_muda(w!("WinshellPorteiro"), Some(ouvir)) else { return };
            P.set(Some(Porteiro {
                h,
                atual: None,
                permissoes,
                avisar: Box::new(avisar),
                ordens,
                tentativas: 0,
                prometido: Cell::new(0),
                sozinhas: 0,
            }));
            let _ = AddClipboardFormatListener(h);
            // O que já estava copiado antes de abrir.
            SetTimer(Some(h), CAPTURAR, 1, None);
            JANELA.store(h.0 as isize, Relaxed);
            let _ = th.send(h.0 as isize);
            atender();
        })
        .ok()?;
    let h = rh.recv().ok()?;
    let _ = std::thread::Builder::new().name("cliques".into()).spawn(ouvir_cliques);
    Some(Controle { h, tx })
}
unsafe extern "system" fn ouvir(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Esvaziar a área de transferência nos devolve uma mensagem no meio do trabalho: aí não há nada a fazer.
    let com = |f: &mut dyn FnMut(&mut Porteiro)| {
        P.with(|p| {
            if let Ok(mut p) = p.try_borrow_mut() {
                if let Some(p) = p.as_mut() {
                    f(p);
                }
            }
        })
    };
    match m {
        WM_CLIPBOARDUPDATE => com(&mut |p| p.mudou()),
        WM_RENDERFORMAT => com(&mut |p| p.pedido(w.0 as u32)),
        WM_TIMER => com(&mut |p| match w.0 {
            CAPTURAR => p.capturar(),
            REARMAR => p.rearmar(),
            EXPIRAR => p.expirar(),
            FORMATAR => {
                p.formatar();
            }
            _ => {}
        }),
        COLAR => com(&mut |p| p.colar(w.0 == 1)),
        ORDEM => com(&mut |p| {
            while let Ok(c) = p.ordens.try_recv() {
                p.por(c);
            }
        }),
        // Fechar não despeja o conteúdo na área de transferência, nem se outro programa mandar fechar.
        WM_CLOSE | WM_RENDERALLFORMATS | WM_DESTROYCLIPBOARD => {}
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

/// Processo e caminho do executável dono de uma janela.
unsafe fn exe_da_janela(j: HWND) -> Option<(u32, String)> {
    let mut pid = 0;
    if j.is_invalid() || GetWindowThreadProcessId(j, Some(&mut pid)) == 0 {
        return None;
    }
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut b = [0u16; 2048];
    let mut n = b.len() as u32;
    let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
    let _ = CloseHandle(p);
    r.ok()?;
    Some((pid, String::from_utf16_lossy(&b[..n as usize])))
}
/// `pid` é o do programa em que você está? Vale o dono da janela em foco, os donos de janelas dentro dela (WebView2, apps da Loja) e
/// outros processos do mesmo executável.
unsafe fn em_uso(pid: u32, exe: &str) -> bool {
    unsafe extern "system" fn cada(h: HWND, l: LPARAM) -> BOOL {
        let a = &mut *(l.0 as *mut (u32, bool));
        let mut p = 0;
        GetWindowThreadProcessId(h, Some(&mut p));
        a.1 |= p == a.0;
        (!a.1).into()
    }
    let f = GetForegroundWindow();
    if f.is_invalid() {
        return false;
    }
    let mut a = (pid, false);
    let l = LPARAM(&mut a as *mut _ as isize);
    if cada(f, l).as_bool() {
        let _ = EnumChildWindows(Some(f), Some(cada), l);
    }
    a.1 || exe_da_janela(f).is_some_and(|x| x.1.eq_ignore_ascii_case(exe))
}
unsafe fn copiar_global(h: HANDLE) -> Option<Vec<u8>> {
    let h = HGLOBAL(h.0);
    let n = GlobalSize(h);
    if n == 0 {
        return None;
    }
    let p = GlobalLock(h) as *const u8;
    if p.is_null() {
        return None;
    }
    let v = std::slice::from_raw_parts(p, n).to_vec();
    let _ = GlobalUnlock(h);
    Some(v)
}
unsafe fn novo_global(d: &[u8]) -> Option<HANDLE> {
    let h = GlobalAlloc(GMEM_MOVEABLE, d.len()).ok()?;
    let p = GlobalLock(h) as *mut u8;
    if p.is_null() {
        let _ = GlobalFree(Some(h));
        return None;
    }
    p.copy_from_nonoverlapping(d.as_ptr(), d.len());
    let _ = GlobalUnlock(h);
    Some(HANDLE(h.0))
}
unsafe fn nome_formato(f: u32) -> String {
    if f < 0xC000 {
        return format!("#{f}");
    }
    let mut b = [0u16; 256];
    let n = GetClipboardFormatNameW(f, &mut b);
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
unsafe fn id_formato(n: &str) -> u32 {
    match n.strip_prefix('#') {
        Some(x) => x.parse().unwrap_or(0),
        None => RegisterClipboardFormatW(&HSTRING::from(n)),
    }
}
const TEXTO: u32 = 13;
const DIB: u32 = 8;

impl Porteiro {
    unsafe fn em(&self, relogio: usize, ms: u32) {
        SetTimer(Some(self.h), relogio, ms, None);
    }
    unsafe fn parar(&self, relogios: &[usize]) {
        for r in relogios {
            let _ = KillTimer(Some(self.h), *r);
        }
    }
    unsafe fn e_minha(&self) -> bool {
        GetClipboardOwner().is_ok_and(|d| d == self.h)
    }
    unsafe fn mudou(&mut self) {
        if self.e_minha() {
            return;
        }
        self.tentativas = 0;
        // Cada novo aviso recomeça a espera.
        self.em(CAPTURAR, ESPERA_COPIA_MS);
    }
    /// Toma a cópia que outro programa acabou de fazer.
    unsafe fn capturar(&mut self) {
        let dono = GetClipboardOwner().unwrap_or_default();
        if dono == self.h {
            return self.parar(&[CAPTURAR]);
        }
        if desde_gesto() < COLANDO_MS && self.tentativas < 20 {
            self.tentativas += 1;
            return self.em(CAPTURAR, ESPERA_COPIA_MS);
        }
        // Ler e esvaziar esperam pela origem. Se ela está ocupada, espera sem segurar a área de transferência.
        if !dono.is_invalid() && self.tentativas < 20 && SendMessageTimeoutW(dono, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None).0 == 0 {
            self.tentativas += 1;
            return self.em(CAPTURAR, 500);
        }
        if OpenClipboard(Some(self.h)).is_err() {
            self.tentativas += 1;
            if self.tentativas < 200 {
                self.em(CAPTURAR, 10);
            } else {
                self.parar(&[CAPTURAR]);
            }
            return;
        }
        self.parar(&[CAPTURAR, EXPIRAR, REARMAR, FORMATAR]);
        SO_TEXTO.store(false, Relaxed);
        self.atual = None;
        self.tomar(dono);
        let _ = CloseClipboard();
    }
    /// Com a área de transferência aberta.
    unsafe fn tomar(&mut self, dono: HWND) {
        let mut fmts = vec![];
        let mut f = 0;
        loop {
            f = EnumClipboardFormats(f);
            if f == 0 {
                break;
            }
            fmts.push((f, nome_formato(f)));
        }
        let tem = |n: &str| fmts.iter().any(|x| x.1 == n);
        // Arquivos do Explorer e afins seguem como antes.
        if !(tem("#13") || tem("#8")) || ARQUIVOS.iter().any(|a| tem(a)) {
            return;
        }
        let origem = exe_da_janela(dono).map(|x| x.1).unwrap_or_default();
        // Dos formatos de imagem equivalentes, o Windows lista primeiro os originais.
        let onde = |n: &str| fmts.iter().position(|x| x.1 == n);
        let v5 = onde("#17").is_some_and(|a| onde("#8").is_none_or(|b| a < b));
        let mut copia = vec![];
        for (f, n) in &fmts {
            let fora = match *f {
                1 | 7 | 16 => tem("#13"),
                2 | 3 | 9 | 14 => true,
                17 => !v5,
                0x80..=0x8E | 0x200..=0x3FF => true,
                _ => OLE.contains(&n.as_str()),
            };
            if fora {
                continue;
            }
            if let Some(d) = GetClipboardData(*f).ok().and_then(|h| copiar_global(h)) {
                copia.push((*f, n.clone(), d));
            }
        }
        if !copia.iter().any(|c| c.0 == TEXTO || c.0 == DIB) {
            return;
        }
        let zero = |n: &str| copia.iter().any(|c| c.1 == n && c.2.starts_with(&[0; 4]));
        let privado = tem("ExcludeClipboardContentFromMonitorProcessing") || tem("Clipboard Viewer Ignore") || zero("CanIncludeInClipboardHistory");
        if !privado {
            let copia = Copia(copia.iter().map(|c| (c.1.clone(), c.2.clone())).collect());
            (self.avisar)(Evento::Copiado { copia, origem: origem.clone() });
        }
        // Origem travada ou conteúdo do Office: fica no histórico, e a área de transferência segue como estava.
        if (!dono.is_invalid() && IsHungAppWindow(dono).as_bool()) || OFFICE.iter().any(|f| tem(f)) {
            return;
        }
        self.sozinhas = 0;
        self.atual = Some(Atual { formatos: copia.into_iter().map(|c| (c.0, c.2)).collect(), origem, lidos: HashMap::new() });
        self.prometer();
        if privado {
            self.em(EXPIRAR, EXPIRA_MS);
        }
    }
    /// Com a área de transferência aberta: esvazia e anuncia os formatos sem entregar os dados.
    unsafe fn prometer(&self) {
        self.prometido.set(GetTickCount64());
        let _ = EmptyClipboard();
        let so_texto = SO_TEXTO.load(Relaxed);
        for (f, _) in self.atual.iter().flat_map(|a| &a.formatos).filter(|f| !so_texto || f.0 == TEXTO) {
            // Prometer sem dados devolve sempre um endereço nulo, que o Rust lê como erro.
            let _ = SetClipboardData(*f, None);
        }
    }
    unsafe fn abrir(&self, vezes: u32) -> bool {
        (0..vezes).any(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            OpenClipboard(Some(self.h)).is_ok()
        })
    }
    /// Ctrl+Shift+V (`sem_formato`), ou Ctrl+V logo depois dele: ajusta a oferta e então cola.
    unsafe fn colar(&mut self, sem_formato: bool) {
        let tem_texto = self.e_minha() && self.atual.as_ref().is_some_and(|a| a.formatos.iter().any(|f| f.0 == TEXTO));
        if sem_formato {
            // Imagem ou arquivos: não há formatação a tirar; o programa recebe o atalho original.
            if !tem_texto {
                return enviar_colar(false);
            }
            // Ocupada: melhor colar com formatação do que não colar.
            if self.abrir(40) {
                SO_TEXTO.store(true, Relaxed);
                self.prometer();
                let _ = CloseClipboard();
                self.em(FORMATAR, 1500);
            }
        } else {
            self.formatar();
        }
        enviar_colar(true);
    }
    /// Volta a oferecer todos os formatos.
    unsafe fn formatar(&mut self) {
        if self.e_minha() {
            if !self.abrir(40) {
                return self.em(FORMATAR, 200);
            }
            SO_TEXTO.store(false, Relaxed);
            self.prometer();
            let _ = CloseClipboard();
        }
        SO_TEXTO.store(false, Relaxed);
        self.parar(&[FORMATAR]);
    }
    unsafe fn pedido(&mut self, fmt: u32) {
        let quem = exe_da_janela(GetOpenClipboardWindow().unwrap_or_default());
        let Some(a) = &mut self.atual else { return };
        let Some((_, dados)) = a.formatos.iter().find(|f| f.0 == fmt) else { return };
        // O gesto só vale se veio depois da última promessa: assim, quem lê a cada aviso de mudança não aproveita o Ctrl+C ou o clique
        // que provocou a cópia.
        let com_gesto = desde_gesto() < GESTO_MS && GESTO.load(Relaxed) >= self.prometido.get();
        let mut monitor = false;
        let ok = match &quem {
            None => com_gesto,
            Some((pid, _)) if *pid == GetCurrentProcessId() => true,
            Some((pid, exe)) => match self.permissoes.lock().ok().and_then(|p| p.regra(exe)) {
                Some(Regra::Permitido) => true,
                Some(Regra::Monitor) => {
                    monitor = true;
                    let n = a.lidos.entry((exe.to_lowercase(), fmt)).or_insert(0);
                    *n += 1;
                    *n <= LEITURAS_MONITOR && !exe.eq_ignore_ascii_case(&a.origem)
                }
                Some(Regra::Barrado) => false,
                None => com_gesto || (!SHELLS.contains(&nome(exe).to_lowercase().as_str()) && em_uso(*pid, exe)),
            },
        };
        if !ok {
            return (self.avisar)(Evento::Barrado(quem.map(|q| q.1)));
        }
        let Some(h) = novo_global(dados) else { return };
        if SetClipboardData(fmt, Some(h)).is_err() {
            let _ = GlobalFree(Some(HGLOBAL(h.0)));
            return;
        }
        // Recolher gera um aviso de mudança. Um programa que lê a cada aviso faria isto girar para sempre; sem gesto seu, a espera
        // dobra a cada volta.
        if com_gesto {
            self.sozinhas = 0;
        }
        self.em(REARMAR, if monitor { RECOLHER_MS } else { RECOLHER_MS << self.sozinhas.min(5) });
        if !monitor && !com_gesto && self.prometido.get() != 0 {
            self.sozinhas += 1;
            self.prometido.set(0);
        }
    }
    /// Depois de entregar, recolhe os dados e volta à promessa.
    unsafe fn rearmar(&mut self) {
        if !self.e_minha() {
            return self.parar(&[REARMAR]);
        }
        // Você ainda está colando.
        if desde_gesto() < COLANDO_MS || !self.abrir(1) {
            return self.em(REARMAR, 200);
        }
        self.parar(&[REARMAR]);
        self.prometer();
        let _ = CloseClipboard();
    }
    unsafe fn expirar(&mut self) {
        if !self.e_minha() {
            return self.parar(&[EXPIRAR]);
        }
        if !self.abrir(1) {
            return self.em(EXPIRAR, 20);
        }
        self.parar(&[EXPIRAR]);
        self.atual = None;
        let _ = EmptyClipboard();
        let _ = CloseClipboard();
    }
    unsafe fn por(&mut self, c: Copia) {
        if !self.abrir(100) {
            return;
        }
        self.parar(&[EXPIRAR, REARMAR, CAPTURAR, FORMATAR]);
        SO_TEXTO.store(false, Relaxed);
        let formatos = c.0.into_iter().map(|(n, d)| (id_formato(&n), d)).filter(|f| f.0 != 0).collect();
        self.atual = Some(Atual { formatos, origem: String::new(), lidos: HashMap::new() });
        self.sozinhas = 0;
        self.prometer();
        let _ = CloseClipboard();
        (self.avisar)(Evento::Pronto);
    }
}

/// Impede outros programas da sua conta, sem administrador, de abrir a memória deste: nela ficam a chave e o que você copiou.
/// Só deixa consultar, esperar e encerrar.
pub fn proteger_processo() {
    use windows::Win32::Security::{Authorization::*, *};
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // OW restringe também o direito que o dono teria de mudar a regra.
        let regra = w!("D:P(A;;0x101401;;;OW)(A;;GA;;;SY)(A;;GA;;;BA)");
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(regra, SDDL_REVISION_1, &mut sd, None).is_ok() {
            let _ = SetKernelObjectSecurity(GetCurrentProcess(), DACL_SECURITY_INFORMATION, sd);
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
    }
}
