//! O que as janelas do winshell têm em comum: cores do tema, fonte do sistema, menus escuros e avisos.
use std::ffi::c_void;
use windows::{core::*, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, Security::*, System::{Com::*, LibraryLoader::*, Registry::*, SystemInformation::GetWindowsDirectoryW, Threading::*}, UI::{Controls::*, HiDpi::*, Shell::{DefSubclassProc, SetWindowSubclass}, WindowsAndMessaging::*}}};

#[derive(Clone, Copy, PartialEq)]
pub struct Cores { pub fundo: COLORREF, pub lista: COLORREF, pub texto: COLORREF, pub fraco: COLORREF, pub aviso: COLORREF, pub marcado: COLORREF, pub linha: COLORREF, pub destaque: COLORREF, pub escuro: bool }
pub const fn rgb(r: u32, g: u32, b: u32) -> COLORREF { COLORREF(r | g << 8 | b << 16) }
pub const ESCURO: Cores = Cores { fundo: rgb(32, 32, 32), lista: rgb(25, 25, 25), texto: rgb(240, 240, 240), fraco: rgb(170, 170, 170), aviso: rgb(255, 200, 87), marcado: rgb(58, 64, 76), linha: rgb(60, 60, 60), destaque: rgb(96, 184, 255), escuro: true };
pub const CLARO: Cores = Cores { fundo: rgb(243, 243, 243), lista: rgb(255, 255, 255), texto: rgb(26, 26, 26), fraco: rgb(95, 95, 95), aviso: rgb(157, 82, 0), marcado: rgb(204, 228, 247), linha: rgb(214, 214, 214), destaque: rgb(0, 103, 192), escuro: false };
pub fn tema() -> Cores {
    // Com um tema do winshell escolhido, ele vale também aqui; no original, estas janelas seguem o Windows.
    if let n @ 1.. = crate::ui::Aparencia::ler().tema {
        let t = &crate::ui::temas::TEMAS[n]; let c = |x: u32| rgb(x >> 16, x >> 8 & 0xFF, x & 0xFF);
        return Cores { fundo: c(t.fundo), lista: c(t.fundo), texto: c(t.texto), fraco: c(t.fraco), aviso: c(t.cores[0]), marcado: c(t.ativo), linha: c(t.ativo), destaque: c(t.cores[t.destaque]), escuro: true };
    }
    let claro = crate::registro::Chave::usuario().abrir(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").ok().and_then(|k| k.numero("AppsUseLightTheme")); if claro == Some(0) { ESCURO } else { CLARO }
}

pub fn enviar(h: HWND, m: u32, w: usize, l: isize) -> isize { unsafe { SendMessageW(h, m, Some(WPARAM(w)), Some(LPARAM(l))).0 } }
pub fn escrever(h: HWND, t: &str) { unsafe { let _ = SetWindowTextW(h, &HSTRING::from(t.replace('\0', "␀"))); } }
pub fn largo(t: &str) -> Vec<u16> { t.encode_utf16().chain([0]).collect() }
pub fn perguntar(h: HWND, titulo: &str, t: &str, tipo: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT { unsafe { MessageBoxW(Some(h), &HSTRING::from(t), &HSTRING::from(titulo), tipo) } }

/// Só em compilações de teste: com `WINSHELL_PROVA` apontando para um arquivo, as preferências deste programa ficam nele, e as suas não são lidas
/// nem mudadas. SAFETY: a chave fica aberta até o programa acabar, porque tudo que ele lê passa a sair dela.
#[cfg(debug_assertions)]
unsafe fn preferencias_de_prova() {
    let Some(a) = std::env::var_os("WINSHELL_PROVA") else { return };
    let mut k = HKEY::default();
    let ok = RegLoadAppKeyW(&HSTRING::from(a.as_os_str()), &mut k, KEY_ALL_ACCESS.0, 0, None).is_ok() && RegOverridePredefKey(HKEY_CURRENT_USER, Some(k)).is_ok();
    assert!(ok, "preferências de prova");
}
/// Primeira chamada de cada programa: nenhuma DLL é procurada na pasta do programa nem na pasta atual.
pub fn iniciar() -> Result<HINSTANCE> { unsafe {
    #[cfg(debug_assertions)]
    preferencias_de_prova();
    SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)?; let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES });
    // O Windows ainda não documenta menus escuros; sem esta função eles só ficam claros. 1 = seguir o tema do sistema.
    if let Ok(u) = LoadLibraryW(w!("uxtheme.dll")) { if let Some(f) = GetProcAddress(u, PCSTR(135 as _)) { let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f); f(1); } }
    Ok(GetModuleHandleW(None)?.into())
} }
pub fn pintar_titulo(h: HWND, c: Cores) { unsafe { let e = BOOL::from(c.escuro); let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &e as *const _ as _, 4); let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &c.fundo as *const _ as _, 4); } }
pub fn vestir(h: HWND, c: Cores) { unsafe { let _ = SetWindowTheme(h, if c.escuro { w!("DarkMode_Explorer") } else { w!("Explorer") }, PCWSTR::null()); } }
pub fn vestir_lista(l: HWND, c: Cores) {
    vestir(l, c); unsafe { let _ = SetWindowSubclass(l, Some(cabecalho), 1, c.fraco.0 as usize); let _ = SetWindowTheme(HWND(enviar(l, LVM_GETHEADER, 0, 0) as _), if c.escuro { w!("DarkMode_ItemsView") } else { w!("ItemsView") }, PCWSTR::null()); }
    for (m, x) in [(LVM_SETBKCOLOR, c.lista), (LVM_SETTEXTBKCOLOR, c.lista), (LVM_SETTEXTCOLOR, c.texto)] { enviar(l, m, 0, x.0 as isize); }
}
pub fn fonte_do_sistema(h: HWND) -> Option<HFONT> { unsafe {
    let mut n = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() }; SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, n.cbSize, Some(&mut n as *mut _ as _), 0, GetDpiForWindow(h)).ok()?; Some(CreateFontIndirectW(&n.lfMessageFont))
} }
pub fn mudou_tema(l: LPARAM) -> bool { l.0 != 0 && unsafe { PCWSTR(l.0 as _).to_string() }.is_ok_and(|s| s == "ImmersiveColorSet") }

#[repr(C)] struct UahMenu { menu: HMENU, hdc: HDC, _marcas: u32 }
#[repr(C)] struct UahItem { dis: DRAWITEMSTRUCT, um: UahMenu, posicao: i32 }
fn barra_do_menu(h: HWND) -> Option<RECT> { unsafe {
    let mut b = MENUBARINFO { cbSize: size_of::<MENUBARINFO>() as u32, ..Default::default() }; GetMenuBarInfo(h, OBJID_MENU, 0, &mut b).ok()?; let mut j = RECT::default(); GetWindowRect(h, &mut j).ok()?; let mut r = b.rcBar; let _ = OffsetRect(&mut r, -j.left, -j.top); Some(r)
} }
fn preencher(d: HDC, r: &RECT, c: COLORREF) { unsafe { let p = CreateSolidBrush(c); FillRect(d, r, p); let _ = DeleteObject(p.into()); } }
/// Barra de menu no tema escuro. Usa mensagens internas do Windows; se deixarem de existir, a barra só volta a ser clara.
pub fn menu_escuro(h: HWND, m: u32, w: WPARAM, l: LPARAM, c: Cores) -> Option<LRESULT> { unsafe {
    if !c.escuro { return None; }
    match m {
        0x0091 => { let u = &*(l.0 as *const UahMenu); preencher(u.hdc, &barra_do_menu(h)?, c.fundo); Some(LRESULT(0)) }
        0x0092 => {
            let u = &*(l.0 as *const UahItem); let mut t = [0u16; 64]; let mut i = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_STRING, dwTypeData: PWSTR(t.as_mut_ptr()), cch: 63, ..Default::default() }; GetMenuItemInfoW(u.um.menu, u.posicao as u32, true, &mut i).ok()?;
            let e = u.dis.itemState.0; let aceso = e & (ODS_SELECTED.0 | ODS_HOTLIGHT.0) != 0; let mut r = u.dis.rcItem; preencher(u.um.hdc, &r, if aceso { c.linha } else { c.fundo });
            SetBkMode(u.um.hdc, TRANSPARENT); SetTextColor(u.um.hdc, if e & (ODS_GRAYED.0 | ODS_DISABLED.0) != 0 { c.fraco } else { c.texto }); let sem = if e & ODS_NOACCEL.0 != 0 { DT_HIDEPREFIX } else { DRAW_TEXT_FORMAT(0) };
            DrawTextW(u.um.hdc, &mut t[..i.cch as usize], &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | sem); Some(LRESULT(0))
        }
        WM_NCPAINT | WM_NCACTIVATE => {
            let r = DefWindowProcW(h, m, w, l); if let Some(b) = barra_do_menu(h) { let d = GetWindowDC(Some(h)); preencher(d, &RECT { top: b.bottom, bottom: b.bottom + 1, ..b }, c.fundo); ReleaseDC(Some(h), d); } Some(r)
        }
        _ => None,
    }
} }

/// Preferências do próprio programa, em `HKCU\Software\winshell\<nome>`. Nada fora dessa chave é gravado.
pub struct Preferencias(HKEY);
impl Preferencias {
    pub fn abrir(nome: &str) -> Option<Self> { /* Compilações de teste guardam à parte: não mexem no que você escolheu. */ let teste; let nome = if cfg!(debug_assertions) { teste = format!("Teste\\{nome}"); teste.as_str() } else { nome }; let mut k = HKEY::default(); unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"Software\winshell\{nome}")), None, None, REG_OPTION_NON_VOLATILE, KEY_QUERY_VALUE | KEY_SET_VALUE, None, &mut k, None) }.is_ok().then_some(Self(k)) }
    pub fn ler(&self, n: &str) -> Option<Vec<u8>> { unsafe { let n = HSTRING::from(n); let mut t = 0; RegQueryValueExW(self.0, &n, None, None, None, Some(&mut t)).ok().ok()?; if t > 65536 { return None; } let mut b = vec![0; t as usize]; RegQueryValueExW(self.0, &n, None, None, Some(b.as_mut_ptr()), Some(&mut t)).ok().ok()?; b.truncate(t as usize); Some(b) } }
    pub fn numero(&self, n: &str) -> Option<u32> { Some(u32::from_le_bytes(self.ler(n)?.try_into().ok()?)) }
    pub fn texto(&self, n: &str) -> Option<String> { let b = self.ler(n)?; Some(String::from_utf16(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>()).ok()?) }
    pub fn gravar(&self, n: &str, tipo: REG_VALUE_TYPE, b: &[u8]) { unsafe { let _ = RegSetValueExW(self.0, &HSTRING::from(n), None, tipo, Some(b)); } }
    pub fn apagar(&self, n: &str) { unsafe { let _ = RegDeleteValueW(self.0, &HSTRING::from(n)); } }
    pub fn gravar_numero(&self, n: &str, v: u32) { self.gravar(n, REG_DWORD, &v.to_le_bytes()); }
    pub fn gravar_texto(&self, n: &str, v: &str) { self.gravar(n, REG_SZ, &largo(v).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>()); }
    /// O Windows traz de volta para a tela uma posição que não existe mais.
    pub fn gravar_janela(&self, h: HWND) { unsafe { let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; if GetWindowPlacement(h, &mut p).is_ok() { self.gravar("Janela", REG_BINARY, std::slice::from_raw_parts(&p as *const _ as *const u8, size_of::<WINDOWPLACEMENT>())); } } }
    /// Põe a janela, ainda escondida, no lugar guardado. Devolve se ela estava maximizada. Quem chama decide como mostrar.
    pub fn lugar_da_janela(&self, h: HWND) -> bool { unsafe { let Some(b) = self.ler("Janela").filter(|b| b.len() == size_of::<WINDOWPLACEMENT>()) else { return false }; let mut p: WINDOWPLACEMENT = std::ptr::read_unaligned(b.as_ptr() as _); p.length = b.len() as u32; let m = p.showCmd == SW_SHOWMAXIMIZED.0 as u32 || p.flags.contains(WPF_RESTORETOMAXIMIZED) && p.showCmd == SW_SHOWMINIMIZED.0 as u32; p.showCmd = SW_HIDE.0 as u32; let _ = SetWindowPlacement(h, &p); m } }
    pub fn por_janela(&self, h: HWND) { unsafe { if let Some(b) = self.ler("Janela").filter(|b| b.len() == size_of::<WINDOWPLACEMENT>()) { let mut p: WINDOWPLACEMENT = std::ptr::read_unaligned(b.as_ptr() as _); p.length = b.len() as u32; if p.showCmd != SW_SHOWMAXIMIZED.0 as u32 { p.showCmd = SW_HIDE.0 as u32; } let _ = SetWindowPlacement(h, &p); } } }
}
impl Drop for Preferencias { fn drop(&mut self) { unsafe { let _ = RegCloseKey(self.0); } } }

unsafe extern "system" fn dialogo_numero(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    match m {
        WM_INITDIALOG => { let _ = SetDlgItemInt(h, 10, l.0 as u32, false); 1 }
        WM_COMMAND => match w.0 & 0xFFFF { 1 => { let v = GetDlgItemInt(h, 10, None, false); let _ = EndDialog(h, v as isize); 1 } 2 => { let _ = EndDialog(h, 0); 1 } _ => 0 },
        _ => 0,
    }
}
/// Pergunta um número em uma caixa pequena. `None` se você cancelar.
pub fn pedir_numero(dono: HWND, titulo: &str, rotulo: &str, atual: u32) -> Option<u32> {
    let mut t: Vec<u16> = vec![]; let dw = |t: &mut Vec<u16>, v: u32| t.extend([v as u16, (v >> 16) as u16]);
    dw(&mut t, WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | (DS_SETFONT | DS_MODALFRAME | DS_CENTER) as u32); dw(&mut t, 0); t.extend([4, 0, 0, 180, 62, 0, 0]); t.extend(largo(titulo)); t.push(9); t.extend(largo("Segoe UI"));
    let v = (WS_CHILD | WS_VISIBLE).0; let tab = v | WS_TABSTOP.0;
    for (e, ex, r, id, classe, texto) in [(v, 0, [8, 8, 164, 10], 11, 0x82, rotulo), (tab | WS_BORDER.0 | (ES_NUMBER | ES_AUTOHSCROLL) as u32, 0, [8, 20, 164, 13], 10, 0x81, ""), (tab | BS_DEFPUSHBUTTON as u32, 0, [66, 42, 50, 14], 1, 0x80, t!("Go to")), (tab, 0, [122, 42, 50, 14], 2, 0x80, t!("Cancel"))] {
        if t.len() % 2 == 1 { t.push(0); } dw(&mut t, e); dw(&mut t, ex); t.extend(r); t.push(id); t.extend([0xFFFF, classe]); t.extend(largo(texto)); t.push(0);
    }
    if t.len() % 2 == 1 { t.push(0); } let alinhado: Vec<u32> = t.chunks(2).map(|c| c[0] as u32 | (c[1] as u32) << 16).collect();
    let r = unsafe { DialogBoxIndirectParamW(None, alinhado.as_ptr() as *const c_void as *const DLGTEMPLATE, Some(dono), Some(dialogo_numero), LPARAM(atual as isize)) }; (r > 0).then_some(r as u32)
}

/// O cabeçalho da lista avisa a própria lista ao ser desenhado; aqui o texto dele acompanha o tema.
unsafe extern "system" fn cabecalho(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, cor: usize) -> LRESULT {
    if m == WM_NOTIFY && (*(l.0 as *const NMHDR)).code == NM_CUSTOMDRAW {
        let d = &*(l.0 as *const NMCUSTOMDRAW); if d.dwDrawStage == CDDS_PREPAINT { return LRESULT(CDRF_NOTIFYITEMDRAW as isize); }
        if d.dwDrawStage == CDDS_ITEMPREPAINT { SetTextColor(d.hdc, COLORREF(cor as u32)); return LRESULT(CDRF_DODEFAULT as isize); }
    }
    DefSubclassProc(h, m, w, l)
}

fn elevado(processo: HANDLE) -> Option<bool> { unsafe {
    let mut t = HANDLE::default(); OpenProcessToken(processo, TOKEN_QUERY, &mut t).ok()?; let mut e = TOKEN_ELEVATION::default(); let mut n = 0; let r = GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n); let _ = CloseHandle(t); r.ok()?; Some(e.TokenIsElevated != 0)
} }
/// O Windows eleva o `taskmgr` sozinho, e o substituto herdaria isso. Aqui a janela volta para a conta comum, pedindo ao Explorador que a abra.
/// Sem Explorador, ou com ele elevado, segue como está: o gerenciador precisa abrir mesmo com a área de trabalho quebrada.
pub fn reabrir_sem_administrador() -> bool { unsafe {
    if !elevado_a_toa() { return false; }
    let mut b = [0u16; 260]; let n = GetWindowsDirectoryW(Some(&mut b)) as usize; let Ok(eu) = std::env::current_exe() else { return false }; std::process::Command::new(format!(r"{}\explorer.exe", String::from_utf16_lossy(&b[..n]))).arg(eu).spawn().is_ok()
} }
/// Este programa está como administrador e o Explorador não. Com os dois elevados (UAC desligado, conta Administrador) reabrir daria no mesmo, sem fim.
pub fn elevado_a_toa() -> bool { unsafe {
    if elevado(GetCurrentProcess()) != Some(true) { return false; } let mut pid = 0; GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid)); if pid == 0 { return false; }
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false }; let e = elevado(p); let _ = CloseHandle(p); e == Some(false)
} }
