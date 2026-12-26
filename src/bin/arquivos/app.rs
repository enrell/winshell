//! O estado do programa: abas, o que cada uma mostra, e a chegada do que as outras linhas de execução preparam.
use super::{
    arranjo::*, arraste, busca, detalhes, discos, enderecos::*, fundo::*, itens::*, lista::*, listar, miniaturas::*, nativo, operacoes::*, previa, som, tamanhos, vigia,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver},
        Arc,
    },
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
    /// Quanto está rolado agora.
    pub y: f32,
    /// Rolagem a repor quando o conteúdo chegar.
    pub rola: Option<f32>,
    /// Largura e tamanho com que as posições foram calculadas.
    pub medida: f32,
    /// Quantas vezes a ordem foi refeita: quem depende dela sabe que mudou.
    pub arrumacoes: u32,
    /// Já procurou `escolher` com a lista completa.
    pub tentou: bool,
    /// O cursor andou pelo teclado: a rolagem acompanha.
    pub mostrar: bool,
    /// Muitos detalhes chegando: refaz o arranjo só neste instante.
    pub refazer_em: Option<f64>,
    /// Nomes a escolher assim que aparecerem.
    pub escolher: Vec<String>,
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
        if self.busca.as_ref().is_some_and(Busca::ativa) {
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
            Some(b) if b.ativa() => &b.vista,
            _ => &self.vista,
        }
    }
    pub fn vm(&mut self) -> &mut Vista {
        match &mut self.busca {
            Some(b) if b.ativa() => &mut b.vista,
            _ => &mut self.vista,
        }
    }
    pub fn buscando(&self) -> bool {
        self.busca.as_ref().is_some_and(Busca::ativa)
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
/// Uma operação em andamento.
pub struct Trabalho {
    pub id: u32,
    pub a: Arc<Andamento>,
    pub titulo: String,
    pub desde: f64,
    pub feito: Feito,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feito {
    Copiou,
    Moveu,
    Excluiu,
    Apagou,
    Renomeou,
    Criou,
    Restaurou,
    Esvaziou,
    Compactou,
    Extraiu,
    Desfez,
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
    Erros(Vec<(String, String)>),
    Renomear { itens: Vec<(Alvo, i64)>, campo: Campo, focou: bool },
    Fechar,
}
pub struct Renomeando {
    pub id: u32,
    pub campo: Campo,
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
/// O botão do mouse apertado sobre um item, antes de virar clique ou arraste.
#[derive(Clone, Copy, Debug)]
pub struct Aperto {
    pub id: u32,
    pub ja_estava: bool,
    pub vazio: bool,
}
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
    pub menu: Option<super::menus::Aberto>,
    pub visao_aberta: Option<winshell::ui::Ret>,
    pub endereco: Option<Campo>,
    pub endereco_focou: bool,
    pub busca_focou: bool,
    pub renomeando: Option<Renomeando>,
    /// Acabou de ser criado: assim que aparecer, já abre o nome para você escrever.
    pub renomear_ao_surgir: Option<PathBuf>,
    pub programas: HashMap<String, Vec<nativo::Programa>>,
    pub recorte: (u32, HashSet<PathBuf>),
    pub arrastando: Option<Arrastando>,
    pub laco: Option<Laco>,
    /// Fixada sendo levada de uma posição para outra.
    pub movendo: Option<(usize, usize)>,
    /// Só dentro daqui os itens aceitam algo solto: o resto está escondido pela rolagem.
    pub limite: Option<winshell::ui::Ret>,
    /// Item apertado: se já estava escolhido, e se foi longe do nome.
    pub aperto: Option<Aperto>,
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
    lateral_em: Option<f64>,
}

/// Preferências à parte para as fotos de teste não misturarem amostra com as pastas de verdade.
fn nome_prefs() -> &'static str {
    if amostra().is_some() {
        "ArquivosAmostra"
    } else {
        t!("Files")
    }
}

impl Arquivos {
    pub fn novo(punho: Punho, pedido: Option<String>) -> Arquivos {
        let (tx, rx) = channel();
        let canal = Canal { tx, av: punho.avisador() };
        let prefs = Preferencias::abrir(nome_prefs());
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
            menu: None,
            visao_aberta: None,
            endereco: None,
            endereco_focou: false,
            busca_focou: false,
            renomeando: None,
            renomear_ao_surgir: None,
            programas: HashMap::new(),
            recorte: (0, HashSet::new()),
            arrastando: None,
            laco: None,
            movendo: None,
            limite: None,
            aperto: None,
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
        self.trocou_de_lugar();
        true
    }
    /// O que estava aberto por cima do lugar antigo não vale para o novo.
    fn trocou_de_lugar(&mut self) {
        self.renomeando = None;
        self.endereco = None;
        self.visao_aberta = None;
        self.laco = None;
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
        self.anotar();
        let i = self.aba;
        self.am().depois.clear();
        self.mostrar_local(i, l, vec![], None);
    }
    fn anotar(&mut self) {
        let i = self.aba;
        let p = self.parada(i);
        let a = self.am();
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
        self.anotar();
        let i = self.aba;
        self.am().depois.clear();
        self.mostrar_local(i, l, vec![de], None);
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
        listar::recarregar(a.local.clone(), a.vista.carga, self.canal.clone(), a.vista.parar.clone());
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
        trabalhar("endereco", move || {
            c.mandar(Novidade::Destino { nova_aba, destino: resolver(&texto, &l) });
        });
    }
    pub fn abrir_janela(&mut self, l: &Local) {
        let r = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(l.endereco()).spawn());
        if r.is_err() {
            self.avisar(t!("Couldn't open another window"));
        }
    }

    // Preferências ---------------------------------------------------------------------------------------------------
    fn jeito_de(&self, l: &Local) -> Jeito {
        self.por_pasta.as_ref().and_then(|p| p.texto(&l.endereco().to_lowercase())).map(|t| Jeito::ler(&t)).unwrap_or_default()
    }
    pub fn mudar_jeito(&mut self, f: impl FnOnce(&mut Jeito)) {
        let a = self.am();
        let antes = a.jeito;
        f(&mut a.jeito);
        if a.jeito == antes {
            return;
        }
        a.vm().sujo = true;
        if a.jeito.visao != antes.visao {
            a.nasceu = -1.0;
            a.vm().rola = Some(0.0);
        }
        let (j, k) = (a.jeito, a.local.endereco().to_lowercase());
        // O nome de um valor no registro não passa disso.
        if let Some(p) = self.por_pasta.as_ref().filter(|_| k.encode_utf16().count() < 16000) {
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
        if let Some(p) = &self.prefs {
            p.gravar_numero("Ocultos", g.ocultos as u32);
            p.gravar_numero("Extensoes", g.extensoes as u32);
            p.gravar_numero("Painel", g.painel as u32);
            p.gravar_numero("PainelLargura", g.painel_l as u32);
            p.gravar_texto("Colunas", &g.colunas.map(|c| c.round().to_string()).join(";"));
        }
        for a in &mut self.abas {
            a.vista.sujo = true;
            a.vm().sujo = true;
        }
    }
    fn ler_fixadas(&mut self) {
        match self.prefs.as_ref().and_then(|p| p.texto("Fixadas")) {
            Some(t) => self.fixadas = t.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect(),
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
    pub fn fixar(&mut self, p: &Path, em: Option<usize>) {
        if conhecida(p).is_some() {
            return;
        }
        let mut v = self.fixadas.clone();
        let mut em = em.unwrap_or(v.len());
        if let Some(i) = v.iter().position(|x| mesmo(x, p)) {
            v.remove(i);
            em -= (em > i) as usize;
        }
        v.insert(em.min(v.len()), p.into());
        self.por_fixadas(v);
    }
    pub fn desafixar(&mut self, p: &Path) {
        let v = self.fixadas.iter().filter(|x| !mesmo(x, p)).cloned().collect();
        self.por_fixadas(v);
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
        self.renomeando = None;
        self.visiveis.clear();
        self.foco_item = 0;
    }

    // Avisos e operações ---------------------------------------------------------------------------------------------
    pub fn avisar(&mut self, t: impl Into<String>) {
        self.aviso = Some(Aviso { texto: t.into(), oferta: Oferta::Nada, ate: -1.0 });
    }
    pub fn operar(&mut self, p: Pedido, feito: Feito) {
        let id = self.numero();
        let n = |v: usize| itens(v as u64);
        let titulo = match &p {
            Pedido::Levar { itens, mover: true, .. } => tf!("Moving {}"; n(itens.len())),
            Pedido::Levar { itens, .. } => tf!("Copying {}"; n(itens.len())),
            Pedido::Excluir { itens, .. } => tf!("Deleting {}"; n(itens.len())),
            Pedido::Renomear(_) => t!("Renaming").into(),
            Pedido::Criar { .. } => t!("Creating").into(),
            Pedido::Restaurar(v) => tf!("Restoring {}"; n(v.len())),
            Pedido::Esvaziar(_) => t!("Emptying the Recycle Bin").into(),
            Pedido::Compactar { itens, .. } => tf!("Compressing {}"; n(itens.len())),
            Pedido::Extrair { .. } => t!("Extracting").into(),
            Pedido::Desfazer(_) => t!("Undoing").into(),
        };
        // Um arquivo tocando ou aberto na prévia ficaria preso.
        if !matches!(p, Pedido::Criar { .. } | Pedido::Compactar { .. } | Pedido::Levar { mover: false, .. }) && self.som.qual.is_some() {
            if let Some(t) = &self.tocador {
                t.parar();
            }
        }
        self.aviso = None;
        let a = comecar(id, p, self.canal.clone(), self.punho.h.0 as isize);
        self.trabalhos.push(Trabalho { id, a, titulo, desde: -1.0, feito });
    }
    fn acabou(&mut self, id: u32, r: Resultado) {
        let Some(i) = self.trabalhos.iter().position(|t| t.id == id) else { return };
        let t = self.trabalhos.remove(i);
        if t.feito == Feito::Criou {
            self.renomear_ao_surgir = r.criados.first().cloned();
        }
        self.escolher_criados(&r.criados);
        let um = match (&r.criados[..], &t.feito) {
            ([p], Feito::Copiou | Feito::Moveu | Feito::Restaurou | Feito::Compactou | Feito::Extraiu) => {
                p.file_name().map(|n| n.to_string_lossy().into_owned())
            }
            _ => None,
        };
        let q = um.clone().unwrap_or_else(|| itens(r.feitos as u64));
        let s = if r.feitos == 1 || winshell::idioma::atual() == winshell::idioma::Idioma::Ingles { "" } else { "s" };
        let verbo = |v: &str| if um.is_some() { format!("{q}: {v}") } else { format!("{q} {v}{s}") };
        let mut texto = match t.feito {
            Feito::Copiou => verbo(t!("copied")),
            Feito::Moveu => verbo(t!("moved")),
            Feito::Excluiu if r.feitos == 1 => t!("1 item went to the Recycle Bin").into(),
            Feito::Excluiu => tf!("{q} went to the Recycle Bin", q),
            Feito::Apagou => verbo(t!("deleted")),
            Feito::Renomeou if r.feitos == 1 => t!("Renamed").into(),
            Feito::Renomeou => verbo(t!("renamed")),
            Feito::Criou => String::new(),
            Feito::Restaurou => verbo(t!("restored")),
            Feito::Esvaziou => t!("The Recycle Bin is empty").into(),
            Feito::Compactou => tf!("{} is ready"; um.unwrap_or_else(|| t!("The file").into())),
            Feito::Extraiu => tf!("Extracted to {}"; um.unwrap_or_else(|| t!("the folder").into())),
            Feito::Desfez => t!("Undone").into(),
        };
        if r.cancelado {
            texto = t!("Canceled").into();
        }
        let volta = !r.voltas.is_empty() && t.feito != Feito::Desfez;
        if volta {
            self.voltas.push(r.voltas);
            if self.voltas.len() > 50 {
                self.voltas.remove(0);
            }
        }
        if !r.erros.is_empty() {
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
            self.dialogo = Some(Dialogo::SemLixeira(r.sem_lixeira));
        }
        self.atualizar_lateral();
        // Onde não há aviso de mudança (Lixeira, rede), lista de novo.
        for i in 0..self.abas.len() {
            let precisa = match &self.abas[i].local {
                Local::Pasta(p) => p.to_string_lossy().starts_with(r"\\"),
                Local::Inicio => false,
                _ => true,
            };
            if precisa {
                self.recarregar(i);
            }
        }
    }
    fn escolher_criados(&mut self, criados: &[PathBuf]) {
        let a = self.am();
        let Some(p) = a.local.pasta() else { return };
        let v: Vec<String> = criados
            .iter()
            .filter(|c| c.parent().is_some_and(|x| mesmo(x, p)))
            .filter_map(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        if !v.is_empty() {
            a.vista.escolher = v;
            a.vista.sujo = true;
        }
    }

    // Chegadas -------------------------------------------------------------------------------------------------------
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
                    self.decidir(i);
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
                    self.decidir(i);
                }
            }
            Novidade::Mudou(c, v) => {
                if let Some((_, x)) = self.vista_de(c) {
                    x.sujo |= x.lista.mudar(v);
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
            Novidade::Destino { nova_aba, destino } => match destino {
                Destino::Ir(l, sel) => {
                    if nova_aba {
                        self.nova_aba(l, true);
                    } else if self.a().vista.carga == 0 {
                        // Primeira pasta desta janela: não há para onde voltar.
                        let i = self.aba;
                        self.mostrar_local(i, l, sel.clone().into_iter().collect(), None);
                    } else {
                        self.ir(l);
                    }
                    if let Some(s) = sel {
                        self.am().vista.escolher = vec![s];
                    }
                }
                Destino::Abrir(p) => {
                    if self.a().vista.carga == 0 {
                        let i = self.aba;
                        self.mostrar_local(i, casa(), vec![], None);
                    }
                    nativo::abrir(vec![Alvo::de(Path::new(&p))], self.punho.h.0 as isize, self.canal.clone());
                }
                Destino::Falha(t) => {
                    if self.a().vista.carga == 0 {
                        let i = self.aba;
                        self.mostrar_local(i, casa(), vec![], None);
                    }
                    self.avisar(t);
                }
            },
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
            Novidade::Fixadas(v) => self.por_fixadas(v),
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
                    self.dialogo = Some(Dialogo::Conflito(c, t.feito));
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
                let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                self.programas.insert(e, v);
                self.programas_no_menu(&p);
            }
            Novidade::Aviso(t) => self.avisar(t),
            Novidade::Escolha(e) => self.escolha_do_windows(q, e),
            Novidade::Solto(s) => self.caiu(s),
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
        self.a().local.pasta().map(Path::to_path_buf).unwrap_or_default()
    }
    pub fn alvo(&self, i: &Item) -> Alvo {
        // Em pastas de verdade o caminho basta; o identificador só serve ao que só o shell conhece.
        let so_shell = !matches!(self.a().local, Local::Pasta(_)) && i.pidl.is_some();
        Alvo { caminho: i.onde(&self.base()), nome: i.nome.clone(), pasta: i.pasta, tam: i.tam, pidl: if so_shell { i.pidl.clone() } else { None } }
    }
    pub fn escolhidos(&self) -> Vec<Alvo> {
        let l = &self.a().v().lista;
        l.escolhidos().into_iter().filter_map(|p| l.em(p)).map(|i| self.alvo(i)).collect()
    }
    pub fn id_item(&self, i: u32) -> Id {
        winshell::ui::id(("item", self.a().n, i))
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
            self.am().vm().sujo = true;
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
