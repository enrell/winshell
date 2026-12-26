//! Placa de vídeo, texto e composição: um conjunto por processo, criado na primeira janela.
//! `unsafe` aqui: todas as chamadas são COM do Windows com ponteiros que vivem durante a chamada.
use std::{cell::{Cell, RefCell}, mem::ManuallyDrop, rc::Rc};
use windows::{core::*, System::DispatcherQueueController, Win32::{Foundation::HMODULE, Graphics::{Direct2D::{Common::*, *}, Direct3D::*, Direct3D11::*, DirectWrite::*, Dxgi::{Common::*, *}}, System::WinRT::*}, UI::Composition::Compositor};

pub struct Gpu {
    pub d3d: ID3D11Device, pub fabrica: ID2D1Factory1, pub ctx: ID2D1DeviceContext, pub dwrite: IDWriteFactory, pub dxgi: IDXGIFactory2,
    /// Muda quando a placa de vídeo é trocada ou reiniciada; imagens antigas deixam de valer.
    pub geracao: u32,
}

// `ManuallyDrop`: se o processo sair sem passar por `encerrar`, nada é solto. Soltar o Direct3D na destruição da linha de
// execução, com as outras já mortas, prende o processo girando para sempre.
thread_local! {
    static ATUAL: ManuallyDrop<RefCell<Option<Rc<Gpu>>>> = const { ManuallyDrop::new(RefCell::new(None)) };
    static GERACAO: Cell<u32> = const { Cell::new(0) };
    static PROCESSADOR: Cell<bool> = const { Cell::new(false) };
    static COMPOSITOR: ManuallyDrop<RefCell<Option<(DispatcherQueueController, Compositor)>>> = const { ManuallyDrop::new(RefCell::new(None)) };
}

fn dispositivo(tipo: D3D_DRIVER_TYPE) -> Result<ID3D11Device> { unsafe {
    let mut d = None;
    D3D11CreateDevice(None, tipo, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED, None, D3D11_SDK_VERSION, Some(&mut d), None, None)?;
    d.ok_or_else(Error::from_thread)
} }

/// Desenha pelo processador em vez da placa de vídeo. Chame antes da primeira janela.
///
/// Para janelas pequenas que ficam abertas o dia todo: o driver de vídeo ocupa uns 40 a 60 MB por processo, e em uma barra de
/// 900 × 62 animando sem parar o processador gastou menos tempo sozinho (0,30 s contra 0,52 s em 6 s, medido em 26/12/2026).
pub fn usar_processador() { PROCESSADOR.with(|p| p.set(true)); }
/// As peças do conjunto, ainda sem dono.
struct Pecas { d3d: ID3D11Device, fabrica: ID2D1Factory1, dwrite: IDWriteFactory }
// SAFETY: nenhuma é presa à linha em que nasceu. Quem as cria entrega e nunca mais as toca: só uma linha as usa de cada vez.
unsafe impl Send for Pecas {}
fn pecas(processador: bool) -> Result<Pecas> { unsafe {
    let d3d = if processador { dispositivo(D3D_DRIVER_TYPE_WARP) } else { dispositivo(D3D_DRIVER_TYPE_HARDWARE) }.or_else(|_| dispositivo(D3D_DRIVER_TYPE_WARP))?;
    Ok(Pecas { d3d, fabrica: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? })
} }
static ADIANTADAS: std::sync::Mutex<Option<std::thread::JoinHandle<Result<Pecas>>>> = std::sync::Mutex::new(None);
/// Acordar a placa de vídeo e as fontes é metade do tempo de abrir uma janela. Chame assim que o programa souber que vai abrir uma: isso
/// anda em outra linha enquanto a janela nasce. Só vale para a linha que vai desenhar.
pub fn adiantar() {
    use windows::Win32::System::LibraryLoader::*;
    // As bibliotecas que a outra linha abrir também só podem vir da pasta do Windows.
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() { return; }
    let p = PROCESSADOR.with(Cell::get);
    let h = std::thread::Builder::new().name("placa".into()).spawn(move || {
        // O primeiro texto escrito abre a coleção de fontes, que é do processo inteiro.
        let letras = std::thread::spawn(|| unsafe { if let Ok(d) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) { esquentar(&d); } });
        let r = pecas(p); let _ = letras.join(); r
    });
    if let (Ok(h), Ok(mut a)) = (h, ADIANTADAS.lock()) { *a = Some(h); }
}
fn esquentar(d: &IDWriteFactory) { unsafe {
    for (f, p) in [(w!("Segoe UI Variable Text"), 400), (w!("Segoe UI Variable Text"), 600), (w!("Segoe UI Variable Display"), 600)] {
        let Ok(f) = d.CreateTextFormat(f, None::<&IDWriteFontCollection>, DWRITE_FONT_WEIGHT(p), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 14.0, w!("pt-BR")) else { continue };
        if let Ok(b) = d.CreateTextLayout(&[65, 103, 233], &f, 100.0, 100.0) { let mut m = DWRITE_TEXT_METRICS::default(); let _ = b.GetMetrics(&mut m); }
    }
} }
/// O conjunto atual, criado se ainda não existir. Sem placa de vídeo utilizável, o Windows desenha pelo processador.
pub fn atual() -> Result<Rc<Gpu>> {
    if let Some(g) = ATUAL.with(|a| a.borrow().clone()) { return Ok(g); }
    let g = unsafe {
        let prontas = ADIANTADAS.lock().ok().and_then(|mut a| a.take()).and_then(|h| h.join().ok()).and_then(Result::ok);
        let Pecas { d3d, fabrica, dwrite } = match prontas { Some(p) => p, None => pecas(PROCESSADOR.with(Cell::get))? };
        let dxgi_dev: IDXGIDevice1 = d3d.cast()?; dxgi_dev.SetMaximumFrameLatency(1)?;
        let dxgi: IDXGIFactory2 = dxgi_dev.GetAdapter()?.GetParent()?;
        let ctx = fabrica.CreateDevice(&dxgi_dev)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        // Sobre fundo transparente o ClearType deixa franjas coloridas.
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Rc::new(Gpu { d3d, fabrica, ctx, dwrite, dxgi, geracao: GERACAO.with(|g| { g.set(g.get() + 1); g.get() }) })
    };
    ATUAL.with(|a| *a.borrow_mut() = Some(g.clone())); Ok(g)
}
/// A placa de vídeo sumiu ou reiniciou: o próximo `atual` cria outro conjunto.
pub fn perdida() { ATUAL.with(|a| *a.borrow_mut() = None); }

/// O compositor do Windows, que junta desfoque e desenho sem passar pelo processador.
pub fn compositor() -> Result<Compositor> {
    if let Some(c) = COMPOSITOR.with(|c| c.borrow().as_ref().map(|c| c.1.clone())) { return Ok(c); }
    let fila = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })? };
    let c = Compositor::new()?; COMPOSITOR.with(|g| *g.borrow_mut() = Some((fila, c.clone()))); Ok(c)
}
/// Antes de o processo terminar, para o Windows soltar tudo na ordem certa.
pub fn encerrar() { let sobra = ADIANTADAS.lock().ok().and_then(|mut a| a.take()); if let Some(h) = sobra { let _ = h.join(); } ATUAL.with(|a| a.borrow_mut().take()); COMPOSITOR.with(|c| c.borrow_mut().take()); }

pub const FORMATO: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
