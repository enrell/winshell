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
/// O conjunto atual, criado se ainda não existir. Sem placa de vídeo utilizável, o Windows desenha pelo processador.
pub fn atual() -> Result<Rc<Gpu>> {
    if let Some(g) = ATUAL.with(|a| a.borrow().clone()) { return Ok(g); }
    let g = unsafe {
        let d3d = if PROCESSADOR.with(Cell::get) { dispositivo(D3D_DRIVER_TYPE_WARP) } else { dispositivo(D3D_DRIVER_TYPE_HARDWARE) }.or_else(|_| dispositivo(D3D_DRIVER_TYPE_WARP))?;
        let dxgi_dev: IDXGIDevice1 = d3d.cast()?; dxgi_dev.SetMaximumFrameLatency(1)?;
        let dxgi: IDXGIFactory2 = dxgi_dev.GetAdapter()?.GetParent()?;
        let fabrica: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let ctx = fabrica.CreateDevice(&dxgi_dev)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        // Sobre fundo transparente o ClearType deixa franjas coloridas.
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Rc::new(Gpu { d3d, fabrica, ctx, dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?, dxgi, geracao: GERACAO.with(|g| { g.set(g.get() + 1); g.get() }) })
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
pub fn encerrar() { ATUAL.with(|a| a.borrow_mut().take()); COMPOSITOR.with(|c| c.borrow_mut().take()); }

pub const FORMATO: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
