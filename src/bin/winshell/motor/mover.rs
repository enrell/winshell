//! Move janelas de outros programas para onde a conta de `rolar` mandou, deslizando. Nada entra nesses programas: só se pede ao
//! Windows que mude o lugar delas, sem esperar resposta, então um programa travado não trava ninguém. A única pergunta que se faz a uma
//! janela é o menor tamanho que ela aceita, a mesma que o Windows faz quando você puxa a borda, e com prazo curto.
//! `unsafe` aqui: perguntas e pedidos simples ao Windows sobre janelas que podem sumir a qualquer momento; todos toleram isso.
use super::{
    ajudante, janelas,
    monitores::{self, Monitor},
    rolar::Caixa,
};
use std::{
    collections::HashMap,
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
pub use winshell::lugares::de_administrador;
use winshell::{
    maos::{Como, Lugar, Recado},
    tela::Preferencias,
    ui::Cor,
};

/// O menor tamanho que um programa aceita: `w` é a janela; `l` traz a largura e, nos 32 bits de cima, a altura.
pub const MINIMO: u32 = WM_APP + 8;
/// Quanto dura o deslize, e quanto dura com um impulso.
const DURA: f32 = 0.26;
const DURA_IMPULSO: f32 = 0.36;
/// Quanto esperar para olhar se todas chegaram, e quantas vezes insistir com uma lenta antes de acreditar que ela não encolhe mais.
const OLHAR: Duration = Duration::from_millis(180);
const INSISTIR: u32 = 5;
/// De quanto em quanto tempo olhar se a que parou de responder já voltou.
const PARADA: Duration = Duration::from_secs(1);

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
fn caixa(r: RECT) -> Caixa {
    Caixa { x: r.left, y: r.top, l: r.right - r.left, a: r.bottom - r.top }
}
fn ret(c: Caixa) -> RECT {
    RECT { left: c.x, top: c.y, right: c.direita(), bottom: c.base() }
}
fn estilo(h: HWND) -> (u32, u32) {
    unsafe { (GetWindowLongPtrW(h, GWL_STYLE) as u32, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) }
}
fn classe(h: HWND) -> String {
    let mut c = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut c) };
    String::from_utf16_lossy(&c[..n as usize])
}
/// Área inteira e área livre do monitor principal.
pub fn monitor() -> (Caixa, Caixa) {
    unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut i);
        (caixa(i.rcMonitor), caixa(i.rcWork))
    }
}
unsafe fn monitor_por(m: HMONITOR) -> Monitor {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut x, mut y) = (96, 96);
    let _ = GetMonitorInfoW(m, &mut i);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    Monitor { tela: caixa(i.rcMonitor), livre: caixa(i.rcWork), escala: x.max(48) as f32 / 96.0 }
}
pub fn monitores() -> Vec<Monitor> {
    unsafe extern "system" fn um(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<Monitor>)).push(monitor_por(m));
        true.into()
    }
    let mut v = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(um), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
/// O monitor em que está a maior parte da janela, do retângulo ou do ponto; fora de todos, o mais próximo.
pub fn monitor_de(h: isize) -> Monitor {
    unsafe { monitor_por(MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST)) }
}
pub fn monitor_da(r: Caixa) -> Monitor {
    unsafe { monitor_por(MonitorFromRect(&ret(r), MONITOR_DEFAULTTONEAREST)) }
}
pub fn monitor_em((x, y): (i32, i32)) -> Monitor {
    unsafe { monitor_por(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)) }
}
/// O monitor da janela e o daquele lado (-1 ou 1), se houver.
pub fn ao_lado(h: isize, lado: i32) -> Option<(Monitor, Monitor)> {
    let de = monitor_de(h);
    Some((de, monitores::vizinho(&monitores(), &de, lado)?))
}
/// Os monitores em que a barra não está.
pub fn outros() -> Vec<Caixa> {
    let eu = monitor().0;
    monitores().into_iter().map(|m| m.tela).filter(|t| *t != eu).collect()
}
pub fn ponteiro() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
pub fn existe(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}
/// À mostra: nem minimizada, nem escondida, nem em outra área do Windows.
pub fn a_mostra(h: isize) -> bool {
    let w = hwnd(janelas::copia(h));
    unsafe {
        let mut oculta = 0u32;
        let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut oculta as *mut _ as _, 4);
        IsWindow(Some(w)).as_bool() && IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool() && oculta == 0
    }
}
/// Fechada, escondida ou minimizada. Estar em outra área do Windows não conta.
pub fn foi_embora(h: isize) -> bool {
    let w = hwnd(janelas::copia(h));
    unsafe { !IsWindow(Some(w)).as_bool() || !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() }
}
/// Entra na arrumação? Ela é só do monitor da barra: nos outros, as janelas ficam onde você as pôs.
pub fn serve(h: isize) -> bool {
    no_principal(h) && obedece(h)
}
/// Uma janela comum, em qualquer monitor, que dá para mover.
pub fn obedece(h: isize) -> bool {
    comum(h) && (!de_administrador(h) || ajudante::pronto())
}
pub fn no_principal(h: isize) -> bool {
    unsafe { MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST) == MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
}
/// Janelas comuns, que mudam de tamanho. Diálogos, avisos e janelas sempre por cima ficam onde estão.
pub fn comum(h: isize) -> bool {
    let w = hwnd(h);
    let (e, x) = estilo(w);
    if e & WS_THICKFRAME.0 == 0 || e & WS_CHILD.0 != 0 || x & (WS_EX_TOPMOST | WS_EX_TOOLWINDOW).0 != 0 {
        return false;
    }
    unsafe { GetWindow(w, GW_OWNER) }.map_or(true, |d| d.is_invalid()) && !matches!(classe(w).as_str(), "#32770" | "OperationStatusWindow" | "Shell_TrayWnd")
}
/// Dá para levar com Win e o mouse: qualquer janela de programa com título ou borda, em qualquer monitor, menos as de tela cheia.
pub fn arrastavel(h: isize) -> bool {
    let w = hwnd(h);
    let (e, x) = estilo(w);
    let moldura = e & WS_CAPTION.0 == WS_CAPTION.0 || e & WS_THICKFRAME.0 != 0;
    if h == 0 || !moldura || e & WS_CHILD.0 != 0 || x & WS_EX_TOOLWINDOW.0 != 0 || area_de_trabalho(h) || tela_cheia(h) {
        return false;
    }
    a_mostra(h) && (!de_administrador(h) || ajudante::pronto())
}
/// O retângulo da janela para o Windows, com a moldura invisível.
pub fn inteira(h: isize) -> Option<Caixa> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut r) }.ok()?;
    Some(caixa(r))
}
/// Muda só o canto da janela, sem esperar por ela. O tamanho fica.
pub fn levar(h: isize, x: i32, y: i32) {
    por(h, Caixa { x, y, ..Default::default() }, [0; 4], true);
}
/// O que se vê da janela e quanto a moldura invisível passa disso em cada lado (esquerda, topo, direita, base).
fn visivel(h: isize) -> Option<(Caixa, [i32; 4])> {
    let (mut r, mut v) = (RECT::default(), RECT::default());
    unsafe {
        GetWindowRect(hwnd(h), &mut r).ok()?;
        if DwmGetWindowAttribute(hwnd(h), DWMWA_EXTENDED_FRAME_BOUNDS, &mut v as *mut _ as _, size_of::<RECT>() as u32).is_err() || v.right <= v.left {
            v = r;
        }
    }
    Some((caixa(v), [v.left - r.left, v.top - r.top, r.right - v.right, r.bottom - v.bottom].map(|m| m.clamp(0, 32))))
}
pub fn lugar(h: isize) -> Option<Caixa> {
    visivel(h).map(|v| v.0)
}
pub fn maximizada(h: isize) -> bool {
    unsafe { IsZoomed(hwnd(h)).as_bool() }
}
/// Vídeo ou jogo do tamanho da tela inteira, sem título: a do monitor da barra, mesmo esperando fora dele, ou a do monitor em que está.
pub fn tela_cheia(h: isize) -> bool {
    let r = inteira(h).unwrap_or_default();
    estilo(hwnd(h)).0 & WS_CAPTION.0 != WS_CAPTION.0 && [monitor().0, monitor_de(h).tela].iter().any(|m| r.l >= m.l && r.a >= m.a)
}
/// Deixa de estar maximizada, sem tomar o teclado de ninguém.
pub fn restaurar(h: isize) {
    if !unsafe { IsWindowVisible(hwnd(h)) }.as_bool() {
        return;
    }
    if de_administrador(h) {
        return ajudante::mandar(Recado::Restaurar { h: h as i64 });
    }
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), SW_SHOWNOACTIVATE);
    }
}
/// Maximiza no monitor em que ela está ou, com `solta`, no monitor desse lugar, que é onde ela fica quando deixar de estar maximizada.
pub fn maximizar(h: isize, solta: Option<Caixa>) {
    if let Some(r) = solta {
        // O Windows não leva uma maximizada de um monitor para outro: antes ela se solta lá.
        return por_estado(h, Some(r), &[SW_SHOWNORMAL, SW_SHOWMAXIMIZED]);
    }
    if de_administrador(h) {
        return por_estado(h, None, &[SW_SHOWMAXIMIZED]);
    }
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), SW_MAXIMIZE);
    }
}
/// Deixa a janela solta em `r`, que conta a moldura invisível, mesmo que ela esteja maximizada.
pub fn soltar_em(h: isize, r: Caixa) {
    por_estado(h, Some(r), &[SW_SHOWNORMAL]);
}
fn por_estado(h: isize, r: Option<Caixa>, estados: &[SHOW_WINDOW_CMD]) {
    let Some(p) = guardar(h) else { return };
    for e in estados {
        devolver(h, &WINDOWPLACEMENT { rcNormalPosition: r.map_or(p.rcNormalPosition, ret), showCmd: e.0 as u32, ..p });
    }
}
/// Onde ela fica quando não está maximizada, mesmo que esteja agora. Com a moldura invisível nos dois casos: contada em um só, a janela
/// cresceria um pouco a cada ida e volta.
pub fn normal(h: isize) -> Option<Caixa> {
    if !maximizada(h) {
        return inteira(h);
    }
    Some(caixa(guardar(h)?.rcNormalPosition)).filter(|r| r.l > 0 && r.a > 0)
}
/// O que se verá dela em `r`, que conta a moldura. Maximizada, ela não tem moldura para medir.
pub fn sem_moldura(h: isize, r: Caixa) -> Caixa {
    let [e, t, d, b] = visivel(h).map_or([0; 4], |v| v.1);
    Caixa { x: r.x + e, y: r.y + t, l: r.l - e - d, a: r.a - t - b }
}
/// Leva uma janela solta para outro monitor. A maximizada chega maximizada.
pub fn levar_para(h: isize, de: &Monitor, para: &Monitor) {
    if maximizada(h) {
        return maximizar(h, normal(h).map(|r| monitores::levar(r, de, para)));
    }
    let Some((r, m)) = visivel(h) else { return };
    chegar(h, monitores::levar(r, de, para), m, false);
}
/// Primeiro o lugar, depois o tamanho: em um monitor de outra escala o programa muda o próprio tamanho assim que chega.
fn chegar(h: isize, c: Caixa, m: [i32; 4], so_lugar: bool) {
    por(h, c, m, true);
    por(h, c, m, so_lugar);
}
/// A janela inteira que está embaixo desse ponto da tela.
pub fn sob((x, y): (i32, i32)) -> isize {
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT).0 as isize }
}
/// Com um menu aberto ou no meio de um arrasto, trocar de janela atrapalharia o que você está fazendo.
pub fn ocupada() -> bool {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let ok = unsafe { GetGUIThreadInfo(0, &mut g) }.is_ok();
    mouse_apertado() || ok && g.flags.0 & (GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE | GUI_INMOVESIZE).0 != 0
}
/// A área de trabalho, ou nada, está na frente.
pub fn area_de_trabalho(h: isize) -> bool {
    h == 0 || h == unsafe { GetShellWindow() }.0 as isize || matches!(classe(hwnd(h)).as_str(), "WorkerW" | "Progman")
}
pub fn mouse_apertado() -> bool {
    // Nos testes, o mouse de quem está usando o PC não muda o resultado.
    if cfg!(test) {
        return false;
    }
    [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}
/// Contorno com a cor de destaque; `None` devolve o de antes.
pub fn contornar(h: isize, cor: Option<Cor>) {
    let c = match cor {
        Some(c) => c.para_windows(),
        // As nossas nascem com um contorno próprio.
        None if classe(hwnd(h)).starts_with("Winshell") => Cor::hex(0x55555f).para_windows(),
        None => DWMWA_COLOR_DEFAULT,
    };
    if de_administrador(h) {
        return ajudante::mandar(Recado::Contornar { h: h as i64, cor: c });
    }
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd(h), DWMWA_BORDER_COLOR, &c as *const _ as _, 4);
    }
}
/// Nenhuma janela da área: o teclado vai para a área de trabalho, e não para uma janela que você não vê.
pub fn largar_teclado() {
    let h = unsafe { GetShellWindow() };
    if !h.is_invalid() {
        janelas::por_na_frente(h);
    }
}

// Lugar de antes --------------------------------------------------------------------------------------------------------------
/// O Windows conta estes lugares a partir da área livre do monitor em que estão, e ela muda com a barra e o Dock. Aqui ficam guardados a
/// partir da tela.
fn contar_da_tela(r: RECT, m: &Monitor, sinal: i32) -> RECT {
    let (x, y) = ((m.livre.x - m.tela.x) * sinal, (m.livre.y - m.tela.y) * sinal);
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}
pub fn guardar(h: isize) -> Option<WINDOWPLACEMENT> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(h), &mut p) }.ok()?;
    p.rcNormalPosition = contar_da_tela(p.rcNormalPosition, &monitor_da(caixa(p.rcNormalPosition)), 1);
    Some(p)
}
pub fn devolver(h: isize, p: &WINDOWPLACEMENT) {
    // Escondida pelo próprio programa: pôr no lugar a faria aparecer.
    if !unsafe { IsWindowVisible(hwnd(h)) }.as_bool() {
        return;
    }
    let mut p = *p;
    p.rcNormalPosition = contar_da_tela(p.rcNormalPosition, &monitor_da(caixa(p.rcNormalPosition)), -1);
    let mini = unsafe { IsIconic(hwnd(h)) }.as_bool();
    p.flags = WPF_ASYNCWINDOWPLACEMENT;
    p.showCmd = if mini {
        SW_SHOWMINNOACTIVE.0 as u32
    } else if p.showCmd == SW_SHOWMAXIMIZED.0 as u32 {
        p.showCmd
    } else {
        SW_SHOWNOACTIVATE.0 as u32
    };
    if de_administrador(h) {
        let c = caixa(p.rcNormalPosition);
        let como = match p.showCmd {
            _ if mini => Como::Minimizada,
            m if m == SW_SHOWMAXIMIZED.0 as u32 => Como::Maximizada,
            _ => Como::Normal,
        };
        return ajudante::mandar(Recado::Devolver { h: h as i64, r: Lugar { x: c.x, y: c.y, l: c.l, a: c.a }, como });
    }
    unsafe {
        let _ = SetWindowPlacement(hwnd(h), &p);
    }
}
/// Fica marcado enquanto há janelas fora da tela por nossa causa: se o winshell cair, o guarda sabe que precisa trazê-las.
pub fn marcar(sim: bool) {
    if let Some(p) = Preferencias::abrir("Rolagem") {
        p.gravar_numero("Fora", sim as u32);
    }
}
unsafe extern "system" fn uma(h: HWND, l: LPARAM) -> BOOL {
    (*(l.0 as *mut Vec<isize>)).push(h.0 as isize);
    true.into()
}
/// Onde uma janela perdida deve reaparecer. `None`: ela já está bem à vista em algum monitor.
fn de_volta(r: Caixa, todos: &[Monitor], tela: Caixa, i: i32) -> Option<Caixa> {
    let ve = |t: Caixa| {
        let (l, a) = (r.direita().min(t.direita()) - r.x.max(t.x), r.base().min(t.base()) - r.y.max(t.y));
        l >= 160.min(r.l) && a >= 80.min(r.a) && r.y > t.y - 20
    };
    if todos.iter().any(|m| ve(m.livre)) {
        return None;
    }
    let (l, a) = (r.l.min(tela.l * 9 / 10), r.a.min(tela.a * 9 / 10));
    let passo = 32 * (i % 8);
    Some(Caixa { x: (tela.x + 40 + passo).min(tela.direita() - l), y: (tela.y + 40 + passo).min(tela.base() - a), l, a })
}
/// Traz para a tela o que ficou fora dela. Só depois de uma queda.
pub fn resgatar() {
    if Preferencias::abrir("Rolagem").and_then(|p| p.numero("Fora")) != Some(1) {
        return;
    }
    let mut v: Vec<isize> = vec![];
    unsafe {
        let _ = EnumWindows(Some(uma), LPARAM(&mut v as *mut _ as isize));
    }
    let (mut i, todos, tela) = (0, monitores(), monitor().1);
    for h in v.into_iter().filter(|h| a_mostra(*h) && obedece(*h)) {
        contornar(h, None);
        let Some((r, m)) = visivel(h) else { continue };
        if let Some(c) = de_volta(r, &todos, tela, i) {
            i += 1;
            por(h, c, m, false);
        }
    }
    marcar(false);
}

// O deslize -------------------------------------------------------------------------------------------------------------------
fn por(h: isize, c: Caixa, m: [i32; 4], so_lugar: bool) {
    let r = Lugar { x: c.x - m[0], y: c.y - m[1], l: c.l + m[0] + m[2], a: c.a + m[1] + m[3] };
    let f = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS | if so_lugar { SWP_NOSIZE } else { SET_WINDOW_POS_FLAGS(0) };
    if unsafe { SetWindowPos(hwnd(h), None, r.x, r.y, r.l, r.a, f) }.is_err_and(|e| e.code() == E_ACCESSDENIED) {
        ajudante::mandar(Recado::Por { h: h as i64, r, so_lugar });
    }
}
pub struct Pedido {
    pub lugares: Vec<(isize, Caixa)>,
    pub vista: Caixa,
    pub desliza: bool,
    /// Vê-se quem vai de um lado para o outro da tela. Sem isto, uma área que não é a de antes nem a de agora cruzaria a tela.
    pub atravessa: bool,
    /// Os monitores por cima dos quais ninguém desliza. O que está neles não tem nada com isto.
    pub outros: Vec<Caixa>,
    /// Estas janelas dão um impulso para um lado e voltam: mostra para onde a coluna foi quando ela termina no mesmo ponto da tela.
    pub impulso: Option<Impulso>,
}
pub struct Impulso {
    pub janelas: Vec<isize>,
    pub x: f32,
    pub y: f32,
}
/// O menor tamanho, contando só o que se vê, que a janela diz aceitar. `None`: não respondeu a tempo, ou é de administrador.
fn minimo_que_diz(h: isize, m: [i32; 4], prazo: u32) -> Option<(i32, i32)> {
    unsafe {
        let g = |i| GetSystemMetrics(i);
        let i = Box::into_raw(Box::new(MINMAXINFO {
            ptMaxSize: POINT { x: g(SM_CXMAXIMIZED), y: g(SM_CYMAXIMIZED) },
            ptMinTrackSize: POINT { x: g(SM_CXMINTRACK), y: g(SM_CYMINTRACK) },
            ptMaxTrackSize: POINT { x: g(SM_CXMAXTRACK), y: g(SM_CYMAXTRACK) },
            ..Default::default()
        }));
        if SendMessageTimeoutW(hwnd(h), WM_GETMINMAXINFO, WPARAM(0), LPARAM(i as isize), SMTO_ABORTIFHUNG, prazo, None).0 == 0 {
            // O bloco fica para trás de propósito: uma janela deste programa ainda poderia escrever nele.
            return None;
        }
        let p = Box::from_raw(i).ptMinTrackSize;
        Some(((p.x - m[0] - m[2]).clamp(1, 16000), (p.y - m[1] - m[3]).clamp(1, 16000)))
    }
}
fn avisar_minimo(central: isize, h: isize, (l, a): (i32, i32)) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(central)), MINIMO, WPARAM(h as usize), LPARAM((l as u32 as u64 | (a as u32 as u64) << 32) as isize));
    }
}
/// Alguma janela vai receber menos do que aceita? Pergunta antes de mover, para a conta sair certa já na primeira vez.
fn nao_vao_caber(p: &Pedido, teimosas: &HashMap<isize, (i32, i32)>, central: isize) -> bool {
    let t = Instant::now();
    let mut alguma = false;
    for (h, para) in p.lugares.iter().filter(|x| x.1.cruza(&p.vista)) {
        let Some((de, m)) = visivel(*h).filter(|v| (v.0.l, v.0.a) != (para.l, para.a)) else { continue };
        // Programas ocupados não seguram as outras: sem resposta, vale o que se vir depois.
        if t.elapsed().as_millis() > 90 || janelas::parada(*h) || tela_cheia(*h) {
            continue;
        }
        let Some(diz) = minimo_que_diz(*h, m, 40) else { continue };
        let vi = teimosas.get(h).copied().unwrap_or_default();
        let min = (diz.0.max(vi.0), diz.1.max(vi.1));
        if (min.0 > para.l + 1 && de.l != para.l) || (min.1 > para.a + 1 && de.a != para.a) {
            avisar_minimo(central, *h, min);
            alguma = true;
        }
    }
    alguma
}
struct Indo {
    h: isize,
    de: Caixa,
    para: Caixa,
    m: [i32; 4],
    /// O tamanho dela não é nosso.
    cheia: bool,
    impulso: (f32, f32),
}
/// Sai depressa e volta com calma, de 0 a 1 e de novo a 0.
fn vai_e_volta(t: f32) -> f32 {
    (t.clamp(0.0, 1.0).powf(0.6) * std::f32::consts::PI).sin().max(0.0)
}
/// O caminho passa pela tela, mesmo começando e acabando fora dela.
fn atravessa(de: Caixa, para: Caixa, v: &Caixa, por_tras: bool) -> bool {
    let x = de.x.min(para.x);
    let varrido = Caixa { x, l: de.direita().max(para.direita()) - x, ..para };
    de.cruza(v) || para.cruza(v) || por_tras && (de.y - para.y).abs() < 20 && varrido.cruza(v)
}
fn curva(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}
fn invade(c: Caixa, outros: &[Caixa]) -> bool {
    outros.iter().any(|o| o.cruza(&c))
}
/// Vê-se a janela indo? Se não, ou se no caminho há outro monitor, ela aparece já no lugar.
fn desliza(de: Caixa, para: Caixa, p: &Pedido) -> bool {
    let (x, y) = (de.x.min(para.x), de.y.min(para.y));
    let caminho = Caixa { x, y, l: de.direita().max(para.direita()) - x, a: de.base().max(para.base()) - y };
    p.desliza && !invade(caminho, &p.outros) && atravessa(de, para, &p.vista, p.atravessa)
}
/// O lugar de espera é do tamanho da coluna. A de tela cheia, que é maior, encosta nele por fora, para nenhuma ponta aparecer.
fn esperar(lugar: Caixa, (l, a): (i32, i32), v: &Caixa) -> Caixa {
    let x = if lugar.direita() <= v.x { lugar.direita() - l } else { lugar.x };
    let y = if lugar.base() <= v.y { lugar.base() - a } else { lugar.y };
    Caixa { x, y, l, a }
}
/// Põe já no lugar o que ninguém vê andar e devolve o que ainda vai deslizar.
fn comecar(p: &Pedido) -> Vec<Indo> {
    let mut indo = vec![];
    for &(h, mut para) in &p.lugares {
        let empurra = p.impulso.as_ref().filter(|i| p.desliza && i.janelas.contains(&h));
        // A que parou não obedece: anda a cópia que o Windows pôs no lugar dela, se já há uma.
        let anda = janelas::copia(h);
        if anda == h && janelas::parada(h) {
            continue;
        }
        let h = anda;
        let Some((de, m)) = visivel(h) else { continue };
        let cheia = tela_cheia(h);
        if cheia {
            let (t, _) = monitor();
            para = if para.cruza(&p.vista) { t } else { esperar(para, (de.l, de.a), &p.vista) };
        }
        // Quem já vai andar bastante não precisa de empurrão.
        let impulso = empurra
            .filter(|i| ((para.x - de.x).abs() as f32) < i.x.abs().max(1.0) && ((para.y - de.y).abs() as f32) < i.y.abs().max(1.0))
            .filter(|i| !invade(Caixa { x: para.x + i.x as i32, y: para.y + i.y as i32, ..para }, &p.outros))
            .map_or((0.0, 0.0), |i| (i.x, i.y));
        if de == para && impulso == (0.0, 0.0) {
            continue;
        }
        let x = Indo { h, de, para, m, cheia, impulso };
        if !desliza(de, para, p) {
            if invade(de, &p.outros) || invade(para, &p.outros) {
                chegar(h, para, m, cheia);
            } else {
                por(h, para, m, cheia);
            }
            continue;
        }
        // O tamanho muda de uma vez, no começo: refazer o desenho a cada quadro custaria caro ao programa.
        if !cheia && (de.l, de.a) != (para.l, para.a) {
            por(h, Caixa { l: para.l, a: para.a, ..de }, m, false);
        }
        indo.push(x);
    }
    indo
}
fn rodar(rx: Receiver<Pedido>, central: isize) {
    let mut proximo: Option<Pedido> = None;
    // As que não encolheram, mesmo dizendo que podiam, e com que tamanho ficaram.
    let mut teimosas: HashMap<isize, (i32, i32)> = HashMap::new();
    loop {
        let Some(mut p) = proximo.take().or_else(|| rx.recv().ok()) else { return };
        // Só o último pedido interessa.
        while let Ok(n) = rx.try_recv() {
            p = n;
        }
        if nao_vao_caber(&p, &teimosas, central) {
            // A conta refeita chega em um instante. Se não vier, é porque não há outra divisão melhor.
            if let Ok(n) = rx.recv_timeout(Duration::from_millis(60)) {
                p = n;
            }
        }
        let indo = comecar(&p);
        let t = Instant::now();
        let dura = if indo.iter().any(|i| i.impulso != (0.0, 0.0)) { DURA_IMPULSO } else { DURA };
        while !indo.is_empty() {
            // Um passo por quadro do monitor. Com a tela apagada não há quadro para esperar.
            if unsafe { DwmFlush() }.is_err() {
                std::thread::sleep(Duration::from_millis(15));
            }
            // Antes de mover mais um quadro: quem saiu da arrumação nesse meio tempo não pode ser puxada de volta.
            match rx.try_recv() {
                Ok(n) => {
                    proximo = Some(n);
                    break;
                }
                Err(TryRecvError::Disconnected) => return,
                Err(_) => {}
            }
            let f = t.elapsed().as_secs_f32() / dura;
            let (k, v) = (curva(f), vai_e_volta(f));
            for i in &indo {
                let entre = |a: i32, b: i32| a + ((b - a) as f32 * k).round() as i32;
                let c = if f >= 1.0 { i.para } else { Caixa { x: entre(i.de.x, i.para.x) + (i.impulso.0 * v) as i32, y: entre(i.de.y, i.para.y) + (i.impulso.1 * v) as i32, ..i.para } };
                por(i.h, c, i.m, f < 1.0 || i.cheia);
            }
            if f >= 1.0 {
                break;
            }
        }
        if proximo.is_some() {
            continue;
        }
        let (mut vez, mut espera, mut quieto) = (0, OLHAR, true);
        loop {
            match rx.recv_timeout(espera) {
                Ok(n) => {
                    proximo = Some(n);
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(_) => {}
            }
            // Com um botão apertado a janela pode estar na sua mão. Espera soltar, e mais um pouco: soltar costuma trazer um pedido novo.
            let apertado = mouse_apertado();
            if apertado || !quieto {
                quieto = !apertado;
                continue;
            }
            vez += 1;
            match de_novo(vez, conferir(&p, &mut teimosas, vez == INSISTIR, central)) {
                Some(n) => (vez, espera) = n,
                None => break,
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Falta {
    Nada,
    /// Alguma ainda não obedeceu.
    Tempo,
    /// Uma está fora do lugar e o programa dela não responde.
    Resposta,
}
/// Olhar de novo? Com que conta e daqui a quanto tempo. Uma parada não é esquecida: vai para o lugar quando voltar.
fn de_novo(vez: u32, f: Falta) -> Option<(u32, Duration)> {
    match f {
        Falta::Nada => None,
        Falta::Tempo => (vez < INSISTIR).then_some((vez, OLHAR)),
        Falta::Resposta => Some((0, PARADA)),
    }
}
/// Depois de tudo parar: quem não coube avisa o mínimo dele, e quem ficou torto é acertado. Um programa ocupado demora a obedecer, e isso
/// não quer dizer que ele não encolhe: só depois de insistir (`ultima`) o tamanho que ele tem vale como mínimo.
fn conferir(p: &Pedido, teimosas: &mut HashMap<isize, (i32, i32)>, ultima: bool, central: isize) -> Falta {
    teimosas.retain(|h, _| existe(*h));
    let mut falta = Falta::Nada;
    for (h, para) in p.lugares.iter().filter(|x| x.1.cruza(&p.vista)) {
        let Some((r, m)) = visivel(*h) else { continue };
        if !a_mostra(*h) || maximizada(*h) || tela_cheia(*h) || mouse_apertado() {
            continue;
        }
        let torta = (r.x - para.x).abs() > 1 || (r.y - para.y).abs() > 1 || (r.l - para.l).abs() > 1 || (r.a - para.a).abs() > 1;
        // O tamanho da que parou não diz nada sobre ela.
        if janelas::parada(*h) {
            if torta && falta == Falta::Nada {
                falta = Falta::Resposta;
            }
            continue;
        }
        let (larga, alta) = (r.l > para.l + 2, r.a > para.a + 2);
        // Já esteve menor do que se pensava: não era teimosia.
        if teimosas.get(h).is_some_and(|t| r.l < t.0 || r.a < t.1) {
            teimosas.remove(h);
        }
        if larga || alta {
            let diz = minimo_que_diz(*h, m, 100);
            if diz.is_some_and(|d| (!larga || d.0 > para.l + 1) && (!alta || d.1 > para.a + 1)) {
                avisar_minimo(central, *h, diz.unwrap_or_default());
            } else if ultima {
                let d = diz.unwrap_or((1, 1));
                let min = (if larga { r.l } else { d.0 }, if alta { r.a } else { d.1 });
                teimosas.insert(*h, min);
                avisar_minimo(central, *h, min);
            } else {
                falta = Falta::Tempo;
                por(*h, *para, m, false);
            }
        } else if torta {
            por(*h, *para, m, false);
        }
    }
    falta
}
/// A linha que move. Dorme enquanto não há pedido. Solto, espera ela acabar: depois disso nada mais muda de lugar.
pub struct Mover(Option<Sender<Pedido>>, Option<std::thread::JoinHandle<()>>);
impl Drop for Mover {
    fn drop(&mut self) {
        self.0 = None;
        if let Some(l) = self.1.take() {
            let _ = l.join();
        }
    }
}
impl Mover {
    pub fn novo(central: isize) -> Mover {
        let (tx, rx) = channel();
        let l = std::thread::Builder::new().name("janelas".into()).stack_size(256 * 1024).spawn(move || rodar(rx, central));
        Mover(Some(tx), l.ok())
    }
    pub fn mandar(&self, p: Pedido) {
        if let Some(tx) = &self.0 {
            let _ = tx.send(p);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    const T: Caixa = Caixa { x: 0, y: 44, l: 1920, a: 1036 };
    #[test]
    fn perdidas_voltam() {
        let c = |x, y| Caixa { x, y, l: 900, a: 700 };
        let m = |livre| Monitor { tela: livre, livre, escala: 1.0 };
        let um = [m(T)];
        assert_eq!(de_volta(c(10, 60), &um, T, 0), None);
        for (x, y) in [(0, 1200), (0, -1100), (-1000, 100), (1980, 100), (1900, 100), (5, -300)] {
            let v = de_volta(c(x, y), &um, T, 3).unwrap();
            assert!(v.x >= T.x && v.y >= T.y && v.direita() <= T.direita() && v.base() <= T.base());
        }
        let v = de_volta(Caixa { x: 3000, y: 0, l: 4000, a: 3000 }, &um, T, 9).unwrap();
        assert!(v.direita() <= T.direita() && v.base() <= T.base());
        // À vista em outro monitor ela não está perdida; embaixo de todos, sim, mesmo mais perto do outro que do da barra.
        let dois = [m(T), m(Caixa { x: 1920, y: 0, l: 1920, a: 1080 })];
        assert_eq!(de_volta(c(2200, 100), &dois, T, 0), None);
        assert!(de_volta(c(2200, 1200), &dois, T, 0).is_some_and(|v| v.direita() <= T.direita() && v.y >= T.y));
    }
    /// Um monitor ao lado não vê nada passar: quem iria por cima dele aparece já no lugar.
    #[test]
    fn nada_desliza_por_cima_do_outro_monitor() {
        let c = |x, y, l, a| Caixa { x, y, l, a };
        let p = |outros: &[Caixa]| Pedido { lugares: vec![], vista: T, desliza: true, atravessa: true, outros: outros.to_vec(), impulso: None };
        let (so, lado) = (p(&[]), p(&[c(1920, 0, 1920, 1080)]));
        let (a, b, fora, embaixo) = (c(8, 52, 944, 1020), c(968, 52, 944, 1020), c(1980, 52, 944, 1020), c(1980, 1192, 944, 1020));
        assert!(desliza(a, b, &so) && desliza(b, fora, &so));
        // Dentro do monitor da barra nada muda; para a direita, só sem vizinho. As áreas descem e sobem na mesma coluna.
        assert!(desliza(a, b, &lado) && !desliza(b, fora, &lado) && !desliza(b, embaixo, &lado) && !desliza(embaixo, a, &lado));
        assert!(desliza(a, c(8, 1192, 944, 1020), &lado));
        assert!(!desliza(a, c(8, 2400, 944, 1020), &p(&[c(0, 1080, 1920, 1080)])));
        assert!(!desliza(a, b, &Pedido { desliza: false, ..p(&[]) }));
    }
    /// Um vídeo em tela cheia é maior do que a coluna dele: esperando ao lado ou em cima, não sobra um pedaço na tela.
    #[test]
    fn a_de_tela_cheia_espera_inteira_fora() {
        let (cheia, tela) = ((1920, 1080), Caixa { x: 0, y: 0, l: 1920, a: 1080 });
        for (x, y) in [(-1012, 52), (1980, 52), (8, -1088), (8, 1192), (-1012, -1088), (1980, 1192)] {
            let r = esperar(Caixa { x, y, l: 952, a: 1020 }, cheia, &T);
            assert!(!r.cruza(&tela) && (r.l, r.a) == cheia, "{x},{y}: {r:?}");
        }
    }
    /// O Windows conta a partir da área livre de cada monitor; o da barra começa embaixo dela.
    #[test]
    fn lugares_guardados_contam_da_tela() {
        let m = |tela: Caixa, livre| Monitor { tela, livre, escala: 1.0 };
        let da_barra = m(Caixa { x: 0, y: 0, l: 1920, a: 1080 }, T);
        let outro = m(Caixa { x: 1920, y: -200, l: 2560, a: 1440 }, Caixa { x: 1970, y: -200, l: 2510, a: 1400 });
        let r = RECT { left: 2000, top: 100, right: 2900, bottom: 800 };
        assert_eq!(contar_da_tela(r, &da_barra, 1), RECT { left: 2000, top: 144, right: 2900, bottom: 844 });
        assert_eq!(contar_da_tela(r, &outro, 1), RECT { left: 2050, top: 100, right: 2950, bottom: 800 });
        for m in [da_barra, outro] {
            assert_eq!(contar_da_tela(contar_da_tela(r, &m, 1), &m, -1), r);
        }
    }
    /// Maximizar e voltar não muda o tamanho de antes: a moldura invisível conta nos dois estados.
    #[test]
    fn o_lugar_de_antes_nao_cresce() {
        unsafe {
            let h = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!("teste"), WS_OVERLAPPEDWINDOW, -20000, 3000, 500, 400, None, None, None, None).unwrap();
            let i = h.0 as isize;
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let (r, ve) = (normal(i).unwrap(), lugar(i).unwrap());
            assert!(ve.l < r.l, "sem moldura invisível este teste não prova nada");
            assert_eq!(sem_moldura(i, r), ve);
            // Só o estilo muda: ela continua longe da tela.
            SetWindowLongPtrW(h, GWL_STYLE, GetWindowLongPtrW(h, GWL_STYLE) | WS_MAXIMIZE.0 as isize);
            assert!(maximizada(i));
            assert_eq!(normal(i), Some(r));
            let _ = DestroyWindow(h);
        }
    }
    #[test]
    fn a_curva_chega() {
        assert_eq!((curva(0.0), curva(1.0), curva(7.0)), (0.0, 1.0, 1.0));
        assert!(curva(0.3) < curva(0.5));
        assert!(vai_e_volta(0.0) < 0.001 && vai_e_volta(1.0) < 0.001 && vai_e_volta(0.32) > 0.95);
        // A vizinha que passa por trás, de um lado ao outro, desliza; a de outra área, longe, não.
        let c = |x, y| Caixa { x, y, l: 900, a: 1000 };
        assert!(atravessa(c(1980, 52), c(-960, 52), &T, true) && !atravessa(c(1980, 52), c(-960, 52), &T, false));
        assert!(!atravessa(c(1980, 1192), c(-960, 1192), &T, true) && !atravessa(c(1980, 52), c(1920, 52), &T, true));
    }
    /// Uma janela que o próprio programa escondeu continua escondida quando o winshell arruma ou sai.
    #[test]
    fn escondida_nao_reaparece() {
        unsafe {
            let h = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!("teste"), WS_OVERLAPPEDWINDOW, -20000, 3000, 500, 400, None, None, None, None).unwrap();
            let i = h.0 as isize;
            let ve = || {
                let mut g = MSG::default();
                for _ in 0..20 {
                    while PeekMessageW(&mut g, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&g);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                IsWindowVisible(h).as_bool()
            };
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let p = guardar(i).unwrap();
            assert!(ve());
            let _ = ShowWindow(h, SW_HIDE);
            restaurar(i);
            assert!(!ve(), "restaurar");
            devolver(i, &p);
            assert!(!ve(), "devolver");
            let _ = DestroyWindow(h);
        }
    }
    /// Uma janela que demora a obedecer não vira uma janela que não encolhe.
    #[test]
    fn lenta_nao_e_teimosa() {
        unsafe extern "system" fn f(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_WINDOWPOSCHANGING {
                let p = &mut *(l.0 as *mut WINDOWPOS);
                let falta = GetWindowLongPtrW(h, GWLP_USERDATA);
                // As primeiras vezes ela finge que não ouviu; com -1, nunca ouve.
                if falta != 0 && !p.flags.contains(SWP_NOSIZE) {
                    if falta > 0 {
                        SetWindowLongPtrW(h, GWLP_USERDATA, falta - 1);
                    }
                    p.flags |= SWP_NOSIZE;
                }
            }
            DefWindowProcW(h, m, w, l)
        }
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), lpszClassName: w!("WinshellTesteLenta"), ..Default::default() });
            let nova = |i: i32| CreateWindowExW(WS_EX_NOACTIVATE, w!("WinshellTesteLenta"), w!("teste"), WS_OVERLAPPEDWINDOW, -20000 + i * 1000, 2000, 900, 700, None, None, None, None).unwrap();
            let (a, b, central) = (nova(0), nova(1), nova(2));
            for (h, n) in [(a, 3), (b, -1)] {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                SetWindowLongPtrW(h, GWLP_USERDATA, n);
            }
            let era = lugar(b.0 as isize).unwrap();
            let vista = Caixa { x: -20000, y: 2000, l: 1920, a: 1036 };
            let alvo = |x| Caixa { x: -20000 + x, y: 2010, l: 500, a: 400 };
            let m = Mover::novo(central.0 as isize);
            m.mandar(Pedido { lugares: vec![(a.0 as isize, alvo(8)), (b.0 as isize, alvo(620))], vista, desliza: false, atravessa: true, outros: vec![], impulso: None });
            let (inicio, mut avisos) = (Instant::now(), vec![]);
            while inicio.elapsed() < Duration::from_secs(8) && avisos.is_empty() {
                let mut g = MSG::default();
                while PeekMessageW(&mut g, None, 0, 0, PM_REMOVE).as_bool() {
                    if g.message == MINIMO {
                        avisos.push((g.wParam.0 as isize, g.lParam.0 as i32, (g.lParam.0 as i64 >> 32) as i32));
                    }
                    DispatchMessageW(&g);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(lugar(a.0 as isize), Some(alvo(8)));
            assert_eq!(avisos, [(b.0 as isize, era.l, era.a)]);
            for h in [a, b, central] {
                let _ = DestroyWindow(h);
            }
        }
    }
    /// Enquanto o programa não responde, anda a cópia que o Windows mostra. Quando ele volta, a janela vai para onde devia estar, e o tamanho que ela
    /// tinha nesse meio tempo não vale como mínimo.
    #[test]
    fn a_que_parou_e_esperada() {
        unsafe {
            let nova = || {
                let h = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!("teste"), WS_OVERLAPPEDWINDOW, -20000, 2000, 900, 700, None, None, None, None).unwrap();
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                h.0 as isize
            };
            let (a, copia) = (nova(), nova());
            let (era, para) = (lugar(a), Caixa { x: -19500, y: 2010, l: 500, a: 400 });
            let p = Pedido { lugares: vec![(a, para)], vista: Caixa { x: -20000, y: 2000, l: 1920, a: 1036 }, desliza: false, atravessa: true, outros: vec![], impulso: None };
            let mut teimosas = HashMap::new();
            // Parou, e o Windows ainda não pôs nada no lugar: ninguém anda.
            janelas::PARES.set(vec![(a, a)]);
            assert!(comecar(&p).is_empty());
            assert_eq!((lugar(a), conferir(&p, &mut teimosas, true, 0)), (era, Falta::Resposta));
            // Agora é a cópia que se vê. Para a arrumação a janela não saiu.
            janelas::PARES.set(vec![(a, copia)]);
            let _ = ShowWindow(hwnd(a), SW_HIDE);
            assert!(a_mostra(a) && !foi_embora(a));
            assert!(comecar(&p).is_empty());
            assert_eq!((lugar(a), lugar(copia)), (era, Some(para)));
            for ultima in [false, true] {
                assert_eq!(conferir(&p, &mut teimosas, ultima, 0), Falta::Resposta);
            }
            assert!(teimosas.is_empty());
            // Voltou.
            janelas::PARES.take();
            let _ = DestroyWindow(hwnd(copia));
            assert!(!a_mostra(a) && foi_embora(a));
            let _ = ShowWindow(hwnd(a), SW_SHOWNOACTIVATE);
            assert_eq!(conferir(&p, &mut teimosas, false, 0), Falta::Tempo);
            assert_eq!((lugar(a), conferir(&p, &mut teimosas, false, 0)), (Some(para), Falta::Nada));
            let _ = DestroyWindow(hwnd(a));
        }
    }
    /// Uma lenta tem um número certo de chances; por uma parada se espera o quanto for, e depois ela tem as mesmas chances.
    #[test]
    fn so_desiste_de_quem_responde() {
        let segue = |f: &dyn Fn(u32) -> Falta, n: u32| {
            let mut vez = 0;
            (1..=n).find(|i| {
                let Some((v, _)) = de_novo(vez + 1, f(*i)) else { return true };
                vez = v;
                false
            })
        };
        assert_eq!(segue(&|_| Falta::Nada, 9), Some(1));
        assert_eq!(segue(&|_| Falta::Tempo, 99), Some(INSISTIR));
        assert_eq!(segue(&|_| Falta::Resposta, 999), None);
        assert_eq!(segue(&|i| if i <= 50 { Falta::Resposta } else { Falta::Tempo }, 99), Some(50 + INSISTIR));
        assert!(de_novo(1, Falta::Resposta).unwrap().1 > de_novo(1, Falta::Tempo).unwrap().1);
    }
    /// Janelas de verdade, nossas, bem longe da tela: chegam ao lugar pedido, e a que tem mínimo avisa.
    #[test]
    fn move_janelas_de_verdade() {
        unsafe extern "system" fn f(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_GETMINMAXINFO && GetWindowLongPtrW(h, GWLP_USERDATA) == 1 {
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 700, y: 100 };
                return LRESULT(0);
            }
            DefWindowProcW(h, m, w, l)
        }
        const LONGE: i32 = -20000;
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), lpszClassName: w!("WinshellTesteMover"), ..Default::default() });
            let nova = |i: i32| {
                CreateWindowExW(WS_EX_NOACTIVATE, w!("WinshellTesteMover"), w!("teste"), WS_OVERLAPPEDWINDOW, LONGE + i * 40, 0, 500, 400, None, None, None, None).unwrap()
            };
            let (a, b, central) = (nova(0), nova(1), nova(2));
            SetWindowLongPtrW(b, GWLP_USERDATA, 1);
            for h in [a, b] {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            let vista = Caixa { x: LONGE, y: 0, l: 1920, a: 1036 };
            let alvo = |x| Caixa { x: LONGE + x, y: 10, l: 600, a: 600 };
            let m = Mover::novo(central.0 as isize);
            let lugares = vec![(a.0 as isize, alvo(8)), (b.0 as isize, alvo(620)), (999_999_999, alvo(0))];
            m.mandar(Pedido { lugares, vista, desliza: true, atravessa: true, outros: vec![], impulso: Some(Impulso { janelas: vec![a.0 as isize], x: 900.0, y: 0.0 }) });
            // Ao menos 900 ms, para ver onde ela para; mais que isso só num PC ocupado.
            let (inicio, mut minimo) = (Instant::now(), None);
            while inicio.elapsed() < Duration::from_millis(900)
                || inicio.elapsed() < Duration::from_secs(6) && (minimo.is_none() || lugar(a.0 as isize) != Some(alvo(8)))
            {
                let mut g = MSG::default();
                while PeekMessageW(&mut g, None, 0, 0, PM_REMOVE).as_bool() {
                    if g.message == MINIMO {
                        minimo = Some((g.wParam.0 as isize, g.lParam.0));
                    }
                    DispatchMessageW(&g);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(lugar(a.0 as isize), Some(alvo(8)));
            let (h, l) = minimo.map(|m| (m.0, m.1 as i32)).expect("sem aviso do mínimo");
            assert!(h == b.0 as isize && (680..=700).contains(&l), "{l}");
            for h in [a, b, central] {
                let _ = DestroyWindow(h);
            }
        }
    }
}
