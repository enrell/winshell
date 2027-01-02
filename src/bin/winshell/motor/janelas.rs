//! Janelas abertas que merecem lugar na barra, agrupadas por programa.
use std::{cell::Cell, collections::HashMap};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::{EnhancedStorage::*, Packaging::Appx::*},
        System::{Com::StructuredStorage, LibraryLoader::*, Threading::*},
        UI::{Shell::PropertiesSystem::*, WindowsAndMessaging::*},
    },
};
use super::mover::{self, de_administrador};
use winshell::{
    lugares::pedir,
    ui::{imagem, Pixels},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Janela {
    pub h: isize,
    pub titulo: String,
    pub chave: String,
    /// Ordem na pilha: a menor foi usada por último.
    pub z: usize,
}
fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
unsafe extern "system" fn uma(h: HWND, l: LPARAM) -> BOOL {
    (*(l.0 as *mut Vec<HWND>)).push(h);
    true.into()
}
fn vale(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let e = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let app = e & WS_EX_APPWINDOW.0 != 0;
        if !app && (e & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 || GetWindow(h, GW_OWNER).is_ok_and(|x| !x.is_invalid())) {
            return false;
        }
        let mut oculta = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut oculta as *mut _ as _, 4);
        oculta == 0 && (GetWindowTextLengthW(h) > 0 || de_verdade(h))
    }
}
/// Sem título, só vale a que tem moldura de janela comum, um tamanho que se vê e não é transparente. Um terminal pode ser assim.
unsafe fn de_verdade(h: HWND) -> bool {
    let e = GetWindowLongPtrW(h, GWL_STYLE) as u32;
    if e & WS_CAPTION.0 != WS_CAPTION.0 || e & WS_THICKFRAME.0 == 0 {
        return false;
    }
    let mut r = RECT::default();
    let _ = GetWindowRect(h, &mut r);
    let (mut alfa, mut quais) = (255, LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
    let _ = GetLayeredWindowAttributes(h, None, Some(&mut alfa), Some(&mut quais));
    IsIconic(h).as_bool() || r.right - r.left >= 160 && r.bottom - r.top >= 80 && (alfa > 0 || !quais.contains(LWA_ALPHA))
}
/// O nome do programa, para a janela sem título.
fn nome_da_chave(c: &str) -> String {
    let n = c.rsplit('\\').next().unwrap_or(c);
    let n = n.strip_suffix(".exe").unwrap_or(n);
    let mut l = n.chars();
    l.next().map_or_else(String::new, |p| p.to_uppercase().chain(l).collect())
}
fn id_da_janela(h: HWND) -> Option<String> {
    unsafe {
        let p: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = p.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let s = StructuredStorage::PropVariantToBSTR(&v).ok()?;
        Some(String::from_utf16_lossy(&s)).filter(|t| !t.is_empty())
    }
}
/// Aplicativo da Loja pelo ID; os outros, pelo executável.
fn chave(h: HWND) -> String {
    unsafe {
        if let Some(i) = id_da_janela(h).filter(|i| i.contains('!')) {
            return i.to_lowercase();
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return format!("pid:{pid}") };
        let mut b = vec![0u16; 1024];
        let mut n = b.len() as u32;
        let r = if GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr()))).is_ok() {
            String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)])
        } else {
            n = b.len() as u32;
            if QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n).is_ok() {
                String::from_utf16_lossy(&b[..n as usize])
            } else {
                format!("pid:{pid}")
            }
        };
        let _ = CloseHandle(p);
        r.to_lowercase()
    }
}

/// O ícone que a janela de um programa mostra na barra de título.
pub fn icone(c: &str) -> Option<Pixels> {
    unsafe {
        let mut v: Vec<HWND> = vec![];
        let _ = EnumWindows(Some(uma), LPARAM(&mut v as *mut _ as isize));
        let h = v.into_iter().find(|h| vale(*h) && chave(*h) == c)?;
        let pedir = |q: u32| {
            let mut r = 0;
            SendMessageTimeoutW(h, WM_GETICON, WPARAM(q as usize), LPARAM(0), SMTO_ABORTIFHUNG, 300, Some(&mut r));
            (r != 0).then_some(r)
        };
        let i = pedir(ICON_BIG).or_else(|| Some(GetClassLongPtrW(h, GCLP_HICON)).filter(|r| *r != 0)).or_else(|| pedir(ICON_SMALL2))?;
        imagem::de_hicon(CopyIcon(HICON(i as _)).ok()?, true).ok()
    }
}

// A que parou de responder ----------------------------------------------------------------------------------------------------
#[cfg(test)]
thread_local! {
    /// A de verdade e a cópia, de mentira.
    pub static PARES: std::cell::RefCell<Vec<(isize, isize)>> = const { std::cell::RefCell::new(vec![]) };
}

pub fn parada(h: isize) -> bool {
    #[cfg(test)]
    if PARES.with_borrow(|l| l.iter().any(|p| p.0 == h || p.1 == h)) {
        return true;
    }
    unsafe { IsHungAppWindow(hwnd(h)) }.as_bool()
}
/// O Windows esconde a janela que parou de responder e mostra no lugar uma cópia, de um programa dele, até ela voltar. Aqui as duas são uma só:
/// nas listas vale a de verdade, que é a mesma antes e depois; o que se vê, e o que você pede, é com a cópia. As funções que ligam uma à outra não
/// estão na documentação do Windows: sem elas, a cópia é só mais uma janela.
fn par(h: isize, funcao: PCSTR) -> isize {
    if !parada(h) {
        return h;
    }
    unsafe {
        let Some(f) = GetModuleHandleW(w!("user32.dll")).ok().and_then(|m| GetProcAddress(m, funcao)) else { return h };
        let f = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(HWND) -> HWND>(f);
        Some(f(hwnd(h))).filter(|p| !p.is_invalid()).map_or(h, |p| p.0 as isize)
    }
}
/// A de verdade, se esta é a cópia dela.
pub fn original(h: isize) -> isize {
    #[cfg(test)]
    if let Some(p) = PARES.with_borrow(|l| l.iter().find(|p| p.1 == h).copied()) {
        return p.0;
    }
    par(h, s!("HungWindowFromGhostWindow"))
}
/// A que está à mostra no lugar desta, se ela parou.
pub fn copia(h: isize) -> isize {
    #[cfg(test)]
    if let Some(p) = PARES.with_borrow(|l| l.iter().find(|p| p.0 == h).copied()) {
        return p.1;
    }
    par(h, s!("GhostWindowFromHungWindow"))
}

/// Guarda a chave de cada janela, que não muda, e a ordem em que elas apareceram.
#[derive(Default)]
pub struct Rastreador {
    chaves: HashMap<isize, (u32, String)>,
    ordem: Vec<isize>,
}
impl Rastreador {
    pub fn ler(&mut self) -> Vec<Janela> {
        let mut v: Vec<HWND> = vec![];
        unsafe {
            let _ = EnumWindows(Some(uma), LPARAM(&mut v as *mut _ as isize));
        }
        v.retain(|h| vale(*h));
        self.juntar(v, std::process::id())
    }
    /// `v`: as que valem, da frente para trás. As do processo `eu` não contam.
    fn juntar(&mut self, v: Vec<HWND>, eu: u32) -> Vec<Janela> {
        unsafe {
            let mut chaves = HashMap::new();
            let mut pilha = HashMap::new();
            for (z, h) in v.into_iter().enumerate() {
                let k = original(h.0 as isize);
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd(k), Some(&mut pid));
                if pid == eu {
                    continue;
                }
                let c = match self.chaves.remove(&k) {
                    Some((p, c)) if p == pid => c,
                    _ => chave(hwnd(k)),
                };
                chaves.insert(k, (pid, c));
                pilha.entry(k).or_insert(z);
                if !self.ordem.contains(&k) {
                    self.ordem.push(k);
                }
            }
            self.ordem.retain(|h| chaves.contains_key(h));
            self.chaves = chaves;
            self.ordem
                .iter()
                .map(|h| {
                    let mut t = [0u16; 256];
                    // O da cópia diz que o programa não responde.
                    let n = GetWindowTextW(hwnd(copia(*h)), &mut t);
                    let chave = self.chaves[h].1.clone();
                    let titulo = if n > 0 { String::from_utf16_lossy(&t[..n as usize]) } else { nome_da_chave(&chave) };
                    Janela { h: *h, titulo, chave, z: pilha[h] }
                })
                .collect()
        }
    }
}
pub fn da_frente() -> isize {
    original(unsafe { GetForegroundWindow() }.0 as isize)
}
pub fn por_na_frente(h: HWND) {
    winshell::lugares::por_na_frente(hwnd(copia(h.0 as isize)));
}
pub fn minimizada(h: isize) -> bool {
    unsafe { IsIconic(hwnd(copia(h))).as_bool() }
}
/// O ID que a janela informou, para achar os documentos recentes do programa.
pub fn id(h: isize) -> Option<String> {
    id_da_janela(hwnd(h))
}
pub fn trazer(h: isize) {
    let h = copia(h);
    if minimizada(h) {
        pedir(h, SC_RESTORE, de_administrador(h));
    }
    por_na_frente(hwnd(h));
}
pub fn minimizar(h: isize) {
    let h = copia(h);
    pedir(h, SC_MINIMIZE, de_administrador(h));
}
/// Pede para fechar; o programa ainda pode perguntar se quer salvar. Se ele parou, quem pergunta é o Windows, e pode encerrá-lo.
pub fn fechar(h: isize) {
    let h = copia(h);
    pedir(h, SC_CLOSE, de_administrador(h));
}
thread_local!(static COBRIA: Cell<isize> = const { Cell::new(0) });
/// Jogo ou vídeo em tela cheia no monitor dado: a barra não aparece por cima.
pub fn tela_cheia(monitor: HMONITOR) -> bool {
    let h = da_frente();
    let fora = unsafe {
        // A área de trabalho é uma só em todos os monitores: quem diz em qual você clicou é o ponteiro.
        let (x, y) = mover::ponteiro();
        monitor != if mover::area_de_trabalho(h) { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) } else { MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST) }
    };
    let c = quem_cobre(h, fora, COBRIA.get(), |h| cobre(h, monitor));
    COBRIA.set(c);
    c != 0
}
/// A janela que cobre o monitor da barra, ou 0. Com você em outro monitor (`fora`), a que cobria continua valendo enquanto cobrir.
fn quem_cobre(frente: isize, fora: bool, cobria: isize, cobre: impl Fn(isize) -> bool) -> isize {
    let h = if fora { cobria } else { frente };
    if h != 0 && cobre(h) { h } else { 0 }
}
fn cobre(h: isize, monitor: HMONITOR) -> bool {
    if !mover::a_mostra(h) {
        return false;
    }
    unsafe {
        let h = hwnd(h);
        if h == GetShellWindow() || MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != monitor {
            return false;
        }
        let mut c = [0u16; 32];
        let n = GetClassNameW(h, &mut c);
        // A captura de tela cobre tudo por um instante: a barra não precisa sair e voltar por isso.
        if ["WorkerW", "Progman", "WinshellCaptura"].contains(&String::from_utf16_lossy(&c[..n as usize]).as_str()) {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() {
            return false;
        }
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        let _ = GetMonitorInfoW(monitor, &mut m);
        let _ = GetWindowRect(h, &mut r);
        let t = m.rcMonitor;
        r.left <= t.left
            && r.top <= t.top
            && r.right >= t.right
            && r.bottom >= t.bottom
            && GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::cell::RefCell;
    thread_local!(static PEDIDOS: RefCell<Vec<(u32, u32)>> = const { RefCell::new(vec![]) });
    /// Uma janela nossa, que nunca aparece, conta o que pediram a ela.
    unsafe fn de_teste(titulo: PCWSTR) -> HWND {
        unsafe extern "system" fn f(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if matches!(m, WM_SYSCOMMAND | WM_CLOSE) {
                PEDIDOS.with_borrow_mut(|p| p.push((m, w.0 as u32)));
                return LRESULT(0);
            }
            DefWindowProcW(h, m, w, l)
        }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), lpszClassName: w!("WinshellTestePedidos"), ..Default::default() });
        CreateWindowExW(WS_EX_NOACTIVATE, w!("WinshellTestePedidos"), titulo, WS_OVERLAPPEDWINDOW, -20000, 5000, 300, 200, None, None, None, None).unwrap()
    }
    /// O Windows troca a janela por uma cópia e depois destroca. Na barra nada muda além do título.
    #[test]
    fn a_que_parou_continua_a_mesma() {
        unsafe {
            let [a, b, c] = [w!("a"), w!("b"), w!("c")].map(|t| de_teste(t));
            let copiada = de_teste(w!("b (Não está respondendo)"));
            let (ib, ic) = (b.0 as isize, copiada.0 as isize);
            let mut r = Rastreador::default();
            let antes = r.juntar(vec![a, b, c], 0);
            assert_eq!(antes.iter().map(|j| (j.h, j.titulo.as_str(), j.z)).collect::<Vec<_>>(), [(a.0 as isize, "a", 0), (ib, "b", 1), (c.0 as isize, "c", 2)]);
            PARES.set(vec![(ib, ic)]);
            // Com a de verdade já escondida, e no instante em que as duas aparecem.
            for v in [vec![copiada, a, c], vec![a, copiada, b, c]] {
                let z = v.iter().position(|h| *h == copiada).unwrap();
                let l = r.juntar(v, 0);
                assert_eq!(l.iter().map(|j| j.h).collect::<Vec<_>>(), antes.iter().map(|j| j.h).collect::<Vec<_>>());
                assert_eq!((l[1].titulo.as_str(), l[1].z), ("b (Não está respondendo)", z));
            }
            // O que você pede chega à cópia, que é quem pode obedecer.
            fechar(ib);
            let mut g = MSG::default();
            assert!(!PeekMessageW(&mut g, Some(b), WM_CLOSE, WM_CLOSE, PM_REMOVE).as_bool() && PeekMessageW(&mut g, Some(copiada), WM_CLOSE, WM_CLOSE, PM_REMOVE).as_bool());
            let _ = ShowWindow(copiada, SW_SHOWMINNOACTIVE);
            assert!(minimizada(ib));
            PARES.take();
            assert_eq!(r.juntar(vec![a, b, c], 0), antes);
            assert!(!minimizada(ib));
            for h in [a, b, c, copiada] {
                let _ = DestroyWindow(h);
            }
        }
    }
    /// As funções que não estão na documentação existem neste Windows, e uma janela comum não tem par.
    #[test]
    fn uma_comum_nao_tem_par() {
        unsafe {
            let h = de_teste(w!("comum"));
            let u = GetModuleHandleW(w!("user32.dll")).unwrap();
            for f in [s!("HungWindowFromGhostWindow"), s!("GhostWindowFromHungWindow")] {
                assert!(GetProcAddress(u, f).is_some());
                // Mesmo perguntando como se ela tivesse parado.
                PARES.set(vec![(1, h.0 as isize)]);
                assert_eq!(par(h.0 as isize, f), h.0 as isize);
                PARES.take();
            }
            assert_eq!((original(h.0 as isize), copia(h.0 as isize), original(0)), (h.0 as isize, h.0 as isize, 0));
            let _ = DestroyWindow(h);
        }
    }
    #[test]
    fn a_de_administrador_obedece_pelo_menu_do_titulo() {
        unsafe {
            let h = de_teste(w!("teste"));
            let i = h.0 as isize;
            for o in [SC_MINIMIZE, SC_RESTORE, SC_CLOSE] {
                pedir(i, o, true);
            }
            // Uma comum continua como sempre: só o pedido de fechar é uma mensagem.
            fechar(i);
            let mut g = MSG::default();
            while PeekMessageW(&mut g, Some(h), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&g);
            }
            assert_eq!(PEDIDOS.take(), [(WM_SYSCOMMAND, SC_MINIMIZE), (WM_SYSCOMMAND, SC_RESTORE), (WM_SYSCOMMAND, SC_CLOSE), (WM_CLOSE, 0)]);
            let _ = DestroyWindow(h);
            // Uma que já fechou não faz mal a ninguém.
            [trazer_de_volta, minimizar, fechar].iter().for_each(|f| f(i));
        }
    }
    /// Um vídeo no monitor da barra continua cobrindo-o enquanto você trabalha no outro.
    #[test]
    fn o_video_cobre_mesmo_com_voce_no_outro_monitor() {
        // 1 é o vídeo, 2 fica no outro monitor, 3 é uma comum no da barra.
        let cobre = |h| h == 1;
        let (mut c, mut passo) = (0, 0);
        for (frente, fora, quer) in [(3, false, 0), (1, false, 1), (2, true, 1), (0, true, 1), (1, false, 1), (2, true, 1), (3, false, 0), (2, true, 0), (1, false, 1)] {
            c = quem_cobre(frente, fora, c, cobre);
            assert_eq!(c, quer, "passo {passo}");
            passo += 1;
        }
        // Ele fechou, ou saiu da tela cheia, com você no outro.
        assert_eq!(quem_cobre(2, true, 1, |_| false), 0);
    }
    /// `trazer` sem tomar o teclado de quem está usando o PC.
    fn trazer_de_volta(h: isize) {
        pedir(h, SC_RESTORE, de_administrador(h));
    }
    #[test]
    fn nome_para_a_janela_sem_titulo() {
        for (c, n) in [(r"c:\programas\éclair.exe", "Éclair"), ("wt.exe", "Wt"), ("loja.app_abc!app", "Loja.app_abc!app"), ("pid:12", "Pid:12"), ("", ""), (r"c:\", ""), (r"c:\.exe", ""), ("ß.exe", "SS")] {
            assert_eq!(nome_da_chave(c), n, "{c}");
        }
    }
}
