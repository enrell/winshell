//! A janela: o que está tocando, o que chega das outras linhas e a ordem em que tudo aparece. Sem `unsafe`.
use crate::{
    controle::{self, Controle, Tecla as TeclaMidia},
    ficha::{self, Ficha},
    fila::{self, Fila, Tipo as Genero},
    janela,
    legenda::{self, Fala},
    lembranca::{Item, Lembranca},
    mkv,
    motor::{self, Aviso, Corrente, Motivo, Motor, Parte, Tocador},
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
    time::{Duration, Instant},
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
    /// Os outros da mesma pasta.
    Vizinhos(u64, Fila),
    /// O que pediram, já conferido no disco, e as legendas que vieram junto. O número é o do pedido: só o último vale.
    Montada(u64, Fila, Vec<PathBuf>),
    Ficha(u64, Box<Ficha>),
    Soltas(u64, Vec<(String, Vec<Fala>)>),
    /// As legendas de dentro de um .mkv, e se ele tem imagem.
    Trilhas(u64, Vec<mkv::Trilha>, bool),
    Falas(u64, usize, Vec<Fala>),
    Pedidos(Vec<PathBuf>),
    Legenda(u64, Option<(String, Vec<Fala>)>),
    Recentes(Vec<Item>),
    Mini(PathBuf, Option<Pixels>),
}
#[derive(Default)]
pub struct Legenda {
    pub nome: String,
    pub lingua: String,
    pub falas: Vec<Fala>,
    /// A trilha de dentro do arquivo, quando é de lá.
    pub trilha: Option<usize>,
    /// O arquivo sugere esta.
    pub padrao: bool,
    /// Só traduz placas e trechos em outra língua.
    pub parcial: bool,
}
/// A que aparece sozinha. Uma solta na língua da pessoa, ou com o nome igual ao do vídeo, alguém pôs ali para ele; depois vêm a de dentro
/// na língua da pessoa, qualquer outra solta e a que o arquivo sugere. Entre iguais, a completa vem antes da que só traduz placas.
fn escolher_legenda(v: &[Legenda], minha: &str) -> Option<usize> {
    let ordem = |l: &Legenda| {
        let na_minha = janela::lingua_curta(&l.lingua) == minha;
        Some(match l.trilha {
            None if na_minha => 0,
            None if l.lingua.is_empty() => 1,
            Some(_) if na_minha => 2,
            None => 3,
            Some(_) if l.padrao => 4,
            Some(_) => return None,
        })
    };
    v.iter().enumerate().filter_map(|(i, l)| Some((ordem(l)?, l.parcial, i))).min().map(|m| m.2)
}
/// Um aviso curto sobre a tela, para o que se faz pelo teclado.
pub struct Eco {
    pub icone: &'static str,
    pub texto: String,
    pub barra: Option<f32>,
    pub em: f64,
}
type FazMotor = Box<dyn Fn(Avisador) -> windows::core::Result<Box<dyn Tocador>>>;
pub struct Player {
    pub motor: Option<Box<dyn Tocador>>,
    /// Quem cria o tocador: nos testes, um de mentira.
    pub faz_motor: FazMotor,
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
    chegaram: bool,
    /// O último pedido, e se a fila dele já está no lugar: a dos vizinhos, mais lenta, não entra mais.
    pedido: u64,
    montou: bool,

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
    /// Quanto o arquivo durava quando este lugar foi guardado.
    durava: Option<f64>,
    /// Quando o lugar foi guardado sozinho pela última vez.
    guardou: f64,
    pub quer_tocar: bool,
    /// O que o Windows não abriu neste arquivo. Costuma avisar antes de o resto ficar pronto.
    recusadas: Vec<Parte>,
    /// As faixas de som que ele não toca, e a escolhida, pela pessoa ou no lugar de uma dessas.
    pub surdas: Vec<u32>,
    pub faixa: Option<u32>,
    /// O tocador já recebeu o arquivo desta abertura.
    entregue: bool,
    /// Falta abrir de novo, calado, porque a placa de vídeo levou o tocador embora.
    reabre: bool,
    calado: bool,
    perdeu_a_placa: Option<Instant>,

    pub legendas: Vec<Legenda>,
    pub legenda: Option<usize>,
    /// A pessoa já escolheu uma, ou nenhuma: as que ainda chegam não mudam isso.
    pub escolheu: bool,
    pub atraso: f64,
    pub previa: Option<Previa>,
    pub mini: Option<Imagem>,

    pub recentes: Option<Vec<Item>>,
    pub minis: HashMap<PathBuf, Option<Imagem>>,

    /// Para onde a linha do tempo está sendo puxada.
    pub arrasta: Option<f64>,
    /// O botão já esteve solto com este arquivo: um arraste não passa de um para o outro.
    pub soltou: bool,
    /// O arquivo acabou com a linha do tempo presa pelo ponteiro.
    acabou_no_arraste: bool,
    /// Onde o ponteiro estava da última vez que andou.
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
    pub manda_teclas: Option<Sender<TeclaMidia>>,
    /// O que o Windows já sabe: tocando e quando foi dito.
    dito: Option<(bool, f64)>,
    acordado: bool,
    titulo: String,
}

/// O ponteiro andou? Um movimento lento vai somando até contar; o tremor de um mouse parado na mesa nunca chega lá.
fn andou(de: &mut Option<(f32, f32)>, agora: Option<(f32, f32)>) -> bool {
    let Some(b) = agora else { return false };
    let a = *de.get_or_insert(b);
    let sim = (a.0 - b.0).abs().max((a.1 - b.1).abs()) > 2.0;
    if sim {
        *de = Some(b);
    }
    sim
}
/// Dá para continuar de onde parou? Com outra duração, é outro arquivo com o mesmo nome.
fn retomar(durava: Option<f64>, dura: Option<f64>) -> bool {
    durava.is_none_or(|a| dura.is_some_and(|b| (a - b).abs() <= 2.0))
}
/// Onde o vídeo aparece: inteiro, com faixas pretas, ou enchendo a janela, com a sobra para fora.
fn lugar_do_video(r: Ret, (l, a): (f32, f32), encher: bool, escala: f32) -> Ret {
    let e = if encher { (r.l / l).max(r.a / a) } else { (r.l / l).min(r.a / a) };
    let d = r.centro(l * e, a * e);
    // Pixels inteiros: sem uma beirada borrada.
    let p = escala.max(0.5);
    ret((d.x * p).round() / p, (d.y * p).round() / p, (d.l * p).round() / p, (d.a * p).round() / p)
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
            faz_motor: Box::new(|a| Ok(Box::new(Motor::novo(a)?))),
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
            chegaram: false,
            pedido: 0,
            montou: false,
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
            durava: None,
            guardou: 0.0,
            quer_tocar: true,
            recusadas: vec![],
            surdas: vec![],
            faixa: None,
            entregue: false,
            reabre: false,
            calado: false,
            perdeu_a_placa: None,
            legendas: vec![],
            legenda: None,
            escolheu: false,
            atraso: 0.0,
            previa: None,
            mini: None,
            recentes: None,
            minis: HashMap::new(),
            arrasta: None,
            soltou: false,
            acabou_no_arraste: false,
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
                // Sem tocador só por um instante: a placa de vídeo mudou.
                Estado::Pronto | Estado::Acabou => self.motor.as_ref().is_none_or(|m| m.tem_video()),
            }
    }
    pub fn tocando(&self) -> bool {
        self.estado == Estado::Pronto && self.motor.as_ref().is_some_and(|m| m.tocando())
    }
    pub fn posicao(&self) -> f64 {
        self.arrasta.or(self.comeca_em).unwrap_or_else(|| self.motor.as_ref().map_or(0.0, |m| m.posicao()))
    }
    /// `None`: ainda não se sabe, ou o arquivo não diz.
    pub fn duracao(&self) -> Option<f64> {
        self.motor.as_ref().filter(|_| self.estado != Estado::Abrindo)?.duracao()
    }
    /// Está aberto, mas não deixa ir a outro lugar: uma gravação interrompida, por exemplo.
    pub fn preso(&self) -> bool {
        matches!(self.estado, Estado::Pronto | Estado::Acabou) && self.motor.as_ref().is_some_and(|m| !m.pula())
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
    /// Um arquivo só começa na hora, e os vizinhos da pasta chegam depois.
    pub fn abrir(&mut self, q: &Quadro, pedidos: Vec<PathBuf>) {
        self.pedido += 1;
        match &pedidos[..] {
            [] => {}
            [p] if fila::tipo(p).is_some() => {
                self.guardar();
                self.fila = Fila { itens: pedidos, atual: 0 };
                self.carregar(q, true);
            }
            _ => self.montar(q, pedidos),
        }
    }
    /// Vários, uma pasta ou uma legenda: outra linha olha o que há no disco. Até lá, o que estava tocando continua.
    fn montar(&mut self, q: &Quadro, pedidos: Vec<PathBuf>) {
        let (mut legendas, pedidos): (Vec<_>, Vec<_>) = pedidos.into_iter().partition(|p| legenda::e_legenda(p));
        if pedidos.len() > 1 {
            // De qual vídeo seria cada uma? As que têm o nome dele são achadas quando ele abre.
            legendas.clear();
        }
        if self.estado == Estado::Vazio && !pedidos.is_empty() {
            (self.estado, self.entregue, self.mexeu) = (Estado::Abrindo, false, q.agora);
        }
        let (tx, av, n) = (self.tx.clone(), q.punho.avisador(), self.pedido);
        std::thread::spawn(move || {
            let _ = tx.send(Chega::Montada(n, Fila::de(&pedidos), legendas));
            av.avisar();
        });
    }
    fn montada(&mut self, q: &mut Quadro, f: Fila, legendas: Vec<PathBuf>) {
        if let Some(c) = f.qual() {
            // O que já está aberto e continua sendo o primeiro não recomeça.
            if matches!(self.estado, Estado::Abrindo | Estado::Pronto) && self.fila.qual().is_some_and(|a| fila::mesmo(a, c)) {
                (self.fila, self.montou) = (f, true);
                self.contar_ao_windows();
            } else {
                self.guardar();
                self.fila = f;
                self.carregar(q, false);
            }
        } else if legendas.is_empty() || self.fila.itens.is_empty() || !self.video() {
            if self.estado == Estado::Abrindo && !self.entregue {
                self.parar();
            }
            self.recado = Some((t!("Nothing to play in there").into(), None, q.agora + 5.0));
            return;
        }
        for l in legendas {
            self.ler_legenda(q, l);
        }
    }
    pub fn ir_para(&mut self, q: &Quadro, i: usize) {
        if i < self.fila.itens.len() {
            self.guardar();
            self.fila.atual = i;
            self.carregar(q, false);
        }
    }
    /// Começa a abrir o atual da fila. `vizinhos`: a fila passa a ser a pasta dele.
    fn carregar(&mut self, q: &Quadro, vizinhos: bool) {
        let Some(c) = self.fila.qual().cloned() else { return };
        let g = self.vez.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(m) = &self.motor {
            m.tocar(false);
        }
        self.fundo_antes = self.fundo();
        self.genero = fila::tipo(&c).unwrap_or(Genero::Video);
        (self.estado, self.ficha, self.capa) = (Estado::Abrindo, Ficha::default(), None);
        (self.legendas, self.legenda, self.escolheu, self.atraso) = (vec![], None, false, 0.0);
        (self.previa, self.mini, self.arrasta, self.recado, self.menu) = (None, None, None, None, None);
        (self.quer_tocar, self.dito) = (true, None);
        (self.recusadas, self.surdas, self.faixa) = (vec![], vec![], None);
        (self.entregue, self.reabre, self.calado, self.montou) = (false, false, false, false);
        (self.soltou, self.acabou_no_arraste) = (false, false);
        (self.comeca_em, self.durava) = self.lembra.onde(&c).unzip();
        self.mexeu = q.agora;
        if let Err(e) = &self.toca {
            // Edições do Windows sem os recursos de mídia.
            let _ = e;
            self.estado = Estado::Falhou(Motivo::SemMidia);
            return;
        }
        let (tx, av, vez, pedido, inicio, genero) = (self.tx.clone(), q.punho.avisador(), self.vez.clone(), self.pedido, self.comeca_em.unwrap_or(0.0), self.genero);
        std::thread::spawn(move || {
            let manda = |m: Chega| {
                let ok = tx.send(m).is_ok();
                av.avisar();
                ok && vez.load(Ordering::Relaxed) == g
            };
            // Uma pasta com nome de vídeo, como "Filme.mkv".
            if c.is_dir() {
                manda(Chega::Montada(pedido, Fila::de(&[c]), vec![]));
                return;
            }
            if !manda(Chega::Arquivo(g, motor::corrente(&c))) {
                return;
            }
            if vizinhos && !manda(Chega::Vizinhos(g, Fila::de(std::slice::from_ref(&c)))) {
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
                mkv::ler(&c, inicio, &mut |t, imagem| manda(Chega::Trilhas(g, t.to_vec(), imagem)), &mut |i, f| manda(Chega::Falas(g, i, f)));
            }
        });
    }
    /// O mesmo arquivo outra vez, do começo: quando ele não deixa voltar, ou o tocador já foi solto.
    pub fn do_comeco(&mut self, q: &Quadro) {
        self.carregar(q, false);
        self.comeca_em = None;
    }
    /// Depois de um erro que pode ter passado, como um pen drive que voltou.
    pub fn de_novo(&mut self, q: &Quadro) {
        let em = self.comeca_em;
        self.carregar(q, false);
        if em.is_some() {
            (self.comeca_em, self.durava) = (em, None);
        }
    }
    /// Só o arquivo, para um tocador novo: a fila, as legendas e o resto continuam valendo.
    fn reabrir(&mut self, q: &Quadro) {
        let Some(c) = self.fila.qual().cloned() else { return };
        (self.calado, self.entregue, self.mexeu) = (true, false, q.agora);
        let (tx, av, g) = (self.tx.clone(), q.punho.avisador(), self.vez.load(Ordering::Relaxed));
        std::thread::spawn(move || {
            let _ = tx.send(Chega::Arquivo(g, motor::corrente(&c)));
            av.avisar();
        });
    }
    pub fn ler_legenda(&self, q: &Quadro, p: PathBuf) {
        let (tx, av, g) = (self.tx.clone(), q.punho.avisador(), self.vez.load(Ordering::Relaxed));
        std::thread::spawn(move || {
            let _ = tx.send(Chega::Legenda(g, legenda::abrir(&p).map(|f| (fila::nome(&p), f))));
            av.avisar();
        });
    }
    /// Volta para a tela inicial.
    pub fn parar(&mut self) {
        self.guardar();
        self.vez.fetch_add(1, Ordering::Relaxed);
        self.pedido += 1;
        (self.motor, self.estado, self.fila, self.recentes) = (None, Estado::Vazio, Fila::default(), None);
        (self.ficha, self.capa, self.ver_fila, self.previa) = (Ficha::default(), None, false, None);
        if let Some(c) = &*self.controle.borrow() {
            c.parado();
        }
    }
    /// Anota onde parou neste arquivo.
    pub fn guardar(&mut self) {
        if self.anotar() {
            let l = self.lembra.clone();
            std::thread::spawn(move || l.gravar());
        }
    }
    fn anotar(&mut self) -> bool {
        let Some(c) = self.fila.qual() else { return false };
        // Sem tocador não há posição: anotar zero apagaria a que já estava guardada.
        if self.teste || self.motor.is_none() || !matches!(self.estado, Estado::Pronto | Estado::Acabou) {
            return false;
        }
        let dura = self.duracao().unwrap_or(0.0);
        self.lembra.anotar(c, if self.estado == Estado::Acabou { dura } else { self.posicao() }, dura);
        true
    }
    /// Solta o tocador sem perder o lugar, nem se estava em pausa.
    fn largar(&mut self) {
        self.guardar();
        if self.estado == Estado::Pronto {
            (self.comeca_em, self.quer_tocar) = (Some(self.posicao()), self.tocando());
        }
        (self.motor, self.arrasta) = (None, None);
    }
    /// O tocador parou com um erro. Ele repete o mesmo aviso: só o primeiro conta.
    fn falhou(&mut self, m: Motivo) {
        match self.estado {
            Estado::Vazio | Estado::Falhou(_) => return,
            // Já tinha tocado tudo.
            Estado::Acabou => return self.motor = None,
            Estado::Abrindo | Estado::Pronto => {}
        }
        if m == Motivo::Placa {
            self.largar();
            // Uma vez: abrir sem parar em uma placa que não volta só travaria o PC.
            self.reabre = self.perdeu_a_placa.replace(Instant::now()).is_none_or(|t| t.elapsed() > Duration::from_secs(10));
            self.estado = if self.reabre { Estado::Abrindo } else { Estado::Falhou(m) };
            return;
        }
        self.guardar();
        if self.estado == Estado::Pronto {
            self.comeca_em = Some(self.posicao());
        }
        (self.estado, self.arrasta) = (Estado::Falhou(m), None);
    }

    // O que chega ----------------------------------------------------------------------------------------------------
    fn receber(&mut self, q: &mut Quadro) {
        if std::mem::take(&mut self.reabre) {
            self.reabrir(q);
        }
        if let (true, Some((_, v))) = (std::mem::take(&mut self.chegaram), &self.juntando) {
            self.abrir(q, v.clone());
        }
        let mut cresceram = vec![];
        while let Ok(m) = self.rx.try_recv() {
            let g = self.vez.load(Ordering::Relaxed);
            match m {
                Chega::Arquivo(n, r) if n == g => self.por_arquivo(q, r),
                Chega::Vizinhos(n, f) if n == g && !self.montou => self.fila = f,
                Chega::Montada(n, f, legendas) if n == self.pedido => self.montada(q, f, legendas),
                Chega::Ficha(n, f) if n == g => {
                    self.capa = f.capa.as_ref().and_then(|p| p.para_tela().ok());
                    self.ficha = *f;
                    self.contar_ao_windows();
                }
                Chega::Soltas(n, v) if n == g => {
                    for (lingua, falas) in v {
                        // Uma delas pode ter sido solta aqui junto com o vídeo.
                        if !self.legendas.iter().any(|l| l.falas == falas) {
                            let parcial = lingua.to_lowercase().contains("forced");
                            self.legendas.push(Legenda { lingua, falas, parcial, ..Default::default() });
                        }
                    }
                    self.por_legenda();
                }
                Chega::Trilhas(n, t, imagem) if n == g => {
                    // Com esta peça o Windows não avisa a imagem que não sabe mostrar.
                    if imagem {
                        self.recusadas.push(Parte::Imagem);
                        self.partes(q);
                    }
                    self.legendas.extend(t.into_iter().enumerate().map(|(i, t)| Legenda { nome: t.nome, lingua: t.lingua, falas: vec![], trilha: Some(i), padrao: t.padrao, parcial: t.parcial }));
                    self.por_legenda();
                }
                Chega::Falas(n, i, f) if n == g => {
                    if let Some(l) = self.legendas.iter_mut().find(|l| l.trilha == Some(i)) {
                        l.falas.extend(f);
                        if !cresceram.contains(&i) {
                            cresceram.push(i);
                        }
                    }
                }
                Chega::Legenda(n, Some((nome, falas))) if n == g => {
                    let i = self.legendas.iter().position(|l| l.falas == falas).unwrap_or_else(|| {
                        self.legendas.push(Legenda { nome, falas, ..Default::default() });
                        self.legendas.len() - 1
                    });
                    (self.legenda, self.escolheu, self.prefs.legendas) = (Some(i), true, true);
                    self.ecoar(q.agora, ic::LEGENDA, t!("Subtitles on").into(), None);
                }
                Chega::Legenda(n, None) if n == g => self.recado = Some((t!("Couldn't read these subtitles").into(), None, q.agora + 5.0)),
                Chega::Pedidos(v) => self.abrir(q, v),
                Chega::Recentes(v) => self.recentes = Some(v),
                Chega::Mini(p, m) => {
                    self.minis.insert(p, m.and_then(|m| m.para_tela().ok()));
                }
                _ => {}
            }
        }
        // Uma vez só: um arquivo pode entregar as falas em milhares de pedaços.
        for l in self.legendas.iter_mut().filter(|l| l.trilha.is_some_and(|i| cresceram.contains(&i))) {
            legenda::arrumar(&mut l.falas);
        }
        while let Some(a) = self.motor.as_mut().and_then(|m| m.aviso()) {
            match a {
                // Do arquivo anterior: o novo ainda está a caminho.
                _ if !self.entregue => {}
                Aviso::Pronto => self.pronto(q),
                // A pessoa ainda está escolhendo o lugar. Ao soltar, continua dali.
                Aviso::Acabou if self.arrasta.is_some() => self.acabou_no_arraste = true,
                Aviso::Acabou => self.acabou(q),
                Aviso::Falhou(m) => self.falhou(m),
                Aviso::Chegou => self.dito = None,
                Aviso::SemParte(p) => {
                    self.recusadas.push(p);
                    self.partes(q);
                }
            }
        }
        while let Ok(t) = self.teclas.try_recv() {
            use crate::acoes::Acao;
            match t {
                // Ainda abrindo: vale para quando abrir.
                TeclaMidia::Tocar | TeclaMidia::Pausar if self.estado == Estado::Abrindo => self.quer_tocar = t == TeclaMidia::Tocar,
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
    /// Até a pessoa escolher, cada leva que chega pode trazer uma melhor.
    fn por_legenda(&mut self) {
        if self.prefs.legendas && !self.escolheu {
            self.legenda = escolher_legenda(&self.legendas, &janela::lingua_curta(winshell::idioma::atual().sigla()));
        }
    }
    fn por_arquivo(&mut self, q: &mut Quadro, r: windows::core::Result<Corrente>) {
        let Some(c) = self.fila.qual().cloned() else { return };
        self.entregue = true;
        let Ok(s) = r else {
            self.estado = Estado::Falhou(Motivo::Leitura);
            return;
        };
        if self.motor.is_none() {
            match (self.faz_motor)(q.punho.avisador()) {
                Ok(m) => self.motor = Some(m),
                Err(e) => {
                    self.estado = Estado::Falhou(Motivo::sem_tocador(&e));
                    return;
                }
            }
            self.som();
        }
        // Um arquivo ruim só se descobre depois, por um aviso. Aqui o problema é o próprio tocador: o próximo arquivo ganha um novo.
        if self.motor.as_mut().is_some_and(|m| m.por(s, &c).is_err()) {
            (self.motor, self.estado) = (None, Estado::Falhou(Motivo::Tocador));
            return;
        }
        if self.genero == Genero::Video && self.previa.is_none() {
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
        let (mut volta, durava, calado) = (self.comeca_em.take(), self.durava.take(), std::mem::take(&mut self.calado));
        if let Some(m) = &mut self.motor {
            volta = volta.filter(|t| retomar(durava, m.duracao()) && m.ir(*t, false));
            m.tocar(self.quer_tocar);
            // Aberto de novo por causa da placa: o som escolhido continua sendo ele.
            if let Some(i) = self.faixa {
                m.escolher(i);
                self.recusadas.retain(|p| *p != Parte::Som);
            }
        }
        if let Some(t) = volta.filter(|_| self.quer_tocar && !calado) {
            self.recado = Some((tf!("Picked up at {tempo}", tempo = horas(t)), Some((t!("Start over"), crate::acoes::Acao::Comeco)), q.agora + 7.0));
        }
        self.partes(q);
        self.contar_ao_windows();
    }
    /// O que o arquivo tem e o Windows não sabe tocar. O resto segue, e a pessoa fica sabendo.
    fn partes(&mut self, q: &Quadro) {
        if self.estado != Estado::Pronto {
            return;
        }
        for p in std::mem::take(&mut self.recusadas) {
            match p {
                Parte::Som => self.sem_som(q),
                Parte::Imagem => {
                    if self.motor.as_ref().is_some_and(|m| !m.tem_video()) {
                        self.recado = Some((t!("Windows can't show this kind of video, so only the sound is playing").into(), None, q.agora + 9.0));
                    }
                }
            }
        }
    }
    /// A faixa ligada não toca: experimenta as outras, uma por vez. Filmes em DTS costumam trazer também uma que o Windows conhece.
    fn sem_som(&mut self, q: &Quadro) {
        let Some(m) = &self.motor else { return };
        let faixas = m.faixas();
        self.surdas.extend(faixas.iter().filter(|f| f.ligada).map(|f| f.indice));
        let outra = faixas.iter().map(|f| f.indice).find(|i| !self.surdas.contains(i));
        let (texto, agir) = match outra {
            Some(i) => {
                m.escolher(i);
                (t!("Windows can't play this sound track, so another one is playing"), None)
            }
            None => (t!("Windows can't play the sound of this video"), Some((t!("Open with another app"), crate::acoes::Acao::AbrirCom))),
        };
        self.faixa = outra;
        self.recado = Some((texto.into(), agir, q.agora + 9.0));
    }
    fn acabou(&mut self, q: &mut Quadro) {
        if self.prefs.repetir == Repetir::Um {
            if !self.pular(0.0) {
                return self.do_comeco(q);
            }
            if let Some(m) = &self.motor {
                m.tocar(true);
            }
            return;
        }
        self.estado = Estado::Acabou;
        self.dito = None;
        // Vídeos só seguem sozinhos se pedirem.
        if let Some(i) = self.proximo().filter(|_| !self.video() || self.prefs.seguir || self.prefs.repetir == Repetir::Tudo) {
            self.ir_para(q, i);
        } else {
            self.guardar();
        }
    }
    /// O que vem depois deste. Com "repetir tudo", depois do último vem o primeiro.
    pub fn proximo(&self) -> Option<usize> {
        self.fila.vizinho(1).or((self.prefs.repetir == Repetir::Tudo && !self.fila.itens.is_empty()).then_some(0))
    }
    /// A linha do tempo foi solta neste lugar.
    pub fn soltar(&mut self, t: f64) {
        self.pular(t);
        if let (true, Some(m)) = (std::mem::take(&mut self.acabou_no_arraste), &self.motor) {
            m.tocar(true);
        }
    }
    pub fn ecoar(&mut self, agora: f64, icone: &'static str, texto: String, barra: Option<f32>) {
        self.eco = Some(Eco { icone, texto, barra, em: agora });
    }

    // Windows --------------------------------------------------------------------------------------------------------
    /// O nome e a capa, para o painel de mídia e para a barra.
    pub fn contar_ao_windows(&self) {
        if let Some(c) = &*self.controle.borrow() {
            let _ = c.mostrar(&self.nome(), &self.ficha.artista, self.video(), self.ficha.capa.as_ref());
            c.vizinhos(self.fila.vizinho(-1).is_some(), self.proximo().is_some());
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
                c.estado(toca, self.posicao(), self.duracao().unwrap_or(0.0));
            }
        }
        // Uma queda de luz não passa por `fechar`.
        if toca && q.agora - self.guardou > 20.0 {
            self.guardou = q.agora;
            self.guardar();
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
        // Os que outros programas entregaram antes do primeiro quadro são da mesma leva.
        if let Some(j) = &mut self.juntando {
            j.0 = Instant::now();
        }
        let p = std::mem::take(&mut self.pedidos);
        self.reunir(p);
    }
    /// O que o Explorador entrega. Vários escolhidos juntos abrem um programa cada um, e chegam em mensagens separadas, quase ao mesmo
    /// tempo; só o primeiro vem pela linha de comando.
    fn reunir(&mut self, v: Vec<PathBuf>) {
        if v.is_empty() {
            return;
        }
        let antes = self.juntando.take().filter(|j| j.0.elapsed().as_millis() < 1200).map(|j| j.1).unwrap_or_default();
        self.juntando = Some((Instant::now(), fila::juntar(antes, v)));
        self.chegaram = true;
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
                q.recortar(r);
                q.d.imagem(i, lugar_do_video(r, (l, a), self.encher, q.punho.escala()), Ajuste::Esticar, 0.0, 1.0);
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
    /// O que a legenda escolhida mostra agora.
    pub fn dizendo(&self) -> String {
        self.legenda.and_then(|i| self.legendas.get(i)).map_or(String::new(), |l| legenda::agora(&l.falas, self.posicao() - self.atraso))
    }
    fn legenda_na_tela(&self, q: &mut Quadro, r: Ret, sobe: f32) {
        let t = self.dizendo();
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
        // Mexer o ponteiro ou andar pelo teclado traz os controles de volta.
        if andou(&mut self.rato, q.rato()) || matches!(q.evento(), Some(Evento::Tecla { tecla: Tecla::TAB, .. })) {
            self.mexeu = q.agora;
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
            // Ainda vendo o que há em uma pasta: não há o que controlar.
            if !self.fila.itens.is_empty() {
                self.controles(q, r, v);
            }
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
            if self.anotar() {
                self.lembra.gravar();
            }
            self.prefs.gravar();
        }
        self.vez.fetch_add(1, Ordering::Relaxed);
        self.motor = None;
        true
    }
    /// A placa de vídeo reiniciou ou foi trocada, e o tocador foi junto: abre o mesmo arquivo no mesmo lugar.
    fn dispositivo_novo(&mut self) {
        (self.capa, self.mini) = (self.ficha.capa.as_ref().and_then(|p| p.para_tela().ok()), None);
        self.minis.clear();
        self.recentes = None;
        self.reabre = match self.estado {
            Estado::Vazio | Estado::Acabou | Estado::Falhou(Motivo::SemMidia) => false,
            // Ainda a caminho: quando chegar, já ganha um tocador novo.
            Estado::Abrindo => self.entregue,
            // O erro pode ter sido esta mesma troca. Um arquivo ruim só falha de novo.
            Estado::Pronto | Estado::Falhou(_) => true,
        };
        self.largar();
        if self.reabre {
            self.estado = Estado::Abrindo;
        }
    }
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, l: isize) -> Option<isize> {
        const COPYDATA: u32 = 0x004A;
        const DROPFILES: u32 = 0x0233;
        match m {
            COPYDATA => {
                let v = janela::recebidos(l)?;
                self.reunir(v);
                p.redesenhar();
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
    fn o_video_guarda_a_proporcao() {
        let r = ret(0.0, 0.0, 1120.0, 690.0);
        for (l, a) in [(1920.0, 1080.0), (1440.0, 1080.0), (1080.0, 1920.0), (2560.0, 1080.0), (16.0, 16.0)] {
            for escala in [0.0, 1.0, 1.25, 1.5, 2.0] {
                let (cabe, enche) = (lugar_do_video(r, (l, a), false, escala), lugar_do_video(r, (l, a), true, escala));
                for v in [cabe, enche] {
                    assert!((v.l / v.a - l / a).abs() < 0.02 * l / a, "{l} por {a}, {escala}: {v:?}");
                    assert!((v.meio().0 - 560.0).abs() <= 2.0 && (v.meio().1 - 345.0).abs() <= 2.0, "{v:?}");
                }
                // Inteiro: encosta em dois lados e não passa de nenhum. Cheio: cobre tudo.
                assert!(cabe.l <= 1121.0 && cabe.a <= 691.0 && (cabe.l > 1118.0 || cabe.a > 688.0), "{cabe:?}");
                assert!(enche.l >= 1119.0 && enche.a >= 689.0, "{enche:?}");
            }
        }
    }
    #[test]
    fn movimento_lento_conta_e_tremor_nao() {
        let (mut a, mut vezes) = (None, 0);
        for i in 0..100 {
            vezes += andou(&mut a, Some((i as f32, 50.0))) as u32;
        }
        assert_eq!(vezes, 33);
        let mut a = None;
        assert!((0..1000).all(|i| !andou(&mut a, Some((50.0 + [0.0, 1.0, 0.0, -1.0][i % 4], 50.0 + [1.0, -1.0][i % 2])))));
        // Sair e voltar ao mesmo lugar não é mexer; voltar por outro lado é.
        assert!(!andou(&mut a, None) && !andou(&mut a, Some((50.0, 51.0))) && andou(&mut a, Some((90.0, 51.0))));
    }
    #[test]
    fn a_legenda_que_aparece_sozinha() {
        let solta = |l: &str| Legenda { lingua: l.into(), parcial: l.contains("forced"), ..Default::default() };
        let dentro = |l: &str, padrao, parcial| Legenda { trilha: Some(0), padrao, parcial, ..solta(l) };
        let q = |v: Vec<Legenda>| escolher_legenda(&v, "pt");
        // Com o nome igual ao do vídeo ninguém sabe a língua, mas alguém a pôs ali para ele.
        assert_eq!(q(vec![solta("en"), solta("")]), Some(1));
        assert_eq!(q(vec![solta(""), solta("pt-BR"), dentro("por", true, false)]), Some(1));
        assert_eq!(q(vec![solta(""), dentro("por", true, false)]), Some(0));
        // A de outra língua não esconde a de dentro, mas vale mais do que uma também em outra.
        assert_eq!(q(vec![solta("en"), dentro("eng", true, false), dentro("por", false, false)]), Some(2));
        assert_eq!(q(vec![solta("es"), dentro("eng", true, false)]), Some(0));
        // Sem nada de fora, a da língua, mesmo que o arquivo sugira outra; se não há, a sugerida, ou nenhuma.
        assert_eq!(q(vec![dentro("eng", true, false), dentro("pt-BR", false, false)]), Some(1));
        assert_eq!(q(vec![dentro("eng", false, false), dentro("jpn", true, false)]), Some(1));
        assert_eq!((q(vec![dentro("eng", false, false)]), q(vec![])), (None, None));
        // A que só traduz placas é a última escolha, e ainda assim melhor do que outra língua.
        assert_eq!(q(vec![dentro("por", true, true), dentro("por", false, false)]), Some(1));
        assert_eq!(q(vec![solta("pt-BR.forced"), solta("pt-BR")]), Some(1));
        assert_eq!(q(vec![dentro("por", false, true), dentro("eng", true, false)]), Some(0));
    }
    #[test]
    fn outra_duracao_e_outro_arquivo() {
        assert!(retomar(None, None) && retomar(None, Some(9.0)) && retomar(Some(600.0), Some(601.9)));
        assert!(!retomar(Some(600.0), Some(603.0)) && !retomar(Some(600.0), Some(590.0)) && !retomar(Some(600.0), None));
    }
    #[test]
    fn tempo_curto_e_longo() {
        assert_eq!((horas(5.9), horas(65.0), horas(3725.0), horas(-3.0)), ("0:05".into(), "1:05".into(), "1:02:05".into(), "0:00".into()));
    }
}
