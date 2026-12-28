//! Janelas: moldura própria, vidro, teclado, mouse e o ritmo dos quadros.
//! `unsafe` aqui: funções do Windows e o ponteiro da janela, que só é usado na linha de execução que a criou e entre WM_NCCREATE e WM_NCDESTROY.
use std::{cell::{Cell, RefCell}, rc::Rc, time::Instant};
use windows::{core::*, Foundation::Numerics::Vector2, UI::Composition::{CompositionStretch, Compositor, ContainerVisual, Desktop::DesktopWindowTarget, RectangleClip, SpriteVisual}, Win32::{Foundation::*, Graphics::{Direct2D::*, Dwm::*, Dxgi::{Common::*, *}, Gdi::*}, System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Ole::CF_UNICODETEXT, WinRT::Composition::*}, UI::{Accessibility::UiaRootObjectId, Controls::{MARGINS, WM_MOUSELEAVE}, HiDpi::*, Input::{Ime::*, KeyboardAndMouse::*}, WindowsAndMessaging::*}}};
use super::{acesso, aparencia::*, base::*, desenho::{self, Desenho}, gpu, quadro::*};
use crate::tela::Preferencias;
use windows::Win32::System::Threading::{GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW};

/// Um programa: diz o que aparece a cada quadro.
pub trait App: 'static {
    fn quadro(&mut self, q: &mut Quadro);
    /// Pediram para fechar. `false` impede.
    fn fechar(&mut self, _: Punho) -> bool { true }
    /// A placa de vídeo reiniciou: jogue fora toda `Imagem` guardada e crie de novo.
    fn dispositivo_novo(&mut self) {}
    /// Mensagem crua do Windows, antes do tratamento comum. `Some` encerra o tratamento.
    fn mensagem(&mut self, _: Punho, _m: u32, _w: usize, _l: isize) -> Option<isize> { None }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo { /// Com título, bordas de redimensionar e lugar na barra de tarefas.
    Normal, /// Solta na tela, sem moldura, acima das outras e fora da barra de tarefas. Com `foco`, pode receber o teclado.
    Flutuante { foco: bool } }

#[derive(Clone, Copy, Debug)]
pub struct Opcoes { /// Nome interno da janela, um por programa.
    pub classe: &'static str, pub titulo: &'static str, pub l: f32, pub a: f32, pub min: (f32, f32), pub tipo: Tipo, /// Lembra posição e tamanho em `HKCU\Software\winshell\<nome>`.
    pub lembrar: Option<&'static str>, /// Fechar esta janela termina o programa.
    pub encerra: bool, /// Cria sem mostrar.
    pub oculta: bool, /// Ícone na barra de tarefas: desenho e cor do fundo.
    pub marca: Option<(&'static str, Cor)> }
impl Default for Opcoes { fn default() -> Self { Opcoes { classe: "Winshell", titulo: "winshell", l: 1080.0, a: 700.0, min: (560.0, 380.0), tipo: Tipo::Normal, lembrar: None, encerra: true, oculta: false, marca: None } } }

const REDESENHAR: u32 = WM_APP + 0x700; const ACESSO: u32 = WM_APP + 0x701; const TEMPO: usize = 0x5753;
/// Número da mensagem que chega a todas as janelas quando a aparência muda.
pub fn aviso_aparencia() -> u32 { thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.aparencia")) }); M.with(|m| *m) }
/// Avisa todas as janelas do winshell que a aparência mudou.
fn aviso_video() -> u32 { thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.video")) }); M.with(|m| *m) }
pub fn avisar_video() { unsafe { let _ = PostMessageW(Some(HWND_BROADCAST), aviso_video(), WPARAM(0), LPARAM(0)); } }
pub fn avisar_aparencia() { unsafe { let _ = PostMessageW(Some(HWND_BROADCAST), aviso_aparencia(), WPARAM(0), LPARAM(0)); } }

/// A janela, para quem precisa mandar nela. Nos testes com roteiro, `h` é nulo e nada acontece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punho { pub h: HWND }
impl Punho {
    pub fn existe(&self) -> bool { !self.h.is_invalid() && unsafe { IsWindow(Some(self.h)).as_bool() } }
    pub fn redesenhar(&self) { if !self.h.is_invalid() { unsafe { let _ = InvalidateRect(Some(self.h), None, false); } } }
    /// O Windows passa a mover a janela com o ponteiro, como se ela tivesse sido pega pelo título. Chame por `q.depois`.
    pub fn arrastar(&self) { if self.h.is_invalid() { return; } unsafe { let mut p = POINT::default(); let _ = GetCursorPos(&mut p); let _ = ReleaseCapture(); let _ = PostMessageW(Some(self.h), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM((p.y as isize) << 16 | (p.x as isize & 0xFFFF))); } }
    /// Pede para fechar, como o X.
    pub fn fechar(&self) { self.postar(WM_CLOSE); }
    fn postar(&self, m: u32) { if !self.h.is_invalid() { unsafe { let _ = PostMessageW(Some(self.h), m, WPARAM(0), LPARAM(0)); } } }
    pub fn titulo(&self, t: &str) { if !self.h.is_invalid() { crate::tela::escrever(self.h, t); } }
    /// Mostra ou esconde. Uma janela sem foco aparece sem tomar o teclado de ninguém.
    pub fn mostrar(&self, sim: bool) { if !self.h.is_invalid() { unsafe { let _ = ShowWindow(self.h, if !sim { SW_HIDE } else if GetWindowLongW(self.h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 { SW_SHOWNOACTIVATE } else { SW_SHOW }); } } }
    /// Ocupa a tela inteira, sem moldura, ou volta ao que era. Chame por `q.depois`.
    pub fn tela_cheia(&self, sim: bool) { if self.h.is_invalid() || self.em_tela_cheia() == sim { return; } unsafe {
        let estilo = GetWindowLongW(self.h, GWL_STYLE) as u32; if sim { let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = GetWindowPlacement(self.h, &mut p); ANTES.with(|a| a.borrow_mut().insert(self.h.0 as isize, p)); SetWindowLongW(self.h, GWL_STYLE, (estilo & !WS_OVERLAPPEDWINDOW.0 | WS_POPUP.0) as i32); let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(MonitorFromWindow(self.h, MONITOR_DEFAULTTONEAREST), &mut m); let r = m.rcMonitor; let _ = SetWindowPos(self.h, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOOWNERZORDER); }
        else { SetWindowLongW(self.h, GWL_STYLE, (estilo & !WS_POPUP.0 | WS_OVERLAPPEDWINDOW.0) as i32); if let Some(p) = ANTES.with(|a| a.borrow_mut().remove(&(self.h.0 as isize))) { let _ = SetWindowPlacement(self.h, &p); } let _ = SetWindowPos(self.h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER); }
    } }
    pub fn em_tela_cheia(&self) -> bool { ANTES.with(|a| a.borrow().contains_key(&(self.h.0 as isize))) }
    pub fn visivel(&self) -> bool { !self.h.is_invalid() && unsafe { IsWindowVisible(self.h).as_bool() } }
    /// Posição e tamanho em pixels da tela.
    pub fn por(&self, r: RECT) { if !self.h.is_invalid() { unsafe { let _ = SetWindowPos(self.h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER); } } }
    pub fn lugar(&self) -> RECT { let mut r = RECT::default(); if !self.h.is_invalid() { unsafe { let _ = GetWindowRect(self.h, &mut r); } } r }
    /// Quantos pixels da tela valem um pixel lógico.
    pub fn escala(&self) -> f32 { if self.h.is_invalid() { ESCALA_DE_TESTE.with(Cell::get) } else { unsafe { GetDpiForWindow(self.h) as f32 / 96.0 } } }
    /// Para acordar a janela de outra linha de execução.
    pub fn avisador(&self) -> Avisador { Avisador(self.h.0 as isize) }
}
/// Acorda a janela de qualquer linha de execução. Mande os dados por um canal e leia-os no quadro.
#[derive(Clone, Copy, Debug)]
pub struct Avisador(isize);
impl Avisador { pub fn avisar(&self) { Punho { h: HWND(self.0 as _) }.postar(REDESENHAR); } }

thread_local! {
    /// Onde cada janela em tela cheia estava antes.
    static ANTES: RefCell<std::collections::HashMap<isize, WINDOWPLACEMENT>> = RefCell::default();
    /// Há um quadro sendo desenhado: outra janela que receba uma mensagem no meio dele espera a vez.
    static DESENHANDO: Cell<bool> = const { Cell::new(false) };
    /// Sem janela, a escala é a que o roteiro de teste pediu.
    pub(super) static ESCALA_DE_TESTE: Cell<f32> = const { Cell::new(1.0) };
}

/// Onde a janela é desenhada e as camadas de vidro atrás dela.
struct Superficie { troca: IDXGISwapChain1, alvo: Option<ID2D1Bitmap1>, conteudo: SpriteVisual, raiz: ContainerVisual, vidros: Vec<(SpriteVisual, RectangleClip)>, _alvo: DesktopWindowTarget, comp: Compositor, tam: (u32, u32), geracao: u32 }
impl Superficie {
    fn nova(h: HWND, tam: (u32, u32)) -> Result<Superficie> { unsafe {
        let g = gpu::atual()?; let comp = gpu::compositor()?;
        let troca = g.dxgi.CreateSwapChainForComposition(&g.d3d, &DXGI_SWAP_CHAIN_DESC1 { Width: tam.0, Height: tam.1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() }, None::<&IDXGIOutput>)?;
        let janela = comp.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?; let raiz = comp.CreateContainerVisual()?; janela.SetRoot(&raiz)?;
        let b = comp.CreateSurfaceBrushWithSurface(&comp.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&troca)?)?; b.SetStretch(CompositionStretch::None)?; b.SetHorizontalAlignmentRatio(0.0)?; b.SetVerticalAlignmentRatio(0.0)?;
        let conteudo = comp.CreateSpriteVisual()?; conteudo.SetBrush(&b)?; conteudo.SetSize(Vector2 { x: tam.0 as f32, y: tam.1 as f32 })?; raiz.Children()?.InsertAtTop(&conteudo)?;
        Ok(Superficie { troca, alvo: None, conteudo, raiz, vidros: vec![], _alvo: janela, comp, tam, geracao: g.geracao })
    } }
    fn medir(&mut self, tam: (u32, u32)) -> Result<()> { if tam == self.tam { return Ok(()); } self.alvo = None; unsafe { self.troca.ResizeBuffers(0, tam.0, tam.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?; } self.conteudo.SetSize(Vector2 { x: tam.0 as f32, y: tam.1 as f32 })?; self.tam = tam; Ok(()) }
    fn alvo(&mut self, dpi: f32) -> Result<ID2D1Bitmap1> {
        if let Some(a) = &self.alvo { return Ok(a.clone()); } let g = gpu::atual()?;
        let a = unsafe { let s: IDXGISurface = self.troca.GetBuffer(0)?; g.ctx.CreateBitmapFromDxgiSurface(&s, Some(&D2D1_BITMAP_PROPERTIES1 { pixelFormat: gpu::FORMATO, dpiX: dpi, dpiY: dpi, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, colorContext: std::mem::ManuallyDrop::new(None) }))? }; self.alvo = Some(a.clone()); Ok(a)
    }
    /// Põe um desfoque atrás de cada área pedida, com os mesmos cantos.
    fn por_vidros(&mut self, v: &[(Ret, f32)], e: f32) -> Result<()> {
        while self.vidros.len() > v.len() { if let Some((s, _)) = self.vidros.pop() { self.raiz.Children()?.Remove(&s)?; } }
        while self.vidros.len() < v.len() { let s = self.comp.CreateSpriteVisual()?; s.SetBrush(&self.comp.CreateHostBackdropBrush()?)?; let c = self.comp.CreateRectangleClip()?; s.SetClip(&c)?; self.raiz.Children()?.InsertAtBottom(&s)?; self.vidros.push((s, c)); }
        for ((r, raio), (s, c)) in v.iter().zip(&self.vidros) { s.SetSize(Vector2 { x: r.direita() * e, y: r.base() * e })?; c.SetLeft(r.x * e)?; c.SetTop(r.y * e)?; c.SetRight(r.direita() * e)?; c.SetBottom(r.base() * e)?; let q = Vector2 { x: raio * e, y: raio * e }; c.SetTopLeftRadius(q)?; c.SetTopRightRadius(q)?; c.SetBottomLeftRadius(q)?; c.SetBottomRightRadius(q)?; }
        Ok(())
    }
}

/// O que um leitor de tela ou o acesso por voz mandou fazer.
pub(super) enum PedidoAcesso { Acionar(Id), Foco(Id), Valor(Id, f32), Texto(Id, Rc<str>) }
/// Anota o pedido e devolve na hora; ele acontece na próxima volta do laço.
pub(super) fn pedir(h: HWND, p: PedidoAcesso) { if let Some(v) = unsafe { viva_de(h) } { v.pedidos.borrow_mut().push(p); v.punho().postar(ACESSO); } }
pub(super) fn ler_nucleo<R>(h: HWND, f: impl FnOnce(&Nucleo) -> R) -> Option<R> { let v = unsafe { viva_de(h) }?; let n = v.n.try_borrow().ok()?; Some(f(&n)) }

struct Viva { h: HWND, op: Opcoes, app: RefCell<Box<dyn App>>, n: RefCell<Nucleo>, sup: RefCell<Option<Superficie>>, ap: Cell<Aparencia>, dpi: Cell<f32>, inicio: Instant, ultimo: Cell<Option<Instant>>, par: Cell<u16>, sobre: Cell<bool>, nc: Cell<bool>, relogio: Cell<bool>, falhas: Cell<u32>, engole: Cell<bool>, /// Um leitor de tela já perguntou por esta janela, e o que ele sabe dela.
    leitor: Cell<bool>, /// Falso enquanto a janela é montada: desenhar um tamanho que já vai mudar seria à toa.
    pronta: Cell<bool>, contado: Cell<(Id, u64)>, pedidos: RefCell<Vec<PedidoAcesso>> }

// `ManuallyDrop` pelo mesmo motivo que em `gpu`.
thread_local!(static DESENHO: std::mem::ManuallyDrop<RefCell<Option<Rc<Desenho>>>> = const { std::mem::ManuallyDrop::new(RefCell::new(None)) });
/// O desenhista desta linha de execução, refeito quando a placa de vídeo muda.
pub(super) fn desenhista() -> Result<Rc<Desenho>> { let g = gpu::atual()?; if let Some(d) = DESENHO.with(|d| d.borrow().clone()).filter(|d| d.g.geracao == g.geracao) { return Ok(d); } let d = Rc::new(Desenho::novo(g)?); DESENHO.with(|x| *x.borrow_mut() = Some(d.clone())); Ok(d) }

/// Uma passagem: com `ev`, só lógica; sem, desenha. É a mesma na tela e nos testes.
#[allow(clippy::too_many_arguments)]
pub(super) fn passagem(app: &mut dyn App, n: &mut Nucleo, d: &Desenho, alvo: &ID2D1Bitmap1, dpi: f32, area: Ret, ap: Aparencia, agora: f64, punho: Punho, janela_comum: bool, ev: Option<Evento>) -> Result<()> {
    let desenha = ev.is_none(); n.comecar(ev, agora, desenha, ap.movimento); d.comecar(alvo, dpi, !desenha); let agora = n.agora.max(agora); let mut q = Quadro { d, t: Tema::de(ap), area, agora, punho, n };
    if janela_comum { q.vidro(area, 0.0); q.d.ret(area, q.t.fundo); } app.quadro(&mut q); q.por_dica(); n.acabar(); d.terminar()
}

impl Viva {
    fn punho(&self) -> Punho { Punho { h: self.h } }
    fn tamanho(&self) -> (u32, u32) { let mut r = RECT::default(); unsafe { let _ = GetClientRect(self.h, &mut r); } (r.right.max(1) as u32, r.bottom.max(1) as u32) }
    fn e(&self) -> f32 { self.dpi.get() / 96.0 }
    /// Devolve se o programa usou o evento.
    fn passar(&self, ev: Option<Evento>) -> bool {
        if !self.pronta.get() { return false; } let desenha = ev.is_none(); if DESENHANDO.replace(true) { self.punho().redesenhar(); return false; } let r = self.passar_sem_tarefas(ev); DESENHANDO.set(false); let usou = match r { Ok(u) => { if desenha { self.falhas.set(0); } u } Err(e) => { self.falhou(e, desenha); false } };
        loop { let Ok(mut n) = self.n.try_borrow_mut() else { break }; if n.tarefas.is_empty() { break; } let t = std::mem::take(&mut n.tarefas); drop(n); for (_, f) in t { f(self.punho()); } self.punho().redesenhar(); }
        usou
    }
    /// Conta ao leitor de tela o que mudou neste quadro.
    fn contar(&self) { if !self.leitor.get() { return; } let agora = self.n.try_borrow().map(|n| (n.foco, acesso::resumo(&n.zonas))); if let Ok(a) = agora { let antes = self.contado.replace(a); if antes != a { acesso::avisar(self.h, (antes.0 != a.0).then_some(a.0), antes.1 != a.1); } } }
    fn atender(&self) {
        let l = std::mem::take(&mut *self.pedidos.borrow_mut()); for p in l { match p {
            PedidoAcesso::Acionar(i) => { let Some(z) = self.n.try_borrow().ok().and_then(|n| n.zonas.iter().find(|z| z.id == i).cloned()) else { continue }; let c = match z.papel { Papel::Fechar => Some(SC_CLOSE), Papel::Minimizar => Some(SC_MINIMIZE), Papel::Maximizar => Some(if unsafe { IsZoomed(self.h).as_bool() } { SC_RESTORE } else { SC_MAXIMIZE }), _ => None }; if let Some(c) = c { unsafe { let _ = PostMessageW(Some(self.h), WM_SYSCOMMAND, WPARAM(c as usize), LPARAM(0)); } continue; } self.rato(Some(z.ret.meio())); self.passar(Some(Evento::Aperta { botao: 0, duplo: false })); self.passar(Some(Evento::Solta { botao: 0 })); self.rato(None); }
            PedidoAcesso::Foco(i) => if let Ok(mut n) = self.n.try_borrow_mut() { n.pedir_foco = Some(i); }, PedidoAcesso::Valor(i, x) => if let Ok(mut n) = self.n.try_borrow_mut() { n.valor_pedido = Some((i, x)); }, PedidoAcesso::Texto(i, t) => if let Ok(mut n) = self.n.try_borrow_mut() { n.texto_pedido = Some((i, t)); },
        } self.punho().redesenhar(); }
    }
    fn passar_sem_tarefas(&self, ev: Option<Evento>) -> Result<bool> {
        let desenha = ev.is_none(); let (Ok(mut app), Ok(mut n), Ok(mut sup)) = (self.app.try_borrow_mut(), self.n.try_borrow_mut(), self.sup.try_borrow_mut()) else { self.punho().redesenhar(); return Ok(false) };
        let tam = self.tamanho(); let g = gpu::atual()?; if sup.as_ref().is_some_and(|s| s.geracao != g.geracao) { *sup = None; app.dispositivo_novo(); }
        if sup.is_none() { *sup = Some(Superficie::nova(self.h, tam)?); } let Some(s) = sup.as_mut() else { return Ok(false) }; s.medir(tam)?; let alvo = s.alvo(self.dpi.get())?; let d = desenhista()?; let e = self.e(); let area = ret(0.0, 0.0, tam.0 as f32 / e, tam.1 as f32 / e);
        n.maximizada = unsafe { IsZoomed(self.h).as_bool() }; n.ativa = unsafe { GetForegroundWindow() } == self.h; n.mods = mods(); passagem(app.as_mut(), &mut n, &d, &alvo, self.dpi.get(), area, self.ap.get(), self.inicio.elapsed().as_secs_f64(), self.punho(), self.op.tipo == Tipo::Normal, ev)?;
        if desenha { s.por_vidros(&n.vidros, e)?; unsafe { s.troca.Present(1, DXGI_PRESENT(0)).ok()?; } self.agendar(&n); self.lugar_ime(&n); } else { self.punho().redesenhar(); } Ok(n.consumiu)
    }
    /// Próximo quadro: já, daqui a pouco ou só quando algo acontecer.
    fn agendar(&self, n: &Nucleo) { unsafe {
        if self.relogio.replace(false) { let _ = KillTimer(Some(self.h), TEMPO); } let some = IsIconic(self.h).as_bool() || !IsWindowVisible(self.h).as_bool() || escondida(self.h);
        if n.animando && !some { self.punho().redesenhar(); } else if let Some(s) = if n.animando { Some(0.5) } else { n.acordar } { self.relogio.set(true); SetTimer(Some(self.h), TEMPO, ((s * 1000.0).ceil() as u32).clamp(USER_TIMER_MINIMUM, 86_400_000), None); }
    } }
    fn falhou(&self, e: Error, desenha: bool) {
        // Placa reiniciada ou trocada é normal; o próximo quadro recria tudo. Uma falha que se repete não pode virar laço sem fim.
        self.n.borrow_mut().animando = false; if let Ok(mut s) = self.sup.try_borrow_mut() { *s = None; } gpu::perdida(); if let Ok(mut a) = self.app.try_borrow_mut() { a.dispositivo_novo(); } if desenha { let f = self.falhas.get() + 1; self.falhas.set(f); if f < 5 { self.punho().redesenhar(); } else { self.relogio.set(true); unsafe { SetTimer(Some(self.h), TEMPO, 2000, None); } } } if cfg!(debug_assertions) { eprintln!("quadro: {e}"); }
    }
    fn lugar_ime(&self, n: &Nucleo) { let Some(r) = n.ime else { return }; unsafe { let c = ImmGetContext(self.h); if c.is_invalid() { return; } let e = self.e(); let p = POINT { x: (r.x * e) as i32, y: (r.y * e) as i32 }; let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, ..Default::default() }); let _ = ImmReleaseContext(self.h, c); } }
    fn ponto(&self, l: LPARAM) -> (f32, f32) { let e = self.e(); (l.0 as i16 as f32 / e, (l.0 >> 16) as i16 as f32 / e) }
    fn ponto_tela(&self, l: LPARAM) -> (f32, f32) { let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 }; unsafe { let _ = ScreenToClient(self.h, &mut p); } let e = self.e(); (p.x as f32 / e, p.y as f32 / e) }
    fn rato(&self, p: Option<(f32, f32)>) { if let Ok(mut n) = self.n.try_borrow_mut() { if n.rato != p { n.rato = p; self.punho().redesenhar(); } } }
    /// O que o ponto é para o Windows: título, borda, botão ou conteúdo.
    fn acerto(&self, l: LPARAM, padrao: LRESULT) -> LRESULT {
        if padrao.0 != HTCLIENT as isize { return padrao; } let p = self.ponto_tela(l); let maximizada = unsafe { IsZoomed(self.h).as_bool() }; let papel = self.n.try_borrow().ok().and_then(|n| n.papel_em(p));
        if self.op.tipo == Tipo::Normal && !maximizada && !self.punho().em_tela_cheia() && p.1 < 5.0 && !matches!(papel, Some(Papel::Fechar | Papel::Maximizar | Papel::Minimizar)) { let l = self.tamanho().0 as f32 / self.e(); return LRESULT(if p.0 < 12.0 { HTTOPLEFT } else if p.0 > l - 12.0 { HTTOPRIGHT } else { HTTOP } as isize); }
        LRESULT(match papel { Some(Papel::Titulo) => HTCAPTION, Some(Papel::Fechar) => HTCLOSE, Some(Papel::Maximizar) => HTMAXBUTTON, Some(Papel::Minimizar) => HTMINBUTTON, _ => HTCLIENT } as isize)
    }
    fn botao_nc(&self, w: usize) -> Option<Papel> { match w as u32 { HTCLOSE => Some(Papel::Fechar), HTMAXBUTTON => Some(Papel::Maximizar), HTMINBUTTON => Some(Papel::Minimizar), _ => None } }
    fn por_nc(&self, p: Option<Papel>) { if let Ok(mut n) = self.n.try_borrow_mut() { if n.barra_nc != p { n.barra_nc = p; self.punho().redesenhar(); } } }
}
fn escondida(h: HWND) -> bool { let mut c = 0u32; unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4).is_ok() && c != 0 } }
fn mods() -> Mods { let a = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0; Mods { ctrl: a(VK_CONTROL), shift: a(VK_SHIFT), alt: a(VK_MENU) } }

/// Põe um texto na área de transferência.
pub fn copiar(t: &str) { unsafe {
    if OpenClipboard(None).is_err() { return; } let _ = EmptyClipboard(); let u: Vec<u16> = t.encode_utf16().chain([0]).collect();
    if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2) { let p = GlobalLock(m) as *mut u16; if !p.is_null() { std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len()); let _ = GlobalUnlock(m); if SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0))).is_err() { let _ = GlobalFree(Some(m)); } } } let _ = CloseClipboard();
} }
/// O texto que está na área de transferência.
pub fn colar() -> Option<String> { unsafe {
    OpenClipboard(None).ok()?; let t = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|m| { let m = HGLOBAL(m.0); let p = GlobalLock(m) as *const u16; if p.is_null() { return None; } let max = GlobalSize(m) / 2; let u = std::slice::from_raw_parts(p, max); let n = u.iter().position(|c| *c == 0).unwrap_or(max); let s = String::from_utf16_lossy(&u[..n]); let _ = GlobalUnlock(m); Some(s) }); let _ = CloseClipboard(); t
} }

/// Como quem abriu o programa pediu que a janela aparecesse: atalho minimizado, sem tomar o foco.
fn pedido_de_quem_abriu() -> Option<SHOW_WINDOW_CMD> { let mut s = STARTUPINFOW::default(); unsafe { GetStartupInfoW(&mut s) }; (s.dwFlags & STARTF_USESHOWWINDOW == STARTF_USESHOWWINDOW).then_some(SHOW_WINDOW_CMD(s.wShowWindow as i32)) }
/// O pedido vale mais que o tamanho lembrado, a não ser que seja o comum.
fn modo_de_abrir(pedido: Option<SHOW_WINDOW_CMD>, maximizada: bool) -> SHOW_WINDOW_CMD { match pedido { Some(p) if p != SW_SHOWNORMAL && p != SW_SHOW && p != SW_SHOWDEFAULT => p, _ if maximizada => SW_SHOWMAXIMIZED, _ => SW_SHOWNORMAL } }

/// Cria uma janela. Várias podem viver no mesmo programa; divida o estado entre elas com `Rc<RefCell<…>>`.
pub fn abrir(op: Opcoes, app: impl App) -> Result<Punho> { unsafe {
    let inst: HINSTANCE = GetModuleHandleW(None)?.into(); let classe = HSTRING::from(op.classe);
    // Registrar de novo a mesma classe falha sem estragar nada. O ícone 1 é o do próprio executável (veja `build.rs`).
    RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(proc_janela), hInstance: inst, lpszClassName: PCWSTR(classe.as_ptr()), hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION))?, ..Default::default() });
    // Uma classe com esse nome e outro dono deixaria a janela transparente, sem erro nenhum.
    let mut ja = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, ..Default::default() };
    GetClassInfoExW(Some(inst), PCWSTR(classe.as_ptr()), &mut ja)?;
    if ja.lpfnWndProc.map(|f| f as usize) != Some(proc_janela as *const () as usize) { return Err(Error::from_hresult(ERROR_CLASS_ALREADY_EXISTS.to_hresult())); }
    let (estilo, ex) = match op.tipo { Tipo::Normal => (WS_OVERLAPPEDWINDOW, WS_EX_NOREDIRECTIONBITMAP), Tipo::Flutuante { foco } => (WS_POPUP, WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | if foco { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE }) };
    let dpi = { let (mut x, mut y) = (0, 0); let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY); if GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() && x > 0 { x } else { GetDpiForSystem() } } as f32; let e = dpi / 96.0; let mut area = RECT::default(); let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default()); let (l, a) = (((op.l * e) as i32).min(area.right - area.left), ((op.a * e) as i32).min(area.bottom - area.top)); let (x, y) = if op.tipo == Tipo::Normal { (area.left + (area.right - area.left - l) / 2, area.top + (area.bottom - area.top - a) / 2) } else { (0, 0) };
    let viva = Rc::new(Viva { h: HWND::default(), op, app: RefCell::new(Box::new(app)), n: RefCell::new(Nucleo::default()), sup: RefCell::new(None), ap: Cell::new(Aparencia::ler()), dpi: Cell::new(dpi), inicio: Instant::now(), ultimo: Cell::new(None), par: Cell::new(0), sobre: Cell::new(false), nc: Cell::new(false), relogio: Cell::new(false), falhas: Cell::new(0), engole: Cell::new(false), leitor: Cell::new(false), pronta: Cell::new(false), contado: Cell::new((0, 0)), pedidos: RefCell::default() });
    let h = CreateWindowExW(ex, PCWSTR(classe.as_ptr()), &HSTRING::from(op.titulo), estilo, x, y, l, a, None, None, Some(inst), Some(Rc::into_raw(viva) as _))?;
    let (escuro, borda, vidro) = (BOOL(1), COLORREF(Cor::hex(0x55555f).para_windows()), BOOL(1)); let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &escuro as *const _ as _, 4); let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &vidro as *const _ as _, 4);
    if op.tipo == Tipo::Normal { let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &borda as *const _ as _, 4); let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cyTopHeight: 1, ..Default::default() }); let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
    let modo = if op.tipo == Tipo::Normal { let maximizada = op.lembrar.and_then(Preferencias::abrir).is_some_and(|p| p.lugar_da_janela(h)); modo_de_abrir(pedido_de_quem_abriu(), maximizada) } else { SW_SHOWNOACTIVATE };
    // O primeiro quadro fica pronto antes de a janela aparecer: nada de piscar em branco.
    if let Some(v) = viva_de(h) { /* O lugar guardado pode ser em outro monitor. */ v.dpi.set(GetDpiForWindow(h).max(96) as f32); v.pronta.set(true); v.passar(None); } if !op.oculta { let _ = ShowWindow(h, modo); }
    // Depois de aparecer: até aqui o Windows mostra o ícone do próprio programa, que é igual.
    if let Some((d, c)) = op.marca { for (qual, lado) in [(ICON_SMALL, GetSystemMetricsForDpi(SM_CXSMICON, dpi as u32)), (ICON_BIG, GetSystemMetricsForDpi(SM_CXICON, dpi as u32))] { if let Ok(i) = super::imagem::marca(d, c, lado as u32).and_then(|p| p.para_hicon()) { SendMessageW(h, WM_SETICON, Some(WPARAM(qual as usize)), Some(LPARAM(i.0 as isize))); } } }
    Ok(Punho { h })
} }
/// O que veio na linha de comando, sem o nome do programa nem o roteiro dos testes.
pub fn argumentos() -> Vec<String> { let mut v: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect(); if cfg!(debug_assertions) { if let Some(i) = v.iter().position(|a| a == "--roteiro") { v.drain(i..(i + 2).min(v.len())); } } v }
/// Atende as janelas até o programa terminar.
pub fn laco() { unsafe { let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } } encerrar(); }
/// O caminho comum: uma janela só. Em compilações de teste aceita `--roteiro` (veja `roteiro`).
pub fn rodar(op: Opcoes, app: impl App) -> Result<()> {
    #[cfg(debug_assertions)] if let Some(r) = super::roteiro::pedido() { let mut app = app; let f = super::roteiro::correr(op, &mut app, &r); drop(app); encerrar(); return f; }
    abrir(op, app)?; laco(); Ok(())
}
/// Solta a placa de vídeo com o programa ainda vivo; deixar para a saída da linha de execução trava o processo.
pub fn encerrar() { DESENHO.with(|d| d.borrow_mut().take()); gpu::encerrar(); }

/// A janela viva. Quem recebe a segura por conta própria: ela pode ser fechada no meio do tratamento de uma mensagem.
unsafe fn viva_de(h: HWND) -> Option<Rc<Viva>> { let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Viva; if p.is_null() { return None; } Rc::increment_strong_count(p); Some(Rc::from_raw(p)) }

unsafe extern "system" fn proc_janela(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCCREATE { let mut v = Rc::from_raw((*(l.0 as *const CREATESTRUCTW)).lpCreateParams as *const Viva); if let Some(v) = Rc::get_mut(&mut v) { v.h = h; } SetWindowLongPtrW(h, GWLP_USERDATA, Rc::into_raw(v) as isize); return DefWindowProcW(h, m, w, l); }
    let Some(v) = viva_de(h) else { return DefWindowProcW(h, m, w, l) };
    if m == WM_DESTROY && v.leitor.get() { acesso::soltar(h); }
    if m == WM_NCDESTROY { let encerra = v.op.encerra; SetWindowLongPtrW(h, GWLP_USERDATA, 0); Rc::decrement_strong_count(Rc::as_ptr(&v)); drop(v); if encerra { PostQuitMessage(0); } return DefWindowProcW(h, m, w, l); }
    if let Ok(mut a) = v.app.try_borrow_mut() { if let Some(r) = a.mensagem(Punho { h }, m, w.0, l.0) { return LRESULT(r); } }
    let normal = v.op.tipo == Tipo::Normal; let botao = |duplo: bool, b: u8| { v.rato(Some(v.ponto(l))); if b == 0 { SetCapture(h); } v.passar(Some(Evento::Aperta { botao: b, duplo })); }; let solta = |b: u8| { v.rato(Some(v.ponto(l))); v.passar(Some(Evento::Solta { botao: b })); /* Só depois: soltar o mouse avisa WM_CAPTURECHANGED na hora, e isso cancelaria o clique. */ if b == 0 { let _ = ReleaseCapture(); } }; let lateral = || if (w.0 >> 16) & 0xFFFF == 1 { 3 } else { 4 };
    match m {
        WM_PAINT => { let _ = ValidateRect(Some(h), None); if let Some(t) = v.ultimo.get() { if t.elapsed().as_micros() < 2500 { std::thread::sleep(std::time::Duration::from_millis(3)); } } v.ultimo.set(Some(Instant::now())); v.passar(None); v.contar(); }
        WM_TIMER if w.0 == TEMPO => { let _ = KillTimer(Some(h), TEMPO); v.relogio.set(false); v.punho().redesenhar(); }
        REDESENHAR => v.punho().redesenhar(), ACESSO => v.atender(), WM_GETOBJECT if l.0 as i32 == UiaRootObjectId => { v.leitor.set(true); return acesso::responder(h, w, l); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => if w.0 != SIZE_MINIMIZED as usize { v.passar(None); },
        WM_DPICHANGED => { v.dpi.set((w.0 & 0xFFFF) as f32); if let Ok(mut s) = v.sup.try_borrow_mut() { if let Some(s) = s.as_mut() { s.alvo = None; } } let r = &*(l.0 as *const RECT); v.punho().por(*r); v.punho().redesenhar(); }
        WM_GETMINMAXINFO if normal => { let e = v.e(); (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (v.op.min.0 * e) as i32, y: (v.op.min.1 * e) as i32 }; }
        // A borda de cima vira conteúdo; as outras três continuam do Windows, para redimensionar por fora.
        WM_NCCALCSIZE if normal && w.0 != 0 => { let p = l.0 as *mut NCCALCSIZE_PARAMS; let topo = (*p).rgrc[0].top; let r = DefWindowProcW(h, m, w, l); if r.0 != 0 { return r; } (*p).rgrc[0].top = topo + if IsZoomed(h).as_bool() { let d = GetDpiForWindow(h); GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) } else { 0 }; }
        WM_NCHITTEST => return if normal { v.acerto(l, DefWindowProcW(h, m, w, l)) } else { LRESULT(HTCLIENT as isize) },
        WM_NCACTIVATE => { v.punho().redesenhar(); return DefWindowProcW(h, m, w, LPARAM(-1)); }
        WM_ACTIVATE => { v.punho().redesenhar(); return DefWindowProcW(h, m, w, l); }
        WM_NCMOUSEMOVE => { v.rato(Some(v.ponto_tela(l))); v.por_nc(v.botao_nc(w.0)); if !v.nc.replace(true) { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 }); } return DefWindowProcW(h, m, w, l); }
        WM_NCMOUSELEAVE => { v.nc.set(false); v.por_nc(None); if !v.sobre.get() { v.rato(None); } }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if v.botao_nc(w.0).is_some() => {}
        WM_NCLBUTTONUP if v.botao_nc(w.0).is_some() => { let c = match v.botao_nc(w.0) { Some(Papel::Fechar) => SC_CLOSE, Some(Papel::Minimizar) => SC_MINIMIZE, _ if IsZoomed(h).as_bool() => SC_RESTORE, _ => SC_MAXIMIZE }; let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(c as usize), LPARAM(0)); }
        WM_MOUSEMOVE => { v.rato(Some(v.ponto(l))); v.por_nc(None); if !v.sobre.replace(true) { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }); } }
        WM_MOUSELEAVE => { v.sobre.set(false); v.rato(None); }
        WM_LBUTTONDOWN => botao(false, 0), WM_LBUTTONDBLCLK => botao(true, 0), WM_LBUTTONUP => solta(0), WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => botao(false, 1), WM_RBUTTONUP => solta(1), WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => botao(false, 2), WM_MBUTTONUP => solta(2),
        WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => { botao(false, lateral()); return LRESULT(1); } WM_XBUTTONUP => { solta(lateral()); return LRESULT(1); }
        // Outro programa tomou o mouse no meio de um arraste.
        WM_CAPTURECHANGED => { let preso = v.n.try_borrow().is_ok_and(|n| n.segurando); if preso { v.rato(None); v.passar(Some(Evento::Solta { botao: 0 })); } }
        WM_MOUSEWHEEL => { v.rato(Some(v.ponto_tela(l))); v.passar(Some(Evento::Roda((w.0 >> 16) as i16 as f32 / 120.0))); } WM_MOUSEHWHEEL => { v.rato(Some(v.ponto_tela(l))); v.passar(Some(Evento::RodaLado((w.0 >> 16) as i16 as f32 / 120.0))); }
        WM_KEYDOWN | WM_SYSKEYDOWN => { let usou = v.passar(Some(Evento::Tecla { tecla: Tecla(w.0 as u16), repete: l.0 >> 30 & 1 == 1 })); v.engole.set(usou); if !usou { return DefWindowProcW(h, m, w, l); } }
        // A tecla já virou um atalho: não digita nem apita.
        WM_CHAR | WM_SYSCHAR if v.engole.get() => {}
        // Letras fora do plano básico, como emojis, chegam em duas mensagens.
        WM_CHAR => { let u = w.0 as u16; if (0xD800..0xDC00).contains(&u) { v.par.set(u); return LRESULT(0); } let alto = v.par.replace(0); let c = if (0xDC00..0xE000).contains(&u) { char::decode_utf16([alto, u]).next().and_then(|r| r.ok()) } else { char::from_u32(u as u32) }; if let Some(c) = c.filter(|c| !c.is_control()) { v.passar(Some(Evento::Letra(c))); } }
        WM_SETCURSOR if (l.0 & 0xFFFF) as u32 == HTCLIENT => { let c = v.n.try_borrow().map(|n| n.cursor).unwrap_or_default(); let i = match c { Cursor::Seta => IDC_ARROW, Cursor::Mao => IDC_HAND, Cursor::Texto => IDC_IBEAM, Cursor::Mover => IDC_SIZEALL, Cursor::Lados => IDC_SIZEWE, Cursor::Altura => IDC_SIZENS, Cursor::Diagonal => IDC_SIZENWSE, Cursor::DiagonalInversa => IDC_SIZENESW, Cursor::Mira => IDC_CROSS, Cursor::Proibido => IDC_NO, Cursor::Nenhum => { SetCursor(None); return LRESULT(1); } }; SetCursor(LoadCursorW(None, i).ok()); return LRESULT(1); }
        WM_CLOSE => { let pode = v.app.try_borrow_mut().map(|mut a| a.fechar(Punho { h })).unwrap_or(false); if pode { if let Some(p) = v.op.lembrar.and_then(Preferencias::abrir) { p.gravar_janela(h); } let _ = DestroyWindow(h); } }
        _ if m == aviso_aparencia() || m == crate::rolagem::aviso() => { crate::idioma::reler(); v.ap.set(Aparencia::ler()); if v.op.tipo == Tipo::Normal { let c = COLORREF(Cor::hex(0x55555f).para_windows()); let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &c as *const _ as _, 4); } v.punho().redesenhar(); }
        _ if m == aviso_video() => { gpu::rever(); v.punho().redesenhar(); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Áreas de memória para desenhar fora da tela: a que recebe o desenho e a que pode ser lida.
pub(super) fn memoria(l: u32, a: u32, dpi: f32) -> Result<(ID2D1Bitmap1, ID2D1Bitmap1)> { Ok((desenho::alvo_de_memoria(l, a, dpi, false)?, desenho::alvo_de_memoria(l, a, dpi, true)?)) }

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn quem_abre_sem_foco_e_obedecido() {
        for p in [SW_SHOWNOACTIVATE, SW_SHOWMINNOACTIVE, SW_SHOWMINIMIZED] { assert_eq!(modo_de_abrir(Some(p), true), p); }
        for p in [None, Some(SW_SHOWNORMAL), Some(SW_SHOWDEFAULT)] { assert_eq!(modo_de_abrir(p, true), SW_SHOWMAXIMIZED); assert_eq!(modo_de_abrir(p, false), SW_SHOWNORMAL); }
        assert_eq!(modo_de_abrir(Some(SW_SHOWMAXIMIZED), false), SW_SHOWMAXIMIZED);
    }
    /// O caminho inteiro de um clique de verdade, com a captura do mouse: soltar não pode cancelar o próprio clique.
    #[test] fn o_clique_do_mouse_chega_ao_botao() {
        struct Um(Rc<Cell<u32>>); impl App for Um { fn quadro(&mut self, q: &mut Quadro) { let r = q.area; if q.tocar(super::super::id("alvo"), r, Papel::Botao, "alvo").clicou { self.0.set(self.0.get() + 1); } } }
        let n = Rc::new(Cell::new(0)); crate::tela::iniciar().unwrap(); let p = abrir(Opcoes { classe: "WinshellTesteClique", titulo: "teste", tipo: Tipo::Flutuante { foco: false }, oculta: true, encerra: false, ..Default::default() }, Um(n.clone())).unwrap();
        let em = Some(LPARAM(20 << 16 | 20)); for _ in 0..2 { for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] { unsafe { SendMessageW(p.h, m, None, em); } } }
        assert_eq!(n.get(), 2); unsafe { let _ = DestroyWindow(p.h); } encerrar();
    }
}
