//! A barra de verdade: uma janela oculta que ouve o Windows e as janelas que você vê. Aqui se decide quando a barra aparece,
//! quando um painel nasce ou morre e o que fazer com cada aviso. Nada é consultado de tempos em tempos, fora o relógio.
//! `unsafe` aqui: mensagens e janelas do Windows, sempre na linha da tela, que é a única que toca em `Central`.
mod avisos;
mod barra;
mod decisoes;
mod doca;
mod encaixe;
#[cfg(debug_assertions)]
pub mod ensaio;
use winshell::lugares;
mod previas;
mod rolagem;
mod visao;
use crate::{
    acao,
    estado::{Estado, Painel},
    motor::{
        apps, bandeja,
        correio::CHEGOU,
        janelas::{self, Rastreador},
        nativa,
        sistema::{self, CLASSE},
        teclado, tempo,
        vigia::{self, Vigia},
    },
};
use decisoes::{Cuidado, Recolher};
use lugares::{Tela, APPBAR};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Power::*, SystemServices::*, Threading::GetCurrentProcessId},
        UI::{Controls::WM_MOUSELEAVE, HiDpi::GetDpiForSystem, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};
use winshell::{
    atalhos::Fixo,
    copias::recado,
    tela,
    ui::{self, Aparencia, Opcoes, Punho, Quadro, Ret, Tipo},
    voz,
};

/// A tecla Windows ou outro `winshell.exe` pedindo o menu. O número é o da barra antiga: uma versão sabe falar com a outra.
const MENU: u32 = WM_APP + 1;
/// Uma janela nossa perdeu o teclado: `l` diz qual.
const FECHAR: u32 = WM_APP + 2;
const ATUALIZAR: u32 = WM_APP + 3;
const LUGAR: u32 = WM_APP + 6;
/// O mouse saiu da barra.
const SAIU: u32 = WM_APP + 7;

// Relógios. Todos tocam uma vez só; o do minuto se arma de novo.
const MINUTO: usize = 1;
const PEDIR: usize = 2;
const JANELAS: usize = 3;
const RECOLHER: usize = 4;
const CHEIA: usize = 5;
const NATIVA: usize = 6;
const LIMPAR: usize = 7;
const SOLTAR: usize = 8;
/// Os ícones foram pedidos mesmo à nossa bandeja?
const CONFERIR: usize = 9;
/// O espaço da barra continua reservado?
const RESERVA: usize = 10;
/// O histórico de cópias saiu: é hora de reabri-lo?
const COPIAS: usize = 11;
const RECOLHER_DOCA: usize = 12;
/// O Windows tirou do lugar as janelas que acabamos de devolver?
const DEVOLVER: usize = 13;
/// Você está arrastando uma janela solta: só toca enquanto o botão está apertado.
const ENCAIXE: usize = 14;
/// O programa de voz saiu, ou você mudou algo nele.
const VOZ: usize = 15;
/// Devolve a prioridade à bandeja depois da inicialização da barra de tarefas do Skydive.
const RETOMAR_BANDEJA: usize = 16;
/// Depois de um aviso de energia: quantas vezes olhar a bateria de novo, e de quanto em quanto.
const ENERGIA: usize = 17;
const OLHADAS: u8 = 4;
const OLHAR_DE_NOVO: u32 = 2500;
/// Quantas vezes insistir quando a do Explorer não sai da frente.
const INSISTIR: u8 = 20;

/// Como o programa foi aberto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modo {
    Normal,
    /// Ao lado da barra do Windows, sem mexer nela.
    AoLado,
    /// Teste com roteiro: janelas fora da tela, sem teclado, sem bandeja e sem mexer em nada.
    Ensaio,
}

pub struct Central {
    pub e: Rc<RefCell<Estado>>,
    h: HWND,
    modo: Modo,
    tela: Cell<Tela>,
    barra: Cell<Option<Punho>>,
    painel: Cell<Option<Punho>>,
    previas: Cell<Option<Punho>>,
    borda: Cell<HWND>,
    /// Só no jeito macOS.
    doca: Cell<Option<Punho>>,
    borda_baixo: Cell<HWND>,
    reservado_doca: Cell<Option<RECT>>,
    visao: Cell<Option<Punho>>,
    bandeja: Cell<HWND>,
    cedida: Cell<bool>,
    skydive: Cell<u32>,
    rastro: RefCell<Rastreador>,
    vigia: RefCell<Vigia>,
    /// Escala que cada janela nossa acha que tem.
    escalas: RefCell<HashMap<isize, u32>>,
    /// Quem estava com o teclado antes de nós.
    antes: Cell<isize>,
    /// O topo da tela está reservado para a barra.
    reservado: Cell<Option<RECT>>,
    /// Quantas vezes seguidas o Windows ficou sem reservar.
    sem_reserva: Cell<u8>,
    /// Quantas vezes ainda olhar a bateria depois do último aviso de energia.
    olhadas: Cell<u8>,
    /// Uma janela está nascendo: nada de criar outra.
    nascendo: Cell<bool>,
    /// Quando o painel, ou a barra, pediu o teclado pela última vez.
    abriu: Cell<f64>,
    /// Relógios já armados que não devem recomeçar.
    armados: Cell<u32>,
    /// Programas com ícone na bandeja, já vigiados.
    donos: RefCell<Vec<u32>>,
    /// Quando os ícones foram pedidos pela última vez e quantas tentativas seguidas falharam.
    pedido: Cell<Option<Instant>>,
    tentativas: Cell<u8>,
    rolar: RefCell<Option<rolagem::Faixa>>,
    encaixe: RefCell<Option<encaixe::Encaixe>>,
    /// As que saíram da arrumação: a janela, o lugar de antes e o que ela ocupava arrumada.
    devolvidas: RefCell<Vec<rolagem::Devolvida>>,
    /// O histórico de cópias e a voz, que são outros programas.
    copias_aberto: Cell<decisoes::Aberto>,
    voz_aberta: Cell<decisoes::Aberto>,
    /// Quando se perguntou ao GitHub pela última versão, com ou sem resposta.
    perguntou: Cell<Option<Instant>>,
    shell: u32,
    renasceu: u32,
    aparencia: u32,
}
thread_local! {
    static CENTRAL: RefCell<Option<Rc<Central>>> = const { RefCell::new(None) };
}
fn atual() -> Option<Rc<Central>> {
    CENTRAL.with(|c| c.try_borrow().ok()?.clone())
}

// O que as ações pedem ------------------------------------------------------------------------------------------------------
/// Você mandou sair: o histórico vai junto. Com `--sair`, de uma atualização, ele continua guardando.
pub fn sair() {
    if let Some(c) = atual() {
        recado::mandar(recado::COPIAS, WM_CLOSE, 0, 0);
        voz::recado::mandar(WM_CLOSE);
        c.postar(WM_CLOSE, 0, 0);
    }
}
pub fn preparar_abertura(alvo: &str) {
    if bandeja::abre_skydive(alvo) {
        if let Some(c) = atual() {
            c.ceder_bandeja();
        }
    }
}
pub fn devolver_teclado() {
    if let Some(c) = atual() {
        c.devolver_teclado();
    }
}
pub fn copias() {
    if let Some(c) = atual() {
        c.copias();
    }
}
pub fn faixa(f: Fixo) {
    if let Some(c) = atual() {
        c.faixa(f);
    }
}
/// `false`: as roláveis estão desligadas.
pub fn ir_area(i: usize) -> bool {
    atual().is_some_and(|c| c.ir_area(i))
}
/// O clique vai na posição do mouse: é lá que o programa abre o menu dele.
pub fn clicar_icone(dono: isize, id: u32, direito: bool) {
    if let Some(c) = atual() {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        c.com(|e| {
            if let Some(i) = e.bandeja.icones.iter().position(|x| (x.dono, x.id) == (dono, id)) {
                e.bandeja.clicar(i, direito, p);
            }
        });
    }
}

fn nossa(h: HWND) -> bool {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut p));
        p == GetCurrentProcessId()
    }
}
/// Nossa ou do histórico de cópias, que é outro programa.
fn frente_da_casa() -> bool {
    let f = unsafe { GetForegroundWindow() };
    nossa(f) || recado::e_do_historico(f)
}
fn frente_nossa() -> bool {
    nossa(unsafe { GetForegroundWindow() })
}

impl Central {
    fn novo(h: HWND, modo: Modo, amostra: bool) -> Rc<Central> {
        let mut e = Estado::novo(modo != Modo::Ensaio, amostra);
        e.ao_lado = modo == Modo::AoLado;
        let tela = Tela::principal();
        (e.monitor, e.escala) = (tela.tamanho(), tela.escala());
        let m = |n: PCWSTR| unsafe { RegisterWindowMessageW(n) };
        Rc::new(Central {
            e: Rc::new(RefCell::new(e)),
            h,
            modo,
            tela: Cell::new(tela),
            barra: Cell::new(None),
            painel: Cell::new(None),
            previas: Cell::new(None),
            borda: Cell::default(),
            doca: Cell::new(None),
            borda_baixo: Cell::default(),
            reservado_doca: Cell::new(None),
            visao: Cell::new(None),
            bandeja: Cell::default(),
            cedida: Cell::new(false),
            skydive: Cell::new(0),
            rastro: RefCell::default(),
            vigia: RefCell::default(),
            escalas: RefCell::default(),
            antes: Cell::new(0),
            reservado: Cell::new(None),
            sem_reserva: Cell::new(0),
            olhadas: Cell::new(0),
            nascendo: Cell::new(false),
            abriu: Cell::new(0.0),
            armados: Cell::new(0),
            donos: RefCell::default(),
            pedido: Cell::new(None),
            tentativas: Cell::new(0),
            rolar: RefCell::default(),
            encaixe: RefCell::default(),
            devolvidas: RefCell::default(),
            copias_aberto: Cell::default(),
            voz_aberta: Cell::default(),
            perguntou: Cell::new(None),
            shell: m(w!("SHELLHOOK")),
            renasceu: m(w!("TaskbarCreated")),
            aparencia: m(w!("winshell.aparencia")),
        })
    }
    /// `None` se o estado estiver em uso, o que só acontece se o Windows nos chamar no meio de um quadro.
    fn com<R>(&self, f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
        let mut e = self.e.try_borrow_mut().ok()?;
        e.agora = e.passou();
        Some(f(&mut e))
    }
    fn postar(&self, m: u32, w: usize, l: isize) {
        unsafe {
            let _ = PostMessageW(Some(self.h), m, WPARAM(w), LPARAM(l));
        }
    }
    /// (Re)começa a contar.
    fn em(&self, relogio: usize, ms: u32) {
        unsafe {
            SetTimer(Some(self.h), relogio, ms, None);
        }
    }
    /// Junta uma rajada de avisos em uma vez só, sem deixar que ela adie a resposta para sempre.
    fn juntar(&self, relogio: usize, ms: u32) {
        let b = 1 << relogio;
        if self.armados.get() & b == 0 {
            self.armados.set(self.armados.get() | b);
            self.em(relogio, ms);
        }
    }
    /// As janelas mudaram: relê já, mesmo com uma releitura sem pressa marcada.
    fn reler_logo(&self) {
        self.armados.set(self.armados.get() | 1 << JANELAS);
        self.em(JANELAS, 60);
    }
    /// A barra do Windows, o teclado e a bandeja são nossos.
    fn manda(&self) -> bool {
        self.modo == Modo::Normal
    }
    fn janelas(&self) -> impl Iterator<Item = Punho> {
        [self.barra.get(), self.painel.get(), self.previas.get(), self.doca.get(), self.visao.get()].into_iter().flatten()
    }
    fn redesenhar(&self) {
        for p in self.janelas() {
            p.redesenhar();
        }
    }
    pub fn escala(&self) -> f32 {
        self.tela.get().escala()
    }
    /// Onde a janela começa no monitor, em pixels lógicos.
    fn origem(&self, p: Punho) -> (f32, f32) {
        self.tela.get().origem(p.lugar())
    }
    fn soube(&self, p: Punho, w: usize) {
        if let Ok(mut s) = self.escalas.try_borrow_mut() {
            s.insert(p.h.0 as isize, (w & 0xFFFF) as u32);
        }
    }
    fn por(&self, p: Punho, r: RECT) {
        let sabe = self.escalas.borrow().get(&(p.h.0 as isize)).copied().unwrap_or_else(|| unsafe { GetDpiForSystem() });
        lugares::por(p, r, self.tela.get().dpi, sabe);
    }
    /// Fim de um quadro: o que foi pedido acontece com o estado livre.
    fn terminar(&self, q: &mut Quadro, e: &mut Estado) {
        for a in std::mem::take(&mut e.acoes) {
            let s = self.e.clone();
            q.depois(a.nome(), move |p| acao::executar(&s, a, p));
        }
        if std::mem::take(&mut e.mudou) {
            q.depois("atualizar", |_| {
                if let Some(c) = atual() {
                    c.atualizar();
                }
            });
        }
    }
    /// O mesmo, para o que foi decidido fora de um quadro.
    fn cumprir(self: &Rc<Self>) {
        let l = self
            .com(|e| {
                e.mudou = false;
                std::mem::take(&mut e.acoes)
            })
            .unwrap_or_default();
        let p = self.barra.get().unwrap_or(Punho { h: self.h });
        for a in l {
            acao::executar(&self.e, a, p);
        }
        self.atualizar();
    }

    // Janelas ----------------------------------------------------------------------------------------------------------------
    fn abrir(self: &Rc<Self>, classe: &'static str, titulo: &'static str, foco: bool, app: impl ui::App) -> Option<Punho> {
        self.nascendo.set(true);
        let p = ui::abrir(
            Opcoes {
                classe,
                titulo,
                l: 400.0,
                a: 100.0,
                tipo: Tipo::Flutuante { foco: foco && self.modo != Modo::Ensaio },
                encerra: false,
                oculta: true,
                ..Default::default()
            },
            app,
        );
        self.nascendo.set(false);
        p.ok()
    }
    /// Faz as janelas seguirem o estado: o painel e as prévias nascem, mudam de lugar ou vão embora.
    fn atualizar(self: &Rc<Self>) {
        if self.nascendo.get() {
            self.postar(ATUALIZAR, 0, 0);
            return;
        }
        let Some((painel, previa, ver, sem_foco)) = self.com(|e| {
            (e.painel.clone(), e.previa.aberta && !e.fechando && e.painel.is_none(), e.visivel && !e.cheia, std::mem::take(&mut e.quer_teclado))
        }) else {
            self.postar(ATUALIZAR, 0, 0);
            return;
        };
        let mut fechou = false;
        match (&painel, self.painel.get().filter(Punho::existe)) {
            (Some(p), None) => {
                self.lembrar_frente();
                match self.abrir("WinshellPainel", titulo(p), true, barra::Painel::novo(self.clone())) {
                    Some(j) => {
                        self.painel.set(Some(j));
                        lugares::mostrar_em_cima(j.h, true);
                        self.pedir_teclado(j);
                        // Os ganchos não contam o que é nosso: se havia um programa em tela cheia, a barra volta com o painel.
                        self.ver_tela_cheia();
                    }
                    None => {
                        self.com(|e| e.soltar_painel());
                        fechou = true;
                    }
                }
            }
            (Some(p), Some(j)) => {
                j.titulo(titulo(p));
                // Aberto de novo enquanto sumia: a janela é a mesma, mas o teclado já tinha ido embora dela.
                if sem_foco {
                    self.lembrar_frente();
                    self.pedir_teclado(j);
                }
            }
            (None, Some(j)) => {
                if unsafe { GetForegroundWindow() } == j.h {
                    self.devolver_teclado();
                }
                self.painel.set(None);
                self.escalas.borrow_mut().remove(&(j.h.0 as isize));
                j.mostrar(false);
                j.fechar();
                fechou = true;
            }
            _ => {}
        }
        match (previa, self.previas.get().filter(Punho::existe)) {
            (true, None) => {
                self.com(|e| e.sem_previa.clear());
                self.previas.set(self.abrir("WinshellPrevias", t!("Preview"), false, previas::Previas::nova(self.clone())));
                if let Some(j) = self.previas.get() {
                    lugares::mostrar_em_cima(j.h, true);
                }
            }
            (true, Some(j)) => {
                if !j.visivel() {
                    self.com(|e| e.sem_previa.clear());
                    lugares::mostrar_em_cima(j.h, true);
                }
            }
            // Fica viva um pouco: quem passeia pela barra abre várias seguidas.
            (false, Some(j)) => {
                if j.visivel() {
                    self.esconder(j);
                    self.em(SOLTAR, 4000);
                    fechou = true;
                }
            }
            _ => {}
        }
        self.janela_da_visao();
        if ver {
            self.mostrar_barra();
        }
        if fechou {
            self.em(RECOLHER, 500);
            self.em(RECOLHER_DOCA, 600);
        }
        self.redesenhar();
    }
    /// Some na hora e esquece onde estava o mouse: escondida, a janela não recebe mais o aviso de que ele saiu.
    fn esconder(&self, p: Punho) {
        p.mostrar(false);
        unsafe {
            SendMessageW(p.h, WM_MOUSELEAVE, None, None);
        }
    }
    fn mostrar_barra(&self) {
        if self.com(|e| e.cheia) == Some(true) {
            return;
        }
        if let Some(b) = self.barra.get() {
            if !b.visivel() {
                lugares::mostrar_em_cima(b.h, true);
            }
            b.redesenhar();
        }
        self.por_borda();
    }
    /// A faixa que chama a barra só existe com ela recolhida: com a barra à mostra, o topo da tela é dos botões.
    fn por_borda(&self) {
        let ver = self.com(|e| e.ap.barra_esconde && !e.visivel && !e.cheia).unwrap_or(false);
        let r = self.tela.get().r;
        self.por_faixa(self.borda.get(), RECT { bottom: r.top + 2, ..r }, ver);
    }
    fn por_faixa(&self, b: HWND, r: RECT, ver: bool) {
        if b.is_invalid() {
            return;
        }
        unsafe {
            let _ = SetWindowPos(
                b,
                Some(HWND_TOPMOST),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | if ver { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
            );
        }
    }
    /// Quem a traz por um motivo passageiro não precisa se lembrar de a esconder: a conta para isso já começa.
    fn trazer_barra(&self) {
        self.com(|e| e.visivel = true);
        self.mostrar_barra();
        self.em(RECOLHER, 1200);
    }

    /// Põe tudo no lugar conforme o monitor e a escolha de esconder. Chamado quando algo disso muda.
    fn lugar(&self) {
        let mut t = Tela::principal();
        match self.modo {
            Modo::Ensaio => {
                t.r.left -= 12000;
                t.r.right -= 12000;
            }
            Modo::Normal | Modo::AoLado => {}
        }
        let mudou = self.tela.replace(t) != t;
        let Some(b) = self.barra.get() else { return };
        let Some((esconde, alto)) = self.com(|e| {
            e.monitor = t.tamanho();
            if e.escala != t.escala() {
                e.escala = t.escala();
                e.icones.clear();
            }
            if mudou {
                decisoes::outra_tela(e);
            }
            if !e.ap.barra_esconde {
                e.visivel = true;
            }
            (e.ap.barra_esconde, e.barra.altura as f32)
        }) else {
            self.postar(LUGAR, 0, 0);
            return;
        };
        let r = t.na_tela(lugares::no_topo(t.tamanho(), alto));
        self.por(b, r);
        if self.manda() {
            // Só pede de novo se mudou: cada pedido faz o Windows avisar as outras barras.
            if !esconde {
                if self.reservado.replace(Some(r)) != Some(r) {
                    bandeja::com_a_do_explorer(self.bandeja.get(), || lugares::reservar(b.h, r, lugares::Lado::Topo));
                }
                self.em(RESERVA, 700);
            } else if self.reservado.take().is_some() {
                lugares::liberar(b.h);
            }
        }
        if self.com(|e| e.visivel && !e.cheia) == Some(true) {
            self.mostrar_barra();
        }
        self.por_borda();
        self.lugar_da_doca();
        self.redesenhar();
        self.vista_mudou();
    }
    /// Recolhe só quando nada nosso está em uso e o ponteiro saiu.
    fn talvez_recolher(&self) {
        self.largar_teclado(false);
        let usando = self.arrastando() || self.com(|e| e.dock).is_some_and(|d| self.ponteiro_em(d));
        match self.com(|e| decisoes::recolher_barra(e, usando)) {
            Some(Recolher::Nao) => {}
            None | Some(Recolher::Depois) => self.em(RECOLHER, 500),
            Some(Recolher::Ja) => {
                self.com(|e| {
                    e.visivel = false;
                    e.previa = Default::default();
                });
                self.por_borda();
                self.redesenhar();
            }
        }
    }
    fn arrastando(&self) -> bool {
        let c = unsafe { GetCapture() };
        !c.is_invalid() && self.janelas().any(|p| p.h == c)
    }
    fn ponteiro_em(&self, dock: Ret) -> bool {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        let t = self.tela.get();
        let r = t.na_tela(dock);
        p.x >= r.left && p.x < r.right && p.y >= t.r.top && p.y < r.bottom
    }
    fn ver_tela_cheia(&self) {
        if self.modo == Modo::Ensaio {
            return;
        }
        let c = janelas::tela_cheia(windows::Win32::Graphics::Gdi::HMONITOR(self.tela.get().monitor as _));
        if self.com(|e| {
            let m = e.cheia != c;
            e.cheia = c;
            if m {
                e.previa = Default::default();
            }
            m
        }) != Some(true)
        {
            return;
        }
        if c {
            for p in self.janelas().filter(|p| Some(*p) != self.painel.get() && Some(*p) != self.visao.get()) {
                if p.visivel() {
                    self.esconder(p);
                }
            }
        } else if self.com(|e| e.visivel) == Some(true) {
            self.trazer_barra();
        }
        if !c {
            self.arrumar();
        }
        self.doca_na_tela_cheia();
        self.por_borda();
    }

    // Teclado ----------------------------------------------------------------------------------------------------------------
    fn lembrar_frente(&self) {
        let f = janelas::da_frente();
        if !frente_da_casa() {
            self.antes.set(f);
        }
    }
    fn pedir_teclado(&self, p: Punho) {
        self.abriu.set(self.com(|e| e.agora).unwrap_or(0.0));
        if self.modo != Modo::Ensaio {
            janelas::por_na_frente(p.h);
        }
    }
    /// O Windows só avisa que o teclado foi embora a quem chegou a recebê-lo. `trocou`: você foi para outro programa.
    fn largar_teclado(&self, trocou: bool) {
        let desde = self.abriu.get();
        if self.modo != Modo::Ensaio && !frente_nossa() && self.com(|e| decisoes::largar_teclado(e, desde, trocou)) == Some(true) {
            self.redesenhar();
        }
    }
    /// Só devolve o que é nosso: se outro programa já veio para a frente, ele fica.
    fn devolver_teclado(&self) {
        self.com(|e| e.teclado = false);
        let a = HWND(self.antes.get() as _);
        unsafe {
            if self.modo != Modo::Ensaio && frente_nossa() && !nossa(a) && IsWindowVisible(a).as_bool() && !IsIconic(a).as_bool() {
                let _ = SetForegroundWindow(a);
            }
        }
    }
    /// O histórico de cópias é outro programa: a barra o abre, e o reabre se ele cair. Se cair três vezes seguidas, desiste e o ícone avisa.
    fn cuidar_copias(&self) {
        if !self.manda() {
            return;
        }
        let atende = recado::mandar(recado::COPIAS, recado::OI, 0, 0);
        // Se ele caiu com o painel aberto, ninguém vai dizer que fechou.
        if !atende && self.com(|e| std::mem::take(&mut e.copias.aberto)) == Some(true) {
            self.redesenhar();
        }
        match decisoes::cuidar(&self.copias_aberto, atende, Instant::now()) {
            Cuidado::Nada => {}
            Cuidado::Abrir => self.abrir_historico("--ligar"),
            Cuidado::Desistir => {
                self.com(|e| e.copias.parado = true);
                self.redesenhar();
            }
        }
    }
    /// O programa de voz também é outro, e só existe com a voz ligada nos Ajustes.
    fn cuidar_voz(&self) {
        if !self.manda() {
            return;
        }
        // Desligada, ele mesmo sai ao receber o aviso.
        let atende = !voz::Voz::ler().pronto() || voz::recado::mandar(voz::recado::OI);
        if decisoes::cuidar(&self.voz_aberta, atende, Instant::now()) == Cuidado::Abrir {
            self.abrir_voz("--ligar");
        }
    }
    fn abrir_voz(&self, como: &str) {
        if let Some(p) = apps::nosso(voz::recado::PROGRAMA) {
            let _ = std::process::Command::new(p).arg(como).spawn();
        }
    }
    fn abrir_historico(&self, como: &str) {
        if let Some(p) = apps::nosso(recado::PROGRAMA) {
            unsafe {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
            let _ = std::process::Command::new(p).arg(como).spawn();
        }
    }
    /// Abre ou fecha o painel do que você copiou.
    fn copias(&self) {
        if self.modo == Modo::Ensaio {
            return;
        }
        self.lembrar_frente();
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        if !recado::mandar(recado::COPIAS, recado::ALTERNAR, 0, self.antes.get()) {
            self.copias_aberto.set(decisoes::Aberto::agora());
            self.abrir_historico("--abrir");
        }
    }
    /// Só uma janela da lista: a área de trabalho, fechada assim, pediria para desligar o PC.
    fn fechar_da_frente(self: &Rc<Self>) {
        if frente_nossa() {
            self.com(decisoes::fechar_o_nosso);
            return self.cumprir();
        }
        if frente_da_casa() {
            return self.copias();
        }
        let f = janelas::da_frente();
        if self.com(|e| e.janelas.iter().any(|j| j.h == f)) == Some(true) {
            janelas::fechar(f);
        }
    }
    fn abrir_nosso(&self, exe: &str) {
        if let Some(p) = apps::nosso(exe) {
            apps::abrir(&p, None, false);
        }
    }
    /// Win sozinha, Win+número e os atalhos escolhidos nos Ajustes.
    fn tecla(self: &Rc<Self>, w: usize) {
        match w {
            teclado::ARQUIVOS => {
                let a = apps::arquivos();
                self.com(|e| e.abrir_app(&a, false));
            }
            teclado::FECHAR => return self.fechar_da_frente(),
            teclado::RAPIDO | teclado::AVISOS => {
                self.lembrar_frente();
                self.com(|e| e.alternar_painel(if w == teclado::RAPIDO { Painel::Rapido } else { Painel::Relogio }));
            }
            teclado::COPIAS => return self.copias(),
            teclado::DITAR => {
                if !voz::recado::mandar(voz::recado::COMECAR) {
                    self.voz_aberta.set(decisoes::Aberto::agora());
                    self.abrir_voz("--comecar");
                }
                return;
            }
            teclado::DITAR_TOQUE => {
                if !voz::recado::mandar(voz::recado::ALTERNAR) {
                    self.voz_aberta.set(decisoes::Aberto::agora());
                    self.abrir_voz("--tocar");
                }
                return;
            }
            teclado::DITOU | teclado::DITAR_NAO => {
                voz::recado::mandar(if w == teclado::DITOU { voz::recado::TERMINAR } else { voz::recado::DESISTIR });
                return;
            }
            teclado::TODAS => return self.alternar_visao(),
            teclado::BANDEJA if self.com(|e| !e.icones_da_bandeja().1.is_empty()) == Some(true) => {
                self.com(|e| e.alternar_painel(Painel::Bandeja));
            }
            teclado::BARRA | teclado::BANDEJA => {
                let ja = self.com(|e| std::mem::replace(&mut e.teclado, true)) == Some(true);
                if ja {
                    self.devolver_teclado();
                } else if let Some(b) = self.barra.get() {
                    self.lembrar_frente();
                    self.com(|e| {
                        e.fechar_painel();
                        (e.por_teclas, e.cheia) = (true, false);
                    });
                    self.trazer_barra();
                    self.pedir_teclado(b);
                }
            }
            teclado::AJUSTES => self.abrir_nosso("winshell-ajustes.exe"),
            teclado::TAREFAS => self.abrir_nosso("winshell-tarefas.exe"),
            teclado::NOTAS => self.abrir_nosso("winshell-notas.exe"),
            teclado::CAPTURAR | teclado::CAPTURAR_TELA | teclado::GRAVAR => {
                // Sem fechar nada antes: um menu ou painel aberto também pode ser capturado.
                if let Some(p) = apps::nosso("winshell-captura.exe") {
                    let como = match w {
                        teclado::CAPTURAR => "area",
                        teclado::CAPTURAR_TELA => "tela",
                        _ => "gravar",
                    };
                    apps::abrir(&p, Some(como), false);
                }
                return;
            }
            n if (teclado::ROLAR..teclado::ROLAR + Fixo::TODOS.len() - Fixo::GERAIS).contains(&n) => {
                self.faixa(Fixo::TODOS[n - teclado::ROLAR + Fixo::GERAIS]);
                return;
            }
            n if (teclado::AREA + 1..=teclado::AREA + 9).contains(&n) => {
                self.ir_area(n - teclado::AREA - 1);
                return;
            }
            n if (teclado::LEVA + 1..=teclado::LEVA + 9).contains(&n) => {
                self.levar_ate(n - teclado::LEVA - 1);
                return;
            }
            teclado::NADA => return,
            teclado::VAZIA => return self.ir_vazia(),
            n if (teclado::ENCAIXA..teclado::ENCAIXA + 12).contains(&n) => return self.encaixar(n - teclado::ENCAIXA),
            n if n >= teclado::MEU => {
                if let Some(m) = winshell::atalhos::Atalhos::ler().meus.get(n - teclado::MEU) {
                    apps::abrir(&m.alvo, None, false);
                    self.com(|e| e.contar_uso(&m.alvo));
                }
            }
            n if (teclado::OUTRA + 1..=teclado::OUTRA + 9).contains(&n) => {
                self.com(|e| {
                    if let Some(a) = e.vagas.get(n - teclado::OUTRA - 1).map(|v| v.app.clone()) {
                        e.abrir_app(&a, false);
                    }
                });
            }
            n if (teclado::PROGRAMA + 1..=teclado::PROGRAMA + 9).contains(&n) => {
                self.com(|e| {
                    if let Some(c) = e.vagas.get(n - teclado::PROGRAMA - 1).map(|v| v.app.chave.clone()) {
                        e.acionar(&c);
                    }
                });
            }
            _ => {
                if self.com(|e| {
                    e.alternar_painel(Painel::Iniciar);
                    e.fechando
                }) == Some(true)
                {
                    self.devolver_teclado();
                }
            }
        }
        self.cumprir();
    }
}
fn titulo(p: &Painel) -> &'static str {
    match p {
        Painel::Iniciar => t!("Launcher"),
        Painel::Rapido => t!("Quick panel"),
        Painel::Relogio => t!("Calendar and notifications"),
        Painel::Bandeja => t!("Hidden icons"),
        Painel::Excesso => t!("More programs"),
        Painel::Programa(_) => t!("Program options"),
        Painel::Barra => t!("Bar options"),
        Painel::Sistema => t!("System"),
        Painel::Uso => t!("Computer usage"),
    }
}

unsafe extern "system" fn ouvir(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = atual().filter(|c| c.h == h).and_then(|c| c.mensagem(m, w.0, l.0)) {
        return LRESULT(r);
    }
    DefWindowProcW(h, m, w, l)
}
/// Faixa invisível no topo da tela: encostar nela traz a barra. A do pé da tela traz o Dock.
unsafe extern "system" fn borda(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_MOUSEMOVE {
        if let Some(c) = atual() {
            if h == c.borda_baixo.get() {
                c.trazer_doca();
            } else {
                c.trazer_barra();
            }
        }
        return LRESULT(0);
    }
    DefWindowProcW(h, m, w, l)
}

fn janela_crua(inst: HINSTANCE, classe: PCWSTR, f: WNDPROC, ex: WINDOW_EX_STYLE) -> Result<HWND> {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: f,
            hInstance: inst,
            lpszClassName: classe,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        CreateWindowExW(ex | WS_EX_TOOLWINDOW, classe, w!("winshell"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)
    }
}

/// O programa de verdade. Só chega aqui sem `--roteiro`.
pub fn correr(args: &[String]) -> Result<()> {
    unsafe {
        let inst = tela::iniciar()?;
        let tem = |s: &str| args.iter().any(|a| a == s);
        if let Ok(h) = FindWindowW(CLASSE, None) {
            let _ = PostMessageW(Some(h), if tem("--sair") { WM_CLOSE } else { MENU }, WPARAM(0), LPARAM(0));
            return Ok(());
        }
        if tem("--sair") || tela::reabrir_sem_administrador() {
            return Ok(());
        }
        // Ao entrar na conta, a barra do Windows precisa nascer antes da nossa bandeja.
        for _ in 0..200 {
            if nativa::barra().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let h = janela_crua(inst, CLASSE, Some(ouvir), WS_EX_NOACTIVATE)?;
        let modo = if tem("--ao-lado") { Modo::AoLado } else { Modo::Normal };
        let c = Central::novo(h, modo, false);
        CENTRAL.with(|x| *x.borrow_mut() = Some(c.clone()));
        let b = janela_crua(inst, w!("WinshellBorda"), Some(borda), WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED)?;
        let _ = SetLayeredWindowAttributes(b, COLORREF(0), 1, LWA_ALPHA);
        c.borda.set(b);
        let b = janela_crua(inst, w!("WinshellBorda"), Some(borda), WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED)?;
        let _ = SetLayeredWindowAttributes(b, COLORREF(0), 1, LWA_ALPHA);
        c.borda_baixo.set(b);
        c.bandeja.set(bandeja::criar(h)?);
        let _ = RegisterShellHookWindow(h);
        bandeja::manter_na_frente(c.bandeja.get());
        nascer(&c)?;
        if modo == Modo::Normal {
            // Se este programa acabar de qualquer jeito, o guarda devolve a barra do Windows.
            nativa::chamar_guarda();
            nativa::esconder();
            teclado::vigiar(h, MENU);
            c.cuidar_copias();
            c.cuidar_voz();
            // Esconder a barra do Windows mexe na ordem das janelas; os ícones só são pedidos depois que ela assenta.
            c.em(PEDIR, 1500);
        }
        viver(&c);
        c.vigia.borrow_mut().ligar(h);
        c.ligar_rolagem();
        c.da_frente();
        c.seguir_parede();
        if tem("--menu") {
            c.tecla(teclado::MENU);
        }
        ui::laco();
        if c.manda() {
            nativa::devolver();
        }
        CENTRAL.with(|x| x.borrow_mut().take());
        Ok(())
    }
}
/// Exercita a API que precisa da barra do Explorer. Só numa sessão de teste, com o Explorer ativo.
#[cfg(all(test, debug_assertions))]
#[test]
#[ignore = "altera a ordem das bandejas por um instante"]
fn abertura_skydive() -> Result<()> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    let iniciar_barra = || unsafe {
        let lista: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        lista.HrInit()
    };
    let inst = tela::iniciar()?;
    iniciar_barra()?;
    let h = janela_crua(inst, w!("WinshellTesteBandeja"), Some(ouvir), WS_EX_NOACTIVATE)?;
    let c = Central::novo(h, Modo::Ensaio, false);
    CENTRAL.with(|x| *x.borrow_mut() = Some(c.clone()));
    let b = bandeja::criar(h)?;
    c.bandeja.set(b);
    bandeja::manter_na_frente(b);
    assert!(bandeja::na_frente(b));
    preparar_abertura(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App");
    assert!(bandeja::na_frente(b));
    preparar_abertura(r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!Skydive");
    c.guardar_lugar();
    bandeja::com_a_do_explorer(b, || {});
    assert!(!bandeja::na_frente(b));
    iniciar_barra()?;
    ui::medidas::passar(1800);
    assert!(bandeja::na_frente(b));
    CENTRAL.with(|x| x.borrow_mut().take());
    unsafe {
        bandeja::fechar(b);
        DestroyWindow(h)?;
    }
    iniciar_barra()
}

/// A janela da barra, ainda escondida.
fn nascer(c: &Rc<Central>) -> Result<()> {
    let b = c.abrir("WinshellTopo", t!("Bar"), false, barra::Barra::nova(c.clone())).ok_or_else(Error::from_thread)?;
    c.barra.set(Some(b));
    Ok(())
}
/// A barra aparece e começa a acompanhar o PC. Comum ao programa e ao ensaio.
fn viver(c: &Rc<Central>) {
    c.com(|e| e.ligar());
    c.lugar();
    c.reler();
    c.e.borrow().correio.entregar_em(c.h);
    c.por_novidade();
    c.em(MINUTO, tempo::ate_o_minuto());
    c.em(RECOLHER, 3000);
    // Mesmo sem ver a bateria agora: logo depois de ligar o PC, ela pode ainda não ter respondido.
    for g in [&GUID_BATTERY_PERCENTAGE_REMAINING, &GUID_ACDC_POWER_SOURCE] {
        unsafe {
            let _ = RegisterPowerSettingNotification(HANDLE(c.h.0), g, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
    }
}
