//! Move janelas de outros programas para onde a conta de `rolar` mandou, deslizando. Nada entra nesses programas: só se pede ao
//! Windows que mude o lugar delas, sem esperar resposta, então um programa travado não trava ninguém. A única pergunta que se faz a uma
//! janela é o menor tamanho que ela aceita, a mesma que o Windows faz quando você puxa a borda, e com prazo curto.
//! `unsafe` aqui: perguntas e pedidos simples ao Windows sobre janelas que podem sumir a qualquer momento; todos toleram isso.
use super::{ajudante, janelas, rolar::Caixa};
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
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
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

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
fn caixa(r: RECT) -> Caixa {
    Caixa { x: r.left, y: r.top, l: r.right - r.left, a: r.bottom - r.top }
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
/// Só há um monitor: o que sai pelos lados não aparece em outro.
pub fn um_monitor() -> bool {
    unsafe { GetSystemMetrics(SM_CMONITORS) <= 1 }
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
    let w = hwnd(h);
    unsafe {
        let mut oculta = 0u32;
        let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut oculta as *mut _ as _, 4);
        IsWindow(Some(w)).as_bool() && IsWindowVisible(w).as_bool() && !IsIconic(w).as_bool() && oculta == 0
    }
}
/// Fechada, escondida ou minimizada. Estar em outra área do Windows não conta.
pub fn foi_embora(h: isize) -> bool {
    let w = hwnd(h);
    unsafe { !IsWindow(Some(w)).as_bool() || !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() }
}
pub fn serve(h: isize) -> bool {
    comum(h) && (!de_administrador(h) || ajudante::pronto())
}
/// Janelas comuns, que mudam de tamanho. Diálogos, avisos, janelas sempre por cima e as de outro monitor ficam onde estão.
pub fn comum(h: isize) -> bool {
    let w = hwnd(h);
    let (e, x) = estilo(w);
    if e & WS_THICKFRAME.0 == 0 || e & WS_CHILD.0 != 0 || x & (WS_EX_TOPMOST | WS_EX_TOOLWINDOW).0 != 0 {
        return false;
    }
    unsafe {
        if GetWindow(w, GW_OWNER).is_ok_and(|d| !d.is_invalid()) || matches!(classe(w).as_str(), "#32770" | "OperationStatusWindow" | "Shell_TrayWnd") {
            return false;
        }
        if MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) != MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) {
            return false;
        }
    }
    true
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
/// Aberta como administrador: não obedece a um programa que não é, só ao ajudante.
pub fn de_administrador(h: isize) -> bool {
    let nada = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | SWP_NOSENDCHANGING;
    unsafe { SetWindowPos(hwnd(h), None, 0, 0, 0, 0, nada) }.is_err_and(|e| e.code() == E_ACCESSDENIED)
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
/// Vídeo ou jogo cobrindo a tela inteira, sem título.
pub fn tela_cheia(h: isize) -> bool {
    let (m, _) = monitor();
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd(h), &mut r) };
    r.right - r.left >= m.l && r.bottom - r.top >= m.a && estilo(hwnd(h)).0 & WS_CAPTION.0 != WS_CAPTION.0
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
pub fn minimizar(h: isize) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), SW_MINIMIZE);
    }
}
pub fn maximizar(h: isize) {
    if de_administrador(h) {
        let r = normal(h).unwrap_or_default();
        return ajudante::mandar(Recado::Devolver { h: h as i64, r: Lugar { x: r.x, y: r.y, l: r.l, a: r.a }, como: Como::Maximizada });
    }
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), SW_MAXIMIZE);
    }
}
/// O que se vê dela quando não está maximizada, mesmo que esteja agora.
pub fn normal(h: isize) -> Option<Caixa> {
    if !maximizada(h) {
        return lugar(h);
    }
    Some(caixa(guardar(h)?.rcNormalPosition)).filter(|r| r.l > 0 && r.a > 0)
}
/// Leva a janela para o monitor daquele lado, no mesmo ponto dele. Sem outro monitor, nada muda.
pub fn outro_monitor(h: isize, lado: i8) {
    unsafe extern "system" fn um(_: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<Caixa>)).push(caixa(*r));
        true.into()
    }
    let mut v: Vec<Caixa> = vec![];
    let Some((r, m)) = visivel(h) else { return };
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(um), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (m.x, m.y));
    let meio = (r.x + r.l / 2, r.y + r.a / 2);
    let Some(i) = v.iter().position(|m| meio.0 >= m.x && meio.0 < m.direita() && meio.1 >= m.y && meio.1 < m.base()) else { return };
    let Some(j) = i.checked_add_signed(lado as isize).filter(|j| *j < v.len()) else { return };
    let x = (r.x - v[i].x).min((v[j].l - r.l).max(0)) + v[j].x;
    let y = (r.y - v[i].y).min((v[j].a - r.a).max(0)) + v[j].y;
    por(h, Caixa { x, y, ..r }, m, true);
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
/// O Windows conta estes lugares a partir da área livre, e ela muda com a barra e o Dock. Aqui ficam guardados a partir da tela.
fn contar_da_tela(p: &mut WINDOWPLACEMENT, sinal: i32) {
    let l = monitor().1;
    let r = &mut p.rcNormalPosition;
    (r.left, r.right, r.top, r.bottom) = (r.left + l.x * sinal, r.right + l.x * sinal, r.top + l.y * sinal, r.bottom + l.y * sinal);
}
pub fn guardar(h: isize) -> Option<WINDOWPLACEMENT> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(h), &mut p) }.ok()?;
    contar_da_tela(&mut p, 1);
    Some(p)
}
pub fn devolver(h: isize, p: &WINDOWPLACEMENT) {
    // Escondida pelo próprio programa: pôr no lugar a faria aparecer.
    if !unsafe { IsWindowVisible(hwnd(h)) }.as_bool() {
        return;
    }
    let mut p = *p;
    contar_da_tela(&mut p, -1);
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
/// Onde uma janela perdida deve reaparecer. `None`: ela já está bem à vista.
fn de_volta(r: Caixa, tela: Caixa, i: i32) -> Option<Caixa> {
    let ve = (r.direita().min(tela.direita()) - r.x.max(tela.x), r.base().min(tela.base()) - r.y.max(tela.y));
    if ve.0 >= 160.min(r.l) && ve.1 >= 80.min(r.a) && r.y > tela.y - 20 {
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
    let mut i = 0;
    for h in v.into_iter().filter(|h| a_mostra(*h) && serve(*h)) {
        contornar(h, None);
        let Some((r, m)) = visivel(h) else { continue };
        if let Some(c) = de_volta(r, monitor().1, i) {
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
        if t.elapsed().as_millis() > 90 || unsafe { IsHungAppWindow(hwnd(*h)) }.as_bool() || tela_cheia(*h) {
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
/// Põe já no lugar o que ninguém vê andar e devolve o que ainda vai deslizar.
fn comecar(p: &Pedido) -> Vec<Indo> {
    let mut indo = vec![];
    for &(h, mut para) in &p.lugares {
        if unsafe { IsHungAppWindow(hwnd(h)) }.as_bool() {
            continue;
        }
        let Some((de, m)) = visivel(h) else { continue };
        let cheia = tela_cheia(h);
        if cheia {
            let (t, _) = monitor();
            para = if para.cruza(&p.vista) { t } else { Caixa { l: de.l, a: de.a, ..para } };
        }
        // Quem já vai andar bastante não precisa de empurrão.
        let impulso = p
            .impulso
            .as_ref()
            .filter(|i| p.desliza && i.janelas.contains(&h) && ((para.x - de.x).abs() as f32) < i.x.abs().max(1.0) && ((para.y - de.y).abs() as f32) < i.y.abs().max(1.0))
            .map_or((0.0, 0.0), |i| (i.x, i.y));
        if de == para && impulso == (0.0, 0.0) {
            continue;
        }
        let x = Indo { h, de, para, m, cheia, impulso };
        if !p.desliza || !atravessa(de, para, &p.vista, p.atravessa) {
            por(h, para, m, cheia);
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
            match rx.try_recv() {
                Ok(n) => {
                    proximo = Some(n);
                    break;
                }
                Err(TryRecvError::Disconnected) => return,
                Err(_) => {}
            }
        }
        if proximo.is_some() {
            continue;
        }
        let (mut vez, mut quieto) = (0, true);
        while vez < INSISTIR {
            match rx.recv_timeout(OLHAR) {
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
            if conferir(&p, &mut teimosas, vez == INSISTIR, central) {
                break;
            }
        }
    }
}
/// Depois de tudo parar: quem não coube avisa o mínimo dele, e quem ficou torto é acertado. Um programa ocupado demora a obedecer, e isso
/// não quer dizer que ele não encolhe: só depois de insistir (`ultima`) o tamanho que ele tem vale como mínimo. Devolve se acabou.
fn conferir(p: &Pedido, teimosas: &mut HashMap<isize, (i32, i32)>, ultima: bool, central: isize) -> bool {
    teimosas.retain(|h, _| existe(*h));
    let mut acabou = true;
    for (h, para) in p.lugares.iter().filter(|x| x.1.cruza(&p.vista)) {
        let Some((r, m)) = visivel(*h) else { continue };
        if !a_mostra(*h) || maximizada(*h) || tela_cheia(*h) || mouse_apertado() {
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
                acabou = false;
                por(*h, *para, m, false);
            }
        } else if (r.x - para.x).abs() > 1 || (r.y - para.y).abs() > 1 || (r.l - para.l).abs() > 1 || (r.a - para.a).abs() > 1 {
            por(*h, *para, m, false);
        }
    }
    acabou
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
        assert_eq!(de_volta(c(10, 60), T, 0), None);
        for (x, y) in [(0, 1200), (0, -1100), (-1000, 100), (1980, 100), (1900, 100), (5, -300)] {
            let v = de_volta(c(x, y), T, 3).unwrap();
            assert!(v.x >= T.x && v.y >= T.y && v.direita() <= T.direita() && v.base() <= T.base());
        }
        let v = de_volta(Caixa { x: 3000, y: 0, l: 4000, a: 3000 }, T, 9).unwrap();
        assert!(v.direita() <= T.direita() && v.base() <= T.base());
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
            m.mandar(Pedido { lugares: vec![(a.0 as isize, alvo(8)), (b.0 as isize, alvo(620))], vista, desliza: false, atravessa: true, impulso: None });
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
            m.mandar(Pedido { lugares, vista, desliza: true, atravessa: true, impulso: Some(Impulso { janelas: vec![a.0 as isize], x: 900.0, y: 0.0 }) });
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
