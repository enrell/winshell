//! Monitores: posição, resolução, atualização, orientação e HDR. Toda mudança de imagem é uma experiência: se ninguém
//! confirmar no prazo, esta linha de execução desfaz sozinha, mesmo que a janela não responda.
//! `unsafe` aqui: funções de vídeo do Windows, com estruturas que levam o próprio tamanho.
use crate::{
    escrita::permitido,
    nucleo::{Canal, Novidade},
};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Devices::Display::*,
        Foundation::*,
        Graphics::Gdi::*,
        UI::{HiDpi::*, WindowsAndMessaging::MONITORINFOF_PRIMARY},
    },
};

type Res<T> = std::result::Result<T, String>;
pub const PRAZO: u32 = 15;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, PartialOrd, Ord)]
pub struct Modo {
    pub l: u32,
    pub a: u32,
    pub hz: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Hdr {
    #[default]
    NaoTem,
    Desligado,
    Ligado,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Monitor {
    /// Nome do Windows para a saída, como `\\.\DISPLAY1`.
    pub saida: String,
    pub nome: String,
    pub x: i32,
    pub y: i32,
    pub atual: Modo,
    /// Quartos de volta: 0 deitada, 1 em pé…
    pub giro: u32,
    pub modos: Vec<Modo>,
    pub principal: bool,
    /// Escala em %.
    pub escala: u32,
    pub hdr: Hdr,
    /// Tela do próprio notebook.
    pub interna: bool,
    pub punho: isize,
}
impl Monitor {
    /// Resoluções que o monitor aceita, da maior para a menor, sem repetir.
    pub fn resolucoes(&self) -> Vec<(u32, u32)> {
        let mut v: Vec<_> = self.modos.iter().map(|m| (m.l, m.a)).collect();
        v.push((self.atual.l, self.atual.a));
        v.sort_by_key(|m| std::cmp::Reverse((m.0 as u64 * m.1 as u64, m.0)));
        v.dedup();
        v
    }
    /// Atualizações possíveis em uma resolução, da menor para a maior.
    pub fn frequencias(&self, l: u32, a: u32) -> Vec<u32> {
        let mut v: Vec<_> = self.modos.iter().filter(|m| (m.l, m.a) == (l, a)).map(|m| m.hz).collect();
        if (self.atual.l, self.atual.a) == (l, a) {
            v.push(self.atual.hz);
        }
        v.sort();
        v.dedup();
        v
    }
    /// Ao trocar de resolução, mantém a atualização de agora ou a mais próxima.
    pub fn modo_para(&self, l: u32, a: u32) -> Modo {
        let hz = self.frequencias(l, a).into_iter().min_by_key(|h| (h.abs_diff(self.atual.hz), std::cmp::Reverse(*h))).unwrap_or(self.atual.hz);
        Modo { l, a, hz }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topologia {
    Estender,
    Duplicar,
    SoEste,
    SoOutro,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
    Modo(String, Modo),
    Girar(String, u32),
    Arranjo(Vec<(String, i32, i32)>),
    Topologia(Topologia),
    Hdr(String, bool),
    Manter,
    Voltar,
}

impl Pedido {
    /// Muda a imagem: vira uma experiência, que volta sozinha sem resposta.
    pub fn experimenta(&self) -> bool {
        matches!(self, Pedido::Modo(..) | Pedido::Girar(..) | Pedido::Arranjo(_) | Pedido::Topologia(_))
    }
    /// Pede o que já é assim. Não há o que mudar, nem por que perguntar se ficou bom.
    pub fn a_toa(&self, ms: &[Monitor]) -> bool {
        let tela = |s: &str| ms.iter().find(|m| m.saida == s);
        match self {
            Pedido::Modo(s, n) => tela(s).is_some_and(|m| m.atual == *n),
            Pedido::Girar(s, g) => tela(s).is_some_and(|m| m.giro % 4 == g % 4),
            Pedido::Arranjo(l) => l.iter().all(|(s, x, y)| tela(s).is_some_and(|m| (m.x, m.y) == (*x, *y))),
            _ => false,
        }
    }
}

/// O que dá para fazer com os monitores. A de verdade fala com o Windows; a dos testes, com a memória.
pub trait Telas {
    fn ler(&mut self) -> Vec<Monitor>;
    /// Aplica só por agora, sem gravar.
    fn experimentar(&mut self, p: &Pedido) -> Res<()>;
    fn manter(&mut self) -> Res<()>;
    fn voltar(&mut self) -> Res<()>;
    fn hdr(&mut self, saida: &str, liga: bool) -> Res<()>;
}

/// Atende até a janela fechar. Se ela fechar no meio de uma experiência, desfaz antes de sair.
/// Toda experiência pedida acaba em um `Confirmar(None)`, dê certo ou não: a janela espera por ele antes de fechar.
pub fn laco(t: &mut dyn Telas, rx: &Receiver<Pedido>, canal: &Canal, prazo: Duration) {
    if !canal.mandar(Novidade::Telas(t.ler())) {
        return;
    }
    let mut guardado = None;
    while let Some(p) = guardado.take().or_else(|| rx.recv().ok()) {
        match p {
            Pedido::Reler => {
                // Uma troca de monitor avisa várias vezes seguidas: espera assentar e lê uma vez só.
                std::thread::sleep(Duration::from_millis(60));
                // Quem interrompe a sequência já saiu da fila: é o próximo a ser atendido.
                guardado = rx.try_iter().find(|p| *p != Pedido::Reler);
            }
            // Não há experiência em curso, mas quem perguntou espera a resposta.
            Pedido::Manter | Pedido::Voltar => {
                canal.mandar(Novidade::Confirmar(None));
            }
            Pedido::Hdr(s, l) => {
                if let Err(e) = t.hdr(&s, l) {
                    canal.falhou(e);
                }
            }
            p => match t.experimentar(&p) {
                Err(e) => {
                    let _ = t.voltar();
                    canal.mandar(Novidade::Confirmar(None));
                    canal.falhou(e);
                }
                Ok(()) => {
                    canal.mandar(Novidade::Telas(t.ler()));
                    canal.mandar(Novidade::Confirmar(Some(prazo.as_secs() as u32)));
                    let fim = Instant::now() + prazo;
                    let manter = loop {
                        match rx.recv_timeout(fim.saturating_duration_since(Instant::now())) {
                            Ok(Pedido::Manter) => break true,
                            Ok(Pedido::Voltar) | Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break false,
                            Ok(Pedido::Reler) => {
                                canal.mandar(Novidade::Telas(t.ler()));
                            }
                            Ok(_) => {}
                        }
                    };
                    let r = if manter { t.manter() } else { t.voltar() };
                    canal.mandar(Novidade::Confirmar(None));
                    if let Err(e) = r {
                        canal.falhou(e);
                    }
                }
            },
        }
        if !canal.mandar(Novidade::Telas(t.ler())) {
            return;
        }
    }
}

// Posição ------------------------------------------------------------------------------------------------------------
type Caixa = (i32, i32, i32, i32);
fn caixa(m: &Monitor) -> Caixa {
    (m.x, m.y, m.atual.l as i32, m.atual.a as i32)
}
fn sobrepoe(a: Caixa, b: Caixa) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}
/// Lugar livre mais perto de `para` encostado em alguém de `outros`.
fn encostar(outros: &[Caixa], (l, a): (i32, i32), para: (i32, i32)) -> Option<(i32, i32)> {
    // Alinha topo, base ou meio quando está quase lá; senão respeita a altura escolhida, mantendo um pedaço da borda em comum.
    let alinhar = |v: i32, tam: i32, o: i32, ot: i32| {
        let folga = ot / 12;
        for p in [o, o + ot - tam, o + (ot - tam) / 2] {
            if (v - p).abs() <= folga {
                return p;
            }
        }
        let borda = tam.min(ot) / 4;
        v.clamp(o - tam + borda, o + ot - borda)
    };
    let mut opcoes = vec![];
    for o in outros {
        let (x, y) = (alinhar(para.0, l, o.0, o.2), alinhar(para.1, a, o.1, o.3));
        opcoes.extend([(o.0 - l, y), (o.0 + o.2, y), (x, o.1 - a), (x, o.1 + o.3)]);
    }
    let livre = |p: &(i32, i32)| !outros.iter().any(|o| sobrepoe((p.0, p.1, l, a), *o));
    opcoes.into_iter().filter(livre).min_by_key(|p| ((p.0 - para.0) as i64).pow(2) + ((p.1 - para.1) as i64).pow(2))
}
/// Dividem um pedaço de borda, e não só a quina.
fn encostam(a: Caixa, b: Caixa) -> bool {
    let junto = |a0: i32, al: i32, b0: i32, bl: i32| (a0 + al).min(b0 + bl) > a0.max(b0);
    let lado = (a.0 + a.2 == b.0 || b.0 + b.2 == a.0) && junto(a.1, a.3, b.1, b.3);
    let pilha = (a.1 + a.3 == b.1 || b.1 + b.3 == a.1) && junto(a.0, a.2, b.0, b.2);
    lado || pilha
}
/// Posições novas quando o monitor `i` é solto em `para`: encosta no vizinho mais próximo, sem buraco nem sobreposição.
/// Se ele ligava dois outros, quem ficou solto também encosta. O Windows exige que o principal fique em (0, 0).
pub fn arranjar(ms: &[Monitor], i: usize, para: (i32, i32)) -> Vec<(i32, i32)> {
    let mut v: Vec<Caixa> = ms.iter().map(caixa).collect();
    let outros: Vec<Caixa> = v.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, c)| *c).collect();
    if let Some((x, y)) = encostar(&outros, (v[i].2, v[i].3), para) {
        (v[i].0, v[i].1) = (x, y);
    }
    let mut juntos = vec![i];
    while juntos.len() < v.len() {
        let soltos: Vec<usize> = (0..v.len()).filter(|k| !juntos.contains(k)).collect();
        if let Some(k) = soltos.iter().find(|k| juntos.iter().any(|j| encostam(v[*j], v[**k]))) {
            juntos.push(*k);
            continue;
        }
        // Ninguém mais encosta: puxa um dos soltos para perto do grupo.
        let grupo: Vec<Caixa> = juntos.iter().map(|j| v[*j]).collect();
        let k = soltos[0];
        if let Some((x, y)) = encostar(&grupo, (v[k].2, v[k].3), (v[k].0, v[k].1)) {
            (v[k].0, v[k].1) = (x, y);
        }
        juntos.push(k);
    }
    // Puxar um para perto pode cair em cima de outro que já estava solto; aí vale o arranjo antigo.
    let bate = (0..v.len()).any(|a| (a + 1..v.len()).any(|b| sobrepoe(v[a], v[b])));
    let v = if bate { ms.iter().map(|m| (m.x, m.y)).collect() } else { v.into_iter().map(|c| (c.0, c.1)).collect() };
    centrar(ms, v, ms.iter().position(|m| m.principal).unwrap_or(0))
}
fn centrar(ms: &[Monitor], v: Vec<(i32, i32)>, p: usize) -> Vec<(i32, i32)> {
    let o = v.get(p).copied().unwrap_or_default();
    debug_assert_eq!(ms.len(), v.len());
    v.into_iter().map(|(x, y)| (x - o.0, y - o.1)).collect()
}
/// As mesmas posições, vistas a partir do novo monitor principal.
pub fn com_principal(ms: &[Monitor], p: usize) -> Vec<(i32, i32)> {
    centrar(ms, ms.iter().map(|m| (m.x, m.y)).collect(), p)
}
pub fn nome_do_giro(g: u32) -> &'static str {
    [t!("Landscape"), t!("Portrait"), t!("Landscape, flipped"), t!("Portrait, flipped")][(g % 4) as usize]
}

// O Windows de verdade -----------------------------------------------------------------------------------------------
type Config = (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>);
/// Como voltar atrás e como gravar a experiência em curso.
enum Experiencia {
    Modo { saida: String, dm: Box<DEVMODEW> },
    Config(Config),
}
#[derive(Default)]
pub struct TelasReais {
    em_curso: Option<Experiencia>,
}

fn config() -> Option<Config> {
    unsafe {
        // O número de monitores pode mudar entre as duas chamadas; tenta de novo.
        for _ in 0..3 {
            let (mut np, mut nm) = (0, 0);
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).ok().ok()?;
            let (mut p, mut m) = (vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize]);
            match QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, p.as_mut_ptr(), &mut nm, m.as_mut_ptr(), None) {
                ERROR_SUCCESS => {
                    p.truncate(np as usize);
                    m.truncate(nm as usize);
                    return Some((p, m));
                }
                ERROR_INSUFFICIENT_BUFFER => {}
                _ => return None,
            }
        }
        None
    }
}
fn aplicar_config(c: &Config, extra: SET_DISPLAY_CONFIG_FLAGS) -> Res<()> {
    permitido()?;
    let r = unsafe { SetDisplayConfig(Some(&c.0), Some(&c.1), SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | extra) };
    if r == 0 {
        Ok(())
    } else {
        Err(crate::escrita::frase(t!("Windows didn't accept that position"), r as u32))
    }
}
fn ate_zero(b: &[u16]) -> String {
    String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[]))
}
fn cabeca<T>(tipo: DISPLAYCONFIG_DEVICE_INFO_TYPE, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: tipo, size: size_of::<T>() as u32, adapterId: adapter, id }
}
fn saida_de(p: &DISPLAYCONFIG_PATH_INFO) -> String {
    let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: cabeca::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, p.sourceInfo.adapterId, p.sourceInfo.id),
        ..Default::default()
    };
    unsafe {
        DisplayConfigGetDeviceInfo(&mut s.header);
    }
    ate_zero(&s.viewGdiDeviceName)
}
// O Windows 11 24H2 separou o HDR da gama ampla, que a cor automática também liga. Ainda não estão na biblioteca `windows`:
// DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2 (tipo 15) e DISPLAYCONFIG_SET_HDR_STATE (tipo 16), do wingdi.h.
const LER_COR_2: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(15);
const POR_HDR: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(16);
#[repr(C)]
#[derive(Default)]
struct Cor2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    /// Bits: 1 aceita, 2 ligada, 8 limitada por política, 16 aceita HDR, 32 a pessoa ligou o HDR, 64 aceita gama ampla, 128 ligou a gama ampla.
    bits: u32,
    codificacao: i32,
    por_canal: u32,
    /// 0 comum, 1 gama ampla, 2 HDR.
    modo: i32,
}
#[repr(C)]
struct PorHdr {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    liga: u32,
}
/// `None`: este Windows é de antes do 24H2.
fn cor_2(p: &DISPLAYCONFIG_PATH_INFO) -> Option<Cor2> {
    let mut c = Cor2 { header: cabeca::<Cor2>(LER_COR_2, p.targetInfo.adapterId, p.targetInfo.id), ..Default::default() };
    (unsafe { DisplayConfigGetDeviceInfo(&mut c.header) } == 0).then_some(c)
}
fn hdr_da_cor(bits: u32) -> Hdr {
    if bits & 16 == 0 || bits & 8 != 0 {
        Hdr::NaoTem
    } else if bits & 32 != 0 {
        Hdr::Ligado
    } else {
        Hdr::Desligado
    }
}
fn hdr_de(p: &DISPLAYCONFIG_PATH_INFO) -> Hdr {
    if let Some(c) = cor_2(p) {
        return hdr_da_cor(c.bits);
    }
    let mut c = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: cabeca::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, p.targetInfo.adapterId, p.targetInfo.id),
        ..Default::default()
    };
    // Bits: 1 aceita, 2 ligado, 4 gama ampla forçada (não é HDR), 8 desligado por política.
    let v = unsafe {
        if DisplayConfigGetDeviceInfo(&mut c.header) != 0 {
            return Hdr::NaoTem;
        }
        c.Anonymous.value
    };
    if v & 1 == 0 || v & 12 != 0 {
        Hdr::NaoTem
    } else if v & 2 != 0 {
        Hdr::Ligado
    } else {
        Hdr::Desligado
    }
}
fn modo_atual(saida: &str) -> Option<DEVMODEW> {
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsExW(&HSTRING::from(saida), ENUM_CURRENT_SETTINGS, &mut d, Default::default()).as_bool() }.then_some(d)
}
fn modos(saida: &str) -> Vec<Modo> {
    let mut v = vec![];
    let s = HSTRING::from(saida);
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    for i in 0..4096 {
        if !unsafe { EnumDisplaySettingsExW(&s, ENUM_DISPLAY_SETTINGS_MODE(i), &mut d, Default::default()) }.as_bool() {
            break;
        }
        if d.dmBitsPerPel == 32 && d.dmPelsWidth.min(d.dmPelsHeight) >= 600 && d.dmDisplayFrequency > 1 {
            v.push(Modo { l: d.dmPelsWidth, a: d.dmPelsHeight, hz: d.dmDisplayFrequency });
        }
    }
    v.sort();
    v.dedup();
    v
}
unsafe extern "system" fn um_monitor(h: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(h, &mut i as *mut _ as _).as_bool() {
        (*(l.0 as *mut Vec<(HMONITOR, MONITORINFOEXW)>)).push((h, i));
    }
    true.into()
}

impl Telas for TelasReais {
    fn ler(&mut self) -> Vec<Monitor> {
        let mut l: Vec<(HMONITOR, MONITORINFOEXW)> = vec![];
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(um_monitor), LPARAM(&mut l as *mut _ as isize));
        }
        let c = config().unwrap_or_default();
        let mut v = vec![];
        for (n, (h, i)) in l.into_iter().enumerate() {
            let saida = ate_zero(&i.szDevice);
            let Some(d) = modo_atual(&saida) else { continue };
            let (mut nomes, mut hdr, mut interna) = (vec![], Hdr::NaoTem, false);
            for p in c.0.iter().filter(|p| saida_de(p) == saida) {
                let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                    header: cabeca::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, p.targetInfo.adapterId, p.targetInfo.id),
                    ..Default::default()
                };
                unsafe {
                    DisplayConfigGetDeviceInfo(&mut t.header);
                }
                let dentro = [
                    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
                    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
                    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
                ]
                .contains(&t.outputTechnology);
                interna |= dentro;
                let nome = ate_zero(&t.monitorFriendlyDeviceName);
                if !nome.trim().is_empty() {
                    nomes.push(nome.trim().to_string());
                } else if dentro {
                    nomes.push(t!("Laptop screen").into());
                }
                if hdr == Hdr::NaoTem {
                    hdr = hdr_de(p);
                }
            }
            let mut dpi = (96, 96);
            unsafe {
                let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi.0, &mut dpi.1);
            }
            let r = i.monitorInfo.rcMonitor;
            let giro = unsafe { d.Anonymous1.Anonymous2.dmDisplayOrientation.0 };
            v.push(Monitor {
                nome: if nomes.is_empty() { tf!("Monitor {}"; n + 1) } else { nomes.join(" + ") },
                x: r.left,
                y: r.top,
                atual: Modo { l: d.dmPelsWidth, a: d.dmPelsHeight, hz: d.dmDisplayFrequency },
                giro,
                modos: modos(&saida),
                principal: i.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                escala: (dpi.0 * 100 + 48) / 96,
                hdr,
                interna,
                punho: h.0 as isize,
                saida,
            });
        }
        v.sort_by_key(|m| (m.x, m.y));
        v
    }
    fn experimentar(&mut self, p: &Pedido) -> Res<()> {
        permitido()?;
        match p {
            Pedido::Modo(s, _) | Pedido::Girar(s, _) => {
                let mut d = modo_atual(s).ok_or(t!("That monitor is no longer connected."))?;
                d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
                if let Pedido::Modo(_, m) = p {
                    d.dmPelsWidth = m.l;
                    d.dmPelsHeight = m.a;
                    d.dmDisplayFrequency = m.hz;
                }
                if let Pedido::Girar(_, g) = p {
                    let antes = unsafe { d.Anonymous1.Anonymous2.dmDisplayOrientation.0 };
                    if (antes + g) % 2 == 1 {
                        std::mem::swap(&mut d.dmPelsWidth, &mut d.dmPelsHeight);
                    }
                    d.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(g % 4);
                    d.dmFields |= DM_DISPLAYORIENTATION;
                }
                // Sem `CDS_UPDATEREGISTRY` nada fica gravado: se o programa cair, o Windows volta ao entrar de novo.
                let n = HSTRING::from(s.as_str());
                let r = unsafe {
                    let t = ChangeDisplaySettingsExW(&n, Some(&d), None, CDS_TEST, None);
                    if t == DISP_CHANGE_SUCCESSFUL {
                        ChangeDisplaySettingsExW(&n, Some(&d), None, CDS_TYPE(0), None)
                    } else {
                        t
                    }
                };
                self.em_curso = Some(Experiencia::Modo { saida: s.clone(), dm: Box::new(d) });
                if r == DISP_CHANGE_SUCCESSFUL {
                    Ok(())
                } else {
                    Err(t!("The monitor didn't accept that option. Nothing changed.").into())
                }
            }
            Pedido::Arranjo(l) => {
                let antes = config().ok_or(t!("Windows didn't say how the monitors are arranged."))?;
                let mut novo = antes.clone();
                for p in &antes.0 {
                    let s = saida_de(p);
                    let i = unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
                    if let (Some((_, x, y)), Some(m)) = (l.iter().find(|x| x.0 == s), novo.1.get_mut(i)) {
                        if m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
                            m.Anonymous.sourceMode.position = POINTL { x: *x, y: *y };
                        }
                    }
                }
                aplicar_config(&novo, Default::default())?;
                self.em_curso = Some(Experiencia::Config(antes));
                Ok(())
            }
            Pedido::Topologia(t) => {
                let antes = config().ok_or(t!("Windows didn't list the monitors."))?;
                let f = match t {
                    Topologia::Estender => SDC_TOPOLOGY_EXTEND,
                    Topologia::Duplicar => SDC_TOPOLOGY_CLONE,
                    Topologia::SoEste => SDC_TOPOLOGY_INTERNAL,
                    Topologia::SoOutro => SDC_TOPOLOGY_EXTERNAL,
                };
                let r = unsafe { SetDisplayConfig(None, None, SDC_APPLY | f) };
                if r != 0 {
                    return Err(t!("Windows couldn't use the monitors that way.").into());
                }
                self.em_curso = Some(Experiencia::Config(antes));
                Ok(())
            }
            _ => Ok(()),
        }
    }
    fn manter(&mut self) -> Res<()> {
        permitido()?;
        match self.em_curso.take() {
            Some(Experiencia::Modo { saida, dm }) => {
                let r = unsafe { ChangeDisplaySettingsExW(&HSTRING::from(saida), Some(&*dm), None, CDS_UPDATEREGISTRY, None) };
                if r == DISP_CHANGE_SUCCESSFUL {
                    Ok(())
                } else {
                    Err(t!("Windows applied it, but couldn't save it for next time.").into())
                }
            }
            Some(Experiencia::Config(_)) => aplicar_config(&config().ok_or(t!("Windows couldn't save it."))?, SDC_SAVE_TO_DATABASE),
            None => Ok(()),
        }
    }
    fn voltar(&mut self) -> Res<()> {
        match self.em_curso.take() {
            Some(Experiencia::Modo { saida, .. }) => {
                permitido()?;
                let r = unsafe { ChangeDisplaySettingsExW(&HSTRING::from(saida), None, None, CDS_TYPE(0), None) };
                if r == DISP_CHANGE_SUCCESSFUL {
                    Ok(())
                } else {
                    Err(t!("Couldn't go back automatically. Open the Windows display screen.").into())
                }
            }
            Some(Experiencia::Config(c)) => aplicar_config(&c, SDC_SAVE_TO_DATABASE),
            None => Ok(()),
        }
    }
    fn hdr(&mut self, saida: &str, liga: bool) -> Res<()> {
        permitido()?;
        let c = config().ok_or(t!("Windows didn't list the monitors."))?;
        let p = c.0.iter().find(|p| saida_de(p) == saida).ok_or(t!("That monitor is no longer connected."))?;
        if cor_2(p).is_some() {
            let s = PorHdr { header: cabeca::<PorHdr>(POR_HDR, p.targetInfo.adapterId, p.targetInfo.id), liga: liga as u32 };
            return if unsafe { DisplayConfigSetDeviceInfo(&s.header) } == 0 { Ok(()) } else { Err(t!("The monitor didn't accept the HDR change.").into()) };
        }
        let mut s = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
            header: cabeca::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>(
                DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
                p.targetInfo.adapterId,
                p.targetInfo.id,
            ),
            ..Default::default()
        };
        s.Anonymous.value = liga as u32;
        if unsafe { DisplayConfigSetDeviceInfo(&s.header) } == 0 {
            Ok(())
        } else {
            Err(t!("The monitor didn't accept the HDR change.").into())
        }
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;
    use std::sync::mpsc;
    pub fn m(s: &str, x: i32, y: i32, l: u32, a: u32, p: bool) -> Monitor {
        Monitor {
            saida: s.into(),
            nome: s.into(),
            x,
            y,
            atual: Modo { l, a, hz: 60 },
            principal: p,
            escala: 100,
            modos: [(1920, 1080, 60), (1920, 1080, 144), (1280, 720, 60), (2560, 1440, 59)].map(|(l, a, hz)| Modo { l, a, hz }).to_vec(),
            ..Default::default()
        }
    }
    #[test]
    fn modos_do_monitor() {
        let t = m("A", 0, 0, 1920, 1080, true);
        assert_eq!(t.resolucoes(), [(2560, 1440), (1920, 1080), (1280, 720)]);
        assert_eq!(t.frequencias(1920, 1080), [60, 144]);
        assert_eq!(t.modo_para(2560, 1440).hz, 59);
        assert_eq!(t.modo_para(1280, 720).hz, 60);
    }
    #[test]
    fn encosta_sem_buraco_nem_sobreposicao() {
        let v = vec![m("A", 0, 0, 1920, 1080, true), m("B", 1920, 0, 1280, 720, false)];
        assert_eq!(arranjar(&v, 1, (-1500, 40)), [(0, 0), (-1280, 0)]);
        assert_eq!(arranjar(&v, 1, (300, -900)), [(0, 0), (320, -720)]);
        assert_eq!(arranjar(&v, 1, (100, 1500)).last(), Some(&(0, 1080)));
        // Solto em cima do outro: vai para fora dele. Mover o principal desloca os demais, porque ele é a origem.
        let r = arranjar(&v, 1, (500, 300));
        assert!(!sobrepoe((r[0].0, r[0].1, 1920, 1080), (r[1].0, r[1].1, 1280, 720)));
        let r = arranjar(&v, 0, (4000, 0));
        assert_eq!(r, [(0, 0), (-1280, 0)]);
        for p in [(-9999, -9999), (9999, 5), (0, 9999), (960, 540)] {
            let r = arranjar(&v, 1, p);
            let (a, b) = ((r[0].0, r[0].1, 1920, 1080), (r[1].0, r[1].1, 1280, 720));
            assert!(!sobrepoe(a, b));
            assert!(sobrepoe((a.0 - 1, a.1 - 1, a.2 + 2, a.3 + 2), b), "{p:?} {r:?}");
        }
        assert_eq!(arranjar(&v[..1], 0, (50, 50)), [(0, 0)]);
    }
    #[test]
    fn tirar_o_do_meio_junta_os_outros() {
        let v = vec![m("E", -1920, 0, 1920, 1080, false), m("M", 0, 0, 1920, 1080, true), m("D", 1920, 0, 1920, 1080, false)];
        for p in [(4000, 0), (1920, -1080), (0, 5000), (-9000, 0)] {
            let r = arranjar(&v, 1, p);
            let c: Vec<Caixa> = r.iter().map(|p| (p.0, p.1, 1920, 1080)).collect();
            assert_eq!(r[1], (0, 0));
            assert!(!sobrepoe(c[0], c[1]) && !sobrepoe(c[1], c[2]) && !sobrepoe(c[0], c[2]), "{r:?}");
            assert!([(0, 1), (1, 2), (0, 2)].iter().filter(|(a, b)| encostam(c[*a], c[*b])).count() >= 2, "{r:?}");
        }
    }
    #[test]
    fn principal_vai_para_a_origem() {
        let v = vec![m("A", 0, 0, 1920, 1080, true), m("B", 1920, 200, 1280, 720, false)];
        assert_eq!(com_principal(&v, 1), [(-1920, -200), (0, 0)]);
    }

    #[derive(Default)]
    pub struct Falsas {
        pub m: Vec<Monitor>,
        pub antes: Option<Vec<Monitor>>,
        pub recusa: bool,
    }
    impl Telas for Falsas {
        fn ler(&mut self) -> Vec<Monitor> {
            self.m.clone()
        }
        fn experimentar(&mut self, p: &Pedido) -> Res<()> {
            if self.recusa {
                return Err("não aceitou".into());
            }
            self.antes = Some(self.m.clone());
            if let Pedido::Modo(s, n) = p {
                for m in &mut self.m {
                    if m.saida == *s {
                        m.atual = *n;
                    }
                }
            }
            Ok(())
        }
        fn manter(&mut self) -> Res<()> {
            self.antes = None;
            Ok(())
        }
        fn voltar(&mut self) -> Res<()> {
            if let Some(a) = self.antes.take() {
                self.m = a;
            }
            Ok(())
        }
        fn hdr(&mut self, _: &str, _: bool) -> Res<()> {
            Ok(())
        }
    }
    fn correr(f: &mut Falsas, l: Vec<Pedido>, fecha: bool) -> Vec<Novidade> {
        let (tx, rx) = mpsc::channel();
        let (c, r) = crate::nucleo::canal_de_teste();
        for p in l {
            tx.send(p).unwrap();
        }
        let guarda = if fecha {
            drop(tx);
            None
        } else {
            Some(tx)
        };
        let h = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            drop(guarda)
        });
        laco(f, &rx, &c, Duration::from_millis(80));
        h.join().unwrap();
        drop(c);
        r.iter().collect()
    }
    #[test]
    fn sem_resposta_volta_sozinha() {
        let novo = Modo { l: 1280, a: 720, hz: 60 };
        let base = || Falsas { m: vec![m("A", 0, 0, 1920, 1080, true)], ..Default::default() };
        let p = || Pedido::Modo("A".into(), novo);
        let mut f = base();
        let n = correr(&mut f, vec![p()], false);
        assert_eq!(f.m[0].atual.l, 1920);
        assert!(n.iter().any(|x| matches!(x, Novidade::Confirmar(Some(_)))));
        assert!(n.iter().any(|x| matches!(x, Novidade::Confirmar(None))));
        let mut f = base();
        correr(&mut f, vec![p(), Pedido::Manter], false);
        assert_eq!(f.m[0].atual, novo);
        let mut f = base();
        correr(&mut f, vec![p(), Pedido::Voltar], false);
        assert_eq!(f.m[0].atual.l, 1920);
        // A janela fechou no meio: também volta.
        let mut f = base();
        correr(&mut f, vec![p()], true);
        assert_eq!(f.m[0].atual.l, 1920);
        let mut f = Falsas { recusa: true, ..base() };
        let n = correr(&mut f, vec![p()], false);
        assert!(n.iter().any(|x| matches!(x, Novidade::Falhou(_))));
        assert!(!n.iter().any(|x| matches!(x, Novidade::Confirmar(Some(_)))));
        assert!(n.iter().any(|x| matches!(x, Novidade::Confirmar(None))), "recusada também acaba: a janela pode estar esperando para fechar");
        // Voltar sem nada em curso também responde.
        let n = correr(&mut base(), vec![Pedido::Voltar], false);
        assert!(n.iter().any(|x| matches!(x, Novidade::Confirmar(None))));
    }
    #[test]
    fn hdr_nao_se_confunde_com_a_gama_ampla() {
        // A cor automática liga a "cor avançada" em um monitor com HDR: o botão continua à vista, desligado.
        assert_eq!(hdr_da_cor(1 | 2 | 16 | 64 | 128), Hdr::Desligado);
        assert_eq!(hdr_da_cor(1 | 2 | 16 | 32), Hdr::Ligado);
        assert_eq!(hdr_da_cor(1 | 2 | 64 | 128), Hdr::NaoTem, "só gama ampla");
        assert_eq!(hdr_da_cor(1 | 8 | 16), Hdr::NaoTem, "a empresa não deixa");
        assert_eq!(hdr_da_cor(0), Hdr::NaoTem);
        assert_eq!((size_of::<Cor2>(), size_of::<PorHdr>()), (36, 24), "os tamanhos do wingdi.h");
    }
    /// Um clique dado logo depois de o Windows avisar que um monitor mudou não pode se perder.
    #[test]
    fn pedido_depois_de_reler_nao_se_perde() {
        let novo = Modo { l: 1280, a: 720, hz: 60 };
        for antes in 1..4 {
            let mut f = Falsas { m: vec![m("A", 0, 0, 1920, 1080, true)], ..Default::default() };
            let mut v = vec![Pedido::Reler; antes];
            v.extend([Pedido::Modo("A".into(), novo), Pedido::Manter]);
            correr(&mut f, v, false);
            assert_eq!(f.m[0].atual, novo, "{antes} releituras antes");
        }
    }
    #[test]
    fn o_que_ja_e_assim_nao_vira_experiencia() {
        let v = [m("A", 0, 0, 1920, 1080, true), Monitor { giro: 1, ..m("B", 1920, 0, 1080, 1920, false) }];
        let modo = |l, a, hz| Pedido::Modo("A".into(), Modo { l, a, hz });
        for (p, toa) in [
            (modo(1920, 1080, 60), true),
            (modo(1920, 1080, 144), false),
            (Pedido::Girar("B".into(), 1), true),
            (Pedido::Girar("B".into(), 0), false),
            (Pedido::Girar("sumiu".into(), 0), false),
            (Pedido::Arranjo(vec![("A".into(), 0, 0), ("B".into(), 1920, 0)]), true),
            (Pedido::Arranjo(vec![("A".into(), 0, 0), ("B".into(), 1920, 40)]), false),
            (Pedido::Topologia(Topologia::Estender), false),
        ] {
            assert!(p.experimenta());
            assert_eq!(p.a_toa(&v), toa, "{p:?}");
        }
        assert!(!Pedido::Reler.experimenta() && !Pedido::Hdr("A".into(), true).experimenta());
    }
    /// Três e quatro monitores, também à esquerda e acima do principal: nenhum em cima de outro, todos encostados, o principal na origem.
    #[test]
    fn muitos_monitores_soltos_em_qualquer_lugar() {
        let quatro = vec![
            m("A", 0, 0, 2560, 1440, true),
            m("B", -1080, -300, 1080, 1920, false),
            m("C", 2560, 200, 1920, 1080, false),
            m("D", 400, -1080, 1920, 1080, false),
        ];
        for v in [&quatro[..3], &quatro[..]] {
            for i in 0..v.len() {
                for p in [(0, 0), (-4000, -4000), (9000, 300), (700, 5000), (1280, 720), (-500, -900), (2560, -1080)] {
                    let r = arranjar(v, i, p);
                    let c: Vec<Caixa> = r.iter().zip(v).map(|(p, m)| (p.0, p.1, m.atual.l as i32, m.atual.a as i32)).collect();
                    assert_eq!(r[0], (0, 0), "{i} em {p:?}: {r:?}");
                    for a in 0..c.len() {
                        assert!((0..c.len()).any(|b| a != b && encostam(c[a], c[b])), "{i} em {p:?}: {a} ficou solto em {r:?}");
                        assert!((a + 1..c.len()).all(|b| !sobrepoe(c[a], c[b])), "{i} em {p:?}: {r:?}");
                    }
                }
            }
        }
    }
}
