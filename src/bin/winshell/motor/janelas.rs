//! Janelas abertas que merecem lugar na barra, agrupadas por programa.
use std::collections::HashMap;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::{EnhancedStorage::*, Packaging::Appx::*},
        System::{Com::StructuredStorage, Threading::*},
        UI::{Shell::PropertiesSystem::*, WindowsAndMessaging::*},
    },
};
pub use winshell::lugares::por_na_frente;
use winshell::ui::{imagem, Pixels};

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

/// Guarda a chave de cada janela, que não muda, e a ordem em que elas apareceram.
#[derive(Default)]
pub struct Rastreador {
    chaves: HashMap<isize, (u32, String)>,
    ordem: Vec<isize>,
}
impl Rastreador {
    pub fn ler(&mut self) -> Vec<Janela> {
        unsafe {
            let mut v: Vec<HWND> = vec![];
            let _ = EnumWindows(Some(uma), LPARAM(&mut v as *mut _ as isize));
            v.retain(|h| vale(*h));
            let eu = std::process::id();
            let mut chaves = HashMap::new();
            let mut pilha = HashMap::new();
            for (z, h) in v.into_iter().enumerate() {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid == eu {
                    continue;
                }
                let k = h.0 as isize;
                let c = match self.chaves.remove(&k) {
                    Some((p, c)) if p == pid => c,
                    _ => chave(h),
                };
                chaves.insert(k, (pid, c));
                pilha.insert(k, z);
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
                    let n = GetWindowTextW(hwnd(*h), &mut t);
                    let chave = self.chaves[h].1.clone();
                    let titulo = if n > 0 { String::from_utf16_lossy(&t[..n as usize]) } else { nome_da_chave(&chave) };
                    Janela { h: *h, titulo, chave, z: pilha[h] }
                })
                .collect()
        }
    }
}
pub fn da_frente() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}
pub fn minimizada(h: isize) -> bool {
    unsafe { IsIconic(hwnd(h)).as_bool() }
}
/// O ID que a janela informou, para achar os documentos recentes do programa.
pub fn id(h: isize) -> Option<String> {
    id_da_janela(hwnd(h))
}
pub fn trazer(h: isize) {
    unsafe {
        let h = hwnd(h);
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        por_na_frente(h);
    }
}
pub fn minimizar(h: isize) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), SW_MINIMIZE);
    }
}
/// Pede para fechar; o programa ainda pode perguntar se quer salvar.
pub fn fechar(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}
/// Jogo ou vídeo em tela cheia no monitor dado: a barra não aparece por cima.
pub fn tela_cheia(monitor: HMONITOR) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() || h == GetShellWindow() || MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != monitor {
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
