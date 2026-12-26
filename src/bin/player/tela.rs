//! A janela: o que está tocando, o que chega das outras linhas e a ordem em que tudo aparece. Sem `unsafe`.
use crate::{
    controle::{self, Controle, Tecla as TeclaMidia},
    ficha::{self, Ficha},
    fila::{self, Fila, Tipo as Genero},
    janela,
    legenda::{self, Fala},
    lembranca::{Item, Lembranca},
    mkv,
    motor::{self, Aviso, Corrente, Motivo, Motor},
    prefs::{Prefs, Repetir},
    previa::Previa,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::*,
        Arc,
    },
    time::Instant,
};
use winshell::ui::*;

pub const PRETO: Cor = Cor::hex(0x010000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    /// Nada escolhido: a tela inicial.
    Vazio,
    Abrindo,
    Pronto,
    Acabou,
    Falhou(Motivo),
}
/// O que as outras linhas mandam. O número diz de qual abertura é: o que sobrou de um arquivo anterior não vale.
pub enum Chega {
    Arquivo(u64, windows::core::Result<Corrente>),
    /// `true`: ainda falta abrir o atual, porque pediram uma pasta ou vários arquivos.
    Fila(u64, Fila, bool),
    Ficha(u64, Box<Ficha>),
    Soltas(u64, Vec<(String, Vec<Fala>)>),
    Trilhas(u64, Vec<mkv::Trilha>),
    Falas(u64, usize, Vec<Fala>),
    Pedidos(Vec<PathBuf>),
    Legenda(Option<(String, Vec<Fala>)>),
    Recentes(Vec<Item>),
    Mini(PathBuf, Option<Pixels>),
}
pub struct Legenda {
    pub nome: String,
    pub lingua: String,
    pub falas: Vec<Fala>,
    /// A trilha de dentro do arquivo, quando é de lá.
    pub trilha: Option<usize>,
}
/// Um aviso curto sobre a tela, para o que se faz pelo teclado.
pub struct Eco {
    pub icone: &'static str,
    pub texto: String,
    pub barra: Option<f32>,
    pub em: f64,
}
pub struct Player {
    pub motor: Option<Motor>,
    toca: windows::core::Result<()>,
    pub estado: Estado,
    pub fila: Fila,
    pub genero: Genero,
    /// A abertura atual. Quem trabalha para uma antiga olha aqui e para.
    vez: Arc<AtomicU64>,
    pub tx: Sender<Chega>,
    rx: Receiver<Chega>,
    pedidos: Vec<PathBuf>,
    comecou: bool,
    pub teste: bool,
    /// Vários arquivos abertos de uma vez chegam um por um.
    juntando: Option<(Instant, Vec<PathBuf>)>,

    pub ficha: Ficha,
    pub capa: Option<Imagem>,
    pub fundo_antes: Cor,
    pub prefs: Prefs,
    pub lembra: Lembranca,
    pub velocidade: f64,
    pub encher: bool,
    pub por_cima: bool,
    pub cheia: bool,
    /// Toca assim que estiver pronto, neste lugar.
    comeca_em: Option<f64>,
    pub quer_tocar: bool,

    pub legendas: Vec<Legenda>,
    pub legenda: Option<usize>,
    pub atraso: f64,
    pub previa: Option<Previa>,
    pub mini: Option<Imagem>,

    pub recentes: Option<Vec<Item>>,
    pub minis: HashMap<PathBuf, Option<Imagem>>,

    pub arrasta: Option<f64>,
    pub rato: Option<(f32, f32)>,
    pub mexeu: f64,
    pub sobre: bool,
    pub movendo: bool,
    pub ver_fila: bool,
    pub resta: bool,
    pub menu: Option<Menu<crate::acoes::Acao>>,
    pub eco: Option<Eco>,
    /// Texto, o que oferecer e até quando.
    pub recado: Option<(String, Option<(&'static str, crate::acoes::Acao)>, f64)>,

    controle: Rc<RefCell<Option<Controle>>>,
    teclas: Receiver<TeclaMidia>,
    manda_teclas: Option<Sender<TeclaMidia>>,
    /// O que o Windows já sabe: tocando e quando foi dito.
    dito: Option<(bool, f64)>,
    acordado: bool,
    titulo: String,
}

pub fn horas(s: f64) -> String {
    let s = s.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

impl Player {
    pub fn novo(pedidos: Vec<PathBuf>, toca: windows::core::Result<()>, teste: bool) -> Player {
        let (tx, rx) = channel();
        let (manda, teclas) = channel();
        Player {
            motor: None,
            toca,
            estado: if pedidos.is_empty() { Estado::Vazio } else { Estado::Abrindo },
            fila: Fila::default(),
            genero: Genero::Video,
            vez: Arc::default(),
            tx,
            rx,
            pedidos,
            comecou: false,
            teste,
            juntando: None,
            ficha: Ficha::default(),
            capa: None,
            fundo_antes: PRETO,
            prefs: Prefs::ler(),
            lembra: Lembranca::ler(),
            velocidade: 1.0,
            encher: false,
            por_cima: false,
            cheia: false,
            comeca_em: None,
            quer_tocar: true,
            legendas: vec![],
            legenda: None,
            atraso: 0.0,
            previa: None,
            mini: None,
            recentes: None,
            minis: HashMap::new(),
            arrasta: None,
            rato: None,
            mexeu: 0.0,
            sobre: false,
            movendo: false,
            ver_fila: false,
            resta: false,
            menu: None,
            eco: None,
            recado: None,
            controle: Rc::default(),
            teclas,
            manda_teclas: Some(manda),
            dito: None,
            acordado: false,
            titulo: String::new(),
        }
    }
    pub fn video(&self) -> bool {
        self.genero == Genero::Video
            && match self.estado {
                Estado::Vazio => false,
                Estado::Abrindo | Estado::Falhou(_) => true,
                Estado::Pronto | Estado::Acabou => self.motor.as_ref().is_some_and(Motor::tem_video),
            }
    }
    pub fn tocando(&self) -> bool {
        self.estado == Estado::Pronto && self.motor.as_ref().is_some_and(Motor::tocando)
    }
    pub fn posicao(&self) -> f64 {
        self.arrasta.or(self.comeca_em).unwrap_or_else(|| self.motor.as_ref().map_or(0.0, Motor::posicao))
    }
    pub fn duracao(&self) -> f64 {
        if self.estado == Estado::Abrindo { 0.0 } else { self.motor.as_ref().map_or(0.0, Motor::duracao) }
    }
    /// O nome que aparece: o título que o arquivo diz ter só vale para músicas; em vídeos costuma ser lixo.
    pub fn nome(&self) -> String {
        match self.fila.qual() {
            Some(_) if !self.video() && !self.ficha.titulo.is_empty() => self.ficha.titulo.clone(),
            Some(p) => fila::nome(p),
            None => String::new(),
        }
    }

    // Abrir ----------------------------------------------------------------------------------------------------------
    /// Um arquivo só traz os vizinhos da pasta. A pasta é lida em outra linha.
    pub fn abrir(&mut self, q: &Quadro, pedidos: Vec<PathBuf>) {
        let Some(p) = pedidos.first().cloned() else { return };
        // Uma legenda solta sobre o vídeo entra nele.
        if pedidos.len() == 1 && legenda::e_legenda(&p) && self.estado != Estado::Vazio {
            return self.ler_legenda(q, p);
        }
        self.guardar();
        self.fila = Fila { itens: vec![p.clone()], atual: 0 };
        self.carregar(q, &pedidos);
    }
    pub fn ir_para(&mut self, q: &Quadro, i: usize) {
        if i < self.fila.itens.len() {
            self.guardar();
            self.fila.atual = i;
            self.carregar(q, &[]);
        }
    }
    /// Começa a abrir o atual da fila. Com `pedidos`, a fila é montada com eles.
    fn carregar(&mut self, q: &Quadro, pedidos: &[PathBuf]) {
        let Some(c) = self.fila.qual().cloned() else { return };
        let g = self.vez.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(m) = &self.motor {
            m.tocar(false);
        }
        self.fundo_antes = self.fundo();
        self.genero = fila::tipo(&c).unwrap_or(Genero::Video);
        (self.estado, self.ficha, self.capa) = (Estado::Abrindo, Ficha::default(), None);
        (self.legendas, self.legenda, self.atraso) = (vec![], None, 0.0);
        (self.previa, self.mini, self.arrasta, self.recado, self.menu) = (None, None, None, None, None);
        (self.quer_tocar, self.dito) = (true, None);
        self.comeca_em = self.lembra.onde(&c);
        self.mexeu = q.agora;
        if let Err(e) = &self.toca {
            // Edições do Windows sem os recursos de mídia.
            let _ = e;
            self.estado = Estado::Falhou(Motivo::SemMidia);
            return;
        }
        let (tx, av, vez, pedidos, inicio, genero) = (self.tx.clone(), q.punho.avisador(), self.vez.clone(), pedidos.to_vec(), self.comeca_em.unwrap_or(0.0), self.genero);
        std::thread::spawn(move || {
            let manda = |m: Chega| {
                let ok = tx.send(m).is_ok();
                av.avisar();
                ok && vez.load(Ordering::Relaxed) == g
            };
            // Uma pasta: descobre o primeiro arquivo dela antes de tudo.
            if c.is_dir() || pedidos.len() > 1 {
                manda(Chega::Fila(g, Fila::de(&pedidos), true));
                return;
            }
            if !manda(Chega::Arquivo(g, motor::corrente(&c))) {
                return;
            }
            if !pedidos.is_empty() && !manda(Chega::Fila(g, Fila::de(&pedidos), false)) {
                return;
            }
            if !manda(Chega::Ficha(g, Box::new(ficha::ler(&c, true)))) || genero == Genero::Som {
                return;
            }
            let soltas = legenda::ao_lado(&c).into_iter().filter_map(|(p, l)| legenda::abrir(&p).map(|f| (l, f))).collect();
            if !manda(Chega::Soltas(g, soltas)) {
                return;
            }
            if c.extension().is_some_and(|e| e.eq_ignore_ascii_case("mkv") || e.eq_ignore_ascii_case("webm")) {
                mkv::ler(&c, inicio, &mut |t| manda(Chega::Trilhas(g, t.to_vec())), &mut |i, f| manda(Chega::Falas(g, i, f)));
            }
        });
    }
    pub fn ler_legenda(&self, q: &Quadro, p: PathBuf) {
        let (tx, av) = (self.tx.clone(), q.punho.avisador());
        std::thread::spawn(move || {
            let _ = tx.send(Chega::Legenda(legenda::abrir(&p).map(|f| (fila::nome(&p), f))));
            av.avisar();
        });
    }
    /// Volta para a tela inicial.
    pub fn parar(&mut self) {
        self.guardar();
        self.vez.fetch_add(1, Ordering::Relaxed);
        (self.motor, self.estado, self.fila, self.recentes) = (None, Estado::Vazio, Fila::default(), None);
        (self.ficha, self.capa, self.ver_fila, self.previa) = (Ficha::default(), None, false, None);
        if let Some(c) = &*self.controle.borrow() {
            c.parado();
        }
    }
    /// Anota onde parou neste arquivo.
    pub fn guardar(&mut self) {
        let Some(c) = self.fila.qual() else { return };
        if self.teste || !matches!(self.estado, Estado::Pronto | Estado::Acabou) {
            return;
        }
        let fim = self.estado == Estado::Acabou;
        let dura = self.duracao();
        self.lembra.anotar(c, if fim { dura } else { self.posicao() }, dura);
        let l = self.lembra.clone();
        std::thread::spawn(move || l.gravar());
    }

    // O que chega ----------------------------------------------------------------------------------------------------
    fn receber(&mut self, q: &mut Quadro) {
        while let Ok(m) = self.rx.try_recv() {
            let g = self.vez.load(Ordering::Relaxed);
            match m {
                Chega::Arquivo(n, r) if n == g => self.por_arquivo(q, r),
                Chega::Fila(n, f, abre) if n == g => {
                    self.fila = f;
                    if self.fila.itens.is_empty() {
                        self.parar();
                        self.recado = Some((t!("Nothing to play in there").into(), None, q.agora + 5.0));
                    } else if abre {
                        self.carregar(q, &[]);
                    }
                }
                Chega::Ficha(n, f) if n == g => {
                    self.capa = f.capa.as_ref().and_then(|p| p.para_tela().ok());
                    self.ficha = *f;
                    self.contar_ao_windows();
                }
                Chega::Soltas(n, v) if n == g => {
                    self.legendas.extend(v.into_iter().map(|(l, falas)| Legenda { nome: String::new(), lingua: l, falas, trilha: None }));
                    if self.prefs.legendas && !self.legendas.is_empty() {
                        self.legenda = Some(self.melhor().unwrap_or(0));
                    }
                }
                Chega::Trilhas(n, t) if n == g => {
                    let padrao = t.iter().position(|t| t.padrao).map(|i| i + self.legendas.len());
                    self.legendas.extend(t.into_iter().enumerate().map(|(i, t)| Legenda { nome: t.nome, lingua: t.lingua, falas: vec![], trilha: Some(i) }));
                    if self.prefs.legendas && self.legenda.is_none() {
                        self.legenda = self.melhor().or(padrao);
                    }
                }
                Chega::Falas(n, i, f) if n == g => {
                    if let Some(l) = self.legendas.iter_mut().find(|l| l.trilha == Some(i)) {
                        l.falas.extend(f);
                        legenda::arrumar(&mut l.falas);
                    }
                }
                Chega::Legenda(Some((nome, falas))) => {
                    self.legendas.push(Legenda { nome, lingua: String::new(), falas, trilha: None });
                    self.legenda = Some(self.legendas.len() - 1);
                    self.prefs.legendas = true;
                    self.ecoar(q.agora, ic::LEGENDA, t!("Subtitles on").into(), None);
                }
                Chega::Legenda(None) => self.recado = Some((t!("Couldn't read these subtitles").into(), None, q.agora + 5.0)),
                Chega::Pedidos(v) => self.abrir(q, v),
                Chega::Recentes(v) => self.recentes = Some(v),
                Chega::Mini(p, m) => {
                    self.minis.insert(p, m.and_then(|m| m.para_tela().ok()));
                }
                _ => {}
            }
        }
        while let Some(a) = self.motor.as_mut().and_then(Motor::aviso) {
            match a {
                Aviso::Pronto => self.pronto(q),
                Aviso::Acabou => self.acabou(q),
                Aviso::Falhou(m) => self.estado = Estado::Falhou(m),
                Aviso::Chegou => self.dito = None,
            }
        }
        while let Ok(t) = self.teclas.try_recv() {
            use crate::acoes::Acao;
            match t {
                TeclaMidia::Tocar if !self.tocando() => self.fazer(q, Acao::Tocar),
                TeclaMidia::Pausar if self.tocando() => self.fazer(q, Acao::Tocar),
                TeclaMidia::Proximo => self.fazer(q, Acao::Proximo),
                TeclaMidia::Anterior => self.fazer(q, Acao::Anterior),
                _ => {}
            }
        }
        if self.previa.as_mut().is_some_and(Previa::receber) {
            self.mini = self.previa.as_ref().and_then(|p| p.ultima.as_ref()).and_then(|p| p.1.para_tela().ok());
        }
    }
    /// A legenda na língua do winshell.
    fn melhor(&self) -> Option<usize> {
        let minha = janela::lingua_curta(winshell::idioma::atual().sigla());
        self.legendas.iter().position(|l| janela::lingua_curta(&l.lingua) == minha)
    }
    fn por_arquivo(&mut self, q: &mut Quadro, r: windows::core::Result<Corrente>) {
        let Some(c) = self.fila.qual().cloned() else { return };
        let Ok(s) = r else {
            self.estado = Estado::Falhou(Motivo::Leitura);
            return;
        };
        if self.motor.is_none() {
            self.motor = Motor::novo(q.punho.avisador()).ok();
            self.som();
        }
        let ok = self.motor.as_mut().is_some_and(|m| m.por(s, &c).is_ok());
        if !ok {
            self.estado = Estado::Falhou(Motivo::Formato);
        }
        if self.genero == Genero::Video {
            self.previa = Some(Previa::nova(c, q.punho.avisador()));
        }
    }
    /// Manda volume e velocidade para o tocador. Nos testes, sempre em silêncio.
    pub fn som(&self) {
        if let Some(m) = &self.motor {
            m.volume(self.prefs.ganho(), self.prefs.mudo || self.teste);
            m.velocidade(self.velocidade);
        }
    }
    fn pronto(&mut self, q: &mut Quadro) {
        if self.estado != Estado::Abrindo {
            return;
        }
        self.estado = Estado::Pronto;
        self.som();
        let volta = self.comeca_em.take();
        if let Some(m) = &mut self.motor {
            if let Some(t) = volta {
                m.ir(t, false);
            }
            m.tocar(self.quer_tocar);
        }
        if let Some(t) = volta.filter(|_| self.quer_tocar) {
            self.recado = Some((tf!("Picked up at {tempo}", tempo = horas(t)), Some((t!("Start over"), crate::acoes::Acao::Comeco)), q.agora + 7.0));
        } else if self.genero == Genero::Video && self.motor.as_ref().is_some_and(|m| !m.tem_video()) {
            self.recado = Some((t!("Windows can't show this kind of video, so only the sound is playing").into(), None, q.agora + 9.0));
        }
        self.contar_ao_windows();
    }
    fn acabou(&mut self, q: &mut Quadro) {
        if self.prefs.repetir == Repetir::Um {
            if let Some(m) = &mut self.motor {
                m.ir(0.0, false);
                m.tocar(true);
            }
            return;
        }
        self.estado = Estado::Acabou;
        self.dito = None;
        let n = self.fila.itens.len();
        let proximo = self.fila.vizinho(1).or((self.prefs.repetir == Repetir::Tudo && n > 0).then_some(0));
        if let Some(i) = proximo.filter(|_| !self.video() || self.prefs.seguir) {
            self.ir_para(q, i);
        } else {
            self.guardar();
        }
    }
    pub fn ecoar(&mut self, agora: f64, icone: &'static str, texto: String, barra: Option<f32>) {
        self.eco = Some(Eco { icone, texto, barra, em: agora });
    }

    // Windows --------------------------------------------------------------------------------------------------------
    /// O nome e a capa, para o painel de mídia e para a barra.
    fn contar_ao_windows(&self) {
        if let Some(c) = &*self.controle.borrow() {
            let _ = c.mostrar(&self.nome(), &self.ficha.artista, self.video(), self.ficha.capa.as_ref());
            c.vizinhos(self.fila.vizinho(-1).is_some(), self.fila.vizinho(1).is_some());
        }
    }
    fn manter(&mut self, q: &mut Quadro) {
        let toca = self.tocando();
        if self.acordado != (toca && self.video()) {
            self.acordado = !self.acordado;
            controle::acordado(self.acordado);
        }
        // De vez em quando também a posição, para quem mostra uma barra de tempo.
        if self.estado != Estado::Vazio && self.estado != Estado::Abrindo && self.dito.is_none_or(|(t, em)| t != toca || q.agora - em > 5.0) {
            self.dito = Some((toca, q.agora));
            if let Some(c) = &*self.controle.borrow() {
                c.estado(toca, self.posicao(), self.duracao());
            }
        }
        let t = match self.nome() {
            n if n.is_empty() => t!("Player").to_string(),
            n => n,
        };
        if t != self.titulo {
            self.titulo = t.clone();
            q.depois("título da janela", move |p| p.titulo(&t));
        }
    }
    fn comecar(&mut self, q: &mut Quadro) {
        self.comecou = true;
        let (guarda, manda) = (self.controle.clone(), self.manda_teclas.take());
        q.depois("arquivos soltos e teclas de mídia", move |p| {
            janela::aceitar_soltos(p.h);
            if let (Some(m), false) = (manda, p.h.is_invalid()) {
                *guarda.borrow_mut() = Controle::novo(p.h, m, p.avisador()).ok();
            }
        });
        let p = std::mem::take(&mut self.pedidos);
        if !p.is_empty() {
            self.abrir(q, p);
        }
    }
    /// O que o Explorador entrega. Vários escolhidos juntos chegam em mensagens separadas, quase ao mesmo tempo.
    fn entregaram(&mut self, p: Punho, v: Vec<PathBuf>) {
        if v.is_empty() {
            return;
        }
        let v = match self.juntando.take() {
            Some((em, mut antes)) if em.elapsed().as_millis() < 1200 => {
                antes.extend(v);
                antes
            }
            _ => v,
        };
        self.juntando = Some((Instant::now(), v.clone()));
        let _ = self.tx.send(Chega::Pedidos(v));
        p.redesenhar();
    }

    // Tela -----------------------------------------------------------------------------------------------------------
    pub fn fundo(&self) -> Cor {
        if self.estado == Estado::Vazio || self.video() {
            return PRETO;
        }
        ficha::fundo(self.ficha.cor.unwrap_or_else(|| self.cor_do_nome().para_hex()))
    }
    /// Uma cor para o que não tem capa: a mesma sempre que o disco for o mesmo.
    pub fn cor_do_nome(&self) -> Cor {
        let k = if self.ficha.disco.is_empty() { self.nome() } else { self.ficha.disco.clone() };
        PALETA[(id(k) >> 8) as usize % PALETA.len()].1
    }
    fn filme(&mut self, q: &mut Quadro, r: Ret) {
        q.d.ret(r, PRETO);
        if let Some(m) = &self.motor {
            if let (Some(i), Some((l, a))) = (m.imagem(), m.medida()) {
                let e = if self.encher { (r.l / l).max(r.a / a) } else { (r.l / l).min(r.a / a) };
                let d = r.centro(l * e, a * e);
                // Pixels inteiros: sem uma beirada borrada.
                let p = q.punho.escala().max(0.5);
                let d = ret((d.x * p).round() / p, (d.y * p).round() / p, (d.l * p).round() / p, (d.a * p).round() / p);
                q.recortar(r);
                q.d.imagem(i, d, Ajuste::Esticar, 0.0, 1.0);
                q.soltar();
            }
        }
        if self.estado == Estado::Abrindo {
            self.esperando(q, r);
        }
    }
    /// Só depois de um instante: quase sempre abre antes.
    pub fn esperando(&self, q: &mut Quadro, r: Ret) {
        let falta = 0.5 - (q.agora - self.mexeu);
        if falta > 0.0 {
            q.acordar_em(falta);
        } else {
            q.progresso(r.centro(180.0, 6.0), -1.0);
            q.animar();
        }
    }
    fn legenda_na_tela(&self, q: &mut Quadro, r: Ret, sobe: f32) {
        let Some(l) = self.legenda.and_then(|i| self.legendas.get(i)) else { return };
        let t = legenda::agora(&l.falas, self.posicao() - self.atraso);
        if t.is_empty() {
            return;
        }
        let tam = (r.a * [0.038, 0.05, 0.066][self.prefs.tamanho as usize]).clamp(15.0, 72.0).round();
        let e = Estilo { quebra: true, ..Estilo::novo(tam).forte().centro().na_base() };
        let c = ret(r.x + r.l * 0.06, r.y, r.l * 0.88, r.a - (r.a * 0.05).max(14.0) - sobe);
        let Some(b) = q.d.bloco(&t, &e, c.l, c.a) else { return };
        // Letra branca com contorno preto: lê-se sobre qualquer cena.
        let g = (tam * 0.07).max(1.5);
        for i in 0..12 {
            let x = i as f32 / 12.0 * std::f32::consts::TAU;
            q.d.por_bloco(&b, (c.x + x.cos() * g, c.y + x.sin() * g), TINTA.fixa());
        }
        q.d.por_bloco(&b, (c.x, c.y), BRANCO.fixa());
    }
}

impl App for Player {
    fn quadro(&mut self, q: &mut Quadro) {
        if !self.comecou {
            self.comecar(q);
        }
        self.receber(q);
        if let Some(m) = &mut self.motor {
            m.atualizar();
        }
        self.cheia = q.punho.em_tela_cheia();
        // Mexer o ponteiro traz os controles de volta.
        if let (Some(a), Some(b)) = (self.rato, q.rato()) {
            if (a.0 - b.0).abs() + (a.1 - b.1).abs() > 1.5 {
                self.mexeu = q.agora;
            }
        }
        if q.rato().is_some() || self.rato.is_none() {
            self.rato = q.rato();
        }
        if !q.em_modal() {
            self.teclado(q);
        }
        let mut r = q.area;
        let lado = q.mola(id("fila"), if self.ver_fila && self.estado != Estado::Vazio { 1.0 } else { 0.0 }, LENTA);
        let painel = r.dir((r.l * 0.45).min(340.0) * lado.clamp(0.0, 1.0));
        if self.estado == Estado::Vazio {
            self.inicial(q);
        } else {
            let video = self.video();
            if video {
                self.filme(q, r);
            } else {
                self.musica(q, r);
            }
            let v = self.superficie(q, r);
            if video {
                self.legenda_na_tela(q, r, (v * (crate::controles::ALTO + 8.0)).max(0.0));
            }
            match self.estado {
                Estado::Falhou(m) => self.falha(q, r, m),
                Estado::Acabou if video => self.fim(q, r),
                _ => {}
            }
            self.controles(q, r, v);
            if lado > 0.005 {
                self.lado(q, painel);
            }
        }
        self.ecos(q, r);
        if let Some(a) = q.menu(&mut self.menu) {
            self.fazer(q, a);
        }
        self.manter(q);
        if self.tocando() {
            if self.video() {
                q.animar();
            } else {
                q.acordar_em(0.25);
            }
        }
    }
    fn fechar(&mut self, _: Punho) -> bool {
        if !self.teste {
            if let (Some(c), Estado::Pronto | Estado::Acabou) = (self.fila.qual().cloned(), self.estado) {
                let d = self.duracao();
                self.lembra.anotar(&c, if self.estado == Estado::Acabou { d } else { self.posicao() }, d);
                self.lembra.gravar();
            }
            self.prefs.gravar();
        }
        self.vez.fetch_add(1, Ordering::Relaxed);
        self.motor = None;
        true
    }
    /// A placa de vídeo reiniciou: abre de novo no mesmo lugar.
    fn dispositivo_novo(&mut self) {
        (self.capa, self.mini) = (self.ficha.capa.as_ref().and_then(|p| p.para_tela().ok()), None);
        self.minis.clear();
        self.recentes = None;
        if matches!(self.estado, Estado::Pronto | Estado::Acabou) {
            self.guardar();
            self.motor = None;
            if !self.fila.itens.is_empty() {
                let _ = self.tx.send(Chega::Pedidos(self.fila.qual().cloned().into_iter().collect()));
            }
        }
    }
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, l: isize) -> Option<isize> {
        const COPYDATA: u32 = 0x004A;
        const DROPFILES: u32 = 0x0233;
        match m {
            COPYDATA => {
                let v = janela::recebidos(l)?;
                self.entregaram(p, v);
                Some(1)
            }
            DROPFILES => {
                let _ = self.tx.send(Chega::Pedidos(janela::soltos(w)));
                p.redesenhar();
                Some(0)
            }
            _ => None,
        }
    }
}
#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn tempo_curto_e_longo() {
        assert_eq!((horas(5.9), horas(65.0), horas(3725.0), horas(-3.0)), ("0:05".into(), "1:05".into(), "1:02:05".into(), "0:00".into()));
    }
}
