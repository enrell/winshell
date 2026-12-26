//! O que a barra sabe e o que está aberto nela. Uma cópia só, dividida pelas janelas. As telas leem e mudam este estado; o que
//! mexe no Windows sai como `Acao` e acontece depois do quadro.
use crate::{
    acao::Acao,
    motor::{
        aparelhos::{Radio, Rede},
        apps,
        areas::{self, Areas},
        avisos::{Acesso, Aviso},
        bandeja::Bandeja,
        correio::{Correio, Novidade},
        indice::Achado,
        janelas::Janela,
        midia::Musica,
        oficina::Linha,
        plugins::Plugins,
        recentes::Recente,
        sistema::Energia,
        som::{Canal, Saida, Volume},
        tempo::{self, Data},
        uso,
        Entrada,
    },
    telas::busca::{self, Item, Pedido},
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::mpsc::{channel, Receiver},
    time::Instant,
};
use winshell::{
    barra::Barra,
    tela::Preferencias,
    ui::{Aparencia, Campo, Imagem, Menu, Pixels, Ret},
};

mod programas;

/// O que cresce da barra. Um por vez.
/// O que a barra sabe do histórico de cópias, que é outro programa.
#[derive(Clone, Copy, Debug, Default)]
pub struct Copias {
    pub a_mostra: bool,
    pub aberto: bool,
    pub parado: bool,
    /// Cada cópia guardada faz o ícone pular.
    pub novas: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Painel {
    Iniciar,
    Rapido,
    Relogio,
    Bandeja,
    /// O que você copiou.
    /// Programas que não couberam na barra.
    Excesso,
    /// Botão direito em um programa: a chave dele.
    Programa(String),
    /// Botão direito na barra.
    Barra,
    /// O menu do canto, no jeito macOS.
    Sistema,
    /// Processador, memória e o resto do computador.
    Uso,
}

/// Um programa na barra: fixado, aberto ou os dois.
#[derive(Clone, Debug, PartialEq)]
pub struct Vaga {
    pub app: Entrada,
    pub fixo: bool,
    pub janelas: Vec<Janela>,
}

pub enum Icone {
    /// Já pedido; ainda não chegou.
    Esperando,
    /// O Windows não tem: aparece a inicial.
    Nenhum,
    Pronto(Imagem),
}

/// O que o lançador mostra. Tab passa de um para o outro.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Modo {
    #[default]
    Tudo,
    Janelas,
    Energia,
}
/// O que o lançador lembra enquanto está aberto.
#[derive(Default)]
pub struct Iniciar {
    pub campo: Campo,
    /// O campo já recebeu o teclado ao abrir.
    pub focou: bool,
    pub modo: Modo,
    pub escolhido: usize,
    pub itens: Vec<Item>,
    pub arquivos: Vec<Achado>,
    /// Número da busca atual: respostas de buscas velhas são jogadas fora.
    pub vez: u64,
    pub procurando: bool,
    pub menu: Option<Menu<Pedido>>,
    pub confirmar: Option<Energia>,
    /// Quando algo foi copiado, para avisar por um instante.
    pub copiou: Option<f64>,
}
#[derive(Default)]
pub struct Rapido {
    pub saidas: bool,
    pub programas: bool,
    /// Valor que está sendo arrastado: o que o Windows conta nesse meio-tempo já é passado.
    pub som: Option<(f32, f64)>,
    pub brilho: Option<(f32, f64)>,
    pub canal: Option<(String, f32, f64)>,
}

/// Miniaturas, ou só o nome, sobre um programa da barra.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Previa {
    pub chave: String,
    /// Só um nome, para o que não é programa.
    pub rotulo: Option<String>,
    /// `false`: ainda esperando o ponteiro parar.
    pub aberta: bool,
    pub desde: f64,
    /// Meio do ícone na tela.
    pub x: f32,
    /// O ponteiro saiu do ícone e da prévia neste instante.
    pub saiu: Option<f64>,
    /// O ponteiro está sobre a própria prévia.
    pub na_janela: bool,
    /// Nasceu do Dock: fica acima dele.
    pub da_doca: bool,
}

/// Todas as janelas à mostra de uma vez.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visao {
    /// Cada janela e onde ela está no monitor.
    pub janelas: Vec<(isize, Ret)>,
    pub foco: isize,
    pub fechando: bool,
}

pub struct Oficinas {
    /// Aplicativos, ícones e atalhos. Sempre viva.
    pub leitura: Linha,
    /// Volume. Sempre viva: os avisos do Windows chegam por ela.
    pub som: Linha,
    /// Rede e avisos. Sempre viva, quase sempre dormindo.
    pub rede: Linha,
    /// Só com o painel rápido aberto: brilho, rádios e música.
    pub aparelhos: Option<Linha>,
    pub brilho: Option<Linha>,
    /// Só com a busca aberta.
    pub busca: Option<Linha>,
}

pub struct Estado {
    /// `false` na mesa dos testes: nada mexe no Windows.
    pub real: bool,
    /// Dados de exemplo: nada é lido do PC.
    pub amostra: bool,
    pub ao_lado: bool,
    pub ap: Aparencia,
    pub opacidade: f32,
    /// O painel que estava aberto quando o botão do mouse desceu na barra.
    no_aperto: Option<Painel>,
    fechou_em: f64,
    // A barra
    pub barra: Barra,
    pub areas: Areas,
    /// As do Windows, guardadas enquanto as roláveis estão à mostra.
    areas_do_windows: Areas,
    pub rolaveis: bool,
    pub modo: winshell::rolagem::Modo,
    // O Dock do jeito macOS
    pub doca_cfg: winshell::rolagem::Dock,
    pub doca_visivel: bool,
    /// Os ícones estão crescidos, e em volta de que ponto.
    pub doca_ampliada: bool,
    pub doca_ponteiro: f32,
    /// Programas que acabaram de ser abertos pelo Dock, e quando.
    pub pulando: Vec<(String, f64)>,
    pub ancoras_doca: HashMap<String, Ret>,
    /// O painel aberto nasceu do Dock.
    pub de_baixo: bool,
    pub visao: Option<Visao>,
    /// Processador e memória, de 0 a 100.
    pub uso: (u8, u8),
    medida: Option<uso::Medida>,
    /// Os últimos minutos dos dois números, para os gráficos do painel.
    pub historia: uso::Historia,
    pub detalhe: Option<Box<uso::Detalhe>>,
    detalhando: Option<uso::Medida>,
    /// A lista do painel está por memória, e não por processador.
    pub por_memoria: bool,
    pub rodando: Plugins,
    pub saidas_plugins: HashMap<String, winshell::plugins::Saida>,
    /// Segundos do relógio comum a todas as janelas.
    pub agora: f64,
    inicio: Instant,
    pub correio: Correio,
    chegada: Receiver<Novidade>,
    pub oficinas: Oficinas,
    // Programas
    pub catalogo: Vec<Entrada>,
    pub catalogo_em: Option<f64>,
    pub fixos: Vec<Entrada>,
    /// Você já escolheu os seus: os do Windows não são mais lidos.
    pub fixos_guardados: bool,
    pub fixos_menu: Option<Vec<Entrada>>,
    do_windows: Vec<Entrada>,
    pub usos: HashMap<String, u32>,
    pub janelas: Vec<Janela>,
    pub frente: isize,
    pub piscando: Vec<(isize, f64)>,
    ordem: Vec<String>,
    pub vagas: Vec<Vaga>,
    nomes: HashMap<String, String>,
    pub icones: HashMap<(String, u8), Icone>,
    pub do_programa: HashMap<String, Vec<Recente>>,
    // Aparelhos
    pub som: Option<Volume>,
    pub canais: Vec<Canal>,
    pub saidas: Vec<Saida>,
    pub rede: Rede,
    pub radios: Vec<Radio>,
    pub brilho: Option<f32>,
    pub luz: Option<bool>,
    pub musica: Option<Musica>,
    pub capa: Option<Imagem>,
    pub bateria: Option<(u8, bool)>,
    // Relógio
    pub hora: String,
    pub hoje: Data,
    pub avisos: Vec<Aviso>,
    pub acesso: Acesso,
    /// Mês à vista no calendário, em relação ao atual.
    pub mes: i32,
    // Bandeja
    pub bandeja: Bandeja,
    pub imagens_bandeja: HashMap<(isize, u32), (Rc<Pixels>, Imagem)>,
    /// Ícones que ficam na barra; os outros moram no painel. `None`: vale o que você escolheu no Windows.
    pub a_vista: Option<HashSet<String>>,
    promovidos: Vec<String>,
    pub escolhendo: bool,
    // Conta
    pub usuario: String,
    pub foto: Option<Imagem>,
    // Tela
    pub painel: Option<Painel>,
    /// O painel está indo embora.
    pub fechando: bool,
    pub iniciar: Iniciar,
    pub rapido: Rapido,
    pub copias: Copias,
    pub previa: Previa,
    /// Janelas minimizadas de que o Windows não guarda imagem.
    pub sem_previa: HashSet<isize>,
    /// A barra está à mostra (ou subindo).
    pub visivel: bool,
    pub cheia: bool,
    /// Setas e Enter andam pela barra.
    pub teclado: bool,
    /// O último toque foi no teclado: vale mostrar quem está com o foco.
    pub por_teclas: bool,
    /// Programas que não couberam na barra.
    pub sobram: Vec<String>,
    /// Tamanho do monitor e onde a barra está nele, em pixels lógicos.
    pub monitor: (f32, f32),
    pub escala: f32,
    pub dock: Ret,
    /// Onde cada peça da barra ficou: os painéis se alinham por elas.
    pub ancoras: HashMap<String, Ret>,
    pub acoes: Vec<Acao>,
    /// Outra janela precisa se atualizar.
    pub mudou: bool,
}

fn preferencias() -> Option<Preferencias> {
    Preferencias::abrir("Shell")
}
impl Estado {
    pub fn novo(real: bool, amostra: bool) -> Estado {
        let (tx, chegada) = channel();
        let mut e = Estado {
            real,
            amostra,
            ao_lado: false,
            ap: Aparencia::default(),
            opacidade: 1.0,
            no_aperto: None,
            fechou_em: 0.0,
            barra: Barra::default(),
            areas: Areas { nomes: vec![String::new()], atual: 0 },
            areas_do_windows: Areas { nomes: vec![String::new()], atual: 0 },
            rolaveis: false,
            modo: Default::default(),
            doca_cfg: winshell::rolagem::Rolagem::default().dock,
            doca_visivel: true,
            doca_ampliada: false,
            doca_ponteiro: 0.0,
            pulando: vec![],
            ancoras_doca: HashMap::new(),
            de_baixo: false,
            visao: None,
            uso: (0, 0),
            historia: Default::default(),
            detalhe: None,
            detalhando: None,
            por_memoria: false,
            medida: None,
            rodando: Plugins::default(),
            saidas_plugins: HashMap::new(),
            agora: 0.0,
            inicio: Instant::now(),
            correio: Correio::novo(tx),
            chegada,
            oficinas: Oficinas {
                leitura: Linha::nova("leitura", true),
                som: Linha::nova("som", false),
                rede: Linha::nova("rede", false),
                aparelhos: None,
                brilho: None,
                busca: None,
            },
            catalogo: vec![],
            catalogo_em: None,
            fixos: vec![],
            fixos_guardados: false,
            fixos_menu: None,
            do_windows: vec![],
            usos: HashMap::new(),
            janelas: vec![],
            frente: 0,
            piscando: vec![],
            ordem: vec![],
            vagas: vec![],
            nomes: HashMap::new(),
            icones: HashMap::new(),
            do_programa: HashMap::new(),
            som: None,
            canais: vec![],
            saidas: vec![],
            rede: Rede::default(),
            radios: vec![],
            brilho: None,
            luz: None,
            musica: None,
            capa: None,
            bateria: None,
            hora: String::new(),
            hoje: Data { ano: 2026, mes: 1, dia: 1 },
            avisos: vec![],
            acesso: Acesso::Lendo,
            mes: 0,
            bandeja: Bandeja::default(),
            imagens_bandeja: HashMap::new(),
            a_vista: None,
            promovidos: vec![],
            escolhendo: false,
            usuario: String::new(),
            foto: None,
            painel: None,
            fechando: false,
            iniciar: Iniciar::default(),
            rapido: Rapido::default(),
            copias: Copias { a_mostra: real || amostra, ..Default::default() },
            previa: Previa::default(),
            sem_previa: HashSet::new(),
            visivel: true,
            cheia: false,
            teclado: false,
            por_teclas: false,
            sobram: vec![],
            monitor: (1920.0, 1080.0),
            escala: 1.0,
            dock: Ret::default(),
            ancoras: HashMap::new(),
            acoes: vec![],
            mudou: false,
        };
        if !amostra {
            e.ler_preferencias();
            e.relogio();
        }
        e
    }
    /// O que você já tinha escolhido na barra antiga continua valendo.
    fn ler_preferencias(&mut self) {
        self.ap = Aparencia::ler();
        // A barra do pé da tela nascia escondida; a do topo tem o lugar dela. Só na primeira vez: depois vale o que você escolher.
        if self.real {
            if let Some(b) = Preferencias::abrir("Barra").filter(|b| b.numero("NoTopo").is_none()) {
                b.gravar_numero("NoTopo", 1);
                self.ap.barra_esconde = false;
                if let Some(a) = Preferencias::abrir("Aparencia") {
                    a.gravar_numero("BarraEsconde", 0);
                }
            }
        }
        let Some(p) = preferencias() else {
            self.fixos = vec![apps::arquivos()];
            return;
        };
        // "Recolhe" era da barra antiga; hoje a escolha vale para todos os programas do winshell.
        if let Some(r) = p.numero("Recolhe") {
            if self.real {
                let tem = Preferencias::abrir("Aparencia").is_some_and(|a| a.numero("BarraEsconde").is_some());
                if !tem {
                    self.ap.barra_esconde = r != 0;
                    if let Some(a) = Preferencias::abrir("Aparencia") {
                        a.gravar_numero("BarraEsconde", (r != 0) as u32);
                    }
                }
            }
        }
        self.opacidade = p.numero("Opacidade").map_or(1.0, |o| o.clamp(30, 100) as f32 / 100.0);
        self.usos = p.texto("Usos").map(|t| apps::usos_de_texto(&t)).unwrap_or_default();
        self.fixos_menu = p.texto("FixadosMenu").map(|t| apps::de_texto(&t));
        self.a_vista = p.texto("BandejaNaBarra").map(|t| t.lines().filter(|l| !l.is_empty()).map(str::to_string).collect());
        match p.texto("Fixados") {
            Some(t) => {
                self.fixos = apps::de_texto(&t);
                self.fixos_guardados = true;
            }
            None => self.fixos = vec![apps::arquivos()],
        }
        // O explorador do Windows, fixado antes de existir o nosso, passa a ser o nosso.
        let a = apps::arquivos();
        for f in self.fixos.iter_mut().chain(self.fixos_menu.iter_mut().flatten()) {
            if f.chave.ends_with(r"\explorer.exe") || f.chave.ends_with(r"\winshell-arquivos.exe") {
                *f = a.clone();
            }
        }
        self.montar();
    }
    pub fn passou(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }
    pub fn mac(&self) -> bool {
        self.modo == winshell::rolagem::Modo::Mac
    }
    pub fn pular(&mut self, chave: &str) {
        self.pulando.retain(|p| p.0 != chave);
        self.pulando.push((chave.into(), self.agora));
    }
    pub fn agir(&mut self, a: Acao) {
        self.acoes.push(a);
    }
    fn guardar(&mut self, nome: &'static str, valor: String) {
        self.agir(Acao::Guardar(nome, valor));
    }

    // Leituras -----------------------------------------------------------------------------------------------------------
    /// Começa a acompanhar o que aparece sempre na barra.
    pub fn ligar(&mut self) {
        if self.amostra {
            return;
        }
        let (c, l) = (self.correio.clone(), self.oficinas.som.clone());
        self.oficinas.som.fazer(move || crate::motor::som::ligar(c, l));
        let (c, l) = (self.correio.clone(), self.oficinas.rede.clone());
        let real = self.real;
        self.oficinas.rede.fazer(move || {
            crate::motor::aparelhos::vigiar_rede(c.clone(), l.clone());
            if real {
                crate::motor::avisos::vigiar(c.clone(), l);
            }
            crate::motor::avisos::contar(&c);
            crate::motor::sistema::usuario(&c);
        });
        areas::vigiar(self.correio.clone());
        self.montar_barra();
        self.promovidos = crate::motor::bandeja::promovidos();
        self.ler_catalogo();
        self.bateria = crate::motor::sistema::bateria();
    }
    /// Lê a montagem e liga só o que os módulos à mostra precisam.
    pub fn montar_barra(&mut self) {
        self.barra = Barra::ler();
        if !self.barra.tem("uso") {
            self.medida = None;
        } else if self.medida.is_none() {
            self.medida = Some(uso::medir(self.correio.clone(), self.historia.clone()));
        }
        // Nos testes nenhum programa de fora é aberto.
        if self.real {
            let l = self.barra.plugins();
            self.saidas_plugins.retain(|k, _| l.contains(k));
            self.rodando.seguir(&l, &self.correio);
        }
    }
    pub fn ler_catalogo(&mut self) {
        // Aplicativos mudam pouco: abrir o menu várias vezes seguidas não relê tudo.
        if self.amostra || self.catalogo_em.is_some_and(|t| self.agora - t < 60.0) {
            return;
        }
        self.catalogo_em = Some(self.agora);
        let c = self.correio.clone();
        let presos = !self.fixos_guardados || self.fixos_menu.is_none();
        // Ler os aplicativos do Windows leva um quinto de segundo: a lista da última vez já serve enquanto isso.
        let primeira = self.catalogo.is_empty();
        self.oficinas.leitura.fazer(move || {
            let guardada = apps::guardados();
            if primeira && !guardada.is_empty() {
                c.mandar(Novidade::Catalogo(guardada.clone()));
            }
            let mut l = apps::instalados();
            for n in apps::nossos() {
                if l.iter().all(|e| e.chave != n.chave) {
                    l.push(n);
                }
            }
            l.sort_by_key(|e| apps::simples(&e.nome));
            if presos {
                c.mandar(Novidade::DoWindows(apps::presos_no_windows(&l)));
            }
            if l != guardada {
                apps::guardar(&l);
            }
            c.mandar(Novidade::Catalogo(l));
        });
    }
    /// `true` se o minuto virou.
    pub fn relogio(&mut self) -> bool {
        if self.amostra {
            return false;
        }
        let h = crate::motor::sistema::relogio();
        let d = tempo::agora().data;
        let m = h != self.hora || d != self.hoje;
        self.hora = h;
        self.hoje = d;
        m
    }
    pub fn ler_avisos(&self) {
        if !self.amostra {
            let c = self.correio.clone();
            self.oficinas.rede.fazer(move || crate::motor::avisos::contar(&c));
        }
    }
    /// Lê o que chegou das outras linhas. `true` se a tela mudou.
    pub fn receber(&mut self) -> bool {
        let mut mudou = false;
        while let Ok(n) = self.chegada.try_recv() {
            mudou |= self.novidade(n);
        }
        mudou
    }
    fn novidade(&mut self, n: Novidade) -> bool {
        match n {
            Novidade::Catalogo(l) => {
                if l != self.catalogo {
                    self.catalogo = l;
                    self.montar();
                    self.rebuscar();
                }
            }
            Novidade::DoWindows(l) => {
                self.do_windows = l;
                if !self.fixos_guardados {
                    let mut f = vec![apps::arquivos()];
                    f.extend(self.do_windows.iter().cloned());
                    self.fixos = f;
                    self.montar();
                }
            }
            Novidade::Icone { alvo, grande, px } => {
                self.icones.insert((alvo, grande), px.and_then(|p| p.para_tela().ok()).map_or(Icone::Nenhum, Icone::Pronto));
            }
            Novidade::Nome { chave, nome } => {
                self.nomes.insert(chave, nome);
                self.montar();
            }
            Novidade::Areas(a) => {
                self.areas_do_windows = a;
                if !self.rolaveis {
                    self.areas = self.areas_do_windows.clone();
                }
            }
            Novidade::Uso { processador, memoria } => self.uso = (processador, memoria),
            Novidade::Detalhe(d) => {
                // Uma medida que chegou depois de o painel fechar.
                if self.painel != Some(Painel::Uso) {
                    return false;
                }
                self.detalhe = Some(d);
            }
            Novidade::Plugin { chave, saida } => {
                self.saidas_plugins.insert(chave, saida);
            }
            Novidade::DoPrograma { chave, lista } => {
                self.do_programa.insert(chave, lista);
            }
            Novidade::Arquivos { vez, lista } => {
                if vez != self.iniciar.vez {
                    return false;
                }
                self.iniciar.procurando = false;
                self.iniciar.arquivos = lista;
                self.juntar_busca();
            }
            Novidade::Som(v) => {
                if self.som == v {
                    return false;
                }
                self.som = v;
            }
            Novidade::Canais(l) => self.canais = l,
            Novidade::Saidas(l) => self.saidas = l,
            Novidade::Rede(r) => {
                if self.rede == r {
                    return false;
                }
                self.rede = r;
            }
            Novidade::Radios(l) => self.radios = l,
            Novidade::Brilho(b) => self.brilho = b,
            Novidade::LuzNoturna(l) => self.luz = l,
            Novidade::Musica(m) => {
                self.capa = m.as_ref().and_then(|m| m.capa.as_ref()).and_then(|p| p.para_tela().ok());
                self.musica = m.map(|m| Musica { capa: None, ..m });
            }
            Novidade::Avisos(a, l) => {
                if self.acesso == a && self.avisos == l {
                    return false;
                }
                self.acesso = a;
                self.avisos = l;
            }
            Novidade::Usuario { nome, foto } => {
                self.usuario = nome;
                self.foto = foto.and_then(|p| p.para_tela().ok());
            }
        }
        true
    }
    /// A placa de vídeo reiniciou: as imagens de antes não servem mais e são pedidas de novo.
    pub fn sem_imagens(&mut self) {
        self.icones.clear();
        self.imagens_bandeja.clear();
        self.capa = None;
        self.foto = None;
        if !self.amostra {
            let c = self.correio.clone();
            self.oficinas.rede.fazer(move || crate::motor::sistema::usuario(&c));
        }
    }

    // Fixados do menu ------------------------------------------------------------------------------------------------------
    /// Até 12. Enquanto você não escolhe: os da barra, os do Windows, os nossos e os que você mais abre.
    pub fn do_menu(&self) -> Vec<Entrada> {
        if let Some(l) = &self.fixos_menu {
            return l.iter().take(12).cloned().collect();
        }
        let mut v: Vec<Entrada> = vec![];
        let mais = apps::buscar(&self.catalogo, "", &self.usos).into_iter().map(|x| x.1).filter(|e| self.usos.contains_key(&e.abrir)).cloned();
        let nossos = apps::NOSSOS.iter().filter_map(|(x, _)| self.catalogo.iter().find(|e| e.chave.ends_with(x))).cloned();
        for e in self.fixos.iter().cloned().chain(mais).chain(nossos).chain(self.do_windows.iter().cloned()) {
            if v.len() < 12 && v.iter().all(|x| x.chave != e.chave) {
                v.push(e);
            }
        }
        v
    }
    pub fn no_menu(&self, chave: &str) -> bool {
        self.do_menu().iter().any(|e| e.chave == chave)
    }
    pub fn por_no_menu(&mut self, l: Vec<Entrada>) {
        let t = apps::para_texto(&l);
        self.fixos_menu = Some(l);
        self.guardar("FixadosMenu", t);
    }
    pub fn fixar_no_menu(&mut self, e: &Entrada, sim: bool) {
        let mut l = self.do_menu();
        l.retain(|x| x.chave != e.chave);
        if sim {
            l.truncate(11);
            l.push(e.clone());
        }
        self.por_no_menu(l);
    }

    // Busca ------------------------------------------------------------------------------------------------------------------
    /// O texto mudou: responde na hora com o que já se sabe e pede os arquivos ao índice.
    pub fn rebuscar(&mut self) {
        let t = self.iniciar.campo.texto().trim().to_string();
        self.iniciar.vez += 1;
        self.iniciar.arquivos.clear();
        self.iniciar.procurando = false;
        self.iniciar.escolhido = 0;
        #[cfg(debug_assertions)]
        if self.amostra && t.chars().count() >= 2 {
            self.iniciar.arquivos = crate::amostra::arquivos(&t);
        }
        if t.chars().count() >= 2 && !self.amostra && self.iniciar.modo == Modo::Tudo {
            self.iniciar.procurando = true;
            let (c, vez) = (self.correio.clone(), self.iniciar.vez);
            let atual = busca::ATUAL.clone();
            atual.store(vez, std::sync::atomic::Ordering::Relaxed);
            // Quem digita rápido deixa buscas para trás: só a última pergunta ao índice.
            self.oficinas.busca.get_or_insert_with(|| Linha::nova("busca", false)).fazer(move || {
                std::thread::sleep(std::time::Duration::from_millis(40));
                if atual.load(std::sync::atomic::Ordering::Relaxed) == vez {
                    c.mandar(Novidade::Arquivos { vez, lista: crate::motor::indice::buscar(&t, 20) });
                }
            });
        }
        self.juntar_busca();
    }
    pub fn juntar_busca(&mut self) {
        let antes = self.iniciar.itens.get(self.iniciar.escolhido).map(|i| i.chave());
        self.iniciar.itens = busca::juntar(self);
        let i = &mut self.iniciar;
        i.escolhido = antes.filter(|_| i.escolhido > 0).and_then(|a| i.itens.iter().position(|x| x.chave() == a)).unwrap_or(0);
    }

    // Painéis ------------------------------------------------------------------------------------------------------------------
    pub fn aberto(&self, p: &Painel) -> bool {
        !self.fechando && self.painel.as_ref() == Some(p)
    }
    pub fn alternar_painel(&mut self, p: Painel) {
        if self.estava_aberto(&p) {
            self.fechar_painel();
        } else {
            self.abrir_painel(p);
        }
    }
    /// O aperto pode tirar o foco do painel, e aí ele já está se fechando quando o clique termina: conta o que você viu ao apertar.
    fn estava_aberto(&mut self, p: &Painel) -> bool {
        self.no_aperto.take().as_ref() == Some(p) || self.aberto(p)
    }
    /// O botão do mouse desceu (`true`) ou subiu na barra.
    pub fn aperto(&mut self, desceu: bool) {
        let aberto = !self.fechando || self.agora - self.fechou_em < 0.15;
        self.no_aperto = self.painel.clone().filter(|_| desceu && aberto);
    }
    /// As áreas da faixa (quantas e qual), ou de novo as do Windows. Devolve se a barra mudou.
    pub fn por_areas(&mut self, rolaveis: Option<(usize, usize)>) -> bool {
        self.rolaveis = rolaveis.is_some();
        let a = match rolaveis {
            Some((n, atual)) => Areas { nomes: vec![String::new(); n], atual },
            None => self.areas_do_windows.clone(),
        };
        let mudou = self.areas != a;
        self.areas = a;
        mudou
    }
    pub fn abrir_lancador(&mut self, m: Modo) {
        if self.iniciar.modo == m && self.estava_aberto(&Painel::Iniciar) {
            return self.fechar_painel();
        }
        self.abrir_painel(Painel::Iniciar);
        self.iniciar.modo = m;
        self.juntar_busca();
    }
    pub fn abrir_painel(&mut self, p: Painel) {
        self.soltar_painel();
        self.de_baixo = false;
        self.previa = Previa::default();
        self.fechando = false;
        self.visivel = true;
        self.mudou = true;
        match &p {
            Painel::Iniciar => {
                self.iniciar = Iniciar { vez: self.iniciar.vez + 1, ..Default::default() };
                self.ler_catalogo();
                self.juntar_busca();
            }
            Painel::Rapido => {
                self.rapido = Rapido::default();
                if !self.amostra {
                    self.ler_aparelhos();
                }
            }
            Painel::Uso => {
                if !self.amostra {
                    self.detalhando = Some(uso::detalhar(self.correio.clone()));
                }
            }
            Painel::Relogio => {
                self.mes = 0;
                self.ler_avisos();
            }
            Painel::Bandeja => {
                self.escolhendo = false;
                if !self.amostra {
                    self.bandeja.limpar();
                }
            }
            Painel::Programa(chave) => {
                if let Some(v) = self.vaga(chave).filter(|_| !self.amostra) {
                    // O ID mais certo é o da janela; sem janela, o do atalho no menu Iniciar.
                    let janela = v.janelas.first().map(|j| j.h);
                    let id = v.app.abrir.strip_prefix(r"shell:AppsFolder\").map(str::to_string);
                    let (chave, c) = (chave.clone(), self.correio.clone());
                    self.oficinas.leitura.fazer(move || {
                        let ids = janela.and_then(crate::motor::janelas::id).into_iter().chain(id);
                        let lista = ids.map(|i| crate::motor::recentes::do_programa(&i, 8)).find(|l| !l.is_empty()).unwrap_or_default();
                        c.mandar(Novidade::DoPrograma { chave, lista });
                    });
                }
            }
            Painel::Excesso | Painel::Barra | Painel::Sistema => {}
        }
        self.painel = Some(p);
    }
    fn ler_aparelhos(&mut self) {
        use crate::motor::{aparelhos, midia, som};
        self.oficinas.som.fazer(som::abrir_mesa);
        let a = Linha::nova("aparelhos", false);
        let (c, l) = (self.correio.clone(), a.clone());
        a.fazer(move || {
            c.mandar(Novidade::Rede(aparelhos::rede()));
            c.mandar(Novidade::LuzNoturna(aparelhos::luz_noturna()));
            midia::ligar(c.clone(), l);
            c.mandar(Novidade::Radios(aparelhos::radios()));
        });
        self.oficinas.aparelhos = Some(a);
        let b = Linha::nova("brilho", false);
        let c = self.correio.clone();
        b.fazer(move || {
            c.mandar(Novidade::Brilho(aparelhos::brilho()));
        });
        self.oficinas.brilho = Some(b);
    }
    /// Começa a sair; a janela some no fim do movimento.
    pub fn fechar_painel(&mut self) {
        if self.painel.is_some() && !self.fechando {
            self.fechando = true;
            self.fechou_em = self.agora;
            self.mudou = true;
        }
    }
    /// O painel já sumiu: solta imagens grandes e as linhas que só ele usava.
    pub fn soltar_painel(&mut self) {
        let Some(p) = self.painel.take() else { return };
        self.fechando = false;
        self.mudou = true;
        match p {
            Painel::Iniciar => {
                self.iniciar = Iniciar { vez: self.iniciar.vez + 1, ..Default::default() };
                self.oficinas.busca = None;
                self.icones.retain(|(_, g), _| *g <= 1);
            }
            Painel::Rapido => {
                self.canais.clear();
                self.capa = None;
                self.musica = None;
                if let Some(a) = self.oficinas.aparelhos.take() {
                    a.fazer(crate::motor::midia::desligar);
                    self.oficinas.som.fazer(crate::motor::som::fechar_mesa);
                }
                self.oficinas.brilho = None;
            }
            Painel::Programa(c) => {
                self.do_programa.remove(&c);
            }
            Painel::Uso if !self.amostra => {
                self.detalhando = None;
                self.detalhe = None;
            }
            _ => {}
        }
    }

    // Bandeja --------------------------------------------------------------------------------------------------------------------
    pub fn na_barra(&self, i: &crate::motor::bandeja::Icone) -> bool {
        match &self.a_vista {
            Some(s) => s.contains(&i.chave),
            None => {
                let exe = i.chave.split('|').next().unwrap_or("");
                !exe.is_empty() && self.promovidos.iter().any(|p| p == exe)
            }
        }
    }
    /// Posições dos ícones que podem aparecer: (na barra, no painel).
    pub fn icones_da_bandeja(&self) -> (Vec<usize>, Vec<usize>) {
        self.bandeja.icones.iter().enumerate().filter(|(_, i)| !i.oculto && i.imagem.is_some()).map(|(k, i)| (k, self.na_barra(i))).fold(
            (vec![], vec![]),
            |(mut a, mut b), (k, s)| {
                if s {
                    a.push(k);
                } else {
                    b.push(k);
                }
                (a, b)
            },
        )
    }
    pub fn por_na_barra(&mut self, chave: &str, sim: bool) {
        let mut s: HashSet<String> = match self.a_vista.take() {
            Some(s) => s,
            None => self.bandeja.icones.iter().filter(|i| self.na_barra(i)).map(|i| i.chave.clone()).collect(),
        };
        if sim {
            s.insert(chave.into());
        } else {
            s.remove(chave);
        }
        let mut l: Vec<&str> = s.iter().map(String::as_str).collect();
        l.sort_unstable();
        let t = l.join("\n");
        self.a_vista = Some(s);
        self.guardar("BandejaNaBarra", t);
        self.mudou = true;
    }
}
/// Grava uma escolha na chave `Shell`. Só o `Acao` chama.
pub fn gravar(nome: &str, valor: &str) {
    if let Some(p) = preferencias() {
        p.gravar_texto(nome, valor);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn e(c: &str) -> Entrada {
        Entrada { chave: c.into(), nome: c.to_uppercase(), abrir: format!("abre {c}") }
    }
    fn j(h: isize, c: &str, z: usize) -> Janela {
        Janela { h, titulo: format!("t{h}"), chave: c.into(), z }
    }
    fn novo() -> Estado {
        let mut s = Estado::novo(false, true);
        s.fixos = ["a", "b", "c"].map(e).to_vec();
        s.montar();
        s
    }
    fn ordem(s: &Estado) -> String {
        s.vagas.iter().map(|v| v.app.chave.clone()).collect()
    }
    #[test]
    fn vagas_guardam_o_lugar() {
        let mut s = novo();
        assert!(s.por_janelas(vec![j(1, "x", 0), j(2, "b", 1), j(3, "x", 2)], 1));
        assert_eq!(ordem(&s), "abcx");
        assert_eq!(s.vagas[3].janelas.len(), 2);
        assert!(!s.vagas[3].fixo);
        assert!(!s.por_janelas(s.janelas.clone(), 1));
        assert!(s.por_janelas(s.janelas.clone(), 2));
        s.mover_vaga("x", 0);
        assert_eq!(ordem(&s), "xabc");
        s.mover_vaga("c", 1);
        assert_eq!(ordem(&s), "xcab");
        s.guardar_ordem();
        assert_eq!(s.fixos.iter().map(|f| f.chave.as_str()).collect::<String>(), "cab");
        assert!(matches!(s.acoes.last(), Some(Acao::Guardar("Fixados", _))));
        s.fixar(&e("x"), true);
        s.por_janelas(vec![], 0);
        assert_eq!(ordem(&s), "xcab");
        s.fixar(&e("x"), false);
        assert_eq!(ordem(&s), "cab");
    }
    #[test]
    fn clique_abre_traz_minimiza_e_alterna() {
        let mut s = novo();
        let ultima = |s: &mut Estado, c: &str| {
            s.acionar(c);
            s.acoes.pop()
        };
        assert_eq!(ultima(&mut s, "a"), Some(Acao::Abrir { alvo: "abre a".into(), admin: false }));
        s.por_janelas(vec![j(1, "a", 5), j(2, "a", 3), j(3, "b", 0)], 3);
        assert_eq!(ultima(&mut s, "b"), Some(Acao::Minimizar(3)));
        assert_eq!(ultima(&mut s, "a"), Some(Acao::Trazer(2)));
        s.frente = 2;
        assert_eq!(ultima(&mut s, "a"), Some(Acao::Trazer(1)));
        s.frente = 1;
        assert_eq!(ultima(&mut s, "a"), Some(Acao::Trazer(2)));
        assert_eq!(ultima(&mut s, "nada"), None);
    }
    #[test]
    fn piscar_para_quando_olha_ou_fecha() {
        let mut s = novo();
        let l = vec![j(1, "a", 0), j(2, "b", 1)];
        s.por_janelas(l.clone(), 1);
        s.piscando = vec![(2, 0.0)];
        s.por_janelas(l.clone(), 1);
        assert_eq!(s.piscando.len(), 1);
        s.por_janelas(l.clone(), 2);
        assert!(s.piscando.is_empty());
        s.piscando = vec![(2, 0.0)];
        s.por_janelas(vec![j(1, "a", 0)], 1);
        assert!(s.piscando.is_empty());
    }
    #[test]
    fn fixados_do_menu() {
        let mut s = novo();
        assert_eq!(s.do_menu().len(), 3);
        s.fixar_no_menu(&e("z"), true);
        assert!(s.no_menu("z") && s.no_menu("a"));
        s.fixar_no_menu(&e("a"), false);
        assert!(!s.no_menu("a"));
        for i in 0..20 {
            s.fixar_no_menu(&e(&format!("n{i}")), true);
        }
        assert_eq!(s.do_menu().len(), 12);
        assert!(s.no_menu("n19"));
    }
    #[test]
    fn painel_um_por_vez() {
        let mut s = novo();
        s.alternar_painel(Painel::Iniciar);
        assert!(s.aberto(&Painel::Iniciar));
        s.alternar_painel(Painel::Relogio);
        assert!(s.aberto(&Painel::Relogio) && !s.aberto(&Painel::Iniciar));
        s.alternar_painel(Painel::Relogio);
        assert!(s.fechando);
        s.alternar_painel(Painel::Relogio);
        assert!(s.aberto(&Painel::Relogio));
    }
    #[test]
    fn clicar_de_novo_fecha() {
        let mut s = novo();
        s.agora = 10.0;
        s.alternar_painel(Painel::Bandeja);
        // Apertar tira o foco do painel antes de o clique terminar.
        s.aperto(true);
        s.fechar_painel();
        s.alternar_painel(Painel::Bandeja);
        s.aperto(false);
        assert!(!s.aberto(&Painel::Bandeja));
        // O foco saiu um instante antes do aperto.
        s.abrir_painel(Painel::Relogio);
        s.fechar_painel();
        s.agora += 0.05;
        s.aperto(true);
        s.alternar_painel(Painel::Relogio);
        s.aperto(false);
        assert!(!s.aberto(&Painel::Relogio));
        // Outro botão: troca de painel.
        s.abrir_painel(Painel::Relogio);
        s.aperto(true);
        s.fechar_painel();
        s.alternar_painel(Painel::Rapido);
        s.aperto(false);
        assert!(s.aberto(&Painel::Rapido));
        // Depois do clique, a tecla abre normalmente, e a barra abre o que acabou de fechar.
        s.soltar_painel();
        s.aperto(true);
        s.alternar_painel(Painel::Rapido);
        assert!(s.aberto(&Painel::Rapido));
    }
    #[test]
    fn so_a_busca_atual_vale() {
        let mut s = novo();
        s.iniciar.vez = 7;
        assert!(!s.novidade(Novidade::Arquivos { vez: 6, lista: vec![] }));
        assert!(s.novidade(Novidade::Arquivos { vez: 7, lista: vec![] }));
    }
}
