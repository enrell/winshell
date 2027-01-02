//! A foto da tela e o que há nela: monitores e janelas, da frente para o fundo.
//! `unsafe` aqui: GDI e perguntas sobre janelas. Tudo que é criado é solto na mesma função.
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::Threading::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use winshell::ui::{ret, Pixels, Ret};

/// Tudo em pixels de verdade, contados do canto da foto.
pub struct Foto {
    pub px: Pixels,
    /// Onde a foto fica na tela.
    pub area: Ret,
    pub monitores: Vec<Ret>,
    pub janelas: Vec<Ret>,
}
fn de(r: RECT) -> Ret {
    ret(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
}
pub fn para_rect(r: Ret) -> RECT {
    RECT { left: r.x.round() as i32, top: r.y.round() as i32, right: r.direita().round() as i32, bottom: r.base().round() as i32 }
}
impl Foto {
    /// O monitor que tem este ponto; no vão entre monitores, o primeiro.
    pub fn monitor_em(&self, p: (f32, f32)) -> Ret {
        let p = (p.0 - self.area.x, p.1 - self.area.y);
        *self.monitores.iter().find(|m| m.contem(p)).or(self.monitores.first()).unwrap_or(&ret(0.0, 0.0, self.area.l, self.area.a))
    }
    pub fn recorte(&self, r: Ret) -> Pixels {
        let r = inteiro(r);
        self.px.parte(r.x as u32, r.y as u32, r.l as u32, r.a as u32)
    }
}
/// Pixels inteiros, com pelo menos um de cada lado e nada antes do começo.
pub fn inteiro(r: Ret) -> Ret {
    let (x, y) = (r.x.round().max(0.0), r.y.round().max(0.0));
    ret(x, y, (r.direita().round() - x).max(1.0), (r.base().round() - y).max(1.0))
}

pub fn ponteiro() -> (f32, f32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x as f32, p.y as f32)
}
/// Anda com o ponteiro, para acertar o pixel pelas setas do teclado.
pub fn andar(dx: i32, dy: i32) {
    let p = ponteiro();
    let _ = unsafe { SetCursorPos(p.0 as i32 + dx, p.1 as i32 + dy) };
}
/// A barra de espaço está apertada agora.
pub fn espaco() -> bool {
    unsafe { GetKeyState(VK_SPACE.0 as i32) < 0 }
}

/// A barrinha de uma gravação em andamento, se houver.
fn barrinha() -> Option<HWND> {
    unsafe { FindWindowW(&HSTRING::from(crate::gravando::OPCOES.classe), None) }.ok().filter(|h| !h.is_invalid())
}
pub fn gravando() -> bool {
    barrinha().is_some()
}
/// Manda parar e guardar. `false` se não há gravação.
pub fn parar_gravacao() -> bool {
    barrinha().is_some_and(|h| unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok())
}

/// Só uma escolha por vez neste usuário. Vale enquanto existir.
pub struct Vez(HANDLE);
impl Drop for Vez {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub fn vez() -> Option<Vez> {
    unsafe {
        let h = CreateMutexW(None, false, w!("Local\\winshell-captura")).ok()?;
        let ja = GetLastError() == ERROR_ALREADY_EXISTS;
        let v = Vez(h);
        (!ja).then_some(v)
    }
}
/// A janela deixa de aparecer em fotos e gravações da tela.
pub fn fora_da_foto(h: HWND) {
    if !h.is_invalid() {
        let _ = unsafe { SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) };
    }
}
/// Muda de lugar e aparece sem tirar o teclado de quem está com ele.
pub fn mostrar_quieta(h: HWND, r: Ret) {
    let r = para_rect(r);
    if !h.is_invalid() {
        let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }
}
/// Fecha o cartão da foto anterior, se ainda estiver na tela.
pub fn fechar_cartao() {
    unsafe {
        if let Ok(h) = FindWindowW(&HSTRING::from(crate::cartao::OPCOES.classe), None) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn sair() {
    unsafe { PostQuitMessage(0) }
}
/// O monitor deste ponto da tela, para a gravação.
pub fn monitor_de(p: (f32, f32)) -> isize {
    unsafe { MonitorFromPoint(POINT { x: p.0 as i32, y: p.1 as i32 }, MONITOR_DEFAULTTONEAREST) }.0 as isize
}

/// A moldura em volta da área que está sendo gravada: quatro janelas finas que não recebem cliques e não saem no vídeo.
pub struct Moldura([HWND; 4]);
impl Moldura {
    /// Em volta de `r` (pixels da tela), do lado de fora, com `g` pixels de grossura.
    pub fn nova(r: Ret, g: i32, cor: winshell::ui::Cor) -> Moldura {
        unsafe extern "system" fn janela(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            DefWindowProcW(h, m, w, l)
        }
        let classe = w!("WinshellCapturaMoldura");
        let r = para_rect(r);
        let lados = [
            (r.left - g, r.top - g, r.right - r.left + 2 * g, g),
            (r.left - g, r.bottom, r.right - r.left + 2 * g, g),
            (r.left - g, r.top, g, r.bottom - r.top),
            (r.right, r.top, g, r.bottom - r.top),
        ];
        let h = lados.map(|(x, y, l, a)| {
            // SAFETY: a classe vale o programa inteiro e a janela é destruída por quem a criou, na mesma linha de execução.
            unsafe {
                let modulo = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
                let c = cor.para_hex();
                // O Windows escreve as cores ao contrário: azul, verde e vermelho.
                let pincel = CreateSolidBrush(COLORREF((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF));
                let w = WNDCLASSW { lpfnWndProc: Some(janela), hInstance: modulo.into(), lpszClassName: classe, hbrBackground: pincel, ..Default::default() };
                if RegisterClassW(&w) == 0 {
                    let _ = DeleteObject(pincel.into());
                }
                let estilo = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
                let h = CreateWindowExW(estilo, classe, None, WS_POPUP, x, y, l, a, None, None, Some(modulo.into()), None).unwrap_or_default();
                if !h.is_invalid() {
                    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
                    fora_da_foto(h);
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                }
                h
            }
        });
        Moldura(h)
    }
}
impl Drop for Moldura {
    fn drop(&mut self) {
        for h in self.0 {
            if !h.is_invalid() {
                let _ = unsafe { DestroyWindow(h) };
            }
        }
    }
}

/// Área livre do monitor, sem as barras, e a escala dele. O ponto é da tela.
pub fn livre(p: (f32, f32)) -> (Ret, f32) {
    unsafe {
        let m = MonitorFromPoint(POINT { x: p.0 as i32, y: p.1 as i32 }, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        let (mut x, mut y) = (96, 96);
        let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(m, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (de(i.rcWork), x as f32 / 96.0)
    }
}

/// Fotografa todos os monitores.
pub fn congelar() -> Option<Foto> {
    let m = |i| unsafe { GetSystemMetrics(i) };
    let (x, y, l, a) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN));
    let area = ret(x as f32, y as f32, l as f32, a as f32);
    let px = copiar(x, y, l, a)?;
    let dentro = |r: Ret| r.mover(-area.x, -area.y).cruza(&ret(0.0, 0.0, area.l, area.a));
    let monitores = monitores().into_iter().filter_map(dentro).collect();
    let janelas = janelas().into_iter().filter_map(dentro).filter(|r| r.l >= 24.0 && r.a >= 24.0).collect();
    Some(Foto { px, area, monitores, janelas })
}
fn copiar(x: i32, y: i32, l: i32, a: i32) -> Option<Pixels> {
    if l <= 0 || a <= 0 {
        return None;
    }
    unsafe {
        let tela = GetDC(None);
        let dc = CreateCompatibleDC(Some(tela));
        // Altura negativa: linhas de cima para baixo.
        let i = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: l, biHeight: -a, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut p = std::ptr::null_mut();
        let b = CreateDIBSection(Some(tela), &i, DIB_RGB_COLORS, &mut p, None, 0).ok();
        let mut v = None;
        if let Some(b) = b.filter(|_| !p.is_null()) {
            let antes = SelectObject(dc, b.into());
            // Com as janelas transparentes junto; sem o ponteiro do mouse.
            if BitBlt(dc, 0, 0, l, a, Some(tela), x, y, SRCCOPY | CAPTUREBLT).is_ok() {
                let _ = GdiFlush();
                let mut dados = std::slice::from_raw_parts(p as *const u8, l as usize * a as usize * 4).to_vec();
                for c in dados.chunks_exact_mut(4) {
                    c[3] = 255;
                }
                v = Some(Pixels { l: l as u32, a: a as u32, dados });
            }
            SelectObject(dc, antes);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, tela);
        v
    }
}
fn monitores() -> Vec<Ret> {
    unsafe extern "system" fn um(_: HMONITOR, _: HDC, r: *mut RECT, v: LPARAM) -> BOOL {
        (*(v.0 as *mut Vec<Ret>)).push(de(*r));
        true.into()
    }
    let mut v: Vec<Ret> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(um), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
fn janelas() -> Vec<Ret> {
    unsafe extern "system" fn uma(h: HWND, v: LPARAM) -> BOOL {
        if let Some(r) = lugar(h) {
            (*(v.0 as *mut Vec<Ret>)).push(r);
        }
        true.into()
    }
    let mut v: Vec<Ret> = vec![];
    unsafe {
        let _ = EnumWindows(Some(uma), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
/// O retângulo que se vê, sem a sombra. `None` para o que não aparece e para a área de trabalho, que é a tela inteira.
fn lugar(h: HWND) -> Option<Ret> {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
        let mut oculta = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut oculta as *mut _ as _, 4).is_ok() && oculta != 0 {
            return None;
        }
        if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
            return None;
        }
        let mut n = [0u16; 64];
        let k = GetClassNameW(h, &mut n) as usize;
        if ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&n[..k]).as_str()) {
            return None;
        }
        let mut r = RECT::default();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() {
            GetWindowRect(h, &mut r).ok()?;
        }
        Some(de(r))
    }
}

/// Uma área de trabalho inventada, com três janelas.
#[cfg(debug_assertions)]
pub fn amostra() -> Result<Foto> {
    use winshell::ui::*;
    let janelas = vec![ret(120.0, 90.0, 720.0, 450.0), ret(620.0, 260.0, 520.0, 400.0), ret(0.0, 760.0, 1280.0, 40.0)];
    let px = imagem::pintar(1280, 800, |d| {
        d.ret(ret(0.0, 0.0, 1280.0, 800.0), MARINHO.fixa());
        for (r, c) in [(janelas[1], AZUL), (janelas[0], BRANCO), (janelas[2], TINTA)] {
            d.caixa(r, 10.0, c.fixa());
            for i in 0..((r.a - 60.0) / 34.0) as usize {
                d.caixa(ret(r.x + 24.0, r.y + 56.0 + 34.0 * i as f32, (r.l - 48.0) * (0.5 + 0.12 * (i % 4) as f32), 14.0), 4.0, [CORAL, VERDE, VIOLETA, LARANJA][i % 4].fixa());
            }
        }
        d.texto(ret(144.0, 100.0, 400.0, 40.0), "Report", &Estilo::novo(20.0).negrito(), TINTA.fixa());
    })?;
    let area = ret(0.0, 0.0, 1280.0, 800.0);
    Ok(Foto { px, area, monitores: vec![area], janelas })
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Lê a tela de verdade, confere só as medidas e joga fora.
    #[test]
    #[ignore = "precisa de uma tela em uso; rode à mão"]
    fn congela_a_tela_inteira() {
        let f = congelar().expect("a tela não deixou fotografar");
        assert_eq!((f.px.l as f32, f.px.a as f32), (f.area.l, f.area.a));
        assert_eq!(f.px.dados.len(), f.px.l as usize * f.px.a as usize * 4);
        assert!(!f.monitores.is_empty());
        println!("{} x {}, {} monitores, {} janelas", f.px.l, f.px.a, f.monitores.len(), f.janelas.len());
    }
    #[test]
    fn contas_da_foto() {
        let f = Foto {
            px: Pixels { l: 4, a: 2, dados: (0..8u8).flat_map(|i| [i, 0, 0, 255]).collect() },
            area: ret(-2.0, 0.0, 4.0, 2.0),
            monitores: vec![ret(2.0, 0.0, 2.0, 2.0), ret(0.0, 0.0, 2.0, 2.0)],
            janelas: vec![],
        };
        // O monitor da esquerda tem coordenadas negativas na tela.
        assert_eq!(f.monitor_em((-1.0, 0.0)), ret(0.0, 0.0, 2.0, 2.0));
        assert_eq!(f.monitor_em((1.0, 1.0)), ret(2.0, 0.0, 2.0, 2.0));
        assert_eq!(f.monitor_em((900.0, 1.0)), ret(2.0, 0.0, 2.0, 2.0));
        let p = f.recorte(ret(2.0, 1.0, 40.0, 40.0));
        assert_eq!((p.l, p.a, p.dados[0]), (2, 1, 6));
        assert_eq!(inteiro(ret(-3.0, 1.6, 5.2, 0.1)), ret(0.0, 2.0, 2.0, 1.0));
    }
    #[test]
    fn so_uma_por_vez() {
        // Se houver uma captura de verdade em andamento, não há o que provar aqui.
        if let Some(a) = vez() {
            assert!(vez().is_none());
            drop(a);
            assert!(vez().is_some());
        }
    }
}
