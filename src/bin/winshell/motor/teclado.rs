//! A tecla Windows sozinha abre o nosso menu; com ela segurada valem os atalhos escolhidos nos Ajustes. O gancho só reage a
//! esses: nada é guardado e nada entra em outros programas. O resto segue direto para o Windows. A única coisa enviada ao
//! Windows é uma tecla sem função, para ele não abrir também o menu dele. Atalhos sem a tecla Windows não passam pelo gancho:
//! quem cuida deles é o próprio Windows, com `RegisterHotKey`. A exceção é o de falar, que vale enquanto está apertado: só o gancho vê
//! a tecla subir. Ele só existe com a voz ligada nos Ajustes.
use super::arrasto;
use std::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed},
};
use winshell::{
    atalhos::{Atalhos, Combo, Fixo, IMPRIMIR},
    copias::porteiro::MARCA,
    rolagem::{Modo, Rolagem},
    voz::Voz,
};
use windows::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static JANELA: AtomicIsize = AtomicIsize::new(0);
static AVISO: AtomicIsize = AtomicIsize::new(0);
static LINHA: AtomicU32 = AtomicU32::new(0);
const RELER: u32 = WM_APP + 1;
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
/// Era do Windows e aqui não faz sentido: some.
pub const NADA: usize = 199;
/// `ENCAIXA + i`: as teclas do encaixe do Windows, na ordem de `encaixe::tecla`.
pub const ENCAIXA: usize = 200;

/// Uma tecla nossa vale pelo código dela no Windows.
#[derive(Clone, Copy, PartialEq)]
enum Tecla {
    Win,
    Nossa(u8),
    Outra,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Acao {
    Passar,
    Engolir,
    Atalho(u8),
    Soltar { menu: bool },
}
/// O que o Windows viu desde que a tecla dele desceu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Win {
    #[default]
    Solta,
    Sozinha,
    /// Junto com outra que ele também viu.
    Usada,
    /// Só com teclas nossas, que ele não viu.
    SoNossas,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Estado {
    win: Win,
    /// Teclas nossas ainda apertadas: a repetição e a subida delas não podem vazar.
    presas: [u64; 4],
}
impl Estado {
    /// A tecla Windows serviu para pegar uma janela: soltá-la não abre o menu.
    fn com_o_mouse(&mut self) {
        if self.win == Win::Sozinha {
            self.win = Win::SoNossas;
        }
    }
    /// Outro programa, ou a tela de bloqueio, pode esconder daqui a subida da tecla Windows. Quem sabe se ela está apertada é o Windows:
    /// sem conferir, cada letra viraria um atalho até o próximo aperto dela.
    fn conferir(&mut self, win_baixa: bool) {
        if !win_baixa {
            self.win = Win::Solta;
        }
    }
    fn presa(&self, k: u8) -> bool {
        self.presas[k as usize / 64] >> (k % 64) & 1 == 1
    }
    fn prender(&mut self, k: u8, sim: bool) {
        let b = 1 << (k % 64);
        let p = &mut self.presas[k as usize / 64];
        *p = if sim { *p | b } else { *p & !b };
    }
}
fn passo(mut e: Estado, t: Tecla, desce: bool) -> (Estado, Acao) {
    let a = match (t, desce) {
        (Tecla::Win, true) => {
            if e.win == Win::Solta {
                e.win = Win::Sozinha;
            }
            Acao::Passar
        }
        (Tecla::Win, false) => match std::mem::take(&mut e.win) {
            Win::Sozinha => Acao::Soltar { menu: true },
            Win::SoNossas => Acao::Soltar { menu: false },
            _ => Acao::Passar,
        },
        (Tecla::Nossa(k), true) if e.presa(k) => Acao::Engolir,
        (Tecla::Nossa(k), true) if e.win != Win::Solta => {
            e.prender(k, true);
            if e.win == Win::Sozinha {
                e.win = Win::SoNossas;
            }
            Acao::Atalho(k)
        }
        (Tecla::Nossa(k), false) if e.presa(k) => {
            e.prender(k, false);
            Acao::Engolir
        }
        (_, true) => {
            if matches!(e.win, Win::Sozinha | Win::SoNossas) {
                e.win = Win::Usada;
            }
            Acao::Passar
        }
        _ => Acao::Passar,
    };
    (e, a)
}
/// O atalho que vale enquanto está apertado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fala {
    ativa: bool,
    /// A tecla principal desceu aqui: nada dela vaza até subir, mesmo que o ditado já tenha acabado.
    presa: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ouviu {
    avisa: Option<usize>,
    engole: bool,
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
/// `agora`: a tecla e as que a acompanham neste instante.
fn falar(mut f: Fala, c: Combo, agora: Combo, desce: bool) -> (Fala, Ouviu) {
    let k = agora.tecla;
    let (avisa, engole) = if k == c.tecla {
        match (desce, f.presa) {
            // A repetição de quem está segurando.
            (true, true) => (None, true),
            (true, false) if agora == c => {
                f = Fala { ativa: true, presa: true };
                (Some(DITAR), true)
            }
            (false, true) => {
                f.presa = false;
                (std::mem::take(&mut f.ativa).then_some(DITOU), true)
            }
            _ => (None, false),
        }
    } else if f.ativa && !desce && acompanha(c, k) {
        // Soltar o Ctrl antes também acaba. O programa precisa ver essa subida.
        f.ativa = false;
        (Some(DITOU), false)
    } else if f.ativa && desce && k == 0x1B {
        f.ativa = false;
        (Some(DITAR_NAO), true)
    } else {
        (None, false)
    };
    (f, Ouviu { avisa, engole })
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
        f => ROLAR + f as usize - Fixo::GERAIS,
    };
    let fixos = Fixo::TODOS.into_iter().filter(|f| *f != Fixo::Ditar && (rolaveis || !f.da_rolagem())).filter_map(|f| Some((a.fixos[f as usize]?, codigo(f))));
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
    Tabela { menu: a.menu, com_win, sem_win, imprimir, ditar }
}
thread_local!(static TABELA: RefCell<Tabela> = RefCell::default());
fn buscar(c: Combo) -> Option<usize> {
    TABELA.with_borrow(|t| t.com_win.iter().find(|x| x.0 == c).map(|x| x.1))
}

fn repete(c: usize) -> bool {
    let i = |f: Fixo| ROLAR + f as usize - Fixo::GERAIS;
    (i(Fixo::MaisEstreita)..=i(Fixo::MaisAlta)).contains(&c)
}

fn tecla(vk: u16, f: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: f, dwExtraInfo: MARCA, ..Default::default() } } }
}
thread_local!(static ESTADO: Cell<Estado> = const { Cell::new(Estado { win: Win::Solta, presas: [0; 4] }) });
/// Win e o botão esquerdo pegaram uma janela (veja `arrasto`).
pub fn com_o_mouse() {
    let mut e = ESTADO.get();
    e.com_o_mouse();
    ESTADO.set(e);
}
unsafe extern "system" fn gancho(c: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if c == HC_ACTION as i32 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != MARCA {
            let baixa = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
            let desce = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let combo = Combo { win: true, ctrl: baixa(VK_CONTROL), alt: baixa(VK_MENU), shift: baixa(VK_SHIFT), tecla: k.vkCode as u8 };
            if let Some(c) = TABELA.with_borrow(|t| t.ditar) {
                thread_local!(static FALA: Cell<Fala> = const { Cell::new(Fala { ativa: false, presa: false }) });
                let agora = Combo { win: baixa(VK_LWIN) || baixa(VK_RWIN), ..combo };
                let (f, o) = falar(FALA.get(), c, agora, desce);
                FALA.set(f);
                if let Some(a) = o.avisa {
                    if a == DITAR {
                        // Soltar a tecla Windows depois não abre o menu.
                        com_o_mouse();
                        if c.alt {
                            // O programa só veria o Alt descer e subir, e abriria o menu dele.
                            SendInput(&[tecla(0xE8, KEYBD_EVENT_FLAGS(0)), tecla(0xE8, KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
                        }
                    }
                    let _ = PostMessageW(Some(HWND(JANELA.load(Relaxed) as _)), AVISO.load(Relaxed) as u32, WPARAM(a), LPARAM(0));
                }
                if o.engole {
                    return LRESULT(1);
                }
            }
            let codigo = buscar(combo);
            let mut antes = ESTADO.get();
            antes.conferir(baixa(VK_LWIN) || baixa(VK_RWIN));
            // A subida também conta: alguns teclados só mandam ela.
            if k.vkCode == IMPRIMIR as u32 && antes.win == Win::Solta {
                thread_local!(static DESCEU: Cell<bool> = const { Cell::new(false) });
                if let Some(c) = TABELA.with_borrow(|t| t.imprimir.iter().find(|x| x.0 == Combo { win: false, ..combo }).map(|x| x.1)) {
                    if !DESCEU.replace(desce) {
                        let _ = PostMessageW(Some(HWND(JANELA.load(Relaxed) as _)), AVISO.load(Relaxed) as u32, WPARAM(c), LPARAM(0));
                    }
                    return LRESULT(1);
                }
            }
            let win = k.vkCode == VK_LWIN.0 as u32 || k.vkCode == VK_RWIN.0 as u32;
            // Win+L tranca a tela e a subida da tecla nunca chega aqui: um aperto novo começa do zero.
            if win && desce && !baixa(VIRTUAL_KEY(k.vkCode as u16)) {
                antes = Estado::default();
            }
            if desce {
                if win {
                    arrasto::ligar(JANELA.load(Relaxed));
                } else {
                    arrasto::largar();
                }
            }
            let t = if win {
                Tecla::Win
            } else if antes.presa(combo.tecla) || codigo.is_some() {
                Tecla::Nossa(combo.tecla)
            } else {
                Tecla::Outra
            };
            let (e, a) = passo(antes, t, desce);
            ESTADO.set(e);
            let avisar = |o: usize| {
                let _ = PostMessageW(Some(HWND(JANELA.load(Relaxed) as _)), AVISO.load(Relaxed) as u32, WPARAM(o), LPARAM(0));
            };
            match a {
                Acao::Passar => {}
                Acao::Engolir => {
                    // Segurar a tecla continua mudando o tamanho; o resto vale uma vez por aperto.
                    if let Some(c) = codigo.filter(|c| desce && repete(*c)) {
                        avisar(c);
                    }
                    return LRESULT(1);
                }
                Acao::Atalho(_) => {
                    // O programa não vê a seta, só o Alt descer e subir, e abriria o menu dele: a tecla sem função no meio evita isso.
                    if combo.alt {
                        SendInput(&[tecla(0xE8, KEYBD_EVENT_FLAGS(0)), tecla(0xE8, KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
                    }
                    if let Some(c) = codigo {
                        avisar(c);
                    }
                    return LRESULT(1);
                }
                // Você preferiu o menu do Windows.
                Acao::Soltar { menu: true } if !TABELA.with_borrow(|t| t.menu) => {}
                Acao::Soltar { menu } => {
                    // Uma tecla sem função antes de soltar faz o Windows entender "atalho" e não abrir o menu dele.
                    SendInput(
                        &[tecla(0xE8, KEYBD_EVENT_FLAGS(0)), tecla(0xE8, KEYEVENTF_KEYUP), tecla(k.vkCode as u16, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY)],
                        size_of::<INPUT>() as i32,
                    );
                    if menu {
                        avisar(MENU);
                    }
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(None, c, w, l)
}
/// Lê as escolhas e pede ao Windows os atalhos sem a tecla dele. Só esta linha usa a tabela: o gancho nunca espera ninguém.
unsafe fn armar(donos: &mut Vec<usize>) {
    for i in 0..donos.len() {
        let _ = UnregisterHotKey(None, i as i32);
    }
    let t = tabela(&Atalhos::ler(), Rolagem::ler().modo, Voz::ler().pronto());
    *donos = t.sem_win.iter().map(|x| x.1).collect();
    for (i, (c, _)) in t.sem_win.iter().enumerate() {
        let _ = RegisterHotKey(None, i as i32, c.marcas(), c.tecla as u32);
    }
    TABELA.with(|x| *x.borrow_mut() = t);
}
/// Os atalhos mudaram nos Ajustes.
pub fn reler() {
    unsafe {
        let _ = PostThreadMessageW(LINHA.load(Relaxed), RELER, WPARAM(0), LPARAM(0));
    }
}
/// Roda em thread própria para nunca atrasar o teclado, mesmo se a barra estiver ocupada.
pub fn vigiar(h: HWND, aviso: u32) {
    JANELA.store(h.0 as isize, Relaxed);
    AVISO.store(aviso as isize, Relaxed);
    std::thread::spawn(|| unsafe {
        let Ok(g) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), GetModuleHandleW(None).ok().map(|m| m.into()), 0) else { return };
        LINHA.store(GetCurrentThreadId(), Relaxed);
        let mut m = MSG::default();
        let mut donos: Vec<usize> = vec![];
        armar(&mut donos);
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            match m.message {
                RELER => armar(&mut donos),
                WM_HOTKEY => {
                    if let Some(c) = donos.get(m.wParam.0) {
                        let _ = PostMessageW(Some(HWND(JANELA.load(Relaxed) as _)), AVISO.load(Relaxed) as u32, WPARAM(*c), LPARAM(0));
                    }
                }
                _ => {}
            }
        }
        let _ = UnhookWindowsHookEx(g);
    });
}

#[cfg(test)]
mod testes {
    use super::{
        falar, passo, tabela,
        Acao::{self, *},
        Estado, Fala, Ouviu,
        Tecla::{self, *},
        AREA, ARQUIVOS, DITAR, DITAR_NAO, DITOU, LEVA, MEU, OUTRA, PROGRAMA, ROLAR,
    };
    use winshell::{
        atalhos::{Atalhos, Combo, Fixo, Meu},
        rolagem::Modo,
    };
    const E: Tecla = Nossa(10);
    const UM: Tecla = Nossa(1);
    fn rodar(l: &[(Tecla, bool)]) -> Vec<Acao> {
        let mut e = Estado::default();
        let v = l
            .iter()
            .filter_map(|(t, d)| {
                let r = passo(e, *t, *d);
                e = r.0;
                (r.1 != Passar).then_some(r.1)
            })
            .collect();
        assert_eq!(e, Estado::default());
        v
    }
    #[test]
    fn so_a_tecla_sozinha() {
        let menu = Soltar { menu: true };
        assert_eq!(rodar(&[(Win, true), (Win, false)]), [menu]);
        assert_eq!(rodar(&[(Win, true), (Win, true), (Win, true), (Win, false)]), [menu]); // repetição ao segurar
        assert!(rodar(&[(Win, true), (Outra, true), (Outra, false), (Win, false)]).is_empty());
        assert!(rodar(&[(Outra, true), (Outra, false), (E, true), (E, false)]).is_empty());
        assert_eq!(rodar(&[(Win, true), (Outra, true), (Win, false), (Outra, false), (Win, true), (Win, false)]), [menu]);
    }
    #[test]
    fn win_e_abre_uma_vez_e_nao_abre_o_menu() {
        let fim = Soltar { menu: false };
        assert_eq!(rodar(&[(Win, true), (E, true), (E, true), (E, false), (Win, false)]), [Atalho(10), Engolir, Engolir, fim]);
        assert_eq!(rodar(&[(Win, true), (E, true), (Win, false), (E, true), (E, false)]), [Atalho(10), fim, Engolir, Engolir]);
    }
    #[test]
    fn pegar_uma_janela_nao_abre_o_menu() {
        let (mut e, _) = passo(Estado::default(), Win, true);
        e.com_o_mouse();
        assert_eq!(passo(e, Win, false), (Estado::default(), Soltar { menu: false }));
        // Sem a tecla, o clique não muda nada.
        let mut e = Estado::default();
        e.com_o_mouse();
        assert_eq!(e, Estado::default());
    }
    /// O Lan Mouse, por exemplo, guarda para o outro computador as teclas soltas lá.
    #[test]
    fn a_subida_que_nao_chegou_aqui() {
        for junto in [&[][..], &[E], &[Outra]] {
            let (mut e, _) = passo(Estado::default(), Win, true);
            for t in junto {
                e = passo(passo(e, *t, true).0, *t, false).0;
            }
            // Ainda apertada: o atalho vale.
            e.conferir(true);
            assert_eq!(passo(e, UM, true).1, Atalho(1));
            // Solta sem aviso: a letra é só uma letra, e uma subida atrasada não abre o menu.
            e.conferir(false);
            assert_eq!(e, Estado::default());
            assert_eq!(passo(e, UM, true).1, Passar);
            assert_eq!(passo(e, Win, false).1, Passar);
        }
        // A tecla do atalho ainda está no dedo: a subida dela não vaza.
        let (e, _) = passo(Estado::default(), Win, true);
        let (mut e, _) = passo(e, E, true);
        e.conferir(false);
        assert_eq!(passo(e, E, false), (Estado::default(), Engolir));
    }
    #[test]
    fn numeros_seguidos_sem_soltar_a_tecla() {
        assert_eq!(
            rodar(&[(Win, true), (UM, true), (UM, false), (UM, true), (UM, false), (Win, false)]),
            [Atalho(1), Engolir, Atalho(1), Engolir, Soltar { menu: false }]
        );
    }
    /// Depois de Win+D, ou de Win+Shift, o Windows já sabe que é um atalho: a subida passa direto.
    #[test]
    fn junto_com_atalhos_do_windows() {
        assert_eq!(rodar(&[(Win, true), (Outra, true), (UM, true), (UM, false), (Outra, false), (Win, false)]), [Atalho(1), Engolir]);
        assert_eq!(rodar(&[(Win, true), (E, true), (E, false), (Outra, true), (Outra, false), (Win, false)]), [Atalho(10), Engolir]);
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
        assert_eq!((acha(Combo::win(b'I')), acha(Combo::win(b'1'))), (Some(super::AJUSTES), Some(PROGRAMA + 1)));
        assert_eq!(t.sem_win, [(sem, MEU + 1)]);
        a.numeros = false;
        a.fixos[0] = None;
        // Soltas: onze nossos, as doze teclas do encaixe e o Win+Z, que some.
        for m in [Modo::Soltas, Modo::Mac] {
            let t = tabela(&a, m, false);
            assert_eq!(t.com_win.len(), 11 + 13);
            assert_eq!(t.imprimir, [(Combo { win: false, ..Combo::win(super::IMPRIMIR) }, super::CAPTURAR)]);
            assert_eq!(t.com_win.iter().filter(|x| matches!(x.1, super::CAPTURAR | super::CAPTURAR_TELA)).count(), 2);
            let acha = |c: Combo| t.com_win.iter().find(|x| x.0 == c).map(|x| x.1);
            assert_eq!(acha(Combo::win(0x25)), Some(super::ENCAIXA));
            assert_eq!(acha(Combo { alt: true, ..Combo::win(0x28) }), Some(super::ENCAIXA + 7));
            // As áreas da barra ainda são as do Windows.
            assert_eq!(acha(Combo { ctrl: true, ..Combo::win(0x25) }), None);
            assert!(t.com_win.iter().any(|x| x.1 == super::TODAS));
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
            assert_eq!(acha(Combo::win(0x25)), Some(super::NADA));
            assert_eq!(acha(Combo { alt: true, ..Combo::win(0x25) }), acha(Combo { shift: true, ..Combo::win(0x25) }));
            // O que você escolheu vem antes.
            assert_eq!(acha(Combo::win(b'Z')), Some(MEU));
        }
        let t = tabela(&a, Modo::Rolar, false);
        let acha = |c: Combo| t.com_win.iter().find(|x| x.0 == c).map(|x| x.1);
        assert_eq!((acha(Combo::win(0x25)), acha(Combo::win(b'2')), acha(Combo { shift: true, ..Combo::win(b'2') })), (Some(ROLAR + 1), Some(AREA + 2), Some(LEVA + 2)));
        assert_eq!(acha(Combo { ctrl: true, ..Combo::win(b'2') }), None);
        let larga = acha(Combo { ctrl: true, ..Combo::win(0x27) }).unwrap();
        assert!(super::repete(larga) && !super::repete(ROLAR + 1) && !super::repete(super::FECHAR));
        a.numeros = true;
        let t = tabela(&a, Modo::Rolar, false);
        let todas: std::collections::HashSet<_> = t.com_win.iter().map(|x| x.0).collect();
        assert_eq!(todas.len(), t.com_win.len(), "combinação repetida");
        assert!(t.com_win.contains(&(Combo { ctrl: true, ..Combo::win(b'2') }, PROGRAMA + 2)));
    }
    /// Ctrl + Espaço, como a barra vê: a tecla, se desce, e se o Ctrl está apertado nesse instante.
    fn ditado(l: &[(u8, bool, bool)]) -> (Vec<usize>, Vec<bool>) {
        let c = Combo { win: false, ctrl: true, ..Combo::win(0x20) };
        let mut f = Fala::default();
        let v: Vec<Ouviu> = l
            .iter()
            .map(|(k, desce, ctrl)| {
                let r = falar(f, c, Combo { ctrl: *ctrl, tecla: *k, ..c }, *desce);
                f = r.0;
                r.1
            })
            .collect();
        assert_eq!(f, Fala::default(), "ficou algo preso");
        (v.iter().filter_map(|o| o.avisa).collect(), v.iter().map(|o| o.engole).collect())
    }
    const CTRL: u8 = 0xA2;
    const ESPACO: u8 = 0x20;
    #[test]
    fn segurar_para_falar() {
        // A repetição não vaza nem começa de novo.
        let (a, e) = ditado(&[(CTRL, true, false), (ESPACO, true, true), (ESPACO, true, true), (ESPACO, false, true), (CTRL, false, true)]);
        assert_eq!((a, e), (vec![DITAR, DITOU], vec![false, true, true, true, false]));
        // Soltar o Ctrl primeiro: o espaço que ainda está apertado não escreve nada.
        let (a, e) = ditado(&[(ESPACO, true, true), (CTRL, false, true), (ESPACO, true, false), (ESPACO, false, false)]);
        assert_eq!((a, e), (vec![DITAR, DITOU], vec![true, false, true, true]));
        // Esc joga fora, e soltar depois não avisa de novo.
        let (a, _) = ditado(&[(ESPACO, true, true), (0x1B, true, true), (ESPACO, false, true)]);
        assert_eq!(a, [DITAR, DITAR_NAO]);
    }
    #[test]
    fn o_espaco_comum_e_so_um_espaco() {
        let (a, e) = ditado(&[(ESPACO, true, false), (ESPACO, false, false), (CTRL, true, false), (b'C', true, true), (b'C', false, true), (CTRL, false, true), (0x1B, true, false)]);
        assert!(a.is_empty() && e.iter().all(|x| !x));
        // Com outra tecla junto é outra combinação.
        let c = Combo { win: false, ctrl: true, ..Combo::win(ESPACO) };
        assert_eq!(falar(Fala::default(), c, Combo { shift: true, ..c }, true).1, Ouviu { avisa: None, engole: false });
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
