//! O programa de verdade: uma janela oculta que ouve a barra, a faixa, que nasce ao falar e morre ao acabar, e a ordem das coisas entre o
//! microfone, o motor e o teclado.
//! `unsafe` aqui: mensagens e janelas do Windows, sempre na linha da tela, que é a única que toca em `Central`.
use crate::{
    canal::{Pedido, Resposta},
    estado::{destino, prazo, volume, Destino, Estado, Fase, TOQUE},
    microfone::{Microfone, Som, HZ},
    mundo::{Mundo, Windows},
    servidor::{Noticia, Servidor},
    tela,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    sync::{Arc, Mutex},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
};
use winshell::{
    atalhos::{self, Atalhos, Combo, Fixo},
    lugares::{self, Tela},
    ui::*,
    voz::{
        recado::{self, ALTERNAR, COMECAR, DESISTIR, OI, TERMINAR},
        Voz,
    },
};

/// Há novidades na caixa.
const CHEGOU: u32 = WM_APP + 0x40;
const ATUALIZAR: u32 = WM_APP + 0x41;

// Relógios. Todos tocam uma vez só e se armam de novo se precisarem.
/// As teclas continuam mesmo apertadas?
const VIGIA: usize = 1;
/// O motor já devia ter respondido.
const PRAZO: usize = 3;
const DIGITAR: usize = 4;
const RECADO: usize = 5;

/// O número de cada um diz de qual motor ou microfone é: as notícias de um que já foi trocado não valem.
enum Item {
    Motor(u32, Noticia),
    Microfone(u32, Ouvido),
}
enum Ouvido {
    Nivel(f32),
    /// O microfone entregou tudo e o motor já sabe.
    Acabou,
    Mudo(String),
}
/// O som de um ditado, para mandar a outro motor se este cair. O microfone dele ainda escreve aqui até o fim do rabo.
type Gravado = Arc<Mutex<Vec<f32>>>;
/// Em segundos.
fn dura(g: &Gravado) -> f64 {
    g.lock().map_or(0, |s| s.len()) as f64 / HZ as f64
}
#[derive(Default)]
struct Caixa {
    itens: Mutex<Vec<Item>>,
}
impl Caixa {
    fn por(&self, h: isize, i: Item) {
        if let Ok(mut v) = self.itens.lock() {
            v.push(i);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), CHEGOU, WPARAM(0), LPARAM(0));
        }
    }
}

pub struct Central {
    pub e: RefCell<Estado>,
    mundo: Box<dyn Mundo>,
    h: HWND,
    /// Teste: fora da tela, sem microfone, sem motor e sem digitar.
    ensaio: bool,
    painel: Cell<Option<Punho>>,
    nascendo: Cell<bool>,
    recorte: Cell<RECT>,
    voz: RefCell<Voz>,
    combo: Cell<Option<Combo>>,
    /// As de falar sem segurar.
    toque: Cell<Option<Combo>>,
    /// O Esc é nosso agora.
    esc: Cell<bool>,
    caixa: Arc<Caixa>,
    servidor: RefCell<Option<Servidor>>,
    vez: Cell<u32>,
    /// O motor em uso já disse que abriu.
    aberto: Cell<bool>,
    microfone: RefCell<Option<Microfone>>,
    qual: Cell<u32>,
    /// O ditado em andamento.
    som: RefCell<Gravado>,
    /// Os terminados e ainda sem texto, do mais antigo para o mais novo.
    pendentes: RefCell<VecDeque<Gravado>>,
    /// Já foram mandados de novo uma vez.
    refeito: Cell<bool>,
    /// O que falta digitar e quantas vezes ainda tentar.
    texto: RefCell<String>,
    tentativas: Cell<u32>,
    /// O que dizer depois de o texto entrar.
    depois: RefCell<Option<String>>,
}
thread_local!(static CENTRAL: RefCell<Option<Rc<Central>>> = const { RefCell::new(None) });
fn atual() -> Option<Rc<Central>> {
    CENTRAL.with(|c| c.try_borrow().ok()?.clone())
}

impl Central {
    fn em_um(mundo: Box<dyn Mundo>, h: HWND, ensaio: bool) -> Rc<Central> {
        Rc::new(Central {
            e: Default::default(),
            mundo,
            h,
            ensaio,
            painel: Cell::new(None),
            nascendo: Cell::new(false),
            recorte: Cell::new(RECT::default()),
            voz: Default::default(),
            combo: Cell::new(None),
            toque: Cell::new(None),
            esc: Cell::new(false),
            caixa: Default::default(),
            servidor: Default::default(),
            vez: Cell::new(0),
            aberto: Cell::new(false),
            microfone: Default::default(),
            qual: Cell::new(0),
            som: Default::default(),
            pendentes: Default::default(),
            refeito: Cell::new(false),
            texto: Default::default(),
            tentativas: Cell::new(0),
            depois: Default::default(),
        })
    }
    /// `None` se o estado estiver em uso, o que só acontece se o Windows nos chamar no meio de um quadro.
    pub fn com<R>(&self, f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
        let mut e = self.e.try_borrow_mut().ok()?;
        e.agora = e.passou();
        Some(f(&mut e))
    }
    fn fase(&self) -> Fase {
        self.com(|e| e.vale()).unwrap_or_default()
    }
    fn postar(&self, m: u32) {
        unsafe {
            let _ = PostMessageW(Some(self.h), m, WPARAM(0), LPARAM(0));
        }
    }
    fn em(&self, relogio: usize, ms: u32) {
        self.mundo.relogio(self.h, relogio, Some(ms));
    }
    fn parar(&self, relogio: usize) {
        self.mundo.relogio(self.h, relogio, None);
    }
    fn reler(&self) {
        *self.voz.borrow_mut() = Voz::ler();
        let a = Atalhos::ler();
        self.combo.set(a.fixos[Fixo::Ditar as usize]);
        self.toque.set(a.fixos[Fixo::DitarToque as usize]);
    }

    // O motor -------------------------------------------------------------------------------------------------------------
    /// Abre o motor se ele não estiver aberto, e dá a ele os ditados que o anterior deixou sem resposta. `false`: não abriu.
    fn motor(&self, so_processador: bool) -> bool {
        if self.servidor.borrow_mut().as_mut().is_some_and(|s| s.vivo()) {
            return true;
        }
        self.vez.set(self.vez.get().wrapping_add(1));
        self.aberto.set(false);
        let (vez, caixa, h) = (self.vez.get(), self.caixa.clone(), self.h.0 as isize);
        let s = self.mundo.motor(so_processador, Box::new(move |n| caixa.por(h, Item::Motor(vez, n))));
        *self.servidor.borrow_mut() = s;
        for som in &*self.pendentes.borrow() {
            self.mandar(som);
            self.pedir(Pedido::Terminar);
        }
        self.marcar_prazo();
        self.servidor.borrow().is_some()
    }
    fn mandar(&self, som: &Gravado) {
        self.pedir(Pedido::Comecar);
        self.pedir(Pedido::Audio(som.lock().map(|s| s.clone()).unwrap_or_default()));
    }
    fn pedir(&self, p: Pedido) {
        if let Some(s) = &*self.servidor.borrow() {
            s.pedir(p);
        }
    }
    /// Quanto o motor ainda tem para responder, contado de agora.
    fn marcar_prazo(&self) {
        let p = self.pendentes.borrow();
        if p.is_empty() {
            return self.parar(PRAZO);
        }
        self.em(PRAZO, prazo(self.aberto.get(), p.iter().map(dura).sum(), self.refeito.get()));
    }
    /// O motor se foi com um ditado no meio: outro recomeça do som guardado. `caiu`: parou de responder ou quebrou, e não saiu por conta
    /// própria depois de um tempo sem uso; o novo usa só o processador.
    fn trocar(self: &Rc<Self>, caiu: bool) {
        if let Some(mut s) = self.servidor.take() {
            s.matar();
        }
        self.parar(PRAZO);
        let falando = self.fase() == Fase::Ouvindo;
        if !falando && self.pendentes.borrow().is_empty() {
            return;
        }
        if caiu {
            self.mundo.placa_falhou();
        }
        if caiu && self.refeito.replace(true) || !self.motor(caiu) {
            self.pendentes.borrow_mut().clear();
            self.fechar_som();
            return self.recado(t!("Voice typing stopped working. Try again; if it happens again, remove the voice model in Settings and download it once more."));
        }
        if falando {
            self.mandar(&self.som.borrow());
            // O microfone ainda manda para o canal do motor antigo: abre de novo, agora para o novo.
            self.ouvir();
        }
    }

    // O ditado ------------------------------------------------------------------------------------------------------------
    fn ouvir(&self) {
        let Some(tx) = self.servidor.borrow().as_ref().map(Servidor::canal) else { return };
        let qual = self.qual.get().wrapping_add(1);
        self.qual.set(qual);
        let (caixa, h, som) = (self.caixa.clone(), self.h.0 as isize, self.som.borrow().clone());
        let conta = move |o| caixa.por(h, Item::Microfone(qual, o));
        let mut junto: Vec<f32> = vec![];
        let entrega = move |s| match s {
            Som::Pedaco(v) => {
                junto.extend_from_slice(&v);
                if let Ok(mut s) = som.lock() {
                    s.extend_from_slice(&v);
                }
                let _ = tx.send(Pedido::Audio(v));
                // A cada 60 ms: a faixa acompanha a voz sem redesenhar à toa.
                if junto.len() >= 960 {
                    conta(Ouvido::Nivel(volume(&junto)));
                    junto.clear();
                }
            }
            // Direto para o motor: o texto não espera a tela.
            Som::Acabou => {
                let _ = tx.send(Pedido::Terminar);
                conta(Ouvido::Acabou);
            }
            Som::Falhou(t) => conta(Ouvido::Mudo(t)),
        };
        let m = self.mundo.microfone(self.voz.borrow().microfone.clone(), Box::new(entrega));
        *self.microfone.borrow_mut() = Some(m);
    }
    fn fechar_som(&self) {
        self.microfone.take();
        // O que ele ainda tinha na fila não conta mais.
        self.qual.set(self.qual.get().wrapping_add(1));
        self.parar(VIGIA);
    }
    /// Um toque: começa, ou acaba o que estiver ouvindo, tenha ele começado como for.
    fn alternar(self: &Rc<Self>) {
        if self.fase() == Fase::Ouvindo {
            self.terminar();
        } else {
            self.comecar(true);
        }
    }
    /// `solto`: sem ninguém segurando nada.
    fn comecar(self: &Rc<Self>, solto: bool) {
        if self.microfone.borrow().is_some() {
            if self.fase() == Fase::Ouvindo {
                return;
            }
            // As teclas desceram de novo antes do fim do rabo: o de antes acaba aqui.
            self.fechar_som();
            self.pedir(Pedido::Terminar);
        }
        if !self.mundo.pronto(&self.voz.borrow()) {
            return self.recado(t!("The voice model isn't on this PC yet. Get it in Settings, Voice typing."));
        }
        if !self.motor(false) {
            return self.recado(t!("Voice typing didn't open"));
        }
        self.parar(RECADO);
        self.depois.take();
        self.refeito.set(false);
        self.som.take();
        self.pedir(Pedido::Comecar);
        self.ouvir();
        let tecla = solto.then(|| self.toque.get().map(Combo::nome).unwrap_or_default());
        self.com(|e| e.comecar(tecla));
        self.em(VIGIA, 150);
        self.atualizar();
    }
    fn terminar(self: &Rc<Self>) {
        if self.fase() != Fase::Ouvindo {
            return;
        }
        self.parar(VIGIA);
        let solto = self.com(|e| e.maos_livres()) == Some(true);
        if self.com(Estado::terminar) != Some(true) {
            if solto {
                // Dois toques seguidos: você mudou de ideia.
                return self.desistir();
            }
            self.fechar_som();
            self.pedir(Pedido::Desistir);
            return self.recado(t!("Hold the keys while you speak"));
        }
        if let Some(m) = &*self.microfone.borrow() {
            m.acabar();
        }
        self.pendurar();
        self.atualizar();
    }
    /// O ditado em andamento acabou de ser dito: falta o texto dele.
    fn pendurar(&self) {
        self.pendentes.borrow_mut().push_back(self.som.take());
        self.marcar_prazo();
    }
    fn desistir(self: &Rc<Self>) {
        if self.fase() != Fase::Ouvindo {
            return;
        }
        self.fechar_som();
        self.pedir(Pedido::Desistir);
        self.com(Estado::fechar);
        self.atualizar();
    }
    /// A barra pode perder a subida das teclas, como quando a tela é trancada; e quem não segura nada pode esquecer o microfone aberto.
    fn vigiar(self: &Rc<Self>) {
        if self.fase() != Fase::Ouvindo {
            return;
        }
        let solto = self.com(|e| e.maos_livres()) == Some(true);
        let presa = solto || self.combo.get().is_none_or(|c| self.mundo.segurando(c));
        if !presa || self.com(|e| e.esquecido()) == Some(true) {
            self.terminar();
        } else {
            self.em(VIGIA, if solto { 1000 } else { 150 });
        }
    }
    fn recado(self: &Rc<Self>, t: &str) {
        // O aviso toma o lugar da faixa: sem ela, o microfone não fica aberto. O rabo de um ditado que já acabou fecha sozinho.
        if self.fase() == Fase::Ouvindo {
            self.fechar_som();
        }
        self.depois.take();
        let s = self.com(|e| {
            e.recado(t);
            e.prazo()
        });
        self.em(RECADO, (s.unwrap_or(3.0) * 1000.0) as u32);
        self.atualizar();
    }
    /// O microfone não abriu, ou foi desligado no meio.
    fn mudo(self: &Rc<Self>, t: String) {
        let ouvindo = self.fase() == Fase::Ouvindo;
        self.fechar_som();
        if ouvindo && dura(&self.som.borrow()) >= TOQUE {
            // O que já se ouviu vale: acaba como se as teclas tivessem subido, e o aviso vem depois do texto.
            self.pedir(Pedido::Terminar);
            self.com(Estado::cortar);
            self.pendurar();
            *self.depois.borrow_mut() = Some(t);
            return;
        }
        self.pedir(Pedido::Desistir);
        if !ouvindo {
            // As teclas já tinham subido e o texto dele era esperado.
            self.pendentes.borrow_mut().pop_back();
            self.marcar_prazo();
        }
        self.recado(&t);
    }
    fn receber(self: &Rc<Self>) {
        let v = self.caixa.itens.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        let mostra_lingua = self.voz.borrow().linguas().len() > 1;
        for i in v {
            match i {
                Item::Microfone(qual, _) if qual != self.qual.get() => {}
                Item::Microfone(_, Ouvido::Nivel(n)) => {
                    self.com(|e| (e.ouve, e.nivel) = (true, if e.fase == Fase::Ouvindo { n } else { 0.0 }));
                }
                Item::Microfone(_, Ouvido::Acabou) => self.fechar_som(),
                Item::Microfone(_, Ouvido::Mudo(t)) => self.mudo(t),
                Item::Motor(vez, _) if vez != self.vez.get() => {}
                Item::Motor(_, Noticia::Chegou(r)) => match r {
                    Resposta::Pronto => {
                        self.aberto.set(true);
                        self.marcar_prazo();
                    }
                    Resposta::Previa(l, t) => {
                        self.com(|e| e.ouvir(mostra_lingua.then_some(l), t));
                    }
                    Resposta::Texto(_, t) => self.chegou(t),
                    Resposta::Falhou(t) => {
                        self.fechar_som();
                        self.pendentes.borrow_mut().clear();
                        self.parar(PRAZO);
                        self.servidor.take();
                        self.recado(&t);
                    }
                    Resposta::Saindo => self.trocar(false),
                },
                Item::Motor(_, Noticia::Saiu) => self.trocar(true),
            }
        }
        self.atualizar();
    }
    fn chegou(self: &Rc<Self>, t: String) {
        self.pendentes.borrow_mut().pop_front();
        self.marcar_prazo();
        let escrevendo = self.fase() == Fase::Escrevendo;
        if t.is_empty() {
            if escrevendo && self.pendentes.borrow().is_empty() {
                let depois = self.depois.take();
                self.recado(depois.as_deref().unwrap_or(t!("Didn't hear anything")));
            }
            return;
        }
        if escrevendo {
            self.com(|e| e.texto = t.clone());
        }
        // O espaço no fim deixa pronto para a próxima frase.
        self.texto.borrow_mut().push_str(&format!("{t} "));
        self.tentativas.set(500);
        self.digitar();
    }
    /// Espera as teclas do atalho subirem e escreve.
    fn digitar(self: &Rc<Self>) {
        if self.texto.borrow().is_empty() {
            return;
        }
        let falta = self.fase() == Fase::Ouvindo || !self.pendentes.borrow().is_empty();
        let n = self.tentativas.get();
        let d = destino(falta, self.mundo.livre(), self.mundo.tem_onde(), n);
        let escreveu = d == Destino::Escrever && self.mundo.escrever(&self.texto.borrow());
        if d == Destino::Esperar || falta && !escreveu {
            // Enquanto você fala não há pressa, e a espera não conta.
            self.tentativas.set(if falta { n } else { n - 1 });
            return self.em(DIGITAR, if falta { 100 } else { 20 });
        }
        let t = self.texto.take();
        if !escreveu {
            let copiou = self.mundo.copiar(t.trim_end());
            return self.recado(if copiou { t!("There was nowhere to type, so the text was copied") } else { t!("There was nowhere to type, and the text couldn't be copied") });
        }
        if self.fase() == Fase::Escrevendo && !falta {
            if let Some(t) = self.depois.take() {
                return self.recado(&t);
            }
            self.com(Estado::fechar);
            self.atualizar();
        }
    }

    // A faixa -------------------------------------------------------------------------------------------------------------
    /// A janela segue o estado.
    pub fn atualizar(self: &Rc<Self>) {
        let Some((aberto, solto)) = self.com(|e| (e.aberto(), e.maos_livres())) else { return self.postar(ATUALIZAR) };
        self.tomar_esc(solto);
        if self.nascendo.get() {
            return self.postar(ATUALIZAR);
        }
        match (aberto, self.painel.get().filter(Punho::existe)) {
            (true, None) => self.nascer(),
            (true, Some(p)) => p.redesenhar(),
            (false, Some(p)) => {
                self.painel.set(None);
                p.mostrar(false);
                p.fechar();
            }
            (false, None) => {}
        }
    }
    /// Segurando as teclas, quem vê o Esc é a barra. Com as mãos livres ela não sabe que estamos ouvindo: o Windows nos entrega o Esc, e
    /// só enquanto a faixa ouve.
    fn tomar_esc(&self, sim: bool) {
        if !self.ensaio && self.esc.replace(sim) != sim {
            self.mundo.esc(self.h, sim);
        }
    }
    /// No pé do monitor principal, acima da barra do Windows ou da Dock.
    fn nascer(self: &Rc<Self>) {
        let mut t = Tela::principal();
        let livre = area_livre(&t);
        if self.ensaio {
            t.r.left -= 12000;
            t.r.right -= 12000;
        }
        let r = lugar(t.tamanho(), livre);
        self.recorte.set(RECT::default());
        self.nascendo.set(true);
        let p = self.mundo.janela(
            Opcoes { classe: "WinshellVozFaixa", titulo: t!("Voice typing"), l: r.l, a: r.a, tipo: Tipo::Flutuante { foco: false }, encerra: false, oculta: true, ..Default::default() },
            Faixa(self.clone()),
        );
        self.nascendo.set(false);
        let Ok(p) = p else {
            // Sem ela ninguém vê que o microfone está aberto.
            if self.fase() == Fase::Ouvindo {
                self.fechar_som();
                self.pedir(Pedido::Desistir);
            }
            self.com(Estado::soltar);
            return self.tomar_esc(false);
        };
        self.painel.set(Some(p));
        lugares::por(p, t.na_tela(r), t.dpi, unsafe { GetDpiForWindow(p.h) });
        lugares::mostrar_em_cima(p.h, true);
    }
    fn mensagem(self: &Rc<Self>, m: u32, w: usize) -> Option<isize> {
        // No meio de um quadro o estado está em uso: a mensagem volta para a fila.
        if (WM_APP..WM_APP + 0x100).contains(&m) && self.e.try_borrow_mut().is_err() {
            self.postar(m);
            return Some(0);
        }
        match m {
            COMECAR => self.comecar(false),
            ALTERNAR => self.alternar(),
            // Pela fila, que espera o quadro em andamento.
            WM_HOTKEY => self.postar(DESISTIR),
            TERMINAR => self.terminar(),
            DESISTIR => self.desistir(),
            OI => {}
            CHEGOU => self.receber(),
            ATUALIZAR => self.atualizar(),
            _ if m == recado::aviso() || m == atalhos::aviso() => {
                let antes = self.voz.borrow().clone();
                self.reler();
                let agora = self.voz.borrow().clone();
                if !agora.ligado {
                    unsafe {
                        let _ = DestroyWindow(self.h);
                    }
                } else if agora != antes && self.fase() != Fase::Ouvindo && self.pendentes.borrow().is_empty() {
                    // O próximo ditado abre o motor com as escolhas novas.
                    self.vez.set(self.vez.get().wrapping_add(1));
                    self.servidor.take();
                }
            }
            WM_TIMER => {
                self.parar(w);
                match w {
                    VIGIA => self.vigiar(),
                    PRAZO => self.trocar(true),
                    DIGITAR => self.digitar(),
                    RECADO => {
                        if matches!(self.fase(), Fase::Recado(_)) {
                            self.com(Estado::fechar);
                            self.atualizar();
                        }
                    }
                    _ => {}
                }
            }
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(self.h);
            },
            WM_DESTROY => unsafe {
                self.fechar_som();
                self.servidor.take();
                if let Some(p) = self.painel.take() {
                    let _ = DestroyWindow(p.h);
                }
                PostQuitMessage(0);
            },
            _ => return None,
        }
        Some(0)
    }
}
/// Até onde vai, em pixels lógicos, a parte de baixo do monitor que as barras não ocupam.
fn area_livre(t: &Tela) -> f32 {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let ok = unsafe { GetMonitorInfoW(HMONITOR(t.monitor as _), &mut i) }.as_bool();
    if ok && i.rcWork.bottom > i.rcMonitor.top {
        (i.rcWork.bottom - i.rcMonitor.top) as f32 / t.escala()
    } else {
        t.tamanho().1
    }
}
/// Perto do pé, sempre cabendo.
fn lugar((l, a): (f32, f32), livre: f32) -> Ret {
    let pl = (tela::LARGURA + 2.0 * tela::FOLGA).min(l - 16.0);
    let pa = tela::ALTURA + 2.0 * tela::FOLGA;
    ret((l - pl) / 2.0, (livre.min(a) - pa - 12.0).max(8.0), pl, pa)
}

pub struct Faixa(Rc<Central>);
impl App for Faixa {
    fn quadro(&mut self, q: &mut Quadro) {
        let c = self.0.clone();
        let Ok(mut e) = c.e.try_borrow_mut() else {
            q.animar();
            return;
        };
        e.agora = e.passou();
        if !e.aberto() {
            return;
        }
        let r = q.area.recuar(tela::FOLGA);
        match tela::faixa(q, &e, r) {
            Some(area) => {
                // Só a faixa existe para o mouse: o que está em volta continua clicável.
                let r = lugares::caber(area.recuar(-tela::FOLGA + 1.0), q.punho.escala());
                if c.recorte.replace(r) != r {
                    q.depois("recortar", move |p| lugares::recortar(p, r));
                }
            }
            None => {
                e.soltar();
                let c = c.clone();
                q.depois("atualizar", move |_| c.atualizar());
            }
        }
    }
}

unsafe extern "system" fn ouvir(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = atual().filter(|c| c.h == h).and_then(|c| c.mensagem(m, w.0)) {
        return LRESULT(r);
    }
    DefWindowProcW(h, m, w, l)
}
pub fn nova(classe: PCWSTR, ensaio: bool) -> Result<Rc<Central>> {
    let inst = winshell::tela::iniciar()?;
    let h = unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ouvir), hInstance: inst, lpszClassName: classe, ..Default::default() });
        CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, classe, w!("winshell"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?
    };
    let c = Central::em_um(Box::new(Windows), h, ensaio);
    CENTRAL.with(|x| *x.borrow_mut() = Some(c.clone()));
    Ok(c)
}
pub fn acabar() {
    CENTRAL.with(|x| x.borrow_mut().take());
}

pub fn correr(args: &[String]) -> Result<()> {
    let tem = |s: &str| args.iter().any(|a| a == s);
    let pedido = if tem("--sair") {
        WM_CLOSE
    } else if tem("--comecar") {
        COMECAR
    } else if tem("--tocar") {
        ALTERNAR
    } else {
        OI
    };
    if recado::mandar(pedido) || tem("--sair") || winshell::tela::reabrir_sem_administrador() {
        return Ok(());
    }
    // A barra pode nos pedir outra vez antes de a primeira ter janela: a segunda entrega o pedido e sai.
    let nome = if cfg!(debug_assertions) { w!("Local\\winshell-voz-teste") } else { w!("Local\\winshell-voz") };
    let Some(_unico) = winshell::tela::unico(nome, || recado::mandar(pedido)) else { return Ok(()) };
    let c = nova(recado::VOZ, false)?;
    c.reler();
    if !c.voz.borrow().ligado {
        return Ok(());
    }
    // As teclas já estavam apertadas quando a barra precisou nos abrir.
    if tem("--comecar") {
        c.comecar(false);
    } else if tem("--tocar") {
        c.alternar();
    }
    laco();
    acabar();
    Ok(())
}

#[cfg(test)]
#[path = "provas.rs"]
mod provas;
#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn cabe_sempre() {
        for ((l, a), livre) in [((1920.0, 1080.0), 1080.0), ((1920.0, 1080.0), 1032.0), ((1280.0, 720.0), 650.0), ((640.0, 400.0), 400.0)] {
            let r = lugar((l, a), livre);
            assert!(r.x >= 8.0 && r.y >= 8.0 && r.direita() <= l - 8.0 && r.base() <= livre, "{l} {a}: {r:?}");
        }
    }
}
