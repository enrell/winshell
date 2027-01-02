//! O visualizador: o que está aberto, o que já foi carregado e a ordem de cada quadro da janela.
//! Nada aqui toca no disco: pedidos vão para outras linhas de execução e voltam como `Recado`. Sem `unsafe`.
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc::{channel, Receiver, Sender}, Arc}};
use windows::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};
use winshell::ui::*;

use crate::{
    acoes::{acordado, minimizada, segurar_desligamento, Apagada}, comandos::Acao, cores::{self, Cores}, edicao::{aplicar, Edicao}, editar::Mesa, fila::{Guarda, Oficina},
    historico::{Dono, Historico}, info::{self, Info}, inicial::Inicial, janelas::Janela,
    gravar, ladrilho::{self, Cheia}, ler::{abrir, transparente, Falha}, lista::{self, Foto, Vigia}, miolo::inteiro, prefs::{mesmo, Listas, Prefs},
    tocador::Tocador, troca::{self, Colado, ParaCopiar}, vista::Vista, apresentar::Apresentacao,
};

mod carregar;
mod palco;
mod recados;

/// Lado das miniaturas, em pixels.
const MINI: u32 = 256;
/// Memória para fotos já decodificadas na medida da tela, e para as mesmas na placa de vídeo.
const MEMORIA: usize = 192 << 20;
const MEMORIA_MINIS: usize = 72 << 20;
/// Segundos parado até os controles sumirem.
const OCIOSO: f64 = 1.8;
/// Medidas da prévia aprovada.
pub const MARGEM: f32 = 16.0;
pub const PAINEL: f32 = 300.0;

/// Uma foto decodificada na medida da tela.
pub struct Pronta { pub px: Arc<Pixels>, /// Medida do arquivo, já na posição certa.
    pub medida: (u32, u32), pub alfa: bool, pub quadros: u32, pub pagina: u32, pub formato: &'static str, pub parcial: bool,
    /// Por que não dá para trocar o original, se for o caso.
    pub so_copia: Option<&'static str>, teto: u32 }
pub struct Mini { px: Pixels, medida: (u32, u32), cores: Cores }
/// Uma imagem colada: só existe aqui, até ser salva.
pub struct Colada { chave: u64, tela: Arc<Pronta>, pub cheia: Arc<Pixels>, pub pasta: Option<PathBuf> }

/// Uma gravação que ainda corre em outra linha: a foto, o que foi pedido dela e se é no lugar do original.
#[derive(Clone, Debug, PartialEq)]
pub struct Gravacao { pub chave: u64, pub edicao: Edicao, pub por_cima: bool }

/// O que as outras linhas de execução mandam para a janela.
pub enum Recado {
    Lista { vez: u64, r: Result<Vec<Arc<Foto>>, Falha>, abrir: Option<PathBuf>, /// A pasta de onde veio, quando foi pedido um só arquivo ou pasta.
        pasta: Option<PathBuf>, completa: bool, /// Posto antes de ler a pasta, para nenhuma mudança escapar entre um e outro.
        vigia: Option<Vigia>, /// A ordem do pedido: cada leitura corre na sua linha, e a de antes pode chegar depois.
        pedido: u64 },
    PastaMudou(u64),
    Mini { chave: u64, r: Result<Box<Mini>, Falha> },
    Tela { chave: u64, r: Result<(Arc<Pronta>, Box<Cores>), Falha> },
    Previa { chave: u64, edicao: Edicao, px: Pixels },
    Info { chave: u64, r: Result<Box<Info>, Falha> },
    Abrir(Vec<PathBuf>),
    Colou(Colado),
    Copiar(Option<Box<ParaCopiar>>),
    Salvou { g: Gravacao, r: Result<Foto, String> },
    PastaParaSalvar(PathBuf),
    Apagou { foto: Arc<Foto>, r: Result<Option<Apagada>, String> },
    Voltou { era: PathBuf, r: Result<(), String> },
    Renomeou { de: Arc<Foto>, r: Result<PathBuf, String> },
    Disse(String),
    Inicial { pedido: u64, listas: Listas, recentes: Vec<Arc<Foto>>, favoritas: Vec<Arc<Foto>>, acabou: bool },
}
/// Manda recados para a janela e a acorda.
#[derive(Clone)]
pub struct Correio { tx: Sender<Recado>, av: Avisador }
impl Correio {
    pub fn mandar(&self, r: Recado) { let _ = self.tx.send(r); self.av.avisar(); }
    /// Toca no disco: chame fora da linha da janela.
    fn vigiar(&self, pasta: &Path, vez: u64) -> Option<Vigia> { let c = self.clone(); Vigia::novo(pasta, move || c.mandar(Recado::PastaMudou(vez))) }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fonte { Nada, Pasta(PathBuf), Soltas(Vec<PathBuf>), Favoritas, Colada }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo { Ver, Cortar, Cor, Tamanho, Apresentar }

/// A foto que está sendo mostrada, que pode ser a anterior enquanto a nova não chega.
pub struct Mostra { pub chave: u64, pub foto: Option<Arc<Foto>>, pub medida: (u32, u32) }
struct Previa { chave: u64, edicao: Edicao, img: Imagem }
pub struct Recadinho { pub texto: String, pub acao: Option<(&'static str, Acao)>, pub ate: f64 }
/// Segundos que um aviso fica na tela: o mínimo dele, ou o bastante para ler sem pressa uma frase comprida.
fn tempo_de_ler(t: &str, minimo: f64) -> f64 { (t.chars().count() as f64 / 12.0).clamp(minimo, 20.0) }

pub struct Visor {
    rx: Receiver<Recado>,
    tx: Sender<Recado>,
    rx_cheia: Receiver<(u64, ladrilho::Aviso)>,
    tx_cheia: Sender<(u64, ladrilho::Aviso)>,
    av: Avisador,
    pub prefs: Prefs,
    pedidos: Vec<PathBuf>,
    comecou: bool,

    pub fonte: Fonte,
    pub vez: u64,
    todas: Vec<Arc<Foto>>,
    pub fotos: Vec<Arc<Foto>>,
    pub so_favoritas: bool,
    pub atual: usize,
    pub listando: bool,
    /// Quantas leituras da lista já foram pedidas, e de qual delas é a que está valendo.
    pub lista_pedida: u64,
    pub lista_aplicada: u64,
    /// A lista a caminho é de uma abertura nova, e não da mesma pasta lida de novo.
    nova: bool,
    pub falha_lista: Option<Falha>,
    vigia: Option<Vigia>,
    pub apagando: HashSet<PathBuf>,

    of_telas: Oficina,
    of_minis: Oficina,
    of_previa: Oficina,
    of_info: Oficina,
    telas: Guarda<Arc<Pronta>>,
    imagens: Guarda<Imagem>,
    minis: Guarda<Imagem>,
    medidas: HashMap<u64, (u32, u32)>,
    pub cores: HashMap<u64, Arc<Cores>>,
    pub falhas: HashMap<u64, Falha>,
    /// Falhas que talvez já tenham passado: são conferidas com o aviso ainda na tela, para ele não piscar. `true`: a da miniatura.
    duvidas: HashSet<(u64, bool)>,
    pub infos: HashMap<u64, Info>,
    pub colada: Option<Colada>,
    paginas: HashMap<u64, u32>,
    teto: u32,

    pub mostra: Option<Mostra>,
    pub espera: Option<f64>,
    ultimo: Option<(Imagem, Ret)>,
    saindo: Option<(Imagem, Ret)>,
    direcao: f32,
    vez_troca: u64,
    suave: bool,
    inicio_troca: f64,
    vez_giro: u64,
    giro_anim: (f32, f32),
    pub vista: Vista,
    previa: Option<Previa>,
    pub cheia: Option<Cheia>,
    cheia_pronta: bool,
    cheia_desde: f64,
    pub tocador: Option<Tocador>,
    pega: Option<(f64, f64)>,
    rastro: Vec<(f64, f64, f64)>,
    fundo: (Cor, Cor),
    vez_fundo: u64,

    pub historicos: HashMap<u64, Historico>,
    pub gesto: u64,
    pub modo: Modo,
    pub mesa: Mesa,
    pub apres: Apresentacao,
    pub info: bool,
    pub altura_do_painel: f32,
    pub inicio: Inicial,
    pub sobre_controles: bool,
    /// A foto está sendo arrastada: nada fica por cima dela.
    arrastando: bool,
    /// Os controles já se apresentaram desde que a foto abriu.
    apresentou: bool,
    /// Última vez que o ponteiro andou, em qualquer lugar.
    moveu: f64,
    /// Foto para onde ir quando a lista chegar.
    pub quer: Option<PathBuf>,
    /// Campo da janela recém-aberta que recebe o teclado assim que for desenhado.
    pub focar: Option<Id>,
    pub em_tela_cheia: bool,
    pub janela: Janela,
    pub menu: Option<Menu<Acao>>,
    pub recado: Option<Recadinho>,
    pub gravando: Vec<Gravacao>,
    pub fechar_mesmo: bool,
    /// Pediram para fechar no meio de uma gravação: fecha quando ela terminar.
    fechar_ao_salvar: bool,
    pub copiada: Option<(u32, f64)>,
    pub rolagem_tira: Option<f32>,
    pub soltando: Arc<AtomicBool>,
    pub agora: f64,
    dt: f64,
    mexeu: f64,
    soltou: bool,
    rato: Option<(f32, f32)>,
    titulo: String,
    vista_desde: f64,
    anotada: u64,
}

impl Visor {
    pub fn novo(pedidos: Vec<PathBuf>) -> Visor {
        let (tx, rx) = channel();
        let (tx_cheia, rx_cheia) = channel();
        // Duas linhas para as fotos: a que se quer ver nunca espera uma vizinha terminar.
        Visor {
            rx, tx, rx_cheia, tx_cheia, av: Punho { h: Default::default() }.avisador(), prefs: Prefs::ler(), pedidos, comecou: false,
            fonte: Fonte::Nada, vez: 0, todas: vec![], fotos: vec![], so_favoritas: false, atual: 0, listando: false, lista_pedida: 0, lista_aplicada: 0, nova: false, falha_lista: None, vigia: None,
            apagando: HashSet::new(),
            of_telas: Oficina::nova(2), of_minis: Oficina::nova(2), of_previa: Oficina::nova(1), of_info: Oficina::nova(1),
            telas: Guarda::nova(MEMORIA), imagens: Guarda::nova(MEMORIA), minis: Guarda::nova(MEMORIA_MINIS), medidas: HashMap::new(),
            cores: HashMap::new(), falhas: HashMap::new(), duvidas: HashSet::new(), infos: HashMap::new(), colada: None, paginas: HashMap::new(), teto: 0,
            mostra: None, espera: None, ultimo: None, saindo: None, direcao: 0.0, vez_troca: 0, suave: false, inicio_troca: 0.0, vez_giro: 0,
            giro_anim: (0.0, 1.0), vista: Vista::default(), previa: None, cheia: None, cheia_pronta: false, cheia_desde: 0.0,
            tocador: None, pega: None, rastro: vec![], fundo: (cores::NEUTRO, cores::NEUTRO), vez_fundo: 0,
            historicos: HashMap::new(), gesto: 1, modo: Modo::Ver, mesa: Mesa::default(), apres: Apresentacao::default(), info: false,
            altura_do_painel: 0.0, inicio: Inicial::default(), sobre_controles: false, arrastando: false, apresentou: false, moveu: f64::NEG_INFINITY, quer: None, focar: None, em_tela_cheia: false,
            janela: Janela::Nenhuma, menu: None, recado: None, gravando: vec![], fechar_mesmo: false, fechar_ao_salvar: false,
            copiada: None, rolagem_tira: None,
            soltando: Arc::new(AtomicBool::new(cfg!(debug_assertions) && std::env::var_os("WINSHELL_SOLTAR").is_some())), agora: 0.0, dt: 0.0,
            mexeu: 0.0, soltou: false, rato: None, titulo: String::new(), vista_desde: 0.0, anotada: 0,
        }
    }
    pub fn correio(&self) -> Correio { Correio { tx: self.tx.clone(), av: self.av } }

    // O que está aberto ------------------------------------------------------------------------------------------------
    pub fn foto(&self) -> Option<Arc<Foto>> { self.fotos.get(self.atual).cloned() }
    pub fn chave_de(&self, f: &Foto) -> u64 { let k = f.chave(); self.paginas.get(&k).map_or(k, |p| id((k, p))) }
    /// Identifica a foto pedida (e a página dela), já carregada ou não.
    pub fn chave(&self) -> Option<u64> { if let Some(c) = &self.colada { return Some(c.chave); } self.fotos.get(self.atual).map(|f| self.chave_de(f)) }
    pub fn pronta(&mut self) -> Option<Arc<Pronta>> {
        let k = self.chave()?;
        if let Some(c) = &self.colada { if c.chave == k { return Some(c.tela.clone()); } }
        self.telas.pegar(k).cloned()
    }
    pub fn falha(&self) -> Option<&Falha> { self.falhas.get(&self.chave()?) }
    /// A foto pedida já é a que está na tela.
    pub fn chegou(&self) -> bool { self.mostra.as_ref().map(|m| m.chave) == self.chave() && self.mostra.is_some() }
    pub fn aberta(&self) -> bool { self.fonte != Fonte::Nada }

    /// Abre arquivos ou uma pasta. O disco é lido em outra linha de execução; a foto pedida aparece antes da lista inteira.
    pub fn abrir(&mut self, v: Vec<PathBuf>) {
        if v.is_empty() { return; }
        self.vez += 1;
        self.vigia = None;
        self.sair_dos_modos();
        self.janela = Janela::Nenhuma;
        self.colada = None;
        self.falha_lista = None;
        self.so_favoritas = false;
        (self.listando, self.nova) = (true, true);
        self.lista_pedida += 1;
        let (c, vez, ordem, pedido) = (self.correio(), self.vez, self.prefs.ordem, self.lista_pedida);
        // Se é arquivo ou pasta, só a outra linha descobre; ela manda a pasta certa junto com a lista.
        self.fonte = if let [um] = v.as_slice() { Fonte::Pasta(um.clone()) } else { Fonte::Soltas(v.clone()) };
        std::thread::spawn(move || {
            if let [um] = v.as_slice() {
                let um = std::path::absolute(um).unwrap_or_else(|_| um.clone());
                if um.is_dir() {
                    let vigia = c.vigiar(&um, vez);
                    return c.mandar(Recado::Lista { vez, pedido, r: lista::listar(&um, None, ordem), abrir: None, pasta: Some(um), completa: true, vigia });
                }
                let pasta = um.parent().unwrap_or(&um).to_path_buf();
                c.mandar(Recado::Lista { vez, pedido, r: Ok(vec![Arc::new(Foto::talvez(&um))]), abrir: Some(um.clone()), pasta: Some(pasta.clone()), completa: false, vigia: None });
                let vigia = c.vigiar(&pasta, vez);
                let r = lista::listar(&pasta, Some(&um), ordem).map(|mut l| {
                    if !l.iter().any(|f| mesmo(&f.caminho, &um)) { l.push(Arc::new(Foto::talvez(&um))); lista::ordenar(&mut l, ordem); }
                    l
                });
                // Se a pasta não puder ser lida, a foto pedida continua na tela sozinha.
                c.mandar(Recado::Lista { vez, pedido, r: r.or_else(|_| Ok(vec![Arc::new(Foto::talvez(&um))])), abrir: Some(um), pasta: Some(pasta), completa: true, vigia });
            } else {
                let primeira = v.iter().find(|p| !p.is_dir()).cloned();
                c.mandar(Recado::Lista { vez, pedido, r: Ok(juntar(&v, ordem)), abrir: primeira, pasta: None, completa: true, vigia: None });
            }
        });
    }
    pub fn abrir_favoritas(&mut self) {
        self.vez += 1;
        self.vigia = None;
        self.sair_dos_modos();
        self.colada = None;
        self.falha_lista = None;
        self.so_favoritas = false;
        self.fonte = Fonte::Favoritas;
        (self.listando, self.nova) = (true, true);
        self.relistar();
    }
    pub fn voltar_ao_inicio(&mut self) {
        self.vez += 1;
        self.vigia = None;
        self.sair_dos_modos();
        self.janela = Janela::Nenhuma;
        self.fonte = Fonte::Nada;
        self.inicio.pediu = false;
        self.colada = None;
        self.info = false;
        (self.todas, self.fotos, self.atual) = (vec![], vec![], 0);
        (self.mostra, self.ultimo, self.saindo, self.cheia, self.tocador, self.falha_lista) = (None, None, None, None, None, None);
        self.por_fundo(cores::NEUTRO);
    }
    /// Lê de novo a mesma fonte: algo mudou no disco, na ordem ou nas favoritas.
    pub fn relistar(&mut self) {
        self.lista_pedida += 1;
        let (c, vez, ordem, fonte, pedido) = (self.correio(), self.vez, self.prefs.ordem, self.fonte.clone(), self.lista_pedida);
        let aberta = self.foto().map(|f| f.caminho.clone());
        let favoritas = self.prefs.listas.favoritas.clone();
        let vigiar = self.vigia.as_ref().is_none_or(Vigia::acabou);
        std::thread::spawn(move || {
            let vigia = if let (true, Fonte::Pasta(p)) = (vigiar, &fonte) { c.vigiar(p, vez) } else { None };
            let r = match fonte {
                Fonte::Pasta(p) => lista::listar(&p, aberta.as_deref(), ordem),
                Fonte::Soltas(v) => Ok(juntar(&v, ordem)),
                Fonte::Favoritas => Ok(juntar(&favoritas, ordem)),
                _ => return
            };
            c.mandar(Recado::Lista { vez, pedido, r, abrir: None, pasta: None, completa: true, vigia });
        });
    }
    /// Refaz a lista visível a partir da lida, mantendo a foto atual quando ela ainda está lá.
    pub fn filtrar(&mut self, quer: Option<&Path>) {
        let agora = quer.map(Path::to_path_buf).or_else(|| self.foto().map(|f| f.caminho.clone()));
        self.fotos = self.todas.iter().filter(|f| !self.apagando.contains(&f.caminho) && (
            !self.so_favoritas || self.prefs.favorita(&f.caminho)
        )).cloned().collect();
        let onde = agora.and_then(|p| self.fotos.iter().position(|f| mesmo(&f.caminho, &p)));
        self.atual = onde.unwrap_or(self.atual).min(self.fotos.len().saturating_sub(1));
    }
    pub fn ir(&mut self, i: usize) {
        if i == self.atual || i >= self.fotos.len() { return; }
        if self.modo != Modo::Apresentar { self.sair_dos_modos(); }
        self.direcao = if i > self.atual { 1.0 } else { -1.0 };
        self.atual = i;
        self.rolagem_tira = None;
    }
    /// Anda pela lista; no fim, volta ao começo.
    pub fn andar(&mut self, d: isize) {
        let n = self.fotos.len() as isize;
        if n < 2 { return; }
        self.ir((self.atual as isize + d).rem_euclid(n) as usize);
        self.direcao = d.signum() as f32;
    }
    pub fn pagina_pedida(&self) -> Option<u32> { self.foto().and_then(|f| self.paginas.get(&f.chave()).copied()) }
    /// A próxima troca aparece no lugar, sem deslizar para um lado.
    pub fn direcao_livre(&mut self) { self.direcao = 0.0; }
    /// A página em que esta foto vai estar quando for vista. `None`: a que ela abre.
    pub fn pagina_de(&mut self, f: &Foto, p: Option<u32>) { match p { Some(p) => self.paginas.insert(f.chave(), p), None => self.paginas.remove(&f.chave()) }; }
    pub fn por_pagina(&mut self, p: u32) { if let Some(f) = self.foto() { self.paginas.insert(f.chave(), p); self.direcao = 0.0; } }

    // Edições ------------------------------------------------------------------------------------------------------------
    pub fn edicao(&self) -> Edicao { self.chave().and_then(|k| self.historicos.get(&k)).map(Historico::atual).unwrap_or_default() }
    /// A gravação em curso da foto que está na tela.
    pub fn gravando_esta(&self) -> Option<&Gravacao> { let k = self.chave()?; self.gravando.iter().find(|g| g.chave == k) }
    pub fn editar(&mut self, e: Edicao, gesto: u64) {
        let Some(k) = self.chave() else { return };
        // O arquivo está virando a versão editada: uma mudança agora seria sobre a de antes.
        if self.gravando_esta().is_some_and(|g| g.por_cima) { return self.dizer(t!("Saving…")); }
        if let Some(t) = &mut self.tocador { t.pausar(); }
        let dono = self.foto().filter(|_| self.colada.is_none()).map(|foto| Dono { foto, pagina: self.pagina_pedida(), apagada: false });
        let h = self.historicos.entry(k).or_default();
        h.dono = dono;
        h.por(e, gesto);
    }
    pub fn medida(&self) -> (u32, u32) { self.mostra.as_ref().map_or((1, 1), |m| m.medida) }
    /// As edições por salvar de fotos que ainda existem.
    pub fn editadas(&self) -> impl Iterator<Item = (u64, &Historico)> { self.historicos.iter().map(|(k, h)| (*k, h)).filter(|(k, h)| h.por_salvar() && self.ainda_existe(*k, h)) }
    pub fn por_salvar(&self) -> usize { self.editadas().count() }
    /// Da pasta aberta sabemos tudo. De outra, só que a foto não foi apagada por aqui. Uma imagem colada só existe na tela.
    fn ainda_existe(&self, k: u64, h: &Historico) -> bool {
        let Some(d) = &h.dono else { return self.chave() == Some(k) };
        let p = &d.foto.caminho;
        if d.apagada || self.apagando.contains(p) { return false; }
        let daqui = matches!(&self.fonte, Fonte::Pasta(f) if p.parent().is_some_and(|x| mesmo(x, f))) && !self.listando && self.falha_lista.is_none();
        !daqui || self.todas.iter().any(|f| f.chave() == d.foto.chave())
    }
    /// O que falta para poder sair, se falta: o fim de uma gravação, que não pode ser cortada no meio, ou a resposta sobre o que não foi salvo.
    fn falta_para_sair(&mut self) -> Option<&'static str> {
        if !self.gravando.is_empty() { self.fechar_ao_salvar = true; return Some(t!("Saving a photo")); }
        if self.por_salvar() == 0 || self.fechar_mesmo { return None; }
        self.janela = Janela::Sair;
        Some(t!("Some photos have changes that weren't saved"))
    }
    /// O que a tela deve mostrar agora: no corte, a imagem inteira; com "ver original" seguro, sem as cores.
    fn desejada(&self) -> Edicao {
        let mut e = self.edicao();
        e.tamanho = None;
        if self.modo == Modo::Cortar { e.corte = None; e.nivel = 0.0; }
        if self.mesa.original { e = Edicao { giro: e.giro, corte: e.corte, nivel: e.nivel, ..Default::default() }; }
        e
    }
    /// Medida em pixels do que está na tela.
    fn medida_vista(&self) -> (f64, f64) {
        let e = self.edicao();
        let m = if self.modo == Modo::Cortar { e.girada(self.medida()) } else { e.medida(self.medida()) };
        (m.0 as f64, m.1 as f64)
    }

    pub fn dizer(&mut self, t: impl Into<String>) { let texto = t.into(); self.recado = Some(Recadinho { ate: self.agora + tempo_de_ler(&texto, 4.0), texto, acao: None }); }
    pub fn dizer_com(&mut self, t: impl Into<String>, nome: &'static str, a: Acao) {
        let texto = t.into();
        self.recado = Some(Recadinho { ate: self.agora + tempo_de_ler(&texto, 8.0), texto, acao: Some((nome, a)) });
    }


    // Quadro -------------------------------------------------------------------------------------------------------------
    /// Os controles vêm ao abrir a foto, com Tab ou quando o mouse anda perto de onde eles ficam. Na apresentação e na edição, com qualquer gesto.
    fn atividade(&mut self, q: &mut Quadro) {
        let andou = q.rato() != self.rato;
        if andou { self.rato = q.rato(); self.moveu = self.agora; }
        let tab = matches!(q.evento(), Some(quadro::Evento::Tecla { tecla: Tecla::TAB, .. }));
        let vale = self.modo != Modo::Ver || tab || q.rato().is_some_and(|p| perto_dos_controles(q.area, p));
        if vale && (andou || q.evento().is_some()) { self.mexeu = self.agora; }
        if !self.aberta() { self.apresentou = false; } else if !self.apresentou && self.chegou() { self.apresentou = true; self.mexeu = self.agora; }
        if matches!(q.evento(), Some(quadro::Evento::Solta { botao: 0 })) { self.gesto += 1; self.soltou = true; }
    }
    pub fn controles_a_mostra(&self, q: &Quadro) -> bool {
        let sempre = !matches!(self.modo, Modo::Ver | Modo::Apresentar) || self.info || self.falha().is_some() || self.falha_lista.is_some()
            || self.fotos.is_empty() && self.colada.is_none() || self.menu.is_some() || self.janela.aberta() || q.em_modal();
        sempre || !self.arrastando && (self.sobre_controles || self.agora - self.mexeu < OCIOSO)
    }
    /// Nos testes, esperar o disco não é ficar parado: quanto faz que ninguém mexe, e como devolver isso depois da espera.
    #[cfg(test)]
    pub fn parado(&self) -> f64 { self.agora - self.mexeu }
    #[cfg(test)]
    pub fn por_parado(&mut self, s: f64) { self.mexeu = self.agora - s; }
    fn anotar(&mut self) {
        // Só entra nas últimas vistas quem ficou um instante na tela, não tudo por onde se passou correndo.
        let Some(m) = &self.mostra else { return };
        if self.anotada == m.chave || self.falhas.contains_key(&m.chave) || self.modo == Modo::Apresentar { return; }
        if self.agora - self.vista_desde > 0.8 { self.anotada = m.chave; if let Some(f) = m.foto.clone() { self.prefs.viu(&f.caminho); } }
    }


    fn acompanhar(&mut self, q: &mut Quadro) {
        // GIF: um trabalhador monta os quadros enquanto a foto está na tela.
        if let (Some(p), Some(m)) = (self.pronta(), &self.mostra) {
            if p.formato == "GIF" && p.quadros > 1 && self.tocador.is_none() && self.colada.is_none() && self.chave() == Some(m.chave) {
                if let Some(f) = &m.foto { self.tocador = Some(Tocador::novo(&f.caminho, m.chave, self.av, self.edicao().nenhuma())); }
            }
        }
        // Minimizada, ninguém vê: o GIF espera.
        if let Some(t) = self.tocador.as_mut().filter(|_| !minimizada(q.punho.h)) {
            t.passo(q);
            let m = t.px.as_ref().map(|p| (p.l, p.a));
            let k = t.chave;
            if let Some(m) = m { self.medidas.insert(k, m); }
        }
        // Giro, corte ou tamanho mudaram a medida: a vista acompanha.
        let v = self.medida_vista();
        if self.mostra.is_some() && v != self.vista.imagem() { self.vista.mudar_imagem(v); }
        if let Some(c) = self.chave().filter(|_| self.chegou()).and_then(|k| self.cores.get(&k)).map(|c| c.fundo) {
            if self.falha().is_none() { self.por_fundo(c); }
        }
        self.anotar();
        let t = if let Some(f) = self.foto() {
            tf!("{} – Images"; f.nome)
        } else if self.colada.is_some() {
            t!("Pasted image – Images").into()
        } else {
            t!("Images").to_string()
        };
        if t != self.titulo { self.titulo = t.clone(); q.depois("título da janela", move |p| p.titulo(&t)); }
    }

    fn comecar(&mut self, q: &mut Quadro) {
        self.comecou = true;
        let (c, em, av) = (self.correio(), self.soltando.clone(), self.av);
        q.depois("aceitar arquivos soltos", move |p| troca::aceitar(p.h, em, move || av.avisar(), move |v| c.mandar(Recado::Abrir(v))));
        let v = std::mem::take(&mut self.pedidos);
        self.abrir(v);
    }
    pub fn sair_dos_modos(&mut self) {
        self.mesa.original = false;
        if self.modo == Modo::Apresentar { acordado(false); }
        self.modo = Modo::Ver;
        self.suave = false;
    }
    pub fn por_suave(&mut self, sim: bool) { self.suave = sim; }
}

/// Arquivos soltos e o conteúdo das pastas entre eles, sem repetir.
fn juntar(v: &[PathBuf], ordem: lista::Ordem) -> Vec<Arc<Foto>> {
    let mut r: Vec<Arc<Foto>> = vec![];
    for p in v {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.clone());
        if p.is_dir() { r.extend(lista::listar(&p, None, ordem).unwrap_or_default()); } else if let Ok(f) = Foto::de(&p) { r.push(Arc::new(f)); }
    }
    let mut vistos = HashSet::new();
    r.retain(|f| vistos.insert(f.caminho.to_string_lossy().to_lowercase()));
    lista::ordenar(&mut r, ordem);
    r
}

/// Faixa do topo, faixa do pé e a altura das setas nos lados.
fn perto_dos_controles(a: Ret, p: (f32, f32)) -> bool {
    let (x, y) = (p.0 - a.x, p.1 - a.y);
    y < 90.0 || y > a.a - 120.0 || (x < 100.0 || x > a.l - 100.0) && (y - a.a / 2.0).abs() < 90.0
}

impl App for Visor {
    fn quadro(&mut self, q: &mut Quadro) {
        self.av = q.punho.avisador();
        self.dt = (q.agora - self.agora).clamp(0.0, 0.05);
        self.agora = q.agora;
        if !self.comecou { self.comecar(q); }
        let escala = q.punho.escala();
        self.receber(q);
        self.conferir_alvo();
        if self.fechar_ao_salvar && self.gravando.is_empty() { self.fechar_ao_salvar = false; q.depois("fechar", |p| p.fechar()); }
        self.atividade(q);
        self.preparar(q, escala);
        self.trocar();
        self.acompanhar(q);
        self.pedir_previa();

        let t = q.mola_de(id(("fundo", self.vez_fundo)), 0.0, 1.0, LENTA);
        let fundo = self.fundo.0.misturar(self.fundo.1, t);
        // No vidro, a cor da foto vira um véu: escuro o bastante para o texto branco, claro o bastante para ver o desfoque.
        if self.aberta() { q.d.ret(q.area, if q.t.vidro { fundo.alfa(0.62) } else { fundo }); }

        let p = q.liga(id("painel"), self.info && self.aberta(), FIRME).clamp(0.0, 1.0);
        let mut livre = q.area;
        let painel = livre.dir((PAINEL * p).round());
        let s = q.tocar(id("foto"), livre, quadro::Papel::Area, t!("Photo"));
        if !self.aberta() {
            self.inicial(q);
        } else {
            let palco = self.palco(livre);
            self.pintar(q, livre, palco, escala);
            self.estados(q, livre);
            if painel.l > 1.0 { self.painel(q, painel); }
            let mostrar = self.controles_a_mostra(q);
            let v = q.liga(id("controles"), mostrar, LENTA).clamp(0.0, 1.0);
            if mostrar {
                if let Some(m) = Some(OCIOSO - (self.agora - self.mexeu)).filter(|m| *m > 0.0) { q.acordar_em(m); }
            } else {
                let parado = self.agora - self.moveu;
                if parado < OCIOSO { q.acordar_em(OCIOSO - parado); }
                if v < 0.5 && parado >= OCIOSO && !self.arrastando && q.rato().is_some() && q.janela_ativa() { q.cursor(quadro::Cursor::Nenhum); }
            }
            match self.modo {
                Modo::Ver => self.controles(q, livre, v),
                Modo::Apresentar => self.apresentacao(q, livre, v),
                _ => self.mesa_de_edicao(q, livre, palco),
            }
            self.gestos(q, s, palco);
        }
        self.recadinho(q);
        if self.soltando.load(Relaxed) { soltar_aqui(q); }
        self.janelas(q);
        let mut m = self.menu.take();
        let a = q.menu(&mut m);
        if self.menu.is_none() { self.menu = m; }
        if let Some(a) = a { self.fazer(q, a); }
        self.atalhos(q);
        // O mouse não deixa o foco preso em um botão: Espaço e setas continuam passando as fotos.
        if std::mem::take(&mut self.soltou) && !q.digitando() && !self.janela.aberta() { q.focar(0); }
        self.avancar_apresentacao(q);
    }
    fn fechar(&mut self, p: Punho) -> bool {
        if self.falta_para_sair().is_some() { p.redesenhar(); return false; }
        acordado(false);
        troca::recusar(p.h);
        true
    }
    /// Desligar ou sair da conta pergunta o mesmo que fechar. Se a pessoa desistir de desligar, a pergunta continua na tela.
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, _: isize) -> Option<isize> {
        if m == WM_ENDSESSION && w == 0 { self.fechar_ao_salvar = false; segurar_desligamento(p.h, None); }
        if m != WM_QUERYENDSESSION { return None; }
        let motivo = self.falta_para_sair()?;
        segurar_desligamento(p.h, Some(motivo));
        p.redesenhar();
        Some(0)
    }
    fn dispositivo_novo(&mut self) {
        // As imagens da placa somem; as da memória comum continuam e voltam para a placa no próximo quadro.
        self.imagens.limpar();
        self.minis.limpar();
        (self.previa, self.ultimo, self.saindo) = (None, None, None);
        if let Some(c) = &mut self.cheia { c.esquecer_tela(); }
        if let Some(t) = &mut self.tocador { t.dispositivo_novo(); }
    }
}
fn soltar_aqui(q: &mut Quadro) {
    let r = q.area.recuar(MARGEM);
    q.d.ret(q.area, TINTA.alfa(0.72));
    q.d.contorno(r, q.t.raio(18.0), q.t.destaque, 3.0);
    let (mx, my) = r.meio();
    q.d.icone_em(ic::IMAGEM, ret(mx - 32.0, my - 60.0, 64.0, 64.0), 64.0, q.t.destaque, 1.8, 1.0);
    q.d.texto(ret(r.x, my + 16.0, r.l, 32.0), t!("Drop to open"), &Estilo::novo(22.0).negrito().centro(), BRANCO);
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::provas::{Janela, FOTOS};
    /// Uma pasta que muda o dia inteiro, como a de capturas de tela, não pode encher a memória com o que já não existe.
    #[test]
    fn o_que_ja_nao_existe_sai_da_memoria() {
        let mut j = Janela::nova("podar");
        j.ver(FOTOS[3]);
        let k = j.a.chave().unwrap();
        for m in 1..50 {
            j.a.medidas.insert(m, (1, 1));
            j.a.cores.insert(m, Default::default());
            j.a.infos.insert(m, Info::default());
            j.a.falhas.insert(m, Falha::Sumiu);
        }
        j.reler();
        assert!(j.a.medidas.len() <= 5 && j.a.cores.len() <= 5 && j.a.infos.is_empty() && j.a.falhas.len() <= 1);
        assert!(j.a.chave() == Some(k) && j.a.medidas.contains_key(&k) && j.a.cores.contains_key(&k));
    }
    /// Soltar arquivos e pastas misturados mostra cada foto uma vez, na ordem de sempre.
    #[test]
    fn soltas_e_pastas_sem_repetir() {
        let d = crate::ler::testes::Pasta::nova("juntar");
        let sub = d.0.join("dentro");
        std::fs::create_dir(&sub).unwrap();
        for p in [d.0.join("10.png"), d.0.join("9.png"), sub.join("2.png"), sub.join("1.png"), sub.join("nota.txt")] { std::fs::write(p, "x").unwrap(); }
        let outra_caixa = PathBuf::from(d.0.join("9.png").to_string_lossy().to_uppercase());
        let pedidos = [d.0.join("10.png"), sub.clone(), d.0.join("9.png"), outra_caixa, sub.join("1.png"), d.0.join("sumiu.png")];
        let nomes: Vec<String> = juntar(&pedidos, lista::Ordem::Nome).iter().map(|f| f.nome.clone()).collect();
        assert_eq!(nomes, ["1.png", "2.png", "9.png", "10.png"]);
        assert!(juntar(&[d.0.join("sumiu.png"), d.0.join("sem isto")], lista::Ordem::Nome).is_empty());
    }
    /// Quando as vizinhas não cabem todas na memória, como numa janela 4K, cada uma que chegava tirava outra, que era pedida de novo, sem fim.
    #[test]
    fn parado_em_uma_foto_as_vizinhas_acabam() {
        use crate::ler::testes::{gravar, quadrantes, Pasta};
        let d = Pasta::nova("vizinhas");
        for i in 0..7 { gravar(&d.0.join(format!("{i}.bmp")), &windows::Win32::Graphics::Imaging::GUID_ContainerFormatBmp, &[quadrantes(200, 150)], &[]); }
        let (p, uma) = (d.0.join("3.bmp"), 200 * 150 * 4);
        let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
        // A tira de miniaturas conta quanto cada uma mede.
        j.ate("as miniaturas", |a| a.medidas.len() == 7);
        for cabem in [1, 2, 3, 4, 5] {
            j.a.telas = Guarda::nova(uma * cabem + uma / 2);
            let mut parados = 0;
            j.ate(&format!("parar com {cabem}"), |a| {
                let pedindo = !a.listando && a.fotos.iter().any(|f| a.of_telas.tem(f.chave()));
                parados = if a.listando || pedindo || !a.chegou() { 0 } else { parados + 1 };
                parados > 30
            });
            let prontas: Vec<&str> = j.a.fotos.iter().filter(|f| j.a.telas.tem(f.chave())).map(|f| f.nome.as_str()).collect();
            let esperadas = [&["3.bmp"][..], &["3.bmp", "4.bmp"], &["2.bmp", "3.bmp", "4.bmp"], &["2.bmp", "3.bmp", "4.bmp", "5.bmp"], &["1.bmp", "2.bmp", "3.bmp", "4.bmp", "5.bmp"]];
            assert_eq!(prontas, esperadas[cabem - 1], "{cabem}");
        }
    }
}
