//! O porteiro. Quando um programa copia, guarda os dados na memória, esvazia a área de transferência do Windows e deixa só a promessa
//! de entregá-los (renderização adiada). A cada pedido, confere qual programa está lendo. Roda em linha própria, para que um programa
//! travado não trave a barra. Aqui fica a parte do Windows; o que ele decide está em `regras`.
//!
//! Quem recebe: o programa em que você está, quem pede logo depois de você colar ou clicar, e os permitidos. Quem lê sozinho em segundo
//! plano é barrado.
//!
//! Limites conhecidos, medidos em `examples/copias.rs`: entre o Ctrl+C e a tomada o conteúdo está aberto; depois de uma entrega, também,
//! até ser recolhido; o que só cola direito com o programa de origem (Word, Excel, desenhos) fica com ele, aberto; e um programa permitido
//! pode ser usado por outro. O Windows não oferece meio de fechar essas brechas. As esperas são folgadas de propósito: mexer na área de
//! transferência enquanto um programa copia ou cola o faz falhar.
//!
//! `unsafe` aqui: mensagens, memória global e área de transferência, sempre na linha da janela do porteiro.
pub use super::regras::{marcas, Evento, Marcas, Perda};
use super::{
    item::Copia,
    permissoes::{nome, Permissoes},
    regras::{Area, Formato, Leitor, Lido, Porteiro, CAPTURAR},
};
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicU8, Ordering::Relaxed},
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

const ORDEM: u32 = WM_APP + 1;
/// Pedido de colagem vindo do teclado. wParam: 1 sem formatação, 0 com a formatação de volta, mais o dobro de quando você apertou; lParam: a
/// janela em que você estava. Hora e janela 0 valem para qualquer uma.
pub const COLAR: u32 = WM_APP + 3;

/// Verdadeiro enquanto só o texto está sendo oferecido.
static SO_TEXTO: AtomicBool = AtomicBool::new(false);
static JANELA: AtomicIsize = AtomicIsize::new(0);
/// As teclas que o próprio winshell envia levam esta marca, para o gancho do teclado não as tomar por suas.
pub const MARCA: usize = 0x77736C6C;

static GESTO: AtomicU64 = AtomicU64::new(0);
/// Você colou (Ctrl+V, Shift+Insert) ou clicou.
pub fn gesto() {
    GESTO.store(unsafe { GetTickCount64() }, Relaxed);
}

// Teclado -------------------------------------------------------------------------------------------------------------------
/// Terminais que já colam só texto com Ctrl+Shift+V. Os que não colam com ela recebem as teclas deles, como qualquer programa.
const TERMINAIS: [&str; 10] = [
    "accela.exe",
    "windowsterminal.exe",
    "conhost.exe",
    "openconsole.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "wsl.exe",
];
#[derive(Clone, Copy, Debug, PartialEq)]
enum Atalho {
    CtrlV,
    CtrlShiftV,
    ShiftInsert,
}
/// Com que teclas um programa cola. Em alguns terminais Ctrl+V é outra coisa: vai para o programa que roda dentro deles.
fn atalho_de_colar(exe: &str) -> Atalho {
    match nome(exe).to_lowercase().as_str() {
        "alacritty.exe" | "wezterm-gui.exe" => Atalho::CtrlShiftV,
        // O Git Bash, o PuTTY e o KiTTY.
        "mintty.exe" | "putty.exe" | "kitty.exe" => Atalho::ShiftInsert,
        _ => Atalho::CtrlV,
    }
}
fn apertada(v: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(v.0 as i32) < 0 }
}
/// Código sem função: evita que Ctrl+Shift sozinho troque o idioma do teclado.
const NADA: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// As teclas que acompanham as outras e em que se mexe para colar.
const MEXIDAS: [VIRTUAL_KEY; 4] = [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL];
/// Quais das `MEXIDAS` você soltou, um bit para cada.
static SOLTAS: AtomicU8 = AtomicU8::new(0);
/// O gancho do teclado conta aqui cada tecla que você mesmo aperta ou solta.
pub fn mexeu(vk: u16, desce: bool) {
    if let Some(i) = MEXIDAS.iter().position(|m| m.0 == vk) {
        if desce {
            SOLTAS.fetch_and(!(1 << i), Relaxed);
        } else {
            SOLTAS.fetch_or(1 << i, Relaxed);
        }
    }
}
/// As teclas que colam, com `true` nas que sobem. O que você ainda segura (`presas`) sobe se atrapalhar, e desce de novo no fim. Sem `atalho`, é
/// um Ctrl+V com o Shift do jeito que estiver.
fn passos(atalho: Option<Atalho>, presas: [bool; 4]) -> Vec<(VIRTUAL_KEY, bool)> {
    let (shift, ctrl, tecla) = match atalho {
        None => (presas[0] || presas[1], true, VK_V),
        Some(Atalho::CtrlV) => (false, true, VK_V),
        Some(Atalho::CtrlShiftV) => (true, true, VK_V),
        Some(Atalho::ShiftInsert) => (true, false, VK_INSERT),
    };
    let (mut antes, mut depois, mut solta) = (vec![], vec![], false);
    for (par, quer, tecla) in [([0, 1], shift, VK_SHIFT), ([2, 3], ctrl, VK_CONTROL)] {
        let suas = par.into_iter().filter(|i| presas[*i]).map(|i| MEXIDAS[i]);
        if quer && suas.clone().next().is_none() {
            antes.push((tecla, false));
            depois.push((tecla, true));
        } else if !quer {
            solta |= suas.clone().next().is_some();
            antes.extend(suas.clone().map(|k| (k, true)));
            depois.extend(suas.map(|k| (k, false)));
        }
    }
    let toque = if solta { vec![(NADA, false), (NADA, true)] } else { vec![] };
    [toque.clone(), antes, vec![(tecla, false), (tecla, true)], depois, toque].concat()
}
/// Quem solta uma tecla bem no meio de `passos` ficaria com ela presa: o que se apertou de novo sobe, se você já a soltou.
fn sobras(p: &[(VIRTUAL_KEY, bool)], soltas: u8) -> Vec<(VIRTUAL_KEY, bool)> {
    let presa = |k: VIRTUAL_KEY| p.iter().rfind(|x| x.0 == k).is_some_and(|x| !x.1);
    MEXIDAS.into_iter().enumerate().filter(|(i, k)| soltas >> i & 1 == 1 && presa(*k)).map(|(_, k)| (k, true)).collect()
}
fn mandar(t: &[(VIRTUAL_KEY, bool)]) {
    let v: Vec<INPUT> = t
        .iter()
        .map(|(vk, solta)| {
            let sobe = if *solta { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            // Sem isto o Insert seria o do teclado numérico, e o Ctrl da direita, o da esquerda.
            let lado = if [VK_INSERT, VK_RCONTROL].contains(vk) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *vk, dwFlags: sobe | lado, dwExtraInfo: MARCA, ..Default::default() } } }
        })
        .collect();
    if !v.is_empty() {
        unsafe {
            SendInput(&v, size_of::<INPUT>() as i32);
        }
    }
}
fn enviar(atalho: Option<Atalho>) {
    let p = passos(atalho, MEXIDAS.map(apertada));
    gesto();
    // De uma vez, sem que outra entrada se misture.
    mandar(&p);
    mandar(&sobras(&p, SOLTAS.load(Relaxed)));
}
/// Cola na janela da frente, com as teclas do programa dela.
pub fn colar_na_frente() {
    enviar(Some(atalho_de_colar(&programa_da_frente())));
}
fn programa_da_frente() -> String {
    unsafe { exe_da_janela(GetForegroundWindow()) }.map_or(String::new(), |x| x.1)
}

/// O que fazer com uma tecla que desceu: se conta como você colando, e se é nossa, com (`false`) ou sem (`true`) a formatação.
fn de_quem_e(vk: u16, [ctrl, alt, shift, win]: [bool; 4], so_texto: bool, terminal: impl Fn() -> bool) -> (bool, Option<bool>) {
    let (v, insert) = (vk == VK_V.0 && ctrl, vk == VK_INSERT.0 && shift);
    if win {
        return (false, None);
    }
    // Ctrl+V logo depois de Ctrl+Shift+V: a formatação precisa voltar antes.
    let nossa = v && !alt && if shift { !terminal() } else { so_texto };
    (v || insert, nossa.then_some(shift))
}
/// O gancho do teclado pergunta aqui a cada V ou Insert que desce. `true`: a tecla é nossa e não deve chegar ao programa.
/// Nada do que é digitado é guardado.
pub fn tecla(vk: u16, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
    let h = JANELA.load(Relaxed);
    if h == 0 {
        return false;
    }
    let terminal = || TERMINAIS.contains(&nome(&programa_da_frente()).to_lowercase().as_str());
    let (colou, nossa) = de_quem_e(vk, [ctrl, alt, shift, win], SO_TEXTO.load(Relaxed), terminal);
    if colou {
        gesto();
    }
    nossa.is_some_and(|sem_formato| unsafe {
        let pedido = WPARAM(sem_formato as usize | (GetTickCount64() as usize) << 1);
        PostMessageW(Some(HWND(h as _)), COLAR, pedido, LPARAM(GetForegroundWindow().0 as isize)).is_ok()
    })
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
struct Posto {
    p: Porteiro<Windows>,
    ordens: Receiver<Copia>,
}
thread_local!(static POSTO: RefCell<Option<Posto>> = const { RefCell::new(None) });

pub struct Controle {
    h: isize,
    tx: Sender<Copia>,
}
impl Controle {
    /// Põe um item do histórico na área de transferência. Um `Evento::Pronto` confirma, ou um `Evento::NaoEntrou` diz que não deu.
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
            POSTO.set(Some(Posto { p: Porteiro::novo(Windows(h), permissoes, Box::new(avisar)), ordens }));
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
    let com = |f: &mut dyn FnMut(&mut Posto)| {
        POSTO.with(|p| {
            if let Ok(mut p) = p.try_borrow_mut() {
                if let Some(p) = p.as_mut() {
                    f(p);
                }
            }
        })
    };
    match m {
        WM_CLIPBOARDUPDATE => com(&mut |x| x.p.mudou()),
        WM_RENDERFORMAT => com(&mut |x| x.p.pedido(w.0 as u32)),
        WM_TIMER => com(&mut |x| x.p.tocou(w.0)),
        COLAR => com(&mut |x| x.p.colar(w.0 & 1 == 1, (w.0 >> 1) as u64, l.0)),
        ORDEM => com(&mut |x| {
            while let Ok(c) = x.ordens.try_recv() {
                x.p.por(c);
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
/// Um console clássico, e você está nele. As janelas de console dizem ser do comando que roda dentro delas.
unsafe fn console_da_frente(j: HWND) -> bool {
    let mut b = [0u16; 32];
    let n = if j.is_invalid() || j != GetForegroundWindow() { 0 } else { GetClassNameW(j, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize]) == "ConsoleWindowClass"
}
unsafe fn copiar_global(h: HANDLE, teto: usize) -> Lido {
    let h = HGLOBAL(h.0);
    let n = GlobalSize(h);
    if n > teto {
        return Lido::Grande;
    }
    let p = if n == 0 { std::ptr::null() } else { GlobalLock(h) as *const u8 };
    if p.is_null() {
        return Lido::Nada;
    }
    let v = std::slice::from_raw_parts(p, n).to_vec();
    let _ = GlobalUnlock(h);
    Lido::Tudo(v)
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

/// A área de transferência de verdade, pela janela do porteiro.
struct Windows(HWND);
impl Area for Windows {
    fn agora(&self) -> u64 {
        unsafe { GetTickCount64() }
    }
    fn gesto(&self) -> u64 {
        GESTO.load(Relaxed)
    }
    fn frente(&self) -> isize {
        unsafe { GetForegroundWindow() }.0 as isize
    }
    fn relogio(&self, qual: usize, ms: u32) {
        unsafe {
            SetTimer(Some(self.0), qual, ms, None);
        }
    }
    fn parar(&self, qual: usize) {
        unsafe {
            let _ = KillTimer(Some(self.0), qual);
        }
    }
    fn esperar(&self) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    fn abrir(&self) -> bool {
        unsafe { OpenClipboard(Some(self.0)) }.is_ok()
    }
    fn fechar(&self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
    fn minha(&self) -> bool {
        unsafe { GetClipboardOwner() }.is_ok_and(|d| d == self.0)
    }
    fn dono(&self) -> isize {
        unsafe { GetClipboardOwner() }.unwrap_or_default().0 as isize
    }
    fn numero(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }
    fn programa(&self, janela: isize) -> Option<String> {
        unsafe { exe_da_janela(HWND(janela as _)) }.map(|x| x.1)
    }
    fn responde(&self, janela: isize) -> bool {
        unsafe { SendMessageTimeoutW(HWND(janela as _), WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None) }.0 != 0
    }
    fn travado(&self, janela: isize) -> bool {
        unsafe { IsHungAppWindow(HWND(janela as _)) }.as_bool()
    }
    fn formatos(&self) -> Vec<Formato> {
        let mut v = vec![];
        let mut f = 0;
        unsafe {
            loop {
                f = EnumClipboardFormats(f);
                if f == 0 {
                    return v;
                }
                v.push((f, nome_formato(f)));
            }
        }
    }
    fn ler(&self, formato: u32, teto: usize) -> Lido {
        unsafe { GetClipboardData(formato).map_or(Lido::Nada, |h| copiar_global(h, teto)) }
    }
    fn esvaziar(&self) {
        unsafe {
            let _ = EmptyClipboard();
        }
    }
    fn prometer(&self, formato: u32) {
        // Prometer sem dados devolve sempre um endereço nulo, que o Rust lê como erro.
        unsafe {
            let _ = SetClipboardData(formato, None);
        }
    }
    fn entregar(&self, formato: u32, d: &[u8]) -> bool {
        unsafe {
            let Some(h) = novo_global(d) else { return false };
            let foi = SetClipboardData(formato, Some(h)).is_ok();
            if !foi {
                let _ = GlobalFree(Some(HGLOBAL(h.0)));
            }
            foi
        }
    }
    fn leitor(&self) -> Leitor {
        unsafe {
            let j = GetOpenClipboardWindow().unwrap_or_default();
            let (pid, exe) = exe_da_janela(j).map_or((0, None), |x| (x.0, Some(x.1)));
            Leitor { pid, exe, eu: pid == GetCurrentProcessId(), console: console_da_frente(j) }
        }
    }
    fn em_uso(&self, l: &Leitor) -> bool {
        unsafe { em_uso(l.pid, l.exe.as_deref().unwrap_or("")) }
    }
    fn formato(&self, nome: &str) -> u32 {
        match nome.strip_prefix('#') {
            Some(x) => x.parse().unwrap_or(0),
            None => unsafe { RegisterClipboardFormatW(&HSTRING::from(nome)) },
        }
    }
    fn so_texto(&self, sim: bool) {
        SO_TEXTO.store(sim, Relaxed);
    }
    fn repetir(&self) {
        enviar(None);
    }
    fn colar(&self) {
        colar_na_frente();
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

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::BTreeSet;
    /// Um teclado: as genéricas contam como as da esquerda.
    fn aplicar(presas: &mut BTreeSet<u16>, (k, sobe): (VIRTUAL_KEY, bool)) {
        let k = match k {
            VK_SHIFT => VK_LSHIFT.0,
            VK_CONTROL => VK_LCONTROL.0,
            k => k.0,
        };
        if sobe {
            presas.remove(&k);
        } else {
            presas.insert(k);
        }
    }
    const TODOS: [Option<Atalho>; 4] = [None, Some(Atalho::CtrlV), Some(Atalho::CtrlShiftV), Some(Atalho::ShiftInsert)];
    /// Com qualquer mistura de Ctrl e Shift no dedo, o programa vê o atalho certo uma vez, e no fim tudo está como você deixou.
    #[test]
    fn cola_com_o_que_estiver_no_dedo() {
        for mistura in 0..16u16 {
            let presas: [bool; 4] = std::array::from_fn(|i| mistura >> i & 1 == 1);
            for a in TODOS {
                let nome = format!("{a:?} com {presas:?}");
                let suas: BTreeSet<u16> = MEXIDAS.iter().zip(presas).filter(|x| x.1).map(|x| x.0 .0).collect();
                let (mut agora, mut vistos) = (suas.clone(), vec![]);
                for p in passos(a, presas) {
                    aplicar(&mut agora, p);
                    if !p.1 && [VK_V, VK_INSERT].contains(&p.0) {
                        let tem = |l: [VIRTUAL_KEY; 2]| l.iter().any(|k| agora.contains(&k.0));
                        vistos.push((p.0, tem([VK_LCONTROL, VK_RCONTROL]), tem([VK_LSHIFT, VK_RSHIFT])));
                    }
                }
                let certo = match a {
                    None => (VK_V, true, presas[0] || presas[1]),
                    Some(Atalho::CtrlV) => (VK_V, true, false),
                    Some(Atalho::CtrlShiftV) => (VK_V, true, true),
                    Some(Atalho::ShiftInsert) => (VK_INSERT, false, true),
                };
                assert_eq!((vistos, agora), (vec![certo], suas), "{nome}");
            }
        }
    }
    /// Você solta uma tecla entre a leitura do teclado e o envio. Sem o acerto do fim, ela ficaria presa até ser apertada de novo.
    #[test]
    fn soltar_no_meio_nao_prende() {
        for mistura in 0..16u16 {
            let presas: [bool; 4] = std::array::from_fn(|i| mistura >> i & 1 == 1);
            for (a, soltou) in TODOS.into_iter().flat_map(|a| (0..4).map(move |i| (a, i))).filter(|x| presas[x.1]) {
                let p = passos(a, presas);
                let mut agora: BTreeSet<u16> = MEXIDAS.iter().zip(presas).filter(|x| x.1).map(|x| x.0 .0).collect();
                // Sobe antes do que se envia, e o gancho viu.
                agora.remove(&MEXIDAS[soltou].0);
                let s = sobras(&p, 1 << soltou);
                p.iter().chain(&s).for_each(|x| aplicar(&mut agora, *x));
                assert!(!agora.contains(&MEXIDAS[soltou].0), "{a:?} com {presas:?}, soltou {soltou}");
                assert_eq!(agora.len() + 1, presas.iter().filter(|x| **x).count(), "as outras continuam no dedo");
            }
            // Sem notícia de que alguma subiu, não se solta nada.
            assert!(TODOS.iter().all(|a| sobras(&passos(*a, presas), 0).is_empty()));
        }
    }
    #[test]
    fn o_gancho_conta_o_que_voce_solta() {
        let d = VK_RSHIFT.0;
        mexeu(d, false);
        assert_eq!(SOLTAS.load(Relaxed), 0b10);
        mexeu(VK_V.0, false);
        mexeu(VK_LCONTROL.0, false);
        assert_eq!(SOLTAS.load(Relaxed), 0b110);
        mexeu(d, true);
        mexeu(VK_LCONTROL.0, true);
        assert_eq!(SOLTAS.load(Relaxed), 0);
    }
    #[test]
    fn cada_programa_com_as_suas_teclas() {
        for (exe, a) in [
            (r"C:\Windows\notepad.exe", Atalho::CtrlV),
            (r"C:\Program Files\WindowsApps\x\WindowsTerminal.exe", Atalho::CtrlV),
            (r"C:\Program Files\Alacritty\Alacritty.exe", Atalho::CtrlShiftV),
            (r"C:\Program Files\WezTerm\wezterm-gui.exe", Atalho::CtrlShiftV),
            (r"C:\Program Files\Git\usr\bin\mintty.exe", Atalho::ShiftInsert),
            (r"C:\x\PUTTY.EXE", Atalho::ShiftInsert),
            ("", Atalho::CtrlV),
        ] {
            assert_eq!(atalho_de_colar(exe), a, "{exe}");
        }
        // Passar Ctrl+Shift+V adiante só serve a quem cola com ele.
        assert!(TERMINAIS.iter().all(|t| atalho_de_colar(t) != Atalho::ShiftInsert));
    }
    #[test]
    fn que_teclas_sao_nossas() {
        let (v, ins) = (VK_V.0, VK_INSERT.0);
        let [ctrl, ctrl_shift, shift, nada] = [[true, false, false, false], [true, false, true, false], [false, false, true, false], [false; 4]];
        // Tecla, o que a acompanha, só texto na oferta, em um terminal: conta como colar? é nossa?
        for (k, com, so_texto, terminal, certo) in [
            (v, ctrl, false, false, (true, None)),
            (v, ctrl, true, false, (true, Some(false))),
            (v, ctrl, true, true, (true, Some(false))),
            (v, ctrl_shift, false, false, (true, Some(true))),
            (v, ctrl_shift, true, false, (true, Some(true))),
            (v, ctrl_shift, false, true, (true, None)),
            (ins, shift, false, false, (true, None)),
            (ins, ctrl, false, false, (false, None)),
            (v, nada, true, false, (false, None)),
            (v, shift, true, false, (false, None)),
            (VK_C.0, ctrl, true, false, (false, None)),
            // Com o Win é da barra; AltGr é Ctrl com Alt, e escreve uma letra em alguns teclados.
            (v, [true, false, false, true], true, false, (false, None)),
            (v, [true, true, false, false], true, false, (true, None)),
            (v, [true, true, true, false], true, false, (true, None)),
        ] {
            assert_eq!(de_quem_e(k, com, so_texto, || terminal), certo, "{k:#x} {com:?} {so_texto} {terminal}");
        }
    }
}
