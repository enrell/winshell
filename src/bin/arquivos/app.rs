//! O estado do programa: abas, o que cada uma mostra, e a chegada do que as outras linhas de execução preparam.
use super::{
    arranjo::*, arraste, busca, detalhes, discos, enderecos::*, fundo::*, gestos::*, itens::*, lista::*, listar, miniaturas::*, nativo, operacoes::*, previa, som,
    tamanhos, transferencia, vigia,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};
use winshell::{
    tela::Preferencias,
    ui::{Campo, Id, Punho, Quadro},
};

/// Fora do que aparece, os detalhes são pedidos em lotes: a fila nunca guarda uma pasta enorme inteira.
const DE_UMA_VEZ: usize = 400;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Estado {
    #[default]
    Carregando,
    Pronta,
    Falhou(Falha),
}
/// Uma lista na tela: a pasta de uma aba ou o resultado de uma busca.
#[derive(Default)]
pub struct Vista {
    pub lista: Lista,
    pub arranjo: Arranjo,
    /// Ordem e grupos precisam ser refeitos.
    pub sujo: bool,
    pub largura: f32,
    pub carga: u32,
    pub parar: Parar,
    pub estado: Estado,
    /// A pasta está sendo lida de novo, e se alguém pediu outra leitura nesse meio-tempo: vem uma de cada vez.
    relendo: bool,
    outra_vez: bool,
    /// Quanto está rolado agora.
    pub y: f32,
    /// Rolagem a repor quando o conteúdo chegar.
    pub rola: Option<f32>,
    /// Largura e tamanho com que as posições foram calculadas.
    pub medida: f32,
    /// Quantas vezes a ordem foi refeita: quem depende dela sabe que mudou.
    pub arrumacoes: u32,
    /// O cursor andou pelo teclado: a rolagem acompanha.
    pub mostrar: bool,
    /// Muitos detalhes chegando: refaz o arranjo só neste instante.
    pub refazer_em: Option<f64>,
    pub escolher: Option<Escolher>,
    /// Quando a pessoa tocou em algo pela última vez com esta lista à vista. O relógio é `Arquivos::numero`: o que foi pedido depois tem um
    /// número maior.
    pub tocada: u32,
}
/// O que o programa vai escolher sozinho assim que aparecer: o que acabou de ser colado, a pasta de onde a pessoa veio.
pub struct Escolher {
    /// O número do pedido. Se a pessoa tocou em algo depois, a seleção já é dela, e isto não vale mais.
    pub desde: u32,
    pub nomes: Vec<String>,
    /// Algum já apareceu: os próximos se somam.
    pub achou: bool,
    /// Rola até o primeiro.
    pub mostrar: bool,
    pub criando: Option<Criando>,
}
/// Uma pasta ou um arquivo novo que ainda não apareceu. O nome dele abre para escrever, e a pessoa já pode estar digitando.
#[derive(Default)]
pub struct Criando {
    pub pasta: bool,
    pub letras: String,
    /// Já veio o Enter.
    pub pronto: bool,
}
impl Escolher {
    pub fn novo(desde: u32, nomes: Vec<String>) -> Escolher {
        Escolher { desde, nomes, achou: false, mostrar: true, criando: None }
    }
}
/// O que você escolheu para uma pasta. Fica guardado por pasta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jeito {
    pub visao: Visao,
    pub tam: f32,
    pub ordem: Option<(Ordem, bool)>,
    pub agrupar: Option<Agrupar>,
}
impl Default for Jeito {
    fn default() -> Self {
        Jeito { visao: Visao::Automatica, tam: 45.0, ordem: None, agrupar: None }
    }
}
impl Jeito {
    pub fn escrever(&self) -> String {
        let o = self.ordem.map_or(String::new(), |(o, d)| format!("{}{}", ["n", "d", "t", "p", "o"][o as usize], if d { "-" } else { "+" }));
        let a = self.agrupar.map_or("", |a| ["nada", "data", "tipo", "tamanho"][a as usize]);
        format!("{};{};{o};{a}", ["auto", "lista", "grade"][self.visao as usize], self.tam.round())
    }
    pub fn ler(t: &str) -> Jeito {
        let mut p = t.split(';');
        let visao = match p.next() {
            Some("lista") => Visao::Lista,
            Some("grade") => Visao::Grade,
            _ => Visao::Automatica,
        };
        let tam = p.next().and_then(|t| t.parse::<f32>().ok()).filter(|t| t.is_finite()).unwrap_or(45.0).clamp(0.0, 100.0);
        let ordem = p.next().and_then(|o| {
            let q = match o.chars().next()? {
                'n' => Ordem::Nome,
                'd' => Ordem::Data,
                't' => Ordem::Tamanho,
                'p' => Ordem::Tipo,
                'o' => Ordem::Origem,
                _ => return None,
            };
            Some((q, o.ends_with('-')))
        });
        let agrupar = match p.next() {
            Some("nada") => Some(Agrupar::Nada),
            Some("data") => Some(Agrupar::Data),
            Some("tipo") => Some(Agrupar::Tipo),
            Some("tamanho") => Some(Agrupar::Tamanho),
            _ => None,
        };
        Jeito { visao, tam, ordem, agrupar }
    }
}
pub struct Parada {
    pub local: Local,
    pub rola: f32,
    pub escolhidos: Vec<String>,
}
#[derive(Default)]
pub struct Busca {
    pub campo: Campo,
    pub filtros: busca::Filtros,
    pub vista: Vista,
    /// Buscar neste instante, se nada mais for digitado.
    pub quando: Option<f64>,
    /// O que está sendo mostrado agora.
    pub feita: (String, busca::Filtros),
}
impl Busca {
    /// Sem texto nem filtro, a pasta continua à vista.
    pub fn ativa(&self) -> bool {
        !self.campo.texto().trim().is_empty() || !self.filtros.nenhum()
    }
}
pub struct Aba {
    pub n: u32,
    pub local: Local,
    pub antes: Vec<Parada>,
    pub depois: Vec<Parada>,
    pub vista: Vista,
    pub busca: Option<Busca>,
    pub jeito: Jeito,
    /// A forma que o conteúdo pede.
    pub auto: Forma,
    pub vigia: Option<vigia::Vigia>,
    /// Quando o conteúdo atual entrou em cena.
    pub nasceu: f64,
}
impl Aba {
    pub fn forma(&self) -> Forma {
        if self.buscando() {
            return if self.jeito.visao == Visao::Grade { Forma::Grade } else { Forma::Detalhes };
        }
        match self.jeito.visao {
            Visao::Automatica => self.auto,
            Visao::Lista if self.local == Local::Lixeira => Forma::Lixeira,
            Visao::Lista => Forma::Detalhes,
            Visao::Grade => Forma::Grade,
        }
    }
    /// No automático, listas mostram as imagens em grade: o nome delas quase nunca diz o que são.
    pub fn misto(&self) -> bool {
        self.jeito.visao == Visao::Automatica && !self.buscando() && matches!(self.auto, Forma::Detalhes | Forma::Datas)
    }
    pub fn ordem(&self) -> (Ordem, bool) {
        self.jeito.ordem.unwrap_or(match self.forma() {
            Forma::Datas | Forma::Fotos | Forma::Lixeira => (Ordem::Data, true),
            _ => (Ordem::Nome, false),
        })
    }
    pub fn v(&self) -> &Vista {
        match &self.busca {
            Some(b) if b.ativa() && !self.na_lista() => &b.vista,
            _ => &self.vista,
        }
    }
    pub fn vm(&mut self) -> &mut Vista {
        let na_lista = self.na_lista();
        match &mut self.busca {
            Some(b) if b.ativa() && !na_lista => &mut b.vista,
            _ => &mut self.vista,
        }
    }
    pub fn buscando(&self) -> bool {
        self.busca.as_ref().is_some_and(Busca::ativa) && !self.na_lista()
    }
    /// Lugares que não são pastas do disco: buscar neles é escolher o que fica à vista. Procurar nos documentos mostraria arquivos vivos como
    /// se estivessem na Lixeira.
    pub fn na_lista(&self) -> bool {
        matches!(self.local, Local::Lixeira | Local::Rede | Local::Casca { .. })
    }
    pub fn filtro(&self) -> &str {
        self.busca.as_ref().filter(|_| self.na_lista()).map_or("", |b| b.feita.0.as_str())
    }
    pub fn base(&self) -> PathBuf {
        self.local.pasta().map(Path::to_path_buf).unwrap_or_default()
    }
    pub fn alvo(&self, i: &Item) -> Alvo {
        // Em pastas de verdade o caminho basta; o identificador só serve ao que só o shell conhece.
        let so_shell = !matches!(self.local, Local::Pasta(_)) && i.pidl.is_some();
        Alvo { caminho: i.onde(&self.base()), nome: i.nome.clone(), pasta: i.pasta, tam: i.tam, pidl: if so_shell { i.pidl.clone() } else { None } }
    }
}
/// Vale para o programa inteiro.
#[derive(Clone, Debug, PartialEq)]
pub struct Gosto {
    pub ocultos: bool,
    pub extensoes: bool,
    pub painel: bool,
    pub painel_l: f32,
    /// Larguras: data, origem, tamanho, tipo.
    pub colunas: [f32; 4],
}
/// Onde o Windows pode não contar o que mudou: a Lixeira, os celulares, a rede.
pub fn sem_aviso(l: &Local, discos: &[Disco]) -> bool {
    match l {
        Local::Pasta(p) => p.to_string_lossy().starts_with(r"\\") || discos.iter().any(|d| d.tipo == TipoDisco::Rede && dentro(Path::new(&d.raiz), p)),
        Local::Inicio => false,
        _ => true,
    }
}
/// Uma operação em andamento.
pub struct Trabalho {
    pub id: u32,
    pub a: Arc<Andamento>,
    pub titulo: String,
    pub desde: f64,
    pub feito: Feito,
}
impl Trabalho {
    /// Quem trabalha segura uma cópia do andamento: quando só resta a nossa, acabou, mesmo que o resultado ainda não tenha sido lido.
    pub fn vivo(&self) -> bool {
        Arc::strong_count(&self.a) > 1
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feito {
    Copiou,
    Moveu,
    /// Moveu o que foi recortado. O número é o da área de transferência na hora de colar.
    Colou(u32),
    Excluiu,
    Apagou,
    Renomeou,
    Criou,
    Restaurou,
    Esvaziou,
    Compactou,
    Extraiu,
    Desfez,
    Trocou,
    Atalho,
}
/// O que a barra branca do rodapé oferece junto do aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oferta {
    Nada,
    Desfazer,
    Erros,
}
pub struct Aviso {
    pub texto: String,
    pub oferta: Oferta,
    pub ate: f64,
}
pub enum Dialogo {
    Excluir(Vec<Alvo>),
    SemLixeira(Vec<Alvo>),
    Esvaziar(usize, u64),
    Conflito(Conflitos, Feito),
    /// Chegaram ao lado de quem iam substituir, que a Lixeira não aceita.
    Trocar(Vec<Troca>),
    Erros(Vec<(String, String)>),
    Renomear { itens: Vec<(Alvo, i64)>, campo: Campo, focou: bool },
    Fechar,
}
pub struct Renomeando {
    pub quem: Quem,
    /// O arquivo, para o nome valer mesmo que a pasta já não esteja aberta.
    pub alvo: Alvo,
    pub campo: Campo,
    /// O campo já teve o teclado.
    pub focou: bool,
    pub erro: Option<&'static str>,
}
/// O item no painel e na visão rápida.
#[derive(Default)]
pub struct Mostra {
    pub chave: Option<(PathBuf, i64, u64)>,
    pub id: u32,
    pub lado: u32,
    pub pronto: Option<Pronto>,
    /// Pede só depois que a seleção para: segurar a seta não abre cem arquivos.
    pub pedir_em: Option<f64>,
}
pub enum Pronto {
    Imagem(winshell::ui::Imagem),
    /// Não abriu; o texto diz por quê.
    Nada(String),
}
/// Um arraste que nasceu nesta janela.
pub struct Arrastando {
    pub itens: Vec<Alvo>,
    pub caminhos: Vec<PathBuf>,
}
/// O retângulo que escolhe o que cerca. `de` é onde o botão desceu, contado a partir do conteúdo.
pub struct Laco {
    pub de: (f32, f32),
    pub antes: Vec<u32>,
}

pub struct Arquivos {
    pub punho: Punho,
    pub canal: Canal,
    rx: Receiver<Novidade>,
    pub abas: Vec<Aba>,
    pub aba: usize,
    pub fechadas: Vec<Local>,
    pub minis: Miniaturas,
    detalhes: detalhes::Leitor,
    tamanhos: tamanhos::Medidor,
    pedidos_tam: u64,
    pedidos: u64,
    pub previas: previa::Leitor,
    pub mostra: Mostra,
    pub rapida: bool,
    /// A moldura já chegou no lugar: daqui em diante só se ajeita.
    pub rapida_de: u8,
    pub painel_alt: f32,
    pub tocador: Option<som::Tocador>,
    pub som: som::Estado,
    pub sorteio: bool,
    pub discos: Vec<Disco>,
    pub lixeira: Option<(u64, u64)>,
    pub fixadas: Vec<PathBuf>,
    pub recentes: Option<Vec<Item>>,
    pub usos: HashMap<String, discos::Uso>,
    medindo: HashMap<String, Parar>,
    pub prefs: Option<Preferencias>,
    por_pasta: Option<Preferencias>,
    pub gosto: Gosto,
    pub trabalhos: Vec<Trabalho>,
    pub voltas: Vec<Vec<Volta>>,
    pub aviso: Option<Aviso>,
    pub erros: Vec<(String, String)>,
    pub dialogo: Option<Dialogo>,
    /// Perguntas que esperam a vez.
    pub espera: VecDeque<Dialogo>,
    /// Desde quando está à vista uma pergunta que surgiu sozinha; -1 antes do primeiro quadro.
    pub surgiu: Option<f64>,
    pub menu: Option<super::menus::Aberto>,
    pub visao_aberta: Option<winshell::ui::Ret>,
    pub endereco: Option<Campo>,
    pub endereco_focou: bool,
    pub busca_focou: bool,
    /// O último aperto foi o segundo de dois. Uma tecla o esquece.
    pub segundo_clique: bool,
    pub renomeando: Option<Renomeando>,
    /// Nomes que já mudaram na tela enquanto o Windows os muda no disco: a operação, a lista e o que os itens eram.
    pub nomes: HashMap<u32, (u32, Vec<Renomeado>)>,
    /// O que cada operação em andamento tira do lugar. Só enquanto há um resultado de busca para acertar.
    saem: HashMap<u32, Vec<PathBuf>>,
    pub programas: HashMap<String, Vec<nativo::Programa>>,
    pub recorte: (u32, HashSet<PathBuf>),
    pub arrastando: Option<Arrastando>,
    pub laco: Option<Laco>,
    /// Fixada sendo levada de uma posição para outra.
    pub movendo: Option<(usize, usize)>,
    /// Só dentro daqui os itens aceitam algo solto: o resto está escondido pela rolagem.
    pub limite: Option<winshell::ui::Ret>,
    /// O que o botão esquerdo está fazendo com os itens.
    pub gesto: Gesto,
    /// Onde ele desceu, contado a partir do conteúdo, e o item em que acabou de subir.
    pub apertou_em: (f32, f32),
    pub soltou_em: Option<Quem>,
    /// Aba embaixo de um arraste, e desde quando.
    pub pairou: Option<(u32, f64)>,
    pub mesa: arraste::MesaDividida,
    pub coluna: Option<(usize, f32)>,
    pub achar: (String, f64),
    /// Itens à vista no último quadro, com o identificador de toque.
    pub visiveis: Vec<(Id, u32)>,
    /// Posições à vista.
    pub a_vista: Vec<usize>,
    pub mudar_tamanho: Option<f32>,
    /// O botão do mouse subiu neste quadro.
    pub soltou_agora: bool,
    /// Pedido feito enquanto a lista estava emprestada para o desenho.
    pub depois_de_desenhar: Option<super::acoes::Acao>,
    chegadas: u32,
    /// Marca da última lista em que nenhum detalhe faltava.
    sem_resto: Id,
    /// Onde cada item apareceu, na janela.
    pub rets: Vec<(u32, winshell::ui::Ret)>,
    pub altura_miolo: f32,
    pub cor_erro: winshell::ui::Cor,
    pub nav: Vec<Id>,
    pub rets_abas: Vec<winshell::ui::Ret>,
    pub painel_a_vista: bool,
    pub foco_item: Id,
    pub contador: u32,
    pub titulo: String,
    pub relogio: Relogio,
    ouvindo: u32,
    pub pode_fechar: bool,
    /// A janela sai quando as operações acabarem, ou nesta hora. E se foi o desligamento do PC que pediu.
    saindo: Option<(Instant, bool)>,
    lateral_em: Option<f64>,
}

/// Preferências à parte para as fotos de teste não misturarem amostra com as pastas de verdade.
fn nome_prefs() -> String {
    if cfg!(test) {
        // Os testes correm juntos: cada um com as suas.
        format!("Arquivos {:?}", std::thread::current().id())
    } else if amostra().is_some() {
        "ArquivosAmostra".into()
    } else {
        "Arquivos".into()
    }
}
fn abrir_prefs() -> Option<Preferencias> {
    let nome = nome_prefs();
    let p = Preferencias::abrir(&nome)?;
    // A chave já teve o nome da tela: com o Windows em inglês, as escolhas ficaram em outro lugar. Vêm de lá uma vez só.
    if p.texto("Fixadas").is_none() {
        for sub in ["", "\\Pastas"] {
            let velha = Preferencias::existente(&format!("{}{sub}", nome.replace("Arquivos", "Files")));
            if let (Some(v), Some(n)) = (velha, Preferencias::abrir(&format!("{nome}{sub}"))) {
                n.trazer(&v);
            }
        }
    }
    Some(p)
}

impl Arquivos {
    pub fn novo(punho: Punho, pedido: Option<String>) -> Arquivos {
        let (tx, rx) = channel();
        let canal = Canal { tx, av: punho.avisador() };
        let prefs = abrir_prefs();
        let n = |c: &str| prefs.as_ref().and_then(|p| p.numero(c));
        let colunas = prefs.as_ref().and_then(|p| p.texto("Colunas")).unwrap_or_default();
        let mut c = [140.0, 190.0, 76.0, 130.0];
        for (c, t) in c.iter_mut().zip(colunas.split(';')) {
            if let Some(v) = t.parse::<f32>().ok().filter(|v| (50.0..=600.0).contains(v)) {
                *c = v;
            }
        }
        let gosto = Gosto {
            ocultos: n("Ocultos") == Some(1),
            extensoes: n("Extensoes") != Some(0),
            painel: n("Painel") != Some(0),
            painel_l: n("PainelLargura").map_or(276.0, |v| (v as f32).clamp(220.0, 560.0)),
            colunas: c,
        };
        let mesa = arraste::MesaDividida::default();
        arraste::receber(punho, mesa.clone(), canal.clone());
        let mut a = Arquivos {
            punho,
            minis: Miniaturas::nova(&canal),
            detalhes: detalhes::Leitor::novo(&canal),
            pedidos: 0,
            tamanhos: tamanhos::Medidor::novo(&canal),
            pedidos_tam: 0,
            previas: previa::Leitor::novo(&canal),
            mostra: Mostra::default(),
            rapida: false,
            rapida_de: 0,
            painel_alt: 0.0,
            tocador: None,
            som: som::Estado::default(),
            sorteio: false,
            canal,
            rx,
            abas: vec![],
            aba: 0,
            fechadas: vec![],
            discos: vec![],
            lixeira: None,
            fixadas: vec![],
            recentes: None,
            usos: HashMap::new(),
            medindo: HashMap::new(),
            prefs,
            por_pasta: Preferencias::abrir(&format!("{}\\Pastas", nome_prefs())),
            gosto,
            trabalhos: vec![],
            voltas: vec![],
            aviso: None,
            erros: vec![],
            dialogo: None,
            espera: VecDeque::new(),
            surgiu: None,
            menu: None,
            visao_aberta: None,
            endereco: None,
            endereco_focou: false,
            busca_focou: false,
            segundo_clique: false,
            renomeando: None,
            nomes: HashMap::new(),
            saem: HashMap::new(),
            programas: HashMap::new(),
            recorte: (0, HashSet::new()),
            arrastando: None,
            laco: None,
            movendo: None,
            limite: None,
            gesto: Gesto::default(),
            apertou_em: (0.0, 0.0),
            soltou_em: None,
            pairou: None,
            mesa,
            coluna: None,
            achar: (String::new(), 0.0),
            visiveis: vec![],
            rets: vec![],
            a_vista: vec![],
            mudar_tamanho: None,
            soltou_agora: false,
            depois_de_desenhar: None,
            chegadas: 0,
            sem_resto: 0,
            altura_miolo: 400.0,
            cor_erro: winshell::ui::CORAL,
            nav: vec![],
            rets_abas: vec![],
            painel_a_vista: false,
            foco_item: 0,
            contador: 0,
            titulo: String::new(),
            relogio: Relogio::novo(),
            ouvindo: nativo::ouvir(punho),
            pode_fechar: false,
            saindo: None,
            lateral_em: None,
        };
        a.ler_fixadas();
        a.atualizar_lateral();
        // Uma pasta comum abre direto; o resto (variáveis, rede, atalhos do shell) é resolvido fora da linha da janela.
        match pedido.filter(|p| !p.trim().is_empty()) {
            None => a.nova_aba(casa(), true),
            Some(p) => {
                a.nova_aba_vazia();
                a.pedir_destino(p, false);
            }
        }
        a
    }

    // Abas -----------------------------------------------------------------------------------------------------------
    pub fn a(&self) -> &Aba {
        &self.abas[self.aba]
    }
    pub fn am(&mut self) -> &mut Aba {
        &mut self.abas[self.aba]
    }
    pub fn numero(&mut self) -> u32 {
        self.contador += 1;
        self.contador
    }
    fn nova_aba_vazia(&mut self) {
        let n = self.numero();
        self.abas.push(Aba {
            n,
            local: Local::Inicio,
            antes: vec![],
            depois: vec![],
            vista: Vista::default(),
            busca: None,
            jeito: Jeito::default(),
            auto: Forma::Inicio,
            vigia: None,
            nasceu: 0.0,
        });
        self.aba = self.abas.len() - 1;
    }
    pub fn nova_aba(&mut self, l: Local, na_frente: bool) {
        let volta = self.aba;
        self.nova_aba_vazia();
        let i = self.aba;
        self.mostrar_local(i, l, vec![], None);
        if !na_frente && self.abas.len() > 1 {
            self.aba = volta;
        } else {
            self.trocou_de_lugar();
        }
    }
    pub fn trocar_aba(&mut self, i: usize) {
        if i < self.abas.len() && i != self.aba {
            self.aba = i;
            self.trocou_de_lugar();
        }
    }
    /// Devolve `false` se era a última: aí quem fecha é a janela.
    pub fn fechar_aba(&mut self, i: usize) -> bool {
        if self.abas.len() < 2 || i >= self.abas.len() {
            return false;
        }
        let a_vista = i == self.aba;
        let a = self.abas.remove(i);
        a.vista.parar.parar();
        if let Some(b) = &a.busca {
            b.vista.parar.parar();
        }
        self.fechadas.push(a.local);
        if self.fechadas.len() > 20 {
            self.fechadas.remove(0);
        }
        if self.aba > i || self.aba == self.abas.len() {
            self.aba -= 1;
        }
        // Fechar outra aba não é sair desta.
        if a_vista {
            self.trocou_de_lugar();
        }
        true
    }
    /// O que estava aberto por cima do lugar antigo não vale para o novo.
    fn trocou_de_lugar(&mut self) {
        self.largar_nome();
        self.endereco = None;
        self.visao_aberta = None;
        // O que já está no ar continua, para poder cair em outra aba; o resto do gesto era com o lugar antigo.
        self.laco = None;
        if !self.gesto.levando() {
            self.gesto.desistir();
        }
        self.rapida = false;
        self.visiveis.clear();
        self.foco_item = 0;
        self.achar.0.clear();
    }

    // Lugares --------------------------------------------------------------------------------------------------------
    pub fn ir(&mut self, l: Local) {
        if self.a().local == l && self.a().busca.is_none() {
            return self.atualizar();
        }
        self.ir_em(self.aba, l, vec![]);
    }
    /// Em uma aba que pode não ser a que está à vista.
    pub fn ir_em(&mut self, i: usize, l: Local, escolher: Vec<String>) {
        self.anotar(i);
        self.abas[i].depois.clear();
        self.mostrar_local(i, l, escolher, None);
    }
    fn anotar(&mut self, i: usize) {
        let p = self.parada(i);
        let a = &mut self.abas[i];
        a.antes.push(p);
        if a.antes.len() > 100 {
            a.antes.remove(0);
        }
    }
    fn parada(&self, i: usize) -> Parada {
        let a = &self.abas[i];
        let l = &a.vista.lista;
        let escolhidos = l.itens.iter().filter(|i| i.sel).take(200).map(|i| i.nome.clone()).collect();
        Parada { local: a.local.clone(), rola: a.vista.rola.unwrap_or(a.vista.y), escolhidos }
    }
    pub fn voltar(&mut self) {
        let i = self.aba;
        if self.a().busca.is_some() {
            return self.fechar_busca();
        }
        if let Some(p) = self.am().antes.pop() {
            let agora = self.parada(i);
            self.am().depois.push(agora);
            self.mostrar_local(i, p.local, p.escolhidos, Some(p.rola));
        }
    }
    pub fn avancar(&mut self) {
        let i = self.aba;
        if let Some(p) = self.am().depois.pop() {
            let agora = self.parada(i);
            self.am().antes.push(agora);
            self.mostrar_local(i, p.local, p.escolhidos, Some(p.rola));
        }
    }
    /// Sobe um nível e deixa escolhida a pasta de onde você veio.
    pub fn subir(&mut self) {
        let Some(l) = self.a().local.acima() else { return };
        let de = match &self.a().local {
            Local::Pasta(p) => p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned()),
            o => o.nome(),
        };
        self.ir_em(self.aba, l, vec![de]);
    }
    fn mostrar_local(&mut self, i: usize, l: Local, escolher: Vec<String>, rola: Option<f32>) {
        let jeito = self.jeito_de(&l);
        let carga = self.numero();
        let a = &mut self.abas[i];
        a.vista.parar.parar();
        if let Some(b) = a.busca.take() {
            b.vista.parar.parar();
        }
        a.auto = match &l {
            Local::Inicio => Forma::Inicio,
            Local::Computador => Forma::Discos,
            Local::Rede => Forma::Rede,
            Local::Lixeira => Forma::Lixeira,
            Local::Pasta(p) if conhecida(p).is_some_and(|c| c.chave == "Downloads") => Forma::Datas,
            _ => Forma::Detalhes,
        };
        // Quem volta encontra a rolagem como deixou, mesmo que o escolhido esteja fora da vista.
        let escolher = (!escolher.is_empty()).then(|| Escolher { mostrar: rola.is_none(), ..Escolher::novo(carga, escolher) });
        a.vista = Vista { carga, rola: Some(rola.unwrap_or(0.0)), escolher, sujo: true, ..Default::default() };
        a.vigia = None;
        a.nasceu = -1.0;
        a.jeito = jeito;
        a.local = l.clone();
        if i == self.aba {
            self.trocou_de_lugar();
        }
        if l == Local::Inicio {
            self.encher_inicio();
            self.pedir_recentes();
            return;
        }
        self.abas[i].vista.lista.vai_ler();
        let parar = self.abas[i].vista.parar.clone();
        listar::carregar(l.clone(), carga, self.canal.clone(), parar);
        if let Local::Pasta(p) = &l {
            self.abas[i].vigia = vigia::vigiar(p.clone(), carga, self.canal.clone());
        }
        if l == Local::Computador {
            self.medir_o_que_falta();
        }
    }
    /// Lista de novo sem piscar: a seleção e a rolagem ficam.
    pub fn atualizar(&mut self) {
        self.relogio = Relogio::novo();
        self.atualizar_lateral();
        self.tamanhos.duvidar(&self.base());
        self.pedidos_tam = 0;
        let i = self.aba;
        let v = &mut self.abas[i].vista;
        if v.estado == Estado::Carregando && v.carga > 0 {
            // Está demorando, e a pessoa pediu de novo: começa do zero.
            let p = self.parada(i);
            return self.mostrar_local(i, p.local, p.escolhidos, Some(p.rola));
        }
        if v.relendo {
            v.parar.parar();
            (v.parar, v.relendo) = (Parar::default(), false);
        }
        self.recarregar(i);
        if self.a().buscando() {
            self.buscar(true);
        }
    }
    pub fn recarregar(&mut self, i: usize) {
        let a = &self.abas[i];
        if a.local == Local::Inicio {
            return self.pedir_recentes();
        }
        if let Estado::Falhou(_) = a.vista.estado {
            // Estava com erro: tenta como se fosse a primeira vez.
            let l = a.local.clone();
            return self.mostrar_local(i, l, vec![], None);
        }
        let a = &mut self.abas[i];
        if a.vista.estado == Estado::Carregando || a.vista.relendo {
            a.vista.outra_vez = true;
            return;
        }
        a.vista.relendo = true;
        a.vista.lista.vai_ler();
        listar::recarregar(a.local.clone(), a.vista.carga, self.canal.clone(), a.vista.parar.clone());
    }
    fn acabou_de_ler(&mut self, i: usize) {
        self.decidir(i);
        let v = &mut self.abas[i].vista;
        v.relendo = false;
        if std::mem::take(&mut v.outra_vez) {
            self.recarregar(i);
        }
    }
    fn pedir_recentes(&self) {
        let c = self.canal.clone();
        trabalhar("recentes", move || {
            c.mandar(Novidade::Recentes(listar::recentes(6)));
        });
    }
    /// O começo é montado aqui: últimos arquivos, pastas de sempre e as que você fixou.
    pub fn encher_inicio(&mut self) {
        let Some(r) = &self.recentes else { return };
        let mut v = r.clone();
        for p in conhecidas().iter().map(|c| c.caminho.clone()).chain(self.fixadas.iter().cloned()) {
            let nome = Local::Pasta(p.clone()).nome();
            let mut i = Item::novo(nome, true, 0, 0, 0, 0);
            i.caminho = Some(p.to_string_lossy().into_owned().into());
            v.push(i);
        }
        for a in self.abas.iter_mut().filter(|a| a.local == Local::Inicio) {
            a.vista.lista.trocar(v.clone());
            a.vista.estado = Estado::Pronta;
            a.vista.sujo = true;
        }
    }
    pub fn pedir_destino(&self, texto: String, nova_aba: bool) {
        let (c, l) = (self.canal.clone(), self.abas.get(self.aba).map_or(Local::Inicio, |a| a.local.clone()));
        let de = self.abas.get(self.aba).map_or((0, 0), |a| (a.n, a.vista.carga));
        trabalhar("endereco", move || {
            c.mandar(Novidade::Destino { nova_aba, destino: resolver(&texto, &l), de });
        });
    }
    pub fn abrir_janela(&mut self, l: &Local) {
        if nativo::de_mentira(|| format!("outra janela em {}", l.nome())) {
            return;
        }
        let r = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(l.endereco()).spawn());
        if r.is_err() {
            self.avisar(t!("Couldn't open another window"));
        }
    }

    // Preferências ---------------------------------------------------------------------------------------------------
    fn jeito_de(&self, l: &Local) -> Jeito {
        let p = self.por_pasta.as_ref();
        // Antes a chave era o endereço como estava escrito, no idioma do PC.
        p.and_then(|p| p.texto(&l.chave()).or_else(|| p.texto(&l.endereco().to_lowercase()))).map(|t| Jeito::ler(&t)).unwrap_or_default()
    }
    pub fn mudar_jeito(&mut self, f: impl FnOnce(&mut Jeito)) {
        let a = self.am();
        let antes = a.jeito;
        f(&mut a.jeito);
        if a.jeito == antes {
            return;
        }
        a.vm().sujo = true;
        // A pasta que está por trás de uma busca também é deste jeito.
        a.vista.sujo = true;
        if a.jeito.visao != antes.visao {
            a.nasceu = -1.0;
            a.vm().rola = Some(0.0);
        }
        let (j, k, antiga) = (a.jeito, a.local.chave(), a.local.endereco().to_lowercase());
        // O nome de um valor no registro não passa disso.
        if let Some(p) = self.por_pasta.as_ref().filter(|_| k.encode_utf16().count() < 16000) {
            if k != antiga {
                p.apagar(&antiga);
            }
            if j == Jeito::default() {
                p.apagar(&k);
            } else {
                p.gravar_texto(&k, &j.escrever());
            }
        }
    }
    pub fn mudar_gosto(&mut self, f: impl FnOnce(&mut Gosto)) {
        let antes = self.gosto.clone();
        f(&mut self.gosto);
        let g = &self.gosto;
        if *g == antes {
            return;
        }
        // Só o que mudou aqui: outra janela pode ter mudado o resto.
        if let Some(p) = &self.prefs {
            for (nome, era, e) in [
                ("Ocultos", antes.ocultos as u32, g.ocultos as u32),
                ("Extensoes", antes.extensoes as u32, g.extensoes as u32),
                ("Painel", antes.painel as u32, g.painel as u32),
                ("PainelLargura", antes.painel_l as u32, g.painel_l as u32),
            ] {
                if era != e {
                    p.gravar_numero(nome, e);
                }
            }
            if g.colunas != antes.colunas {
                p.gravar_texto("Colunas", &g.colunas.map(|c| c.round().to_string()).join(";"));
            }
        }
        for a in &mut self.abas {
            a.vista.sujo = true;
            a.vm().sujo = true;
        }
    }
    fn fixadas_guardadas(&self) -> Option<Vec<PathBuf>> {
        let t = self.prefs.as_ref()?.texto("Fixadas")?;
        Some(t.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect())
    }
    fn ler_fixadas(&mut self) {
        match self.fixadas_guardadas() {
            Some(v) => self.fixadas = v,
            None => {
                let c = self.canal.clone();
                trabalhar("fixadas", move || {
                    c.mandar(Novidade::Fixadas(fixadas_do_windows()));
                });
            }
        }
    }
    pub fn por_fixadas(&mut self, v: Vec<PathBuf>) {
        self.fixadas = v;
        if let Some(p) = &self.prefs {
            p.gravar_texto("Fixadas", &self.fixadas.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n"));
        }
        self.encher_inicio();
    }
    /// Muda a partir do que está guardado: outra janela pode ter fixado algo depois que esta abriu.
    fn mudar_fixadas(&mut self, f: impl FnOnce(&mut Vec<PathBuf>)) {
        let mut v = self.fixadas_guardadas().unwrap_or_else(|| self.fixadas.clone());
        f(&mut v);
        self.por_fixadas(v);
    }
    pub fn fixar(&mut self, p: &Path, em: Option<usize>) {
        if conhecida(p).is_none() {
            self.por_na_ordem(p, em.unwrap_or(self.fixadas.len()));
        }
    }
    /// Entra antes da que está nesta posição da tela. Já fixada, só troca de lugar.
    pub fn por_na_ordem(&mut self, p: &Path, em: usize) {
        let seguinte = self.fixadas.iter().skip(em).find(|x| !mesmo(x, p)).cloned();
        self.mudar_fixadas(|v| {
            v.retain(|x| !mesmo(x, p));
            let em = seguinte.and_then(|s| v.iter().position(|x| mesmo(x, &s))).unwrap_or(v.len());
            v.insert(em, p.into());
        });
    }
    pub fn desafixar(&mut self, p: &Path) {
        self.mudar_fixadas(|v| v.retain(|x| !mesmo(x, p)));
    }

    // Discos ---------------------------------------------------------------------------------------------------------
    pub fn atualizar_lateral(&self) {
        let c = self.canal.clone();
        trabalhar("lateral", move || {
            c.mandar(Novidade::Lateral { discos: discos(), lixeira: nativo::lixeira() });
        });
    }
    pub fn medir(&mut self, raiz: &str) {
        if self.medindo.contains_key(raiz) {
            return;
        }
        let p = Parar::default();
        self.medindo.insert(raiz.into(), p.clone());
        discos::medir(raiz.into(), self.canal.clone(), p);
    }
    pub fn medindo(&self, raiz: &str) -> bool {
        self.medindo.contains_key(raiz)
    }
    fn medir_o_que_falta(&mut self) {
        let fixos: Vec<String> = self.discos.iter().filter(|d| d.tipo == TipoDisco::Fixo && d.total > 0).map(|d| d.raiz.clone()).collect();
        for r in fixos {
            if !self.usos.contains_key(&r) {
                if let Some(u) = discos::guardado(&self.prefs, &r) {
                    self.usos.insert(r.clone(), u);
                }
            }
            if amostra().is_none() && self.usos.get(&r).is_none_or(discos::velho) {
                self.medir(&r);
            }
        }
    }

    // Busca ----------------------------------------------------------------------------------------------------------
    pub fn abrir_busca(&mut self) {
        self.endereco = None;
        self.busca_focou = false;
        if self.a().busca.is_none() {
            self.am().busca = Some(Busca::default());
        }
    }
    pub fn fechar_busca(&mut self) {
        if let Some(b) = self.am().busca.take() {
            b.vista.parar.parar();
            let a = self.am();
            a.nasceu = -1.0;
            a.vista.sujo = true;
            self.trocou_de_lugar();
        }
    }
    /// Recomeça a busca se o texto ou os filtros mudaram.
    pub fn buscar(&mut self, de_novo: bool) {
        if self.a().na_lista() {
            let a = self.am();
            if let Some(b) = &mut a.busca {
                b.feita.0 = b.campo.texto().trim().to_string();
                a.vista.sujo = true;
            }
            return;
        }
        if de_novo {
            self.largar_nome();
        }
        let carga = self.numero();
        let (canal, ocultos) = (self.canal.clone(), self.gosto.ocultos);
        let raizes: Vec<PathBuf> = match &self.a().local {
            Local::Pasta(p) => vec![p.clone()],
            Local::Computador => self.discos.iter().filter(|d| d.total > 0 && d.tipo != TipoDisco::Rede).map(|d| PathBuf::from(&d.raiz)).collect(),
            _ => conhecidas().iter().map(|c| c.caminho.clone()).chain(self.fixadas.iter().cloned()).collect(),
        };
        let a = self.am();
        let Some(b) = &mut a.busca else { return };
        let quer = (b.campo.texto().trim().to_string(), b.filtros);
        if quer == b.feita && !de_novo {
            return;
        }
        b.vista.parar.parar();
        b.feita = quer.clone();
        b.vista = Vista { carga, rola: Some(0.0), sujo: true, ..Default::default() };
        if b.ativa() {
            busca::buscar(quer.0, raizes, quer.1, ocultos, carga, canal, b.vista.parar.clone());
        }
        self.visiveis.clear();
        self.foco_item = 0;
    }

    // Avisos e operações ---------------------------------------------------------------------------------------------
    pub fn avisar(&mut self, t: impl Into<String>) {
        self.aviso = Some(Aviso { texto: t.into(), oferta: Oferta::Nada, ate: -1.0 });
    }
    pub fn operar(&mut self, p: Pedido, feito: Feito) {
        // As provas da janela respondem no lugar do disco.
        #[cfg(test)]
        use super::provas::comecar;
        let id = self.numero();
        let n = |v: usize| itens(v as u64);
        let titulo = match &p {
            Pedido::Levar { itens, mover: true, .. } => tf!("Moving {}"; n(itens.len())),
            Pedido::Levar { itens, .. } => tf!("Copying {}"; n(itens.len())),
            Pedido::Excluir { itens, .. } => tf!("Deleting {}"; n(itens.len())),
            Pedido::Renomear(_) => t!("Renaming").into(),
            Pedido::Criar { .. } | Pedido::Atalhos { .. } => t!("Creating").into(),
            Pedido::Restaurar(v) => tf!("Restoring {}"; n(v.len())),
            Pedido::Esvaziar(_) => t!("Emptying the Recycle Bin").into(),
            Pedido::Compactar { itens, .. } => tf!("Compressing {}"; n(itens.len())),
            Pedido::Extrair { .. } => t!("Extracting").into(),
            Pedido::Desfazer(_) => t!("Undoing").into(),
            Pedido::Trocar(v) => tf!("Replacing {}"; n(v.len())),
        };
        // Um arquivo tocando ou aberto na prévia ficaria preso.
        let mut soltando = None;
        if !matches!(p, Pedido::Criar { .. } | Pedido::Compactar { .. } | Pedido::Levar { mover: false, .. }) {
            if let (Some(t), Some(q)) = (&self.tocador, &self.som.qual) {
                soltando = Some(t.parar(q.clone()));
            }
        }
        self.aviso = None;
        if self.abas.iter().any(|a| a.busca.is_some()) {
            self.saem.insert(id, p.saem_de(|_| true));
        }
        let a = comecar(id, p, self.canal.clone(), self.punho.h.0 as isize, soltando);
        self.trabalhos.push(Trabalho { id, a, titulo, desde: -1.0, feito });
    }
    fn acabou(&mut self, id: u32, r: Resultado) {
        let Some(i) = self.trabalhos.iter().position(|t| t.id == id) else { return };
        let t = self.trabalhos.remove(i);
        match t.feito {
            Feito::Criou => self.surgiu(id, r.criados.first()),
            Feito::Renomeou => self.assentar_nomes(id, &r.criados),
            _ => self.escolher_criados(id, &r.criados),
        }
        self.acertar_buscas(id, t.feito, &r.voltas);
        // Só agora o recorte foi gasto: se algo ficou para trás, dá para colar de novo. E o que foi copiado nesse meio-tempo é outra coisa.
        if r.feitos > 0 && r.erros.is_empty() && !r.cancelado && t.feito == Feito::Colou(transferencia::numero()) {
            transferencia::esvaziar();
            self.recorte = Default::default();
        }
        let um = match (&r.criados[..], &t.feito) {
            ([p], Feito::Copiou | Feito::Moveu | Feito::Colou(_) | Feito::Restaurou | Feito::Compactou | Feito::Extraiu) => {
                p.file_name().map(|n| n.to_string_lossy().into_owned())
            }
            _ => None,
        };
        let q = um.clone().unwrap_or_else(|| itens(r.feitos as u64));
        let s = if r.feitos == 1 || winshell::idioma::atual() == winshell::idioma::Idioma::Ingles { "" } else { "s" };
        let verbo = |v: &str| if um.is_some() { format!("{q}: {v}") } else { format!("{q} {v}{s}") };
        let mut texto = match t.feito {
            Feito::Copiou => verbo(t!("copied")),
            Feito::Moveu | Feito::Colou(_) => verbo(t!("moved")),
            Feito::Excluiu if r.feitos == 1 => t!("1 item went to the Recycle Bin").into(),
            Feito::Excluiu => tf!("{q} went to the Recycle Bin", q),
            Feito::Apagou => verbo(t!("deleted")),
            Feito::Renomeou if r.feitos == 1 => t!("Renamed").into(),
            Feito::Renomeou => verbo(t!("renamed")),
            Feito::Criou | Feito::Atalho => String::new(),
            Feito::Restaurou => verbo(t!("restored")),
            Feito::Esvaziou => t!("The Recycle Bin is empty").into(),
            Feito::Compactou => tf!("{} is ready"; um.unwrap_or_else(|| t!("The file").into())),
            Feito::Extraiu => tf!("Extracted to {}"; um.unwrap_or_else(|| t!("the folder").into())),
            Feito::Desfez => t!("Undone").into(),
            Feito::Trocou => verbo(t!("replaced")),
        };
        if r.cancelado {
            texto = t!("Canceled").into();
        }
        // Desfazer também devolve passos: os que não deram agora, para tentar de novo.
        let volta = !r.voltas.is_empty();
        if volta {
            self.voltas.push(r.voltas);
            if self.voltas.len() > 50 {
                self.voltas.remove(0);
            }
        }
        if !r.erros.is_empty() {
            // Fechar sozinha agora esconderia o que deu errado.
            if matches!(self.dialogo, Some(Dialogo::Fechar)) {
                self.dialogo = None;
            }
            let (n, m) = &r.erros[0];
            let texto = match (r.erros.len(), n.is_empty()) {
                (1, true) => tf!("It didn't work: {m}", m),
                (1, false) => format!("{n}: {m}"),
                (k, _) => tf!("{k} items were left out", k),
            };
            let oferta = if r.erros.len() > 1 {
                Oferta::Erros
            } else if volta {
                Oferta::Desfazer
            } else {
                Oferta::Nada
            };
            self.erros = r.erros;
            self.aviso = Some(Aviso { texto, oferta, ate: -1.0 });
        } else if !texto.is_empty() && (r.feitos > 0 || r.cancelado || t.feito == Feito::Esvaziou) {
            self.aviso = Some(Aviso { texto, oferta: if volta { Oferta::Desfazer } else { Oferta::Nada }, ate: -1.0 });
        }
        if !r.sem_lixeira.is_empty() {
            self.perguntar(Dialogo::SemLixeira(r.sem_lixeira));
        }
        if !r.trocas.is_empty() {
            self.perguntar(Dialogo::Trocar(r.trocas));
        }
        self.atualizar_lateral();
        // Onde não há aviso de mudança (Lixeira, rede), lista de novo.
        for i in 0..self.abas.len() {
            if sem_aviso(&self.abas[i].local, &self.discos) {
                self.recarregar(i);
            }
        }
    }
    /// Deixa escolhido o que a operação trouxe, se ninguém tocou em nada desde que ela foi pedida: a pessoa pode já estar com outro arquivo
    /// escolhido, e a próxima tecla é para ele.
    fn escolher_criados(&mut self, id: u32, criados: &[PathBuf]) {
        let a = self.am();
        let Some(p) = a.local.pasta().filter(|_| a.vista.carga < id && a.vista.tocada < id) else { return };
        let v: Vec<String> = criados
            .iter()
            .filter(|c| c.parent().is_some_and(|x| mesmo(x, p)))
            .filter_map(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        if !v.is_empty() {
            a.vista.escolher = Some(Escolher::novo(id, v));
            a.vista.sujo = true;
        }
    }
    /// Deixa estes escolhidos na pasta atual, assim que aparecerem.
    pub fn escolher_logo(&mut self, nomes: Vec<String>) {
        if nomes.is_empty() {
            return;
        }
        let desde = self.numero();
        let v = &mut self.am().vista;
        v.escolher = Some(Escolher::novo(desde, nomes));
        v.sujo = true;
    }
    /// O que foi criado entra na lista na hora, sem esperar o aviso do disco: a pessoa quer escrever o nome.
    fn surgiu(&mut self, id: u32, criado: Option<&PathBuf>) {
        let Some(v) = self.abas.iter_mut().map(|a| &mut a.vista).find(|v| v.escolher.as_ref().is_some_and(|e| e.desde == id)) else { return };
        let nome = criado.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let (Some(nome), Some(e)) = (nome, &mut v.escolher) else {
            v.escolher = None;
            return;
        };
        e.nomes = vec![nome.clone()];
        let pasta = e.criando.as_ref().is_some_and(|c| c.pasta);
        v.sujo = true;
        if !v.lista.itens.iter().any(|i| i.nome == nome) {
            v.lista.mudar(vec![(nome.clone(), Some(Item::novo(nome, pasta, 0, agora(), agora(), 0)))]);
        }
    }
    /// Renomeia. Na tela os nomes mudam já, nos próprios itens; quando a operação acabar, `assentar_nomes` devolve os que o Windows recusou.
    pub fn dar_nomes(&mut self, carga: u32, v: Vec<(Alvo, String)>) {
        let base = self.vista_com(carga).map(|(a, _)| a.base()).unwrap_or_default();
        let mut antes = vec![];
        if let Some((_, x)) = self.vista_de(carga) {
            antes = x.lista.renomear(&base, &v.iter().map(|(a, n)| (&*a.caminho, n.as_str())).collect());
            x.sujo = true;
        }
        self.operar(Pedido::Renomear(v), Feito::Renomeou);
        if let Some(t) = self.trabalhos.last() {
            self.nomes.insert(t.id, (carga, antes));
        }
        self.punho.redesenhar();
    }
    fn assentar_nomes(&mut self, id: u32, criados: &[PathBuf]) {
        let Some((carga, antes)) = self.nomes.remove(&id) else { return };
        let base = self.vista_com(carga).map(|(a, _)| a.base()).unwrap_or_default();
        if let Some((i, x)) = self.vista_de(carga) {
            x.sujo = true;
            if x.lista.assentar(&base, antes, &criados.iter().map(|p| igualado(p)).collect()) {
                self.recarregar(i);
            }
        }
    }
    /// O resultado de uma busca vem de muitas pastas, e ninguém vigia todas: depois de cada operação ele é acertado aqui.
    fn acertar_buscas(&mut self, id: u32, feito: Feito, voltas: &[Volta]) {
        let saem = self.saem.remove(&id).unwrap_or_default();
        for a in &mut self.abas {
            let raiz = a.local.pasta().map(Path::to_path_buf);
            let Some(b) = a.busca.as_mut().filter(|b| b.ativa()) else { continue };
            if matches!(feito, Feito::Desfez | Feito::Restaurou) {
                // Voltou algo que o resultado talvez já tenha deixado para trás: procura de novo quando a aba aparecer.
                b.feita.0 = "\0".into();
                b.quando = Some(0.0);
                continue;
            }
            // Quem foi para fora da pasta da busca sai do resultado.
            let fica = |p: &Path| raiz.as_ref().is_none_or(|r| dentro(r, p));
            let foram = voltas.iter().filter_map(|v| match v {
                Volta::Levar { de, para } => Some((para.as_path(), Some(de.as_path()).filter(|p| fica(p)))),
                _ => None,
            });
            b.vista.sujo |= b.vista.lista.seguir(foram);
        }
        if !saem.is_empty() {
            let c = self.canal.clone();
            trabalhar("sumiram", move || {
                c.mandar(Novidade::Sumiram(saem.into_iter().filter(|p| !ha(p)).collect()));
            });
        }
    }

    // Chegadas -------------------------------------------------------------------------------------------------------
    /// A aba e a lista com esta carga, se ainda estiverem abertas.
    pub fn vista_com(&self, carga: u32) -> Option<(&Aba, &Vista)> {
        self.abas.iter().find_map(|a| [Some(&a.vista), a.busca.as_ref().map(|b| &b.vista)].into_iter().flatten().find(|v| v.carga == carga).map(|v| (a, v)))
    }
    fn vista_de(&mut self, carga: u32) -> Option<(usize, &mut Vista)> {
        self.abas.iter_mut().enumerate().find_map(|(i, a)| {
            if a.vista.carga == carga {
                return Some((i, &mut a.vista));
            }
            a.busca.as_mut().map(|b| &mut b.vista).filter(|v| v.carga == carga).map(|v| (i, v))
        })
    }
    pub fn receber(&mut self, q: &mut Quadro) {
        // Um limite por quadro: mil novidades de uma vez não podem segurar a tela.
        for _ in 0..200 {
            let Ok(n) = self.rx.try_recv() else { return };
            self.chegadas = self.chegadas.wrapping_add(1);
            self.chegou(q, n);
        }
        q.animar();
    }
    fn chegou(&mut self, q: &mut Quadro, n: Novidade) {
        match n {
            Novidade::Itens(c, v) => {
                if let Some((i, x)) = self.vista_de(c) {
                    let primeiro = x.lista.itens.is_empty();
                    x.lista.receber(v);
                    x.sujo = true;
                    if primeiro {
                        self.decidir(i);
                    }
                }
            }
            Novidade::Fim(c, f) => {
                if let Some((i, x)) = self.vista_de(c) {
                    x.estado = f.map_or(Estado::Pronta, Estado::Falhou);
                    x.sujo = true;
                    x.lista.acabou_de_ler();
                    self.acabou_de_ler(i);
                }
            }
            Novidade::Tudo(c, r) => {
                if let Some((i, x)) = self.vista_de(c) {
                    match r {
                        Ok(v) => {
                            x.lista.trocar(v);
                            x.estado = Estado::Pronta;
                        }
                        Err(f) => {
                            x.lista.limpar();
                            x.estado = Estado::Falhou(f);
                        }
                    }
                    x.sujo = true;
                    self.acabou_de_ler(i);
                }
            }
            Novidade::Mudou(c, v) => {
                if let Some(i) = self.abas.iter().position(|a| a.vista.carga == c) {
                    let a = &mut self.abas[i];
                    if let (Some(b), Some(p)) = (a.busca.as_mut(), a.local.pasta()) {
                        // Do que está sendo mudado aqui cuida o fim da operação, que sabe para onde foi.
                        let nosso = |x: &PathBuf| self.saem.values().flatten().any(|s| s == x);
                        let sumiram: Vec<PathBuf> = v.iter().filter(|m| m.1.is_none()).map(|m| p.join(&m.0)).filter(|x| !nosso(x)).collect();
                        b.vista.sujo |= b.vista.lista.seguir(sumiram.iter().map(|p| (p.as_path(), None)));
                    }
                    a.vista.sujo |= a.vista.lista.mudar(v);
                }
            }
            Novidade::Sumiram(v) => {
                for b in self.abas.iter_mut().filter_map(|a| a.busca.as_mut()) {
                    b.vista.sujo |= b.vista.lista.seguir(v.iter().map(|p| (p.as_path(), None)));
                }
            }
            Novidade::Refazer(c) => {
                if let Some((i, _)) = self.vista_de(c) {
                    self.recarregar(i);
                }
            }
            Novidade::Extras(v) => self.extras(q, v),
            Novidade::Tamanho(p, o) => self.chegou_tamanho(q, &p, o),
            Novidade::Miniatura(k, p) => self.minis.receber(k, p),
            Novidade::Destino { nova_aba, destino, de } => {
                // Uma resposta que demorou não tira ninguém de onde já está: vale se a aba ainda existe e não saiu do lugar.
                let onde = self.abas.iter().position(|a| (a.n, a.vista.carga) == de);
                let Some(i) = onde.or(nova_aba.then_some(self.aba)) else { return };
                let primeira = self.abas[i].vista.carga == 0;
                match destino {
                    Destino::Ir(l, sel) => {
                        let sel: Vec<String> = sel.into_iter().collect();
                        if nova_aba {
                            self.nova_aba(l, true);
                            self.escolher_logo(sel);
                        } else if primeira {
                            // Primeira pasta desta janela: não há para onde voltar.
                            self.mostrar_local(i, l, sel, None);
                        } else if self.abas[i].local != l || self.abas[i].busca.is_some() {
                            self.ir_em(i, l, sel);
                        } else {
                            self.recarregar(i);
                            if i == self.aba {
                                self.escolher_logo(sel);
                            }
                        }
                    }
                    Destino::Abrir(p) => {
                        if primeira {
                            self.mostrar_local(i, casa(), vec![], None);
                        }
                        nativo::abrir(vec![Alvo::so(Path::new(&p))], self.punho.h.0 as isize, self.canal.clone());
                    }
                    Destino::Falha(t) => {
                        if primeira {
                            self.mostrar_local(i, casa(), vec![], None);
                        }
                        self.avisar(t);
                    }
                }
            }
            Novidade::Lateral { discos, lixeira } => {
                let mudou = self.discos != discos;
                self.lixeira = lixeira;
                if mudou {
                    self.discos = discos;
                    for i in 0..self.abas.len() {
                        if self.abas[i].local == Local::Computador {
                            self.recarregar(i);
                            self.medir_o_que_falta();
                        }
                    }
                }
            }
            Novidade::Fixadas(mut v) => self.mudar_fixadas(|ja| {
                // O que a pessoa fixou antes de as do Windows chegarem fica no fim.
                ja.retain(|p| !v.iter().any(|x| mesmo(x, p)));
                v.append(ja);
                *ja = v;
            }),
            Novidade::Recentes(v) => {
                self.recentes = Some(v);
                self.encher_inicio();
            }
            Novidade::Previa(id, c) => self.previa_pronta(id, c),
            Novidade::Som(e) => self.mudou_o_som(e),
            Novidade::Operacao(id, r) => self.acabou(id, r),
            Novidade::Conflito(id, c) => {
                if let Some(i) = self.trabalhos.iter().position(|t| t.id == id) {
                    let t = self.trabalhos.remove(i);
                    self.saem.remove(&id);
                    self.perguntar(Dialogo::Conflito(c, t.feito));
                }
            }
            Novidade::Uso(r, u) => {
                if u.quando > 0 {
                    self.medindo.remove(&r);
                    discos::guardar(&self.prefs, &r, &u);
                }
                self.usos.insert(r, u);
            }
            Novidade::Programas(p, v) => {
                self.programas.insert(nativo::terminacao(&p), v);
                self.programas_no_menu();
            }
            Novidade::Apontam { pastas, resto, na_frente } => {
                for p in pastas {
                    self.nova_aba(Local::Pasta(p), na_frente);
                }
                self.abrir_arquivos(resto);
            }
            Novidade::Aviso(t) => self.avisar(t),
            Novidade::Escolha(e) => self.escolha_do_windows(q, e),
            Novidade::Solto(s) => self.caiu(s),
            Novidade::Fixar(v, em) => v.iter().enumerate().for_each(|(k, p)| self.fixar(p, Some(em + k))),
            Novidade::Arrastou(f) => {
                if f == arraste::Fora::Moveu {
                    let i = self.aba;
                    self.recarregar(i);
                }
            }
        }
    }
    /// Escolhe a forma da pasta pelo que há nela.
    fn decidir(&mut self, i: usize) {
        let a = &mut self.abas[i];
        let Local::Pasta(p) = &a.local else { return };
        let f = forma_do_conteudo(&a.vista.lista.itens, conhecida(p).map(|c| c.chave));
        if f != a.auto {
            a.auto = f;
            a.vista.sujo = true;
        }
    }
    fn extras(&mut self, q: &mut Quadro, v: Vec<(PathBuf, i64, Extra)>) {
        let mapa: HashMap<PathBuf, (i64, Extra)> = v.into_iter().map(|(p, m, e)| (p, (m, e))).collect();
        for a in &mut self.abas {
            let ordem = a.ordem().0;
            let importa = matches!(a.forma(), Forma::Fotos | Forma::Album | Forma::Datas) || a.misto() || ordem == Ordem::Origem;
            let base = a.local.pasta().map(Path::to_path_buf).unwrap_or_default();
            let x = a.vm();
            let nomes: HashSet<_> = mapa.keys().filter_map(|p| p.file_name()).collect();
            let mut mudou = false;
            for it in &mut x.lista.itens {
                if !nomes.contains(std::ffi::OsStr::new(&it.nome)) {
                    continue;
                }
                let Some((m, e)) = mapa.get(&it.onde(&base)) else { continue };
                if *m != it.modif {
                    continue;
                }
                let velho = it.extra.take().map(|e| *e).unwrap_or_default();
                it.extra = Some(Box::new(Extra {
                    lido: true,
                    de: velho.de,
                    conteudo: velho.conteudo,
                    quando: if velho.quando > 0 { velho.quando } else { e.quando },
                    espaco: velho.espaco,
                    ocupa: velho.ocupa,
                    ..e.clone()
                }));
                mudou = true;
            }
            if mudou && importa {
                if x.lista.itens.len() < 2000 {
                    x.sujo = true;
                } else if x.refazer_em.is_none() {
                    x.refazer_em = Some(q.agora + 0.5);
                }
            }
        }
    }
    /// Pede os detalhes que faltam: de tudo quando a ordem depende deles, só do que aparece no resto.
    pub fn pedir_detalhes(&mut self) {
        let a = self.a();
        // Percorrer a lista custa em pastas enormes: só quando algo novo chegou ou a rolagem andou.
        let v = a.v();
        let vista = (self.visiveis.len(), self.visiveis.first().map(|v| v.1), self.visiveis.last().map(|v| v.1));
        let marca = winshell::ui::id((v.carga, v.arrumacoes, v.lista.cursor, vista, self.chegadas));
        if marca == self.pedidos {
            return;
        }
        let base = a.local.pasta().map(Path::to_path_buf).unwrap_or_default();
        let l = &a.v().lista;
        let falta = |i: &Item| !i.na_nuvem() && !i.ex().lido && i.pidl.is_none() && !matches!(i.tipo, Tipo::Disco | Tipo::Aparelho | Tipo::Computador);
        let (forma, ordem, misto) = (a.forma(), a.ordem().0, a.misto());
        let todos = |i: &Item| match forma {
            Forma::Fotos => matches!(i.tipo, Tipo::Imagem | Tipo::Video),
            Forma::Album => i.tipo == Tipo::Musica,
            Forma::Datas => !i.pasta && i.modif > 0,
            _ => ordem == Ordem::Origem || misto && i.tipo == Tipo::Imagem,
        };
        let tudo = matches!(forma, Forma::Fotos | Forma::Album | Forma::Datas) || misto || ordem == Ordem::Origem;
        let resto_de = winshell::ui::id((l.itens.len(), v.carga, v.arrumacoes, self.chegadas));
        let pede = |i: &Item| detalhes::Pedido { caminho: i.onde(&base), modif: i.modif, tipo: i.tipo };
        let vistos = self.a_vista.iter().copied().chain(l.pos_cursor()).filter_map(|p| l.em(p));
        let mut v: Vec<detalhes::Pedido> = vistos.filter(|i| falta(i)).map(pede).collect();
        // O resto só é procurado de novo quando algo mudou desde a vez em que não sobrou nada.
        if tudo && self.sem_resto != resto_de {
            let n = v.len();
            v.extend(l.itens.iter().filter(|i| falta(i) && todos(i)).take(n + DE_UMA_VEZ).map(pede));
            if v.len() == n {
                self.sem_resto = resto_de;
            }
        }
        self.pedidos = marca;
        self.detalhes.0.por(v);
    }

    /// Quanto ocupa cada pasta à vista; de todas, quando a ordem é por tamanho.
    pub fn pedir_tamanhos(&mut self) {
        let a = self.a();
        let v = a.v();
        let vista = (self.visiveis.len(), self.visiveis.first().map(|v| v.1), self.visiveis.last().map(|v| v.1));
        let marca = winshell::ui::id((v.carga, v.arrumacoes, v.lista.cursor, vista, self.chegadas));
        if marca == self.pedidos_tam {
            return;
        }
        let base = self.base();
        let l = &v.lista;
        let por_tamanho = a.ordem().0 == Ordem::Tamanho;
        let serve = |i: &&Item| i.pasta && i.pidl.is_none() && !i.na_nuvem() && matches!(i.tipo, Tipo::Pasta);
        let em_linha = |p: &usize| l.grupo_de(*p).is_some_and(|g| l.grupos[g].celula == Celula::Linha);
        let vistos = self.a_vista.iter().copied().filter(em_linha).chain(l.pos_cursor()).filter_map(|p| l.em(p));
        let mut ja = HashSet::new();
        let mut quer: Vec<(PathBuf, i64, Option<tamanhos::Ocupa>)> = vec![];
        let escolhidos = l.itens.iter().filter(|i| i.sel).take(if l.conta().sem_medida > 0 { 200 } else { 0 });
        let resto = l.itens.iter().take(if por_tamanho { DE_UMA_VEZ * 4 } else { 0 });
        for i in vistos.chain(escolhidos).chain(resto).filter(serve) {
            if ja.insert(i.id) {
                quer.push((i.onde(&base), i.modif, i.ex().ocupa));
            }
        }
        let mesmo_disco = !matches!(a.local, Local::Lixeira) && (a.buscando() || tamanhos::mede(&base));
        quer.retain(|p| if a.buscando() { tamanhos::mede(&p.0) } else { mesmo_disco });
        self.pedidos_tam = marca;
        let mut falta = vec![];
        for (p, modif, tem) in quer {
            // O que já se sabe aparece na hora, mesmo velho; a conta nova chega depois.
            let sabe = self.tamanhos.sabe(&p, modif);
            if let Some((o, _)) = sabe.filter(|s| tem != Some(s.0)) {
                let _ = self.canal.tx.send(Novidade::Tamanho(p.clone(), o));
                self.punho.redesenhar();
            }
            if !sabe.is_some_and(|s| s.1) {
                falta.push(tamanhos::Pedido { caminho: p, modif, tem: sabe.map(|s| s.0).or(tem.filter(|o| o.certo)) });
            }
        }
        self.tamanhos.querer(falta);
    }
    fn chegou_tamanho(&mut self, q: &mut Quadro, p: &Path, o: tamanhos::Ocupa) {
        for a in &mut self.abas {
            let por_tamanho = a.ordem().0 == Ordem::Tamanho;
            let base = a.local.pasta().map(Path::to_path_buf).unwrap_or_default();
            let x = a.vm();
            let nome = p.file_name().unwrap_or_default();
            let achou = x.lista.por_tamanho(|i| nome == std::ffi::OsStr::new(&i.nome) && i.onde(&base) == p, o);
            // Reordenar a cada número faria a lista pular sem parar.
            if achou && por_tamanho && o.certo && x.refazer_em.is_none() {
                x.refazer_em = Some(q.agora + 0.6);
            }
        }
    }

    // Itens ----------------------------------------------------------------------------------------------------------
    pub fn base(&self) -> PathBuf {
        self.a().base()
    }
    pub fn alvo(&self, i: &Item) -> Alvo {
        self.a().alvo(i)
    }
    pub fn escolhidos(&self) -> Vec<Alvo> {
        let l = &self.a().v().lista;
        l.escolhidos().into_iter().filter_map(|p| l.em(p)).map(|i| self.alvo(i)).collect()
    }
    /// Os números recomeçam em cada lugar: sem a carga, o foco e o movimento de um item passariam para outro, na pasta seguinte.
    pub fn id_item(&self, i: u32) -> Id {
        winshell::ui::id(("item", self.a().v().carga, i))
    }

    // Janela ---------------------------------------------------------------------------------------------------------
    /// O Windows avisou que um disco entrou ou saiu, ou que a Lixeira mudou. Vários avisos seguidos viram um só.
    pub fn sistema_mudou(&mut self) {
        self.lateral_em = Some(-1.0);
        self.punho.redesenhar();
    }
    pub fn cuidar_do_tempo(&mut self, q: &mut Quadro) {
        if let Some(t) = &mut self.lateral_em {
            if *t < 0.0 {
                *t = q.agora + 0.4;
            }
            if *t <= q.agora {
                self.lateral_em = None;
                self.atualizar_lateral();
                for i in 0..self.abas.len() {
                    if matches!(self.abas[i].local, Local::Lixeira | Local::Computador) {
                        self.recarregar(i);
                    }
                }
            } else {
                q.acordar_em(*t - q.agora);
            }
        }
        // À meia-noite "Hoje" muda.
        if q.agora > 0.0 && agora() > self.relogio.hoje + DIA {
            self.relogio = Relogio::novo();
            for a in &mut self.abas {
                a.vista.sujo = true;
                a.vm().sujo = true;
            }
        }
    }
    /// Pediram para fechar. Com algo em andamento, pergunta antes.
    pub fn quer_fechar(&mut self) -> bool {
        if self.pode_fechar || self.trabalhos.is_empty() {
            self.encerrar();
            return true;
        }
        if self.saindo.is_none() {
            // O que já estava sendo perguntado volta depois.
            if let Some(d) = self.dialogo.replace(Dialogo::Fechar).filter(|d| !matches!(d, Dialogo::Fechar)) {
                self.espera.push_front(d);
            }
            self.surgiu = None;
            nativo::levantar(self.punho);
            self.punho.redesenhar();
        }
        false
    }
    /// Para tudo, e fecha quando o que estava no meio se desfizer: o pedaço de um arquivo, um .zip pela metade.
    pub fn sair_ja(&mut self) {
        for t in &self.trabalhos {
            t.a.parar.parar();
        }
        self.sair_em(Duration::from_secs(10));
    }
    pub fn sair_em(&mut self, limite: Duration) {
        self.saindo = Some((Instant::now() + limite, false));
        nativo::relogio_de_saida(self.punho, true);
    }
    pub fn cuidar_da_saida(&mut self) {
        let Some((ate, _)) = self.saindo else { return };
        if self.trabalhos.iter().any(Trabalho::vivo) && Instant::now() < ate {
            return;
        }
        self.saindo = None;
        nativo::relogio_de_saida(self.punho, false);
        self.pode_fechar = true;
        self.punho.fechar();
    }
    /// O PC vai desligar. Com algo no meio, pede que espere e diz por quê; quando acabar, a janela sai do caminho sozinha.
    pub fn segurar_o_pc(&mut self) -> bool {
        let Some(t) = self.trabalhos.iter().find(|t| t.vivo()) else { return false };
        nativo::segurar_desligamento(self.punho, Some(&t.titulo));
        if self.saindo.is_none() {
            self.sair_em(Duration::from_secs(86_400));
            self.saindo.iter_mut().for_each(|s| s.1 = true);
        }
        true
    }
    /// O PC desliga já (`sim`), ou alguém desistiu de desligar.
    pub fn fim_da_sessao(&mut self, sim: bool) {
        nativo::segurar_desligamento(self.punho, None);
        if !sim {
            if self.saindo.is_some_and(|s| s.1) {
                self.saindo = None;
                nativo::relogio_de_saida(self.punho, false);
            }
            return;
        }
        self.encerrar();
        // O Windows dá uns cinco segundos antes de matar o programa: é o tempo de desfazer o que estava no meio.
        let ate = Instant::now() + Duration::from_secs(4);
        while self.trabalhos.iter().any(Trabalho::vivo) && Instant::now() < ate {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    pub fn encerrar(&mut self) {
        arraste::parar_de_receber(self.punho);
        nativo::parar_de_ouvir(self.ouvindo);
        for a in &self.abas {
            a.vista.parar.parar();
            if let Some(b) = &a.busca {
                b.vista.parar.parar();
            }
        }
        for p in self.medindo.values() {
            p.parar();
        }
        for t in &self.trabalhos {
            t.a.parar.parar();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn jeito_vai_e_volta() {
        for j in [
            Jeito::default(),
            Jeito { visao: Visao::Grade, tam: 80.0, ordem: Some((Ordem::Tamanho, true)), agrupar: Some(Agrupar::Tipo) },
            Jeito { visao: Visao::Lista, tam: 0.0, ordem: Some((Ordem::Origem, false)), agrupar: Some(Agrupar::Nada) },
        ] {
            assert_eq!(Jeito::ler(&j.escrever()), j);
        }
        assert_eq!(Jeito::ler("x;NaN;?;"), Jeito::default());
        assert_eq!(Jeito::ler("grade;900").tam, 100.0);
    }
}
