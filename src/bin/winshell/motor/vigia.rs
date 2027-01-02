//! Avisos do Windows no lugar de consultas: janela da frente, janelas que entram ou saem, tela cheia, a barra do Explorer voltando
//! e programas da bandeja que morreram. Cada aviso vira uma mensagem para a janela central; aqui nada é decidido.
//! `unsafe` aqui: ganchos fora do processo, que chegam pela fila de mensagens da linha que os pediu, e esperas do sistema.
use super::nativa;
use std::{cell::Cell, collections::HashMap};
use windows::Win32::{
    Foundation::*,
    System::Threading::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

/// `w` diz o que houve.
pub const AVISO: u32 = WM_APP + 41;
pub const FRENTE: usize = 0;
pub const JANELAS: usize = 1;
pub const TAMANHO: usize = 2;
pub const NATIVA: usize = 3;
/// Um programa da bandeja terminou.
pub const TERMINOU: usize = 4;

/// O que uma janela qualquer começou ou terminou: `l` é ela.
pub const PEGOU: usize = 5;
pub const SOLTOU: usize = 6;
pub const MINIMIZOU: usize = 7;
/// Win e o clique escolheram esta janela.
pub const ERGUER: usize = 8;
pub const SKYDIVE: usize = 9;

thread_local! { static CENTRAL: Cell<isize> = const { Cell::new(0) }; static FRENTE_AGORA: Cell<isize> = const { Cell::new(0) }; }
fn postar(w: usize) {
    let h = CENTRAL.get();
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), AVISO, WPARAM(w), LPARAM(0));
        }
    }
}
unsafe extern "system" fn ouvir(_: HWINEVENTHOOK, e: u32, h: HWND, objeto: i32, filho: i32, _: u32, _: u32) {
    if objeto != OBJID_WINDOW.0 || filho != 0 {
        return;
    }
    match e {
        EVENT_OBJECT_CREATE => {
            if let Some(pid) = super::bandeja::janela_skydive(h) {
                let c = CENTRAL.get();
                if c != 0 {
                    let _ = PostMessageW(Some(HWND(c as _)), AVISO, WPARAM(SKYDIVE), LPARAM(pid as isize));
                }
            }
        }
        EVENT_SYSTEM_FOREGROUND => postar(FRENTE),
        EVENT_OBJECT_CLOAKED | EVENT_OBJECT_UNCLOAKED => postar(JANELAS),
        EVENT_OBJECT_LOCATIONCHANGE if h.0 as isize == FRENTE_AGORA.get() => postar(TAMANHO),
        _ => {}
    }
}
/// A barra do Explorer ou uma irmã dela mudou: ele às vezes a mostra de novo sozinho.
unsafe extern "system" fn ouvir_nativa(_: HWINEVENTHOOK, e: u32, h: HWND, objeto: i32, _: i32, _: u32, _: u32) {
    if objeto != OBJID_WINDOW.0 || !matches!(e, EVENT_OBJECT_SHOW | EVENT_OBJECT_REORDER | EVENT_OBJECT_LOCATIONCHANGE) {
        return;
    }
    let mut c = [0u16; 32];
    let n = GetClassNameW(h, &mut c);
    if matches!(String::from_utf16_lossy(&c[..n as usize]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        postar(NATIVA);
    }
}
/// Arrastar, mudar de tamanho, minimizar e voltar: só com as janelas roláveis.
unsafe extern "system" fn ouvir_mao(_: HWINEVENTHOOK, e: u32, h: HWND, objeto: i32, _: i32, _: u32, _: u32) {
    let w = match e {
        EVENT_SYSTEM_MOVESIZESTART => PEGOU,
        EVENT_SYSTEM_MOVESIZEEND => SOLTOU,
        EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => MINIMIZOU,
        _ => return,
    };
    let c = CENTRAL.get();
    if objeto == OBJID_WINDOW.0 && c != 0 {
        let _ = PostMessageW(Some(HWND(c as _)), AVISO, WPARAM(w), LPARAM(h.0 as isize));
    }
}
struct Gancho(HWINEVENTHOOK);
impl Drop for Gancho {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}
fn pedir(de: u32, ate: u32, f: unsafe extern "system" fn(HWINEVENTHOOK, u32, HWND, i32, i32, u32, u32), pid: u32, linha: u32) -> Option<Gancho> {
    let g = unsafe { SetWinEventHook(de, ate, None, Some(f), pid, linha, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
    (!g.is_invalid()).then_some(Gancho(g))
}

/// Vive na linha da tela, que atende as mensagens.
#[derive(Default)]
pub struct Vigia {
    sempre: Vec<Gancho>,
    frente: Option<Gancho>,
    nativa: Option<Gancho>,
    mao: Vec<Gancho>,
    donos: HashMap<u32, (isize, isize)>,
}
impl Vigia {
    pub fn ligar(&mut self, central: HWND) {
        CENTRAL.set(central.0 as isize);
        self.sempre = [
            pedir(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, ouvir, 0, 0),
            pedir(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, ouvir, 0, 0),
            pedir(EVENT_OBJECT_CREATE, EVENT_OBJECT_CREATE, ouvir, 0, 0),
        ].into_iter().flatten().collect();
        self.seguir_nativa();
    }
    /// Mudanças de tamanho só da janela da frente: ouvir as de todas acordaria a barra o tempo todo.
    pub fn seguir_frente(&mut self, h: isize) {
        if FRENTE_AGORA.replace(h) == h && self.frente.is_some() {
            return;
        }
        self.frente = None;
        let (mut pid, w) = (0, HWND(h as _));
        let linha = unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
        if linha != 0 {
            self.frente = pedir(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, ouvir, pid, linha);
        }
    }
    pub fn seguir_mao(&mut self, sim: bool) {
        self.mao.clear();
        if sim {
            let l = [(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)];
            self.mao = l.into_iter().filter_map(|(a, b)| pedir(a, b, ouvir_mao, 0, 0)).collect();
        }
    }
    /// De novo quando o Explorer reinicia.
    pub fn seguir_nativa(&mut self) {
        self.nativa = nativa::barra().and_then(|h| {
            let mut pid = 0;
            let linha = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            pedir(EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE, ouvir_nativa, pid, linha)
        });
    }
    /// Espera o fim de cada programa com ícone na bandeja. Quem é encerrado à força não avisa, e o ícone ficaria lá.
    pub fn seguir_donos(&mut self, pids: &[u32]) {
        let sairam: Vec<u32> = self.donos.keys().copied().filter(|p| !pids.contains(p)).collect();
        for p in sairam {
            self.soltar_dono(p);
        }
        for p in pids {
            if *p == 0 || self.donos.contains_key(p) {
                continue;
            }
            unsafe {
                let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, *p) else { continue };
                let mut espera = HANDLE::default();
                if RegisterWaitForSingleObject(&mut espera, h, Some(terminou), Some(CENTRAL.get() as _), INFINITE, WT_EXECUTEONLYONCE).is_ok() {
                    self.donos.insert(*p, (h.0 as isize, espera.0 as isize));
                } else {
                    let _ = CloseHandle(h);
                }
            }
        }
    }
    fn soltar_dono(&mut self, p: u32) {
        if let Some((h, e)) = self.donos.remove(&p) {
            unsafe {
                let _ = UnregisterWait(HANDLE(e as _));
                let _ = CloseHandle(HANDLE(h as _));
            }
        }
    }
}
impl Drop for Vigia {
    fn drop(&mut self) {
        CENTRAL.set(0);
        let l: Vec<u32> = self.donos.keys().copied().collect();
        for p in l {
            self.soltar_dono(p);
        }
    }
}
unsafe extern "system" fn terminou(central: *mut core::ffi::c_void, _: u8) {
    let _ = PostMessageW(Some(HWND(central)), AVISO, WPARAM(TERMINOU), LPARAM(0));
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn espera_e_solta() {
        let mut v = Vigia::default();
        let Ok(mut f) = std::process::Command::new(r"C:\Windows\System32\cmd.exe").args(["/c", "exit"]).spawn() else { return };
        let p = f.id();
        v.seguir_donos(&[p, 0]);
        let _ = f.wait();
        assert!(v.donos.len() <= 1);
        v.seguir_donos(&[]);
        assert!(v.donos.is_empty());
    }
    /// Quem é encerrado à força avisa a janela central, uma vez só; quem já tinha saído da bandeja não interessa mais.
    #[test]
    fn avisa_quem_acabou() {
        use std::{os::windows::process::CommandExt, process::*, time::*};
        let espera = || {
            let mut c = Command::new(r"C:\Windows\System32\cmd.exe");
            c.args(["/c", "pause"]).stdin(Stdio::piped()).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().unwrap()
        };
        let acabar = |mut f: Child| {
            f.kill().unwrap();
            f.wait().unwrap();
        };
        unsafe {
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), windows::core::w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            let avisos = |ate: u64| {
                let (ate, mut n, mut m) = (Instant::now() + Duration::from_millis(ate), 0, MSG::default());
                while n == 0 && Instant::now() < ate {
                    std::thread::sleep(Duration::from_millis(2));
                    while PeekMessageW(&mut m, Some(h), AVISO, AVISO, PM_REMOVE).as_bool() {
                        assert_eq!(m.wParam.0, TERMINOU);
                        n += 1;
                    }
                }
                n
            };
            CENTRAL.set(h.0 as isize);
            let mut v = Vigia::default();
            let (a, b) = (espera(), espera());
            v.seguir_donos(&[a.id(), b.id()]);
            v.seguir_donos(&[a.id(), b.id()]);
            let um = a.id();
            acabar(a);
            assert_eq!((avisos(10_000), avisos(30)), (1, 0));
            v.seguir_donos(&[um]);
            acabar(b);
            assert_eq!(avisos(50), 0);
            drop(v);
            let _ = DestroyWindow(h);
        }
    }
}
