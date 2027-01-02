//! A tecla Windows sozinha abre o nosso menu; com ela segurada valem os atalhos escolhidos nos Ajustes. O gancho só reage a
//! esses: nada é guardado e nada entra em outros programas. O resto segue direto para o Windows. A única coisa enviada ao
//! Windows é uma tecla sem função, para ele não abrir também o menu dele. Atalhos sem a tecla Windows não passam pelo gancho:
//! quem cuida deles é o próprio Windows, com `RegisterHotKey`. A exceção é o de falar, que vale enquanto está apertado: só o gancho vê
//! a tecla subir. O de falar com um toque pode ser uma tecla sozinha, como o Alt direito, e isso também só o gancho percebe. Os dois só
//! existem com a voz ligada nos Ajustes.
use super::arrasto;
use std::{
    cell::{Cell, RefCell},
    sync::{
        atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed},
        Mutex,
    },
};
use winshell::{
    atalhos::{Atalhos, Combo, Fixo, IMPRIMIR},
    copias::porteiro::MARCA,
    rolagem::{Modo, Rolagem},
    voz::Voz,
};
use windows::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount, Threading::*},
    UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static JANELA: AtomicIsize = AtomicIsize::new(0);
static AVISO: AtomicIsize = AtomicIsize::new(0);
static LINHA: AtomicU32 = AtomicU32::new(0);
const RELER: u32 = WM_APP + 1;
const REFAZER: u32 = WM_APP + 2;
/// De quanto em quanto tempo se olha se o gancho ainda é chamado, e depois de quanto silêncio dele se desconfia.
const CONFERE: u32 = 60_000;
const CALADO: u32 = 30_000;
/// O que chega na mensagem. `PROGRAMA + 1` abre o primeiro programa da barra; `OUTRA + 1` abre mais uma janela dele.
pub const MENU: usize = 0;
pub const ARQUIVOS: usize = 1;
pub const BARRA: usize = 2;
pub const BANDEJA: usize = 3;
pub const AJUSTES: usize = 4;
pub const TAREFAS: usize = 5;
pub const NOTAS: usize = 6;
pub const PROGRAMA: usize = 10;
pub const OUTRA: usize = 20;
pub const RAPIDO: usize = 7;
pub const AVISOS: usize = 8;
pub const FECHAR: usize = 9;
pub const COPIAS: usize = 30;
pub const TODAS: usize = 31;
pub const CAPTURAR: usize = 32;
pub const CAPTURAR_TELA: usize = 33;
pub const GRAVAR: usize = 38;
/// `ROLAR + i`: o atalho `i` das janelas roláveis, na ordem de `Fixo`. `AREA + 1` vai à área 1, `LEVA + 1` leva a coluna.
pub const ROLAR: usize = 40;
pub const AREA: usize = 70;
pub const LEVA: usize = 80;
/// `MEU + i` é o atalho `i` da sua lista.
pub const MEU: usize = 100;
/// Vai à primeira área vazia.
pub const VAZIA: usize = 198;
/// As teclas de falar desceram, subiram, ou você apertou Esc com elas.
pub const DITAR: usize = 34;
pub const DITOU: usize = 35;
pub const DITAR_NAO: usize = 36;
/// O toque que começa ou acaba.
pub const DITAR_TOQUE: usize = 37;
/// Era do Windows e aqui não faz sentido: some.
pub const NADA: usize = 199;
/// `ENCAIXA + i`: as teclas do encaixe do Windows, na ordem de `encaixe::tecla`.
pub const ENCAIXA: usize = 200;

/// O teclado repete a última tecla apertada, e a primeira repetição vem em no máximo um segundo.
const REPETE: u32 = 1100;
const ESC: u8 = 0x1B;

/// Uma tecla como o gancho a vê, e o que o Windows já sabia antes dela.
#[derive(Clone, Copy, Debug)]
struct Evento {
    /// Ela e as que a acompanham neste instante.
    agora: Combo,
    desce: bool,
    /// O Windows já a via apertada. Uma tecla engolida aqui ele nunca vê: se vê, a descida dela passou, e a subida também tem de passar.
    vista: bool,
    quando: u32,
}
/// O que fazer com ela.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Resposta {
    avisa: [Option<usize>; 2],
    engole: bool,
    /// O Windows precisa ver uma tecla sem função agora: veja `disfarcar`.
    disfarca: bool,
}
impl Resposta {
    fn avisar(&mut self, c: usize) {
        self.avisa[self.avisa[0].is_some() as usize] = Some(c);
    }
}
/// O que o Windows viu desde que a tecla dele desceu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Win {
    #[default]
    Solta,
    Sozinha,
    /// Junto com outra que ele também viu.
    Usada,
    /// Só com teclas nossas, e a sem função ainda não chegou a ele.
    SoNossas,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Estado {
    win: Win,
    /// Teclas cuja descida foi engolida aqui: a repetição e a subida delas também não podem vazar.
    presas: [u64; 4],
    /// A última tecla que desceu e quando, só para reconhecer a repetição.
    ultima: (u8, u32),
    /// As teclas de falar estão apertadas.
    falando: bool,
}
impl Estado {
    fn presa(&self, k: u8) -> bool {
        self.presas[k as usize / 64] >> (k % 64) & 1 == 1
    }
    fn prender(&mut self, k: u8, sim: bool) {
        let b = 1 << (k % 64);
        let p = &mut self.presas[k as usize / 64];
        *p = if sim { *p | b } else { *p & !b };
    }
    /// A tecla Windows serviu para algo nosso: soltá-la não pode abrir menu nenhum. Devolve se o Windows ainda precisa ver outra tecla com ela.
    fn servir(&mut self) -> bool {
        if self.win == Win::Sozinha {
            self.win = Win::SoNossas;
        }
        self.win == Win::SoNossas
    }
    /// A tecla sem função chegou.
    fn disfarcada(&mut self) {
        if self.win == Win::SoNossas {
            self.win = Win::Usada;
        }
    }
    /// Há uma tecla nossa no dedo? Quem segura continua mandando a repetição: sem ela, foi a subida que se perdeu.
    fn segurando(&self, agora: u32) -> bool {
        (self.win != Win::Solta || self.falando || self.presas != [0; 4]) && agora.wrapping_sub(self.ultima.1) <= REPETE
    }
}
/// A tecla acompanha a principal nesta combinação? Os dois lados do teclado contam.
fn acompanha(c: Combo, k: u8) -> bool {
    match k {
        0x11 | 0xA2 | 0xA3 => c.ctrl,
        0x12 | 0xA4 | 0xA5 => c.alt,
        0x10 | 0xA0 | 0xA1 => c.shift,
        0x5B | 0x5C => c.win,
        _ => false,
    }
}
/// Todas as que acompanham a principal estão apertadas? Outras a mais não importam.
fn acompanhada(c: Combo, agora: Combo) -> bool {
    (agora.win || !c.win) && (agora.ctrl || !c.ctrl) && (agora.alt || !c.alt) && (agora.shift || !c.shift)
}
/// O que fazer com cada tecla. Uma subida ou uma descida pode não chegar aqui: com uma janela de administrador na frente, na tela de bloqueio, ou com outro
/// programa segurando o teclado. Por isso nada do que está guardado vale sem conferir com o Windows ou com o relógio.
fn decidir(mut e: Estado, t: &Tabela, v: Evento) -> (Estado, Resposta) {
    let (k, mut r) = (v.agora.tecla, Resposta::default());
    let win = matches!(k, 0x5B | 0x5C);
    let presa = e.presa(k);
    // Outra descida de uma tecla engolida é um aperto novo: a subida do anterior se perdeu.
    let repetida = presa && v.desce && e.ultima.0 == k && v.quando.wrapping_sub(e.ultima.1) <= REPETE;
    e.prender(k, repetida);
    if v.desce {
        e.ultima = (k, v.quando);
    }
    // Quem sabe se a tecla dele está apertada é o Windows: sem conferir, cada letra viraria um atalho. Um aperto novo começa do zero.
    if !v.agora.win || win && v.desce && !v.vista {
        e.win = Win::Solta;
    }
    if e.falando {
        // Acaba quando a principal sobe, ou uma das que a acompanham, e o programa precisa ver a subida destas.
        let segue = t.ditar.is_some_and(|c| acompanhada(c, v.agora) && if k == c.tecla { repetida } else { v.desce || !acompanha(c, k) });
        if !segue {
            e.falando = false;
            r.avisar(DITOU);
        } else if v.desce && k == ESC && !repetida {
            e.falando = false;
            e.prender(k, true);
            r.avisar(DITAR_NAO);
            r.engole = true;
            r.disfarca = e.servir();
            return (e, r);
        }
    }
    let combo = Combo { win: e.win != Win::Solta, ..v.agora };
    let lista = if combo.win { &t.com_win } else { &t.imprimir };
    let codigo = lista.iter().find(|x| x.0 == combo).map(|x| x.1);
    if repetida {
        // Segurar a tecla continua mudando o tamanho; o resto vale uma vez por aperto.
        if let Some(c) = codigo.filter(|c| repete(*c)) {
            r.avisar(c);
        }
        r.engole = true;
    } else if presa && !v.desce {
        r.engole = !v.vista;
    } else if v.desce && t.ditar == Some(v.agora) {
        e.prender(k, true);
        e.falando = true;
        r.avisar(DITAR);
        r.engole = true;
        // A tecla Windows pode ter descido onde o gancho não vê.
        if v.agora.win && e.win == Win::Solta {
            e.win = Win::Sozinha;
        }
        // O programa só veria o Alt descer e subir, e abriria o menu dele.
        r.disfarca = e.servir() || v.agora.alt;
    } else if win && v.desce {
        if e.win == Win::Solta {
            e.win = Win::Sozinha;
        }
    } else if win {
        // A subida da tecla Windows passa sempre: se o disfarce falhar, no máximo o menu dele também abre.
        match std::mem::take(&mut e.win) {
            Win::Sozinha if t.menu => {
                r.disfarca = true;
                r.avisar(MENU);
            }
            Win::SoNossas => r.disfarca = true,
            _ => {}
        }
    } else if let Some(c) = codigo.filter(|_| v.desce || k == IMPRIMIR && !v.vista) {
        // Alguns teclados só mandam a subida do Print Screen.
        e.prender(k, v.desce);
        r.avisar(c);
        r.engole = true;
        // Já aqui, e não quando a tecla Windows subir: o atalho pode trazer uma janela de administrador, e essa subida não chegaria.
        r.disfarca = e.servir() || v.agora.alt;
    } else if v.desce && e.win != Win::Solta {
        e.win = Win::Usada;
    }
    (e, r)
}
/// Outro programa pode estar guardando o teclado para si, como o Lan Mouse enquanto você usa o outro computador. Com uma tecla junto isso se vê, porque para o
/// Windows ela não está apertada; uma sozinha, como o Print Screen, é oferecida a ele antes.
fn oferecer(antes: &Estado, v: &Evento, r: &Resposta) -> bool {
    r.engole && !antes.presa(v.agora.tecla) && v.agora == Combo::sozinha(v.agora.tecla)
}
/// Está na hora de pôr um gancho novo no lugar deste? O Windows tira em silêncio o que demora a responder, e não há como perguntar se ele ainda está lá.
/// `calado` e `entrada`: há quanto tempo ele não é chamado, e há quanto tempo o PC não recebe nada, nem do mouse.
fn renovar(pedido: bool, segurando: bool, calado: u32, entrada: u32) -> bool {
    !segurando && (pedido || calado >= CALADO && entrada.saturating_add(1000) < calado)
}
/// Mais que isto, em milissegundos, a tecla foi segurada: você ia escrever um "ç" com o AltGr e desistiu.
const TOQUE: u32 = 400;
/// O Ctrl que o Windows inventa junto com o AltGr vem com esta marca no lugar da tecla.
const INVENTADO: u32 = 0x200;
/// Uma tecla que desce e sobe sem mais nenhuma no meio. Guarda desde quando ela está sozinha.
type Toque = Option<u32>;
/// `vista`: o Windows já a via apertada, então esta descida é só a repetição. `so`: nenhuma outra tecla de atalho está apertada. Devolve se foi um toque.
fn tocar(t: Toque, alvo: u8, k: u8, desce: bool, vista: bool, so: bool, quando: u32) -> (Toque, bool) {
    match (k == alvo, desce) {
        (true, true) if !vista => (so.then_some(quando), false),
        (true, true) => (t, false),
        // Se o Windows não a viu descer, ela é de outro programa: você a tocou no outro computador do Lan Mouse, por exemplo.
        (true, false) => (None, vista && t.is_some_and(|d| quando.wrapping_sub(d) <= TOQUE)),
        // Qualquer outra tecla no meio: é o AltGr de sempre.
        (false, true) => (None, false),
        (false, false) => (t, false),
    }
}
/// As combinações com a tecla Windows, e o que cada uma avisa.
#[derive(Default)]
struct Tabela {
    menu: bool,
    com_win: Vec<(Combo, usize)>,
    sem_win: Vec<(Combo, usize)>,
    /// Print Screen sem a tecla Windows. O Windows não entrega essa a `RegisterHotKey` quando a captura dele está ligada: passa pelo gancho.
    imprimir: Vec<(Combo, usize)>,
    /// Falar para digitar, com a voz ligada.
    ditar: Option<Combo>,
    /// A tecla que, tocada sozinha, começa ou acaba um ditado.
    toque: Option<u8>,
}
/// As combinações com que o Windows arruma janelas. Enquanto o winshell roda elas são dele: as que você não usa em outro atalho fazem o
/// equivalente no jeito em uso, ou nada. `codigo` traduz um atalho nosso.
fn do_windows(m: Modo, codigo: impl Fn(Fixo) -> usize) -> Vec<(Combo, usize)> {
    let mut v = vec![];
    for i in 0..4u8 {
        let c = Combo::win(0x25 + i);
        let (alt, shift, ctrl) = (Combo { alt: true, ..c }, Combo { shift: true, ..c }, Combo { ctrl: true, ..c });
        if m.arruma() {
            let leva = [Fixo::LevarEsquerda, Fixo::LevarAcima, Fixo::LevarDireita, Fixo::LevarAbaixo][i as usize];
            v.extend([(alt, codigo(leva)), (c, NADA), (shift, NADA), (ctrl, NADA)]);
        } else {
            let i = ENCAIXA + i as usize;
            v.extend([(c, i), (alt, i + 4), (shift, i + 8)]);
        }
    }
    // Win+Z escolhia um lugar para a janela. Win+Ctrl+D e F4 criavam e fechavam áreas do Windows; soltas, as da barra ainda são essas.
    v.push((Combo::win(b'Z'), if m.arruma() { codigo(Fixo::Largura) } else { NADA }));
    if m.arruma() {
        let ctrl = |k| Combo { ctrl: true, ..Combo::win(k) };
        v.extend([(ctrl(b'D'), VAZIA), (ctrl(0x73), NADA)]);
    }
    v
}
fn tabela(a: &Atalhos, modo: Modo, voz: bool) -> Tabela {
    let rolaveis = modo.arruma();
    let codigo = |f: Fixo| match f {
        Fixo::Arquivos => ARQUIVOS,
        Fixo::Barra => BARRA,
        Fixo::Bandeja => BANDEJA,
        Fixo::Ajustes => AJUSTES,
        Fixo::Tarefas => TAREFAS,
        Fixo::Notas => NOTAS,
        Fixo::Rapido => RAPIDO,
        Fixo::Avisos => AVISOS,
        Fixo::FecharJanela => FECHAR,
        Fixo::Copias => COPIAS,
        Fixo::Todas => TODAS,
        Fixo::Capturar | Fixo::CapturarTecla => CAPTURAR,
        Fixo::CapturarTela => CAPTURAR_TELA,
        Fixo::Gravar => GRAVAR,
        Fixo::DitarToque => DITAR_TOQUE,
        f => ROLAR + f as usize - Fixo::GERAIS,
    };
    let vale = |f: &Fixo| match f {
        Fixo::Ditar => false,
        Fixo::DitarToque => voz,
        f => rolaveis || !f.da_rolagem(),
    };
    let fixos = Fixo::TODOS.into_iter().filter(vale).filter_map(|f| Some((a.fixos[f as usize]?, codigo(f)))).filter(|x| !x.0.toque());
    let meus = a.meus.iter().enumerate().filter_map(|(i, m)| Some((m.combo?, MEU + i)));
    let (mut com_win, sem_win): (Vec<_>, Vec<_>) = fixos.chain(meus).partition(|x| x.0.win);
    let (imprimir, sem_win) = sem_win.into_iter().partition(|x| x.0.tecla == IMPRIMIR);
    // Com as roláveis, os números são das áreas, e os programas passam para Win+Ctrl. Os seus vêm antes: o que já é seu continua.
    for n in 1..=9u8 {
        let c = Combo::win(b'0' + n);
        if rolaveis {
            com_win.extend([(c, AREA + n as usize), (Combo { shift: true, ..c }, LEVA + n as usize)]);
        }
        if a.numeros {
            let c = Combo { ctrl: rolaveis, ..c };
            com_win.extend([(c, PROGRAMA + n as usize), (Combo { shift: true, ..c }, OUTRA + n as usize)]);
        }
    }
    for x in do_windows(modo, codigo) {
        if com_win.iter().all(|y| y.0 != x.0) {
            com_win.push(x);
        }
    }
    let ditar = a.fixos[Fixo::Ditar as usize].filter(|_| voz);
    // O que você segura para falar vem antes do que o Windows fazia com as mesmas teclas.
    com_win.retain(|x| Some(x.0) != ditar);
    let toque = a.fixos[Fixo::DitarToque as usize].filter(|c| voz && c.toque()).map(|c| c.tecla);
    Tabela { menu: a.menu, com_win, sem_win, imprimir, ditar, toque }
}
thread_local!(static TABELA: RefCell<Tabela> = RefCell::default());

fn repete(c: usize) -> bool {
    let i = |f: Fixo| ROLAR + f as usize - Fixo::GERAIS;
    (i(Fixo::MaisEstreita)..=i(Fixo::MaisAlta)).contains(&c)
}

fn avisar(c: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(JANELA.load(Relaxed) as _)), AVISO.load(Relaxed) as u32, WPARAM(c), LPARAM(0));
    }
}
/// Uma tecla sem função no meio faz o Windows entender "atalho" e não abrir o menu dele, e o programa da frente não abrir o seu com um Alt que desceu e subiu.
/// Devolve se ela chegou.
fn disfarcar() -> bool {
    let tecla = |f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: f, dwExtraInfo: MARCA, ..Default::default() } } };
    unsafe { SendInput(&[tecla(KEYBD_EVENT_FLAGS(0)), tecla(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) == 2 }
}
thread_local! {
    static ESTADO: Cell<Estado> = const { Cell::new(Estado { win: Win::Solta, presas: [0; 4], ultima: (0, 0), falando: false }) };
    /// Quando o gancho foi chamado pela última vez.
    static CHAMADO: Cell<u32> = const { Cell::new(0) };
}
fn disfarcar_agora() {
    if disfarcar() {
        let mut e = ESTADO.get();
        e.disfarcada();
        ESTADO.set(e);
    }
}
/// Win e o botão esquerdo pegaram uma janela (veja `arrasto`).
pub fn com_o_mouse() {
    let mut e = ESTADO.get();
    let falta = e.servir();
    ESTADO.set(e);
    if falta {
        disfarcar_agora();
    }
}
unsafe extern "system" fn gancho(c: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let adiante = || CallNextHookEx(None, c, w, l);
    if c != HC_ACTION as i32 {
        return adiante();
    }
    CHAMADO.set(GetTickCount());
    let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
    if k.dwExtraInfo == MARCA {
        return adiante();
    }
    let baixa = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
    let desce = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let agora = Combo { win: baixa(VK_LWIN) || baixa(VK_RWIN), ctrl: baixa(VK_CONTROL), alt: baixa(VK_MENU), shift: baixa(VK_SHIFT), tecla: k.vkCode as u8 };
    let v = Evento { agora, desce, vista: baixa(VIRTUAL_KEY(k.vkCode as u16)), quando: k.time };
    // O Ctrl inventado desce antes do AltGr e sobe antes dele: não conta como outra tecla.
    let inventado = k.vkCode == VK_LCONTROL.0 as u32 && k.scanCode & INVENTADO != 0;
    if let Some(alvo) = TABELA.with_borrow(|t| t.toque).filter(|_| !inventado) {
        thread_local!(static SOZINHA: Cell<Toque> = const { Cell::new(None) });
        let outras = [VK_SHIFT, VK_LWIN, VK_RWIN, VK_LMENU, VK_RMENU, VK_RCONTROL];
        // Com o AltGr, o Ctrl da esquerda parece apertado.
        let so = outras.into_iter().all(|v| v.0 as u8 == alvo || !baixa(v)) && (alvo == VK_RMENU.0 as u8 || !baixa(VK_LCONTROL));
        let (t, tocou) = tocar(SOZINHA.get(), alvo, agora.tecla, desce, v.vista, so, k.time);
        SOZINHA.set(t);
        if tocou {
            if alvo == VK_RMENU.0 as u8 {
                // Num teclado sem AltGr, soltar o Alt sozinho abriria o menu do programa.
                disfarcar();
            }
            avisar(DITAR_TOQUE);
        }
    }
    let antes = ESTADO.get();
    let (e, r) = TABELA.with_borrow(|t| decidir(antes, t, v));
    if oferecer(&antes, &v, &r) {
        let dele = adiante();
        if dele.0 != 0 {
            return dele;
        }
    }
    // Guardado antes de mandar qualquer coisa: o que se manda passa por aqui de novo.
    ESTADO.set(e);
    if r.disfarca {
        disfarcar_agora();
    }
    if desce {
        if matches!(agora.tecla, 0x5B | 0x5C) {
            arrasto::ligar(JANELA.load(Relaxed), !v.vista);
        } else {
            arrasto::largar();
        }
    }
    // A subida da tecla Windows chega ao programa da frente antes de o nosso menu tomar o lugar dele.
    let volta = if r.engole { LRESULT(1) } else { adiante() };
    r.avisa.into_iter().flatten().for_each(avisar);
    volta
}

/// A tabela nova, enquanto a linha do gancho não a pega.
static NOVA: Mutex<Option<Tabela>> = Mutex::new(None);
fn ler() -> Tabela {
    tabela(&Atalhos::ler(), Rolagem::ler().modo, Voz::ler().pronto())
}
/// Os atalhos mudaram nos Ajustes. Quem lê o registro e o disco é outra linha: na do gancho, todas as teclas do PC esperariam.
pub fn reler() {
    std::thread::spawn(|| {
        static VEZ: Mutex<()> = Mutex::new(());
        // Uma leitura de cada vez: a última a entregar é a que leu por último.
        let _vez = VEZ.lock();
        let t = ler();
        if let Ok(mut n) = NOVA.lock() {
            *n = Some(t);
        }
        mandar(RELER);
    });
}
/// Houve um bom motivo para o Windows ter tirado o gancho: o PC voltou de uma suspensão, ou a tela foi destrancada.
pub fn refazer() {
    mandar(REFAZER);
}
fn mandar(m: u32) {
    unsafe {
        let _ = PostThreadMessageW(LINHA.load(Relaxed), m, WPARAM(0), LPARAM(0));
    }
}
/// A tela de bloqueio e o pedido de permissão do Windows ficam em outra área de trabalho, onde o gancho não alcança.
unsafe extern "system" fn trocou_de_tela(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    refazer();
}
unsafe extern "system" fn trocou_a_frente(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    arrasto::frente(h.0 as isize);
}
/// Pede ao Windows os atalhos sem a tecla dele. Só esta linha usa a tabela: o gancho nunca espera ninguém.
unsafe fn armar(t: Tabela, donos: &mut Vec<usize>) {
    for i in 0..donos.len() {
        let _ = UnregisterHotKey(None, i as i32);
    }
    *donos = t.sem_win.iter().map(|x| x.1).collect();
    for (i, (c, _)) in t.sem_win.iter().enumerate() {
        let _ = RegisterHotKey(None, i as i32, c.marcas(), c.tecla as u32);
    }
    TABELA.set(t);
}
unsafe fn prender_gancho() -> Option<HHOOK> {
    SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), GetModuleHandleW(None).ok().map(|m| m.into()), 0).ok()
}
/// Há quanto tempo ninguém mexe no teclado nem no mouse.
unsafe fn sem_entrada(agora: u32) -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    if GetLastInputInfo(&mut i).as_bool() {
        agora.wrapping_sub(i.dwTime)
    } else {
        u32::MAX
    }
}
/// Roda em thread própria para nunca atrasar o teclado, mesmo se a barra estiver ocupada.
pub fn vigiar(h: HWND, aviso: u32) {
    JANELA.store(h.0 as isize, Relaxed);
    AVISO.store(aviso as isize, Relaxed);
    std::thread::spawn(|| unsafe {
        let mut m = MSG::default();
        // Cria a fila de mensagens desta linha: daqui em diante nenhum recado para ela se perde.
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        LINHA.store(GetCurrentThreadId(), Relaxed);
        // Com o PC cheio, quem demora a responder perde o gancho: esta linha, que quase não trabalha, passa na frente.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut donos: Vec<usize> = vec![];
        // As escolhas antes do gancho: enquanto são lidas, nenhuma tecla espera.
        armar(ler(), &mut donos);
        SetWinEventHook(EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH, None, Some(trocou_de_tela), 0, 0, WINEVENT_OUTOFCONTEXT);
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(trocou_a_frente), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut g = prender_gancho();
        CHAMADO.set(GetTickCount());
        let mut pedido = false;
        let mut relogio = SetTimer(None, 0, if g.is_some() { CONFERE } else { 1000 }, None);
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            match m.message {
                RELER => {
                    let t = NOVA.lock().ok().and_then(|mut n| n.take());
                    if let Some(t) = t {
                        armar(t, &mut donos);
                    }
                }
                WM_HOTKEY => {
                    if let Some(c) = donos.get(m.wParam.0) {
                        avisar(*c);
                    }
                }
                REFAZER | WM_TIMER => {
                    if m.message == REFAZER {
                        pedido = true;
                        // O botão pode ter subido onde o gancho não vê.
                        arrasto::largar();
                    }
                    let agora = GetTickCount();
                    if g.is_none() || renovar(pedido, ESTADO.get().segurando(agora), agora.wrapping_sub(CHAMADO.get()), sem_entrada(agora)) {
                        // O velho sai antes, e esta linha não atende ninguém no meio: nunca há dois nossos.
                        if let Some(g) = g.take() {
                            let _ = UnhookWindowsHookEx(g);
                        }
                        g = prender_gancho();
                        CHAMADO.set(agora);
                        pedido = false;
                    }
                    // Com uma tecla no dedo, ou se ele não prendeu, olha de novo daqui a pouco.
                    relogio = SetTimer(None, relogio, if pedido || g.is_none() { 1000 } else { CONFERE }, None);
                }
                _ => {}
            }
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::BTreeSet;
    use winshell::atalhos::{Meu, ALT_DIREITO, CTRL_DIREITO, ESPACO};
    const WIN: u8 = 0x5B;
    const CTRL: u8 = 0xA2;
    const ALT: u8 = 0xA4;
    const SHIFT: u8 = 0xA0;
    const E: u8 = b'E';
    /// Nenhum atalho nosso com ela.
    const D: u8 = b'D';
    const DOIS: u8 = b'2';
    const DIREITA: u8 = 0x27;

    /// Um Windows de mentira: sabe só do que passou pelo gancho e, como o de verdade, abre o menu dele quando a tecla dele desce e sobe sem outra no meio.
    struct Mundo {
        e: Estado,
        t: Tabela,
        hora: u32,
        vistas: BTreeSet<u8>,
        chegou: Vec<(u8, bool)>,
        avisos: Vec<usize>,
        so_win: bool,
        menus: usize,
        /// Uma janela de administrador está na frente: o gancho não é chamado.
        longe: bool,
        /// Outro programa, depois do nosso gancho, fica com tudo, como o Lan Mouse.
        outro: bool,
        /// O Windows não aceita a tecla sem função.
        recusa: bool,
    }
    impl Mundo {
        fn com(t: Tabela) -> Mundo {
            let (e, vistas) = Default::default();
            Mundo { e, t, hora: 1000, vistas, chegou: vec![], avisos: vec![], so_win: false, menus: 0, longe: false, outro: false, recusa: false }
        }
        fn novo() -> Mundo {
            Mundo::com(tabela(&Atalhos::default(), Modo::Soltas, true))
        }
        fn chega(&mut self, k: u8, desce: bool) {
            match (matches!(k, 0x5B | 0x5C), desce) {
                (true, true) => self.so_win |= !self.vistas.contains(&k),
                (true, false) => self.menus += std::mem::take(&mut self.so_win) as usize,
                (false, true) => self.so_win = false,
                _ => {}
            }
            if desce {
                self.vistas.insert(k);
            } else {
                self.vistas.remove(&k);
            }
            self.chegou.push((k, desce));
        }
        /// Uma tecla desce ou sobe no teclado. Devolve se os programas a viram.
        fn tecla(&mut self, k: u8, desce: bool) -> bool {
            self.hora = self.hora.wrapping_add(20);
            if !self.longe {
                let ve = |l: [u8; 2]| l.iter().any(|k| self.vistas.contains(k));
                let agora = Combo { win: ve([WIN, 0x5C]), ctrl: ve([CTRL, 0xA3]), alt: ve([ALT, 0xA5]), shift: ve([SHIFT, 0xA1]), tecla: k };
                let v = Evento { agora, desce, vista: self.vistas.contains(&k), quando: self.hora };
                let (e, r) = decidir(self.e, &self.t, v);
                if self.outro && oferecer(&self.e, &v, &r) {
                    return false;
                }
                self.e = e;
                if r.disfarca && !self.recusa {
                    self.chega(0xE8, true);
                    self.chega(0xE8, false);
                    self.e.disfarcada();
                }
                assert!(desce || !r.engole || !v.vista, "engoliu a subida de uma tecla que o Windows vê apertada: {k:#x}");
                let atalho = r.avisa.iter().flatten().any(|c| *c != MENU && *c != DITOU);
                assert!(!atalho || !self.so_win || self.recusa, "se a subida da tecla Windows se perder, o menu dele abre");
                self.avisos.extend(r.avisa.into_iter().flatten());
                if r.engole {
                    return false;
                }
            }
            if !self.outro {
                self.chega(k, desce);
            }
            !self.outro
        }
        /// Várias, na ordem. Devolve os avisos que saíram e confere que nada sobrou.
        fn rodar(&mut self, l: &[(u8, bool)]) -> Vec<usize> {
            for (k, desce) in l {
                self.tecla(*k, *desce);
            }
            self.livre();
            std::mem::take(&mut self.avisos)
        }
        fn livre(&self) {
            assert!(self.vistas.is_empty(), "o Windows ainda vê apertadas: {:x?}", self.vistas);
            assert_eq!((self.e.win, self.e.presas, self.e.falando), (Win::Solta, [0; 4], false));
        }
        fn toca(&mut self, k: u8) -> (bool, bool) {
            (self.tecla(k, true), self.tecla(k, false))
        }
        fn aperta(&mut self, l: &[u8]) {
            for k in l {
                self.tecla(*k, true);
            }
        }
        /// A última que desceu sobe primeiro.
        fn solta(&mut self, l: &[u8]) {
            for k in l.iter().rev() {
                self.tecla(*k, false);
            }
        }
    }
    fn rodar(l: &[(u8, bool)]) -> Vec<usize> {
        let mut m = Mundo::novo();
        let v = m.rodar(l);
        assert_eq!(m.menus, 0);
        v
    }
    #[test]
    fn so_a_tecla_sozinha() {
        assert_eq!(rodar(&[(WIN, true), (WIN, false)]), [MENU]);
        assert_eq!(rodar(&[(WIN, true), (WIN, true), (WIN, true), (WIN, false)]), [MENU]); // repetição ao segurar
        assert!(rodar(&[(WIN, true), (D, true), (D, false), (WIN, false)]).is_empty());
        assert!(rodar(&[(D, true), (D, false), (E, true), (E, false)]).is_empty());
        assert_eq!(rodar(&[(WIN, true), (D, true), (WIN, false), (D, false), (WIN, true), (WIN, false)]), [MENU]);
        // Você preferiu o menu do Windows.
        let mut m = Mundo::com(tabela(&Atalhos { menu: false, ..Default::default() }, Modo::Soltas, false));
        assert!(m.rodar(&[(WIN, true), (WIN, false)]).is_empty());
        assert_eq!(m.menus, 1);
    }
    #[test]
    fn win_e_abre_uma_vez_e_nao_abre_o_menu() {
        let mut m = Mundo::novo();
        assert_eq!(m.rodar(&[(WIN, true), (E, true), (E, true), (E, false), (WIN, false)]), [ARQUIVOS]);
        assert_eq!(m.rodar(&[(WIN, true), (E, true), (WIN, false), (E, true), (E, false)]), [ARQUIVOS]);
        // Nenhum programa viu a letra.
        assert!(m.menus == 0 && m.chegou.iter().all(|x| x.0 != E));
    }
    /// Win+número pode trazer uma janela de administrador: dali em diante o gancho não vê mais nada, nem a tecla Windows subir.
    #[test]
    fn o_atalho_ja_esconde_o_menu_do_windows() {
        let mut m = Mundo::novo();
        m.aperta(&[WIN, DOIS]);
        m.longe = true;
        m.solta(&[WIN, DOIS]);
        assert_eq!((m.avisos, m.menus), (vec![PROGRAMA + 2], 0));
    }
    /// A tecla sem função pode não chegar: no máximo o menu do Windows também abre, e a tecla dele nunca fica presa.
    #[test]
    fn a_subida_da_tecla_windows_sempre_passa() {
        for l in [&[][..], &[E], &[D], &[E, D]] {
            let mut m = Mundo::novo();
            m.recusa = true;
            m.tecla(WIN, true);
            for k in l {
                m.toca(*k);
            }
            assert!(m.tecla(WIN, false));
            m.livre();
            assert_eq!(m.avisos, if l.is_empty() { vec![MENU] } else { l.iter().filter(|k| **k == E).map(|_| ARQUIVOS).collect() });
        }
        // Recusada no atalho e aceita na subida.
        let mut m = Mundo::novo();
        m.recusa = true;
        m.tecla(WIN, true);
        m.toca(E);
        m.recusa = false;
        m.tecla(WIN, false);
        assert_eq!((m.avisos, m.menus), (vec![ARQUIVOS], 0));
    }
    #[test]
    fn pegar_uma_janela_nao_abre_o_menu() {
        let mut m = Mundo::novo();
        m.tecla(WIN, true);
        assert!(m.e.servir());
        m.tecla(WIN, false);
        assert!(m.avisos.is_empty() && m.menus == 0);
        m.livre();
        // Sem a tecla, o clique não muda nada.
        assert!(!m.e.servir());
        m.livre();
    }
    /// O Lan Mouse, por exemplo, guarda para o outro computador as teclas soltas lá.
    #[test]
    fn a_subida_que_nao_chegou_aqui() {
        for junto in [&[][..], &[E], &[D]] {
            let mut m = Mundo::novo();
            m.tecla(WIN, true);
            for k in junto {
                m.toca(*k);
            }
            // Ainda apertada: o atalho vale.
            m.toca(DOIS);
            assert_eq!(m.avisos.pop(), Some(PROGRAMA + 2));
            m.avisos.clear();
            // Solta sem aviso: a letra é só uma letra, e uma subida atrasada não abre o menu.
            m.vistas.clear();
            assert_eq!(m.toca(DOIS), (true, true));
            m.tecla(WIN, false);
            assert!(m.avisos.is_empty());
            m.livre();
        }
        // A tecla do atalho ainda está no dedo: nem a repetição nem a subida dela vazam.
        let mut m = Mundo::novo();
        m.aperta(&[WIN, E]);
        m.vistas.clear();
        assert!(!m.tecla(E, true) && !m.tecla(E, false));
        assert_eq!(m.avisos, [ARQUIVOS]);
        m.livre();
    }
    /// A janela de administrador ficou com a subida: a próxima vez que você aperta a mesma tecla é uma letra, não um resto do atalho.
    #[test]
    fn a_subida_perdida_nao_come_a_proxima_tecla() {
        let ditar = &[CTRL, ESPACO][..];
        for (atalho, aviso) in [(&[WIN, DOIS][..], PROGRAMA + 2), (&[WIN, DIREITA], ENCAIXA + 2), (ditar, DITAR), (&[IMPRIMIR], CAPTURAR)] {
            let k = *atalho.last().unwrap();
            let mut m = Mundo::novo();
            m.aperta(atalho);
            m.longe = true;
            m.solta(atalho);
            m.longe = false;
            m.hora += 5000;
            if atalho == ditar {
                // O ditado que ficou sem fim acaba na primeira tecla, e Esc volta a ser só Esc.
                assert_eq!(m.toca(ESC), (true, true));
                assert_eq!(m.avisos, [DITAR, DITOU]);
            }
            m.avisos.clear();
            let sozinha = k == IMPRIMIR;
            assert_eq!(m.toca(k), (!sozinha, !sozinha), "{k:#x}");
            assert_eq!(m.avisos, if sozinha { vec![aviso] } else { vec![] });
            // E o atalho continua valendo.
            m.avisos.clear();
            m.aperta(atalho);
            m.solta(atalho);
            assert_eq!(m.avisos.first(), Some(&aviso));
            m.livre();
        }
    }
    /// A repetição mais lenta do teclado ainda é a mesma tecla; depois dela, ou com outra no meio, é outro aperto.
    #[test]
    fn a_repeticao_mais_lenta() {
        let mut m = Mundo::novo();
        m.aperta(&[WIN, E]);
        for _ in 0..5 {
            m.hora += 1000;
            assert!(!m.tecla(E, true));
        }
        assert_eq!(m.avisos, [ARQUIVOS]);
        m.hora += REPETE;
        m.tecla(E, true);
        assert_eq!(m.avisos, [ARQUIVOS, ARQUIVOS]);
        // A subida se perdeu e você já digita outra coisa.
        m.vistas.clear();
        assert!(m.tecla(D, true) && m.tecla(D, false));
        assert_eq!(m.toca(E), (true, true));
        m.livre();
    }
    /// A tecla engolida chegou ao Windows por outro caminho, repetida em uma janela de administrador: a subida dela tem de passar.
    #[test]
    fn a_subida_passa_se_o_windows_ve_a_tecla() {
        let mut m = Mundo::novo();
        m.aperta(&[WIN, DOIS]);
        m.longe = true;
        m.tecla(DOIS, true);
        m.longe = false;
        m.tecla(WIN, false);
        assert!(m.tecla(DOIS, false));
        m.livre();
    }
    #[test]
    fn numeros_seguidos_sem_soltar_a_tecla() {
        assert_eq!(rodar(&[(WIN, true), (DOIS, true), (DOIS, false), (DOIS, true), (DOIS, false), (WIN, false)]), [PROGRAMA + 2, PROGRAMA + 2]);
    }
    /// Depois de Win+D, ou de Win+Shift, o Windows já sabe que é um atalho.
    #[test]
    fn junto_com_atalhos_do_windows() {
        assert_eq!(rodar(&[(WIN, true), (D, true), (DOIS, true), (DOIS, false), (D, false), (WIN, false)]), [PROGRAMA + 2]);
        assert_eq!(rodar(&[(WIN, true), (E, true), (E, false), (D, true), (D, false), (WIN, false)]), [ARQUIVOS]);
        assert_eq!(rodar(&[(WIN, true), (SHIFT, true), (DOIS, true), (DOIS, false), (SHIFT, false), (WIN, false)]), [OUTRA + 2]);
    }
    /// Segurar só repete o que muda o tamanho, e só com a tecla Windows apertada.
    #[test]
    fn segurar_continua_mudando_o_tamanho() {
        let mut m = Mundo::com(tabela(&Atalhos::default(), Modo::Rolar, false));
        m.aperta(&[WIN, CTRL, DIREITA, DIREITA, DIREITA]);
        let larga = m.avisos[0];
        assert!(m.avisos == [larga; 3] && repete(larga));
        m.tecla(WIN, false);
        m.tecla(DIREITA, true);
        assert_eq!(m.avisos.len(), 3);
        m.avisos.clear();
        assert!(m.rodar(&[(CTRL, false), (DIREITA, true), (DIREITA, false)]).is_empty());
        // Levar para o lado, não.
        m.rodar(&[(WIN, true), (DIREITA, true), (DIREITA, true), (DIREITA, false), (WIN, false)]);
        assert!(!repete(FECHAR) && !repete(CAPTURAR));
    }
    /// O Windows não entrega esta a `RegisterHotKey`, e há teclados que só mandam a subida.
    #[test]
    fn print_screen() {
        assert_eq!(rodar(&[(IMPRIMIR, true), (IMPRIMIR, true), (IMPRIMIR, false)]), [CAPTURAR]);
        assert_eq!(rodar(&[(IMPRIMIR, false), (IMPRIMIR, false)]), [CAPTURAR; 2]);
        assert_eq!(rodar(&[(WIN, true), (IMPRIMIR, true), (IMPRIMIR, false), (WIN, false)]), [CAPTURAR_TELA]);
        // Com Ctrl ela não é nossa. Soltar o Ctrl antes não transforma a subida em uma captura.
        let mut m = Mundo::novo();
        m.tecla(CTRL, true);
        assert!(m.tecla(IMPRIMIR, true));
        m.tecla(CTRL, false);
        assert!(m.tecla(IMPRIMIR, false) && m.avisos.is_empty());
        m.livre();
    }
    /// O outro computador pede a tecla antes: o que você aperta lá não acontece aqui.
    #[test]
    fn o_teclado_do_outro_computador() {
        let mut m = Mundo::novo();
        m.outro = true;
        for l in [&[WIN][..], &[WIN, E], &[IMPRIMIR], &[CTRL, ESPACO], &[CTRL, ESPACO, ESC], &[D]] {
            m.aperta(l);
            m.solta(l);
            assert!(m.avisos.is_empty() && m.chegou.is_empty(), "{l:x?}");
        }
        m.livre();
    }
    const TECLAS: [u8; 13] = [WIN, 0x5C, CTRL, 0xA5, ALT, SHIFT, DOIS, E, D, ESPACO, ESC, IMPRIMIR, DIREITA];
    /// Teclas ao acaso, com trechos em que o gancho não é chamado, em que outro programa fica com tudo e em que a tecla sem função é recusada. Em nenhum momento
    /// o Windows pode ver apertada uma tecla que ninguém segura, e no fim cada uma volta a ser só ela.
    #[test]
    fn ao_acaso() {
        for semente in 1..=60u32 {
            let mut s = semente.wrapping_mul(0x9E37_79B9) | 1;
            let mut sorte = |n: usize| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 16) as usize % n
            };
            let mut m = Mundo::com(tabela(&Atalhos::default(), if semente % 2 == 0 { Modo::Soltas } else { Modo::Rolar }, semente % 5 != 0));
            // Nesta sessão, a tecla Windows está quase sempre no meio.
            let mut dedos: Vec<u8> = vec![];
            for passo in 0..400 {
                m.hora = m.hora.wrapping_add([0, 0, 0, 100, 400, 3000][sorte(6)]);
                match sorte(20) {
                    0 | 1 => m.longe = !m.longe,
                    2 => m.recusa = !m.recusa,
                    // Ele entra e sai com o mouse, de mãos livres: o que já estava apertado seria culpa dele.
                    3 if dedos.is_empty() => m.outro = !m.outro,
                    4..=7 if !dedos.is_empty() => m.aperta(&dedos[dedos.len() - 1..]),
                    8..=13 if dedos.len() < 4 => {
                        let k = TECLAS[sorte(TECLAS.len())];
                        if !dedos.contains(&k) {
                            dedos.push(k);
                            m.tecla(k, true);
                        }
                    }
                    _ if !dedos.is_empty() => {
                        let k = dedos.remove(sorte(dedos.len()));
                        m.tecla(k, false);
                    }
                    _ => {}
                }
                assert!(m.vistas.iter().all(|k| dedos.contains(k)), "semente {semente}, passo {passo}: {:x?} presas, com {dedos:x?} no dedo", m.vistas);
            }
            m.solta(&dedos);
            assert!(m.vistas.is_empty());
            (m.longe, m.outro, m.recusa) = (false, false, false);
            m.hora = m.hora.wrapping_add(3000);
            assert!(!m.e.segurando(m.hora), "o gancho nunca mais seria trocado");
            let antes = m.avisos.len();
            for k in [DOIS, E, D, ESPACO, ESC, DIREITA] {
                assert_eq!(m.toca(k), (true, true), "semente {semente}: {k:#x} sumiu");
            }
            // Um ditado que tinha perdido as subidas acabou na primeira delas.
            assert!(m.avisos[antes..].iter().all(|c| *c == DITOU) && m.avisos.len() <= antes + 1);
            m.avisos.drain(..antes);
            m.avisos.clear();
            m.menus = 0;
            assert_eq!(m.rodar(&[(IMPRIMIR, true), (IMPRIMIR, false), (WIN, true), (WIN, false)]), [CAPTURAR, MENU]);
            assert_eq!(m.menus, 0);
        }
    }
    /// Cada começo de ditado tem um fim só, mesmo com subidas perdidas.
    #[test]
    fn cada_ditado_tem_um_fim() {
        let mut s = 7u32;
        let mut sorte = |n: usize| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 16) as usize % n
        };
        for c in [Combo { ctrl: true, ..Combo::sozinha(ESPACO) }, Combo::win(b'H'), Combo::sozinha(0x7C), Combo { ctrl: true, alt: true, ..Combo::sozinha(D) }] {
            let mut a = Atalhos::default();
            a.fixos[Fixo::Ditar as usize] = Some(c);
            let mut m = Mundo::com(tabela(&a, Modo::Soltas, true));
            let mut dedos: Vec<u8> = vec![];
            for _ in 0..4000 {
                m.hora = m.hora.wrapping_add([0, 0, 300, 2000][sorte(4)]);
                match sorte(8) {
                    0 => m.longe = !m.longe,
                    1..=4 if dedos.len() < 5 => {
                        let k = [WIN, CTRL, ALT, c.tecla, c.tecla, ESC, E][sorte(7)];
                        if !dedos.contains(&k) {
                            dedos.push(k);
                        }
                        m.tecla(k, true);
                    }
                    _ if !dedos.is_empty() => m.solta(&[dedos.remove(sorte(dedos.len()))]),
                    _ => {}
                }
            }
            m.longe = false;
            m.solta(&dedos);
            m.hora += 3000;
            m.toca(c.tecla);
            m.toca(E);
            let v: Vec<bool> = m.avisos.iter().filter(|c| matches!(**c, DITAR | DITOU | DITAR_NAO)).map(|c| *c == DITAR).collect();
            assert!(v.len() > 20 && v.len() % 2 == 0 && v.chunks(2).all(|p| p == [true, false]), "{c:?}: {v:?}");
        }
    }
    /// O gancho some sem aviso: em pouco tempo há outro no lugar, e nunca no meio de um atalho.
    #[test]
    fn o_gancho_volta() {
        // Sendo chamado, ou sem ninguém no PC, não há o que trocar.
        assert!(!renovar(false, false, 10, 10) && !renovar(false, false, CONFERE, CONFERE) && !renovar(false, false, CONFERE, CONFERE - 16));
        assert!(renovar(false, false, CONFERE, 200) && renovar(true, false, 0, 0));
        assert!(!renovar(false, true, CONFERE, 200) && !renovar(true, true, 0, 0));
        // Alguém digita ou mexe o mouse o tempo todo, e o Windows tira o gancho em um momento qualquer.
        for some in (0..CONFERE).step_by(7000) {
            let (mut vivo, mut chamado, mut entrada, mut voltou) = (true, 0, 0, None);
            for agora in (0..4 * CONFERE).step_by(500) {
                entrada = if agora % 3000 == 0 { agora } else { entrada };
                vivo &= agora != some / 500 * 500 + CONFERE;
                if vivo && entrada == agora {
                    chamado = agora;
                }
                if agora % CONFERE == 0 && renovar(false, false, agora - chamado, agora - entrada) {
                    (vivo, chamado, voltou) = (true, agora, Some(agora));
                }
            }
            assert!(vivo && voltou.is_some_and(|v| v <= some + 3 * CONFERE), "{some}: {voltou:?}");
        }
    }
    #[test]
    fn codigos() {
        let sem = Combo { win: false, ctrl: true, alt: true, shift: false, tecla: b'T' };
        let mut a = Atalhos::default();
        a.meus = vec![Meu { combo: None, alvo: "x".into() }, Meu { combo: Some(sem), alvo: "y".into() }];
        let t = tabela(&a, Modo::Soltas, false);
        let acha = |c: Combo| t.com_win.iter().find(|x| x.0 == c).map(|x| x.1);
        assert_eq!(acha(Combo::win(b'E')), Some(ARQUIVOS));
        assert_eq!(acha(Combo::win(b'3')), Some(PROGRAMA + 3));
        assert_eq!(acha(Combo { shift: true, ..Combo::win(b'3') }), Some(OUTRA + 3));
        assert_eq!((acha(Combo::win(b'0')), acha(Combo::win(b'D'))), (None, None));
        assert_eq!((acha(Combo::win(b'I')), acha(Combo::win(b'1'))), (Some(AJUSTES), Some(PROGRAMA + 1)));
        assert_eq!((acha(Combo { shift: true, ..Combo::win(b'R') }), acha(Combo::win(b'R'))), (Some(GRAVAR), None));
        assert_eq!(t.sem_win, [(sem, MEU + 1)]);
        a.numeros = false;
        a.fixos[0] = None;
        // Soltas: doze nossos, as doze teclas do encaixe e o Win+Z, que some.
        for m in [Modo::Soltas, Modo::Mac] {
            let t = tabela(&a, m, false);
            assert_eq!(t.com_win.len(), 12 + 13);
            assert_eq!(t.imprimir, [(Combo { win: false, ..Combo::win(IMPRIMIR) }, CAPTURAR)]);
            assert_eq!(t.com_win.iter().filter(|x| matches!(x.1, CAPTURAR | CAPTURAR_TELA)).count(), 2);
            let acha = |c: Combo| t.com_win.iter().find(|x| x.0 == c).map(|x| x.1);
            assert_eq!(acha(Combo::win(0x25)), Some(ENCAIXA));
            assert_eq!(acha(Combo { alt: true, ..Combo::win(0x28) }), Some(ENCAIXA + 7));
            // As áreas da barra ainda são as do Windows.
            assert_eq!(acha(Combo { ctrl: true, ..Combo::win(0x25) }), None);
            assert!(t.com_win.iter().any(|x| x.1 == TODAS));
        }
        // Arrumadas: nada do encaixe do Windows sobra, nem para um atalho que você tirou.
        for m in [Modo::Rolar, Modo::Lado] {
            let mut a = Atalhos::default();
            a.fixos[Fixo::Esquerda as usize] = None;
            a.meus = vec![Meu { combo: Some(Combo::win(b'Z')), alvo: "z".into() }];
            let t = tabela(&a, m, false);
            let acha = |c: Combo| t.com_win.iter().find(|x| x.0 == c).map(|x| x.1);
            for i in 0..4 {
                let c = Combo::win(0x25 + i);
                for c in [c, Combo { alt: true, ..c }, Combo { shift: true, ..c }, Combo { ctrl: true, ..c }] {
                    assert!(acha(c).is_some(), "{c:?}");
                }
            }
            assert_eq!(acha(Combo::win(0x25)), Some(NADA));
            assert_eq!(acha(Combo { alt: true, ..Combo::win(0x25) }), acha(Combo { shift: true, ..Combo::win(0x25) }));
            // O que você escolheu vem antes.
            assert_eq!(acha(Combo::win(b'Z')), Some(MEU));
        }
        let t = tabela(&a, Modo::Rolar, false);
        let acha = |c: Combo| t.com_win.iter().find(|x| x.0 == c).map(|x| x.1);
        assert_eq!((acha(Combo::win(0x25)), acha(Combo::win(b'2')), acha(Combo { shift: true, ..Combo::win(b'2') })), (Some(ROLAR + 1), Some(AREA + 2), Some(LEVA + 2)));
        assert_eq!(acha(Combo { ctrl: true, ..Combo::win(b'2') }), None);
        let larga = acha(Combo { ctrl: true, ..Combo::win(0x27) }).unwrap();
        assert!(repete(larga) && !repete(ROLAR + 1) && !repete(FECHAR));
        a.numeros = true;
        let t = tabela(&a, Modo::Rolar, false);
        let todas: std::collections::HashSet<_> = t.com_win.iter().map(|x| x.0).collect();
        assert_eq!(todas.len(), t.com_win.len(), "combinação repetida");
        assert!(t.com_win.contains(&(Combo { ctrl: true, ..Combo::win(b'2') }, PROGRAMA + 2)));
    }
    #[test]
    fn segurar_para_falar() {
        let so_o_ctrl = [(CTRL, true), (CTRL, false)];
        for (l, v) in [
            // A repetição não vaza nem começa de novo.
            (&[(CTRL, true), (ESPACO, true), (ESPACO, true), (ESPACO, false), (CTRL, false)][..], [DITAR, DITOU]),
            // Soltar o Ctrl primeiro: o espaço que ainda está apertado não escreve nada.
            (&[(CTRL, true), (ESPACO, true), (CTRL, false), (ESPACO, true), (ESPACO, false)], [DITAR, DITOU]),
            // Esc joga fora, e soltar depois não avisa de novo. O programa não vê o Esc descer, repetir nem subir.
            (&[(CTRL, true), (ESPACO, true), (ESC, true), (ESC, true), (ESPACO, false), (ESC, false), (CTRL, false)], [DITAR, DITAR_NAO]),
        ] {
            let mut m = Mundo::novo();
            assert_eq!(m.rodar(l), v);
            assert_eq!(m.chegou, so_o_ctrl);
        }
        // Esc com a tecla Windows no dedo também serviu para isto: nem o nosso menu nem o do Windows abrem quando ela subir.
        let mut m = Mundo::novo();
        m.aperta(&[CTRL, ESPACO, WIN, ESC]);
        m.solta(&[CTRL, ESPACO, WIN, ESC]);
        assert_eq!((&m.avisos[..], m.menus), (&[DITAR, DITAR_NAO][..], 0));
        m.livre();
        // Esc como a tecla de falar: segurá-la não joga fora o que você diz.
        let mut a = Atalhos::default();
        a.fixos[Fixo::Ditar as usize] = Some(Combo { ctrl: true, ..Combo::sozinha(ESC) });
        let mut m = Mundo::com(tabela(&a, Modo::Soltas, true));
        assert_eq!(m.rodar(&[(CTRL, true), (ESC, true), (ESC, true), (ESC, false), (CTRL, false)]), [DITAR, DITOU]);
        // A tecla Windows desceu em uma janela de administrador, e a letra, já fora dela.
        a.fixos[Fixo::Ditar as usize] = Some(Combo::win(b'H'));
        let mut m = Mundo::com(tabela(&a, Modo::Soltas, true));
        m.longe = true;
        m.tecla(WIN, true);
        m.longe = false;
        m.toca(b'H');
        m.tecla(WIN, false);
        assert_eq!((&m.avisos[..], m.menus), (&[DITAR, DITOU][..], 0));
        m.livre();
    }
    #[test]
    fn o_espaco_comum_e_so_um_espaco() {
        for l in [
            [(ESPACO, true), (ESPACO, false), (CTRL, true), (b'C', true), (b'C', false), (CTRL, false), (ESC, true), (ESC, false)],
            // Com outra tecla junto é outra combinação.
            [(CTRL, true), (SHIFT, true), (ESPACO, true), (ESPACO, true), (ESPACO, false), (SHIFT, false), (CTRL, false), (D, true)],
        ] {
            let mut m = Mundo::novo();
            for (k, desce) in l {
                assert!(m.tecla(k, desce));
            }
            assert!(m.avisos.is_empty() && m.chegou == l);
        }
    }
    /// O Alt direito, como a barra vê: a tecla, se desce, se já estava apertada e quando. Devolve quantos toques foram.
    fn toques(l: &[(u8, bool, bool, u32)]) -> usize {
        let mut t: Toque = None;
        l.iter()
            .filter(|(k, desce, ja, quando)| {
                let r = tocar(t, ALT_DIREITO, *k, *desce, *ja, true, *quando);
                t = r.0;
                r.1
            })
            .count()
    }
    const ALTGR: u8 = ALT_DIREITO;
    #[test]
    fn um_toque_no_alt_direito() {
        assert_eq!(toques(&[(ALTGR, true, false, 1000), (ALTGR, false, true, 1090)]), 1);
        // Um para começar e outro para acabar.
        assert_eq!(toques(&[(ALTGR, true, false, 0), (ALTGR, false, true, 90), (ALTGR, true, false, 5000), (ALTGR, false, true, 5080)]), 2);
        // O relógio do Windows dá a volta a cada 49 dias.
        assert_eq!(toques(&[(ALTGR, true, false, u32::MAX - 20), (ALTGR, false, true, 60)]), 1);
    }
    #[test]
    fn o_altgr_continua_escrevendo() {
        // AltGr + C escreve "ç", com a letra solta antes ou depois dele.
        assert_eq!(toques(&[(ALTGR, true, false, 0), (b'C', true, true, 80), (b'C', false, true, 120), (ALTGR, false, true, 160)]), 0);
        assert_eq!(toques(&[(ALTGR, true, false, 0), (b'C', true, true, 80), (ALTGR, false, true, 120), (b'C', false, false, 160)]), 0);
        // Segurou e desistiu, com ou sem a repetição do teclado.
        assert_eq!(toques(&[(ALTGR, true, false, 0), (ALTGR, false, true, TOQUE + 1)]), 0);
        assert_eq!(toques(&[(ALTGR, true, false, 0), (ALTGR, true, true, 300), (ALTGR, true, true, 330), (ALTGR, false, true, 900)]), 0);
        // A repetição depois da letra não faz a tecla parecer sozinha.
        assert_eq!(toques(&[(ALTGR, true, false, 0), (b'C', true, true, 50), (b'C', false, true, 90), (ALTGR, true, true, 100), (ALTGR, false, true, 150)]), 0);
        // Uma subida que veio sem a descida, e outra tecla que não é a escolhida.
        assert_eq!(toques(&[(ALTGR, false, true, 10), (CTRL_DIREITO, true, false, 20), (CTRL_DIREITO, false, false, 60)]), 0);
        // Com Shift ou Win já apertados é outra coisa.
        let (t, _) = tocar(None, ALTGR, ALTGR, true, false, false, 0);
        assert!(!tocar(t, ALTGR, ALTGR, false, true, false, 50).1);
        // O Windows não a viu descer: o toque foi no outro computador.
        assert_eq!(toques(&[(ALTGR, true, false, 0), (ALTGR, false, false, 90)]), 0);
    }
    #[test]
    fn o_toque_so_com_a_voz_ligada() {
        let mut a = Atalhos::default();
        for ligada in [false, true] {
            let t = tabela(&a, Modo::Soltas, ligada);
            assert_eq!(t.toque, ligada.then_some(ALT_DIREITO));
            // O Windows não aceita um Alt sozinho como atalho: nem se pede.
            assert!(t.sem_win.iter().chain(&t.com_win).chain(&t.imprimir).all(|x| x.1 != DITAR_TOQUE && !x.0.toque()));
        }
        // Uma combinação comum segue o caminho das outras.
        for c in [Combo { ctrl: true, shift: true, ..Combo::sozinha(b'D') }, Combo::win(b'H')] {
            a.fixos[Fixo::DitarToque as usize] = Some(c);
            let tem = |t: Tabela| t.toque.is_none() && t.sem_win.iter().chain(&t.com_win).any(|x| *x == (c, DITAR_TOQUE));
            assert!(tem(tabela(&a, Modo::Soltas, true)) && !tem(tabela(&a, Modo::Soltas, false)));
        }
    }
    #[test]
    fn falar_so_com_a_voz_ligada() {
        let mut a = Atalhos::default();
        let c = a.fixos[Fixo::Ditar as usize].unwrap();
        for ligada in [false, true] {
            let t = tabela(&a, Modo::Soltas, ligada);
            assert_eq!(t.ditar, ligada.then_some(c));
            // O Windows nunca fica com ele: só o gancho vê a tecla subir.
            assert!(t.sem_win.iter().chain(&t.com_win).all(|x| x.0 != c));
        }
        // Win + H, que no Windows abre o ditado dele, ou uma seta do encaixe.
        a.fixos[Fixo::Ditar as usize] = Some(Combo::win(0x25));
        let t = tabela(&a, Modo::Soltas, true);
        assert!(t.com_win.iter().all(|x| x.0 != Combo::win(0x25)));
    }
}
