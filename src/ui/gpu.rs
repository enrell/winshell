//! Placa de vídeo, texto e composição: um conjunto por processo, criado na primeira janela.
//! `unsafe` aqui: todas as chamadas são COM do Windows com ponteiros que vivem durante a chamada.
use std::{cell::{Cell, RefCell}, mem::ManuallyDrop, rc::Rc};
use windows::{core::*, System::DispatcherQueueController, Win32::{Foundation::HMODULE, Graphics::{Direct2D::{Common::*, *}, Direct3D::*, Direct3D11::*, DirectWrite::*, Dxgi::{Common::*, *}}, System::{Registry::*, WinRT::*}}, UI::Composition::Compositor};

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

/// Uma placa de vídeo do PC. O número que o Windows dá a ela muda a cada vez que liga; a chave, que é o fabricante e o modelo, não.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placa { pub nome: String, pub chave: String, pub memoria: u64, /// Tem algum monitor ligado nela.
    pub com_tela: bool }
fn adaptadores() -> Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)> { unsafe {
    let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return vec![] };
    // A que desenha pelo processador não é uma placa.
    (0..).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| { let d = a.GetDesc1().ok()?; (d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).then_some((a, d)) }).collect()
} }
fn chave(d: &DXGI_ADAPTER_DESC1) -> String { format!("{:04x}:{:04x}", d.VendorId, d.DeviceId) }
/// As placas do PC, a que o Windows prefere primeiro. Demora alguns milissegundos: não chame ao desenhar.
pub fn placas() -> Vec<Placa> {
    let mut v: Vec<Placa> = vec![];
    for (a, d) in adaptadores() {
        let n = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len()); let com_tela = unsafe { a.EnumOutputs(0) }.is_ok();
        let p = Placa { nome: String::from_utf16_lossy(&d.Description[..n]), chave: chave(&d), memoria: d.DedicatedVideoMemory as u64, com_tela };
        // Duas iguais contam como uma: a chave não as separa.
        match v.iter_mut().find(|x| x.chave == p.chave) { Some(x) => x.com_tela |= com_tela, None => v.push(p) }
    }
    v
}
/// Para quem vale a escolha. O player pode ter a dele: decodificar vídeo é o trabalho mais pesado daqui.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uso { Tudo, Player }
static USO_DO_PLAYER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Este programa é o player. Chame antes da primeira janela.
pub fn sou_o_player() { USO_DO_PLAYER.store(true, std::sync::atomic::Ordering::Relaxed); }
impl Uso { fn valor(self) -> &'static str { match self { Uso::Tudo => "Placa", Uso::Player => "PlacaDoPlayer" } } }
/// A chave da placa escolhida nos Ajustes. `None`: a que o Windows preferir; para o player, a mesma dos outros programas.
pub fn escolhida(u: Uso) -> Option<String> { crate::tela::Preferencias::abrir("Video")?.texto(u.valor()).filter(|t| !t.is_empty()) }
/// Grava e avisa os programas abertos, que trocam na hora.
pub fn escolher(u: Uso, chave: Option<&str>) {
    let Some(p) = crate::tela::Preferencias::abrir("Video") else { return };
    match chave { Some(c) => p.gravar_texto(u.valor(), c), None => p.apagar(u.valor()) }
    super::janela::avisar_video();
}
/// A placa escolhida, se ela ainda está no PC.
fn preferida() -> Option<IDXGIAdapter1> {
    let player = USO_DO_PLAYER.load(std::sync::atomic::Ordering::Relaxed);
    let c = player.then(|| escolhida(Uso::Player)).flatten().or_else(|| escolhida(Uso::Tudo))?;
    // Já se viu que ela não responde: nem tenta.
    if muda(&c) { return None; }
    adaptadores().into_iter().find(|(_, d)| chave(d) == c).map(|x| x.0)
}

/// O que se sabe de cada placa desde que o PC ligou: 0 não respondeu; outro número é a hora, em segundos ligado, em que ela respondeu.
/// A chave do registro é volátil: o Windows a apaga ao reiniciar, e uma placa que travou tem nova chance.
const ESTADO: PCWSTR = if cfg!(debug_assertions) { w!(r"Software\winshell\Teste\PlacasVistas") } else { w!(r"Software\winshell\PlacasVistas") };
fn vista(chave: &str) -> Option<u32> { unsafe {
    let (mut v, mut n) = (0u32, 4u32);
    RegGetValueW(HKEY_CURRENT_USER, ESTADO, &HSTRING::from(chave), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok().then_some(v)
} }
fn anotar(chave: &str, bom: bool) { unsafe {
    let mut k = HKEY::default(); if RegCreateKeyExW(HKEY_CURRENT_USER, ESTADO, None, None, REG_OPTION_VOLATILE, KEY_SET_VALUE, None, &mut k, None).is_err() { return; }
    let v = if bom { ligado().max(1) } else { 0 }; let _ = RegSetValueExW(k, &HSTRING::from(chave), None, REG_DWORD, Some(&v.to_le_bytes())); let _ = RegCloseKey(k);
} }
fn ligado() -> u32 { unsafe { (windows::Win32::System::SystemInformation::GetTickCount64() / 1000) as u32 } }
/// Ela não respondeu desde que o PC ligou.
pub fn muda(chave: &str) -> bool { vista(chave) == Some(0) }
/// Faz em outra linha e desiste depois do prazo. Com o driver travado a chamada nunca volta, e a linha fica para trás.
fn com_prazo<T: Send + 'static>(ate: std::time::Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel(); std::thread::Builder::new().spawn(move || { let _ = tx.send(f()); }).ok()?; rx.recv_timeout(ate).ok()
}
struct Leva<T>(T);
// SAFETY: a placa e o dispositivo passam de uma linha para a outra uma única vez, e quem entrega não os toca mais.
unsafe impl<T> Send for Leva<T> {}
impl<T> Leva<T> { fn abrir(self) -> T { self.0 } }
const PRAZO: std::time::Duration = std::time::Duration::from_millis(2500);
/// Depois disto a placa é conferida de novo antes de ser usada.
const VALE: u32 = 600;
/// O dispositivo na placa escolhida, se ela responde. Quem confere é outro processo: com o driver travado, a chamada fica presa segurando
/// uma trava do Direct3D, e este programa não abriria mais nem na outra placa. O prazo é para o caso raro de ela travar logo depois.
fn na_escolhida() -> Option<ID3D11Device> {
    let p = preferida()?; let c = unsafe { p.GetDesc1() }.ok().map(|d| chave(&d))?; let p = Leva(p);
    if !vista(&c).is_some_and(|t| ligado().saturating_sub(t) < VALE) && !responde(&c) { return None; }
    match com_prazo(PRAZO, move || dispositivo(D3D_DRIVER_TYPE_UNKNOWN, Some(&p.abrir())).ok().map(Leva)) { Some(d) => d.map(Leva::abrir), None => { anotar(&c, false); None } }
}
/// O outro lado de `responde`, em um processo só para isso: `--testar-placa <chave>`. Devolve o código de saída.
pub fn testar(c: &str) -> i32 {
    let Some((p, _)) = adaptadores().into_iter().find(|(_, d)| chave(d) == c) else { return 2 };
    let Ok(d) = dispositivo(D3D_DRIVER_TYPE_UNKNOWN, Some(&p)) else { return 3 };
    // Criar pode bastar para o driver aceitar; só terminar um trabalho prova que ela desenha.
    unsafe {
        let mut q = None; let Ok(x) = d.GetImmediateContext() else { return 3 };
        if d.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q)).is_err() { return 3; } let Some(q) = q else { return 3 };
        x.End(&q); x.Flush(); let mut feito = BOOL(0);
        while x.GetData(&q, Some(&mut feito as *mut _ as _), 4, 0).is_err() || !feito.as_bool() { if d.GetDeviceRemovedReason().is_err() { return 3; } std::thread::sleep(std::time::Duration::from_millis(5)); }
    }
    0
}
/// Experimenta a placa em outro processo: se o driver estiver travado, quem fica preso é ele, e não quem perguntou. Demora até 4 segundos.
pub fn responde(chave: &str) -> bool {
    use std::{os::windows::process::CommandExt, process::{Command, Stdio}};
    // Só os Ajustes sabem responder. Sem eles por perto não há como conferir, e vale confiar.
    let Some(e) = std::env::current_exe().ok().map(|e| e.with_file_name("winshell-ajustes.exe")).filter(|e| e.is_file()) else { return true };
    let filho = Command::new(e).args(["--testar-placa", chave]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_0000 /* CREATE_NO_WINDOW */).spawn();
    let Ok(mut f) = filho else { return true }; let fim = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let bom = loop {
        match f.try_wait() { Ok(Some(s)) => break s.success(), Ok(None) if std::time::Instant::now() < fim => std::thread::sleep(std::time::Duration::from_millis(20)), _ => { let _ = f.kill(); break false; } }
    };
    anotar(chave, bom); bom
}
/// A escolha mudou. Se for outra placa, o próximo quadro recria tudo nela.
pub fn rever() {
    if PROCESSADOR.with(Cell::get) { return; }
    let Some(g) = ATUAL.with(|a| a.borrow().clone()) else { return };
    let luid = |a: IDXGIAdapter| unsafe { a.GetDesc() }.ok().map(|d| (d.AdapterLuid.HighPart, d.AdapterLuid.LowPart));
    let quer = preferida().or_else(|| adaptadores().into_iter().next().map(|x| x.0)).and_then(|a| luid(a.into()));
    let atual = g.d3d.cast::<IDXGIDevice>().and_then(|d| unsafe { d.GetAdapter() }).ok().and_then(luid);
    if quer.is_some() && quer != atual { perdida(); }
}

/// Com `placa`, o tipo tem de ser "desconhecido": é a própria placa que diz o que é.
fn dispositivo(tipo: D3D_DRIVER_TYPE, placa: Option<&IDXGIAdapter1>) -> Result<ID3D11Device> { unsafe {
    let mut d = None; let placa: Option<IDXGIAdapter> = placa.map(|p| p.cast()).transpose()?;
    D3D11CreateDevice(placa.as_ref(), if placa.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { tipo }, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED, None, D3D11_SDK_VERSION, Some(&mut d), None, None)?;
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
    // A escolhida, a que o Windows prefere e, por fim, o processador.
    let minha = if processador { None } else { na_escolhida() };
    let d3d = match minha { Some(d) => d, None => if processador { dispositivo(D3D_DRIVER_TYPE_WARP, None) } else { dispositivo(D3D_DRIVER_TYPE_HARDWARE, None) }.or_else(|_| dispositivo(D3D_DRIVER_TYPE_WARP, None))? };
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

#[cfg(test)]
mod testes {
    use super::*;
    fn em_uso() -> String { unsafe { let d = atual().unwrap().d3d.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap().GetDesc().unwrap(); format!("{:04x}:{:04x}", d.VendorId, d.DeviceId) } }
    /// Só as placas com monitor: abrir outra só para testar pode acordar uma placa desligada, e ficar preso se ela não responder.
    #[test] fn usa_a_placa_escolhida_e_troca_na_hora() {
        crate::tela::preferencias_de_teste();
        let v = placas(); assert!(v.iter().all(|p| p.chave.len() == 9 && !p.nome.is_empty()));
        let padrao = em_uso(); let antes = atual().unwrap().geracao;
        assert!(com_prazo(std::time::Duration::from_millis(30), || std::thread::sleep(std::time::Duration::from_secs(1))).is_none()); assert_eq!(com_prazo(PRAZO, || 7), Some(7));
        assert_eq!(testar("ffff:ffff"), 2);
        // Uma que não existe não atrapalha: continua a do Windows, sem recriar nada.
        escolher(Uso::Tudo, Some("ffff:ffff")); assert!(preferida().is_none()); rever(); assert_eq!((em_uso(), atual().unwrap().geracao), (padrao.clone(), antes));
        for p in v.iter().filter(|p| p.com_tela) {
            escolher(Uso::Tudo, Some(&p.chave)); assert_eq!(escolhida(Uso::Tudo).as_ref(), Some(&p.chave)); rever(); assert_eq!(em_uso(), p.chave);
            perdida(); assert_eq!(em_uso(), p.chave); assert_eq!(testar(&p.chave), 0);
            // Marcada como muda, ninguém mais a procura; desmarcada, volta a valer.
            anotar(&p.chave, false); assert!(muda(&p.chave) && preferida().is_none()); anotar(&p.chave, true); assert!(!muda(&p.chave) && preferida().is_some());
        }
        escolher(Uso::Tudo, None); assert_eq!(escolhida(Uso::Tudo), None); rever(); assert_eq!(em_uso(), padrao);
    }
}
