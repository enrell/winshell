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
        habito::Habito,
        janelas::Janela,
        midia::Musica,
        oficina::Linha,
        plugins::Plugins,
        recentes::Recente,
        sistema::{Bateria, Energia},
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
    ui::{Aparencia, Campo, Id, Imagem, Menu, Pixels, Ret},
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
    pub menu: Option<Menu<Pedido>>,
    pub confirmar: Option<Energia>,
    /// Se a conta foi copiada, e quando: o aviso dura um instante.
    pub copiou: Option<(bool, f64)>,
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
    /// Onde o ponteiro estava no último quadro.
    pub ponteiro: Option<(f32, f32)>,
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
    pub habito: Habito,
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
    pub bateria: Option<Bateria>,
    // Relógio
    pub hora: String,
    pub hoje: Data,
    /// Há uma versão nova, e você ainda não a pulou.
    pub nova: Option<winshell::atualizacao::Versao>,
    pub avisos: Vec<Aviso>,
    pub acesso: Acesso,
    /// Mês à vista no calendário, em relação ao atual.
    pub mes: i32,
    /// O que a roda já andou sem completar um passo, e sobre quem.
    pub roda: (Id, f32),
    /// A última peça que recebeu o foco em um painel que rola.
    pub foco_visto: Id,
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
    /// Um painel acabou de ser aberto e a janela dele precisa do teclado.
    pub quer_teclado: bool,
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
            },
            catalogo: vec![],
            catalogo_em: None,
            fixos: vec![],
            fixos_guardados: false,
            fixos_menu: None,
            do_windows: vec![],
            habito: Habito::default(),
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
            nova: None,
            avisos: vec![],
            acesso: Acesso::Lendo,
            mes: 0,
            roda: (0, 0.0),
            foco_visto: 0,
            bandeja: Bandeja::default(),
            imagens_bandeja: HashMap::new(),
            a_vista: None,
            promovidos: vec![],
            escolhendo: false,
            usuario: String::new(),
            foto: None,
            painel: None,
            fechando: false,
            quer_teclado: false,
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
        let hoje = tempo::agora().data.dias();
        self.habito = match p.texto("Habito") {
            Some(t) => Habito::de_texto(&t),
            // De antes de a data contar.
            None => Habito::de_contagem(&p.texto("Usos").unwrap_or_default(), hoje),
        };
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
                    self.juntar_busca();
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
                if self.areas_do_windows == a {
                    return false;
                }
                self.areas_do_windows = a;
                if !self.rolaveis {
                    self.areas = self.areas_do_windows.clone();
                }
            }
            // O gráfico do painel anda a cada medida, mesmo com os números iguais.
            Novidade::Uso { processador, memoria } => return trocar(&mut self.uso, (processador, memoria)) || self.painel == Some(Painel::Uso),
            Novidade::Detalhe(d) => {
                // Uma medida que chegou depois de o painel fechar.
                if self.painel != Some(Painel::Uso) {
                    return false;
                }
                self.detalhe = Some(d);
            }
            Novidade::Plugin { chave, saida } => {
                if self.saidas_plugins.get(&chave) == Some(&saida) {
                    return false;
                }
                self.saidas_plugins.insert(chave, saida);
            }
            Novidade::DoPrograma { chave, lista } => {
                self.do_programa.insert(chave, lista);
            }
            Novidade::Som(v) => return trocar(&mut self.som, v),
            Novidade::Canais(l) => return trocar(&mut self.canais, l),
            Novidade::Saidas(l) => return trocar(&mut self.saidas, l),
            Novidade::Rede(r) => return trocar(&mut self.rede, r),
            Novidade::Radios(l) => return trocar(&mut self.radios, l),
            Novidade::Brilho(b) => return trocar(&mut self.brilho, b),
            Novidade::LuzNoturna(l) => return trocar(&mut self.luz, l),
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
        let mais = self.mais_usados().into_iter().filter(|x| x.0 > 0.0).map(|x| x.1.clone()).collect::<Vec<_>>();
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
    /// O texto mudou: o melhor resultado volta a ser o escolhido.
    pub fn rebuscar(&mut self) {
        self.iniciar.escolhido = 0;
        self.juntar_busca();
    }
    /// A lista pode ter mudado por fora: o escolhido continua o mesmo e, se sumiu, vale quem ficou no lugar dele. O primeiro não é uma escolha,
    /// é o melhor resultado, seja ele qual for.
    pub fn juntar_busca(&mut self) {
        let antes = self.iniciar.itens.get(self.iniciar.escolhido).map(|i| i.chave());
        self.iniciar.itens = busca::juntar(self);
        let i = &mut self.iniciar;
        i.escolhido = match antes {
            Some(a) if i.escolhido > 0 => i.itens.iter().position(|x| x.chave() == a).unwrap_or(i.escolhido.min(i.itens.len().saturating_sub(1))),
            _ => 0,
        };
    }

    /// O Windows respondeu à cópia que o lançador pediu.
    pub fn copiou(&mut self, deu: bool) {
        self.iniciar.copiou = Some((deu, self.agora));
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
        self.quer_teclado = true;
        self.visivel = true;
        self.mudou = true;
        match &p {
            Painel::Iniciar => {
                self.iniciar = Iniciar::default();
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
        let c = self.correio.clone();
        a.fazer(move || {
            c.mandar(Novidade::Rede(aparelhos::rede()));
            c.mandar(Novidade::LuzNoturna(aparelhos::luz_noturna()));
            midia::ligar(c.clone());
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
                self.iniciar = Iniciar::default();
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
    /// Ele mesmo foi escolhido, ou o programa dele, com todos os ícones que tiver.
    pub fn na_barra(&self, i: &crate::motor::bandeja::Icone) -> bool {
        let exe = do_exe(&i.chave);
        match &self.a_vista {
            Some(s) => s.contains(&i.chave) || !exe.is_empty() && s.contains(exe),
            None => !exe.is_empty() && self.promovidos.iter().any(|p| p == exe),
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
        // A primeira escolha parte da do Windows, que é por programa: vale também para os que ainda não abriram.
        let mut s: HashSet<String> = self.a_vista.take().unwrap_or_else(|| self.promovidos.iter().cloned().collect());
        if sim {
            s.insert(chave.into());
        } else {
            s.remove(chave);
            let exe = do_exe(chave);
            if s.remove(exe) {
                s.extend(self.bandeja.icones.iter().map(|i| &i.chave).filter(|c| *c != chave && do_exe(c) == exe).cloned());
            }
        }
        let mut l: Vec<&str> = s.iter().map(String::as_str).collect();
        l.sort_unstable();
        let t = l.join("\n");
        self.a_vista = Some(s);
        self.guardar("BandejaNaBarra", t);
        self.mudou = true;
    }
}
/// Guarda o que chegou. `false` se já era assim: não há o que redesenhar.
fn trocar<T: PartialEq>(antes: &mut T, novo: T) -> bool {
    let mudou = *antes != novo;
    *antes = novo;
    mudou
}
/// O programa na chave de um ícone da bandeja. Vazio se não se sabe qual é.
fn do_exe(chave: &str) -> &str {
    chave.split('|').next().unwrap_or("")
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
    /// A primeira escolha parte do que o Windows já mostrava: nem os outros ícones, nem os de programas ainda fechados, somem.
    #[test]
    fn escolher_um_icone_nao_esquece_os_do_windows() {
        let ic = |chave: &str| crate::motor::bandeja::Icone {
            chave: chave.into(),
            imagem: Some(Rc::new(Pixels { l: 1, a: 1, dados: vec![0; 4] })),
            ..Default::default()
        };
        let mut s = novo();
        s.promovidos = vec![r"c:\a.exe".into(), r"c:\fechado.exe".into()];
        s.bandeja.icones = vec![ic(r"c:\a.exe|1"), ic(r"c:\a.exe|2"), ic(r"c:\b.exe|1"), ic("|7")];
        assert_eq!(s.icones_da_bandeja(), (vec![0, 1], vec![2, 3]));
        s.por_na_barra(r"c:\b.exe|1", true);
        assert_eq!(s.icones_da_bandeja(), (vec![0, 1, 2], vec![3]));
        // Só agora o outro programa abriu.
        s.bandeja.icones.push(ic(r"c:\fechado.exe|1"));
        assert_eq!(s.icones_da_bandeja(), (vec![0, 1, 2, 4], vec![3]));
        // Tirar um não leva junto os outros do mesmo programa.
        s.por_na_barra(r"c:\a.exe|1", false);
        assert_eq!(s.icones_da_bandeja(), (vec![1, 2, 4], vec![0, 3]));
        // Um ícone sem programa conhecido só vale por ele mesmo.
        s.por_na_barra("|7", true);
        s.bandeja.icones.push(ic("|8"));
        assert_eq!(s.icones_da_bandeja(), (vec![1, 2, 3, 4], vec![0, 5]));
        // O que foi guardado vale igual ao abrir de novo.
        let g = s.acoes.iter().rev().find_map(|a| match a {
            Acao::Guardar("BandejaNaBarra", t) => Some(t.clone()),
            _ => None,
        });
        s.a_vista = g.map(|t| t.lines().map(str::to_string).collect());
        assert_eq!(s.icones_da_bandeja(), (vec![1, 2, 3, 4], vec![0, 5]));
        // E tirar sem ter escolhido nada antes.
        let mut s = novo();
        s.promovidos = vec![r"c:\a.exe".into()];
        s.bandeja.icones = vec![ic(r"c:\a.exe|1"), ic(r"c:\a.exe|2")];
        s.por_na_barra(r"c:\a.exe|2", false);
        assert_eq!(s.icones_da_bandeja(), (vec![0], vec![1]));
    }
    /// O que chega igual ao que já se sabia não redesenha nada: as medidas de uso chegam a cada dois segundos, o dia todo.
    #[test]
    fn noticia_repetida_nao_redesenha() {
        let mut s = novo();
        let uso = |p| Novidade::Uso { processador: p, memoria: 50 };
        assert!(s.novidade(uso(10)) && !s.novidade(uso(10)) && s.novidade(uso(11)));
        s.abrir_painel(Painel::Uso);
        assert!(s.novidade(uso(11)), "o gráfico do painel anda a cada medida");
        s.soltar_painel();
        assert!(!s.novidade(uso(11)));
        let canal = Canal { chave: "a".into(), nome: "A".into(), nivel: 0.5, mudo: false };
        let areas = Areas { nomes: vec!["x".into()], atual: 0 };
        let plugin = winshell::plugins::Saida { texto: "21".into(), ..Default::default() };
        let l: Vec<(&str, Box<dyn Fn() -> Novidade>)> = vec![
            ("som", Box::new(|| Novidade::Som(Some(Volume { nivel: 0.3, ..Default::default() })))),
            ("canais", Box::new(move || Novidade::Canais(vec![canal.clone()]))),
            ("saídas", Box::new(|| Novidade::Saidas(vec![Saida { id: "a".into(), nome: "A".into(), atual: true }]))),
            ("rede", Box::new(|| Novidade::Rede(Rede { nome: "casa".into(), ..Default::default() }))),
            ("rádios", Box::new(|| Novidade::Radios(vec![Radio { bluetooth: true, ligado: false }]))),
            ("brilho", Box::new(|| Novidade::Brilho(Some(0.4)))),
            ("luz", Box::new(|| Novidade::LuzNoturna(Some(true)))),
            ("áreas", Box::new(move || Novidade::Areas(areas.clone()))),
            ("plugin", Box::new(move || Novidade::Plugin { chave: "p".into(), saida: plugin.clone() })),
        ];
        for (nome, n) in l {
            assert!(s.novidade(n()), "{nome}: a primeira vez");
            assert!(!s.novidade(n()), "{nome}: a repetida");
        }
        assert_eq!((s.brilho, s.luz, s.areas.nomes.len(), s.radios.len()), (Some(0.4), Some(true), 1, 1));
    }
    #[test]
    fn o_lancador_troca_de_modo_ou_fecha() {
        let mut s = novo();
        s.por_janelas(vec![j(1, "a", 0), j(2, "b", 1)], 1);
        s.abrir_lancador(Modo::Janelas);
        assert!(s.aberto(&Painel::Iniciar) && s.iniciar.modo == Modo::Janelas);
        assert_eq!(s.iniciar.itens.len(), 2, "a lista já vem com o modo");
        // Outro atalho com ele aberto troca o que se vê; o mesmo fecha.
        s.abrir_lancador(Modo::Energia);
        assert!(s.aberto(&Painel::Iniciar) && s.iniciar.modo == Modo::Energia);
        s.abrir_lancador(Modo::Energia);
        assert!(!s.aberto(&Painel::Iniciar));
        s.soltar_painel();
        assert!(s.iniciar.modo == Modo::Tudo && s.iniciar.itens.is_empty(), "o próximo começa do zero");
    }
    #[test]
    fn soltar_o_painel_leva_so_o_que_e_dele() {
        let mut s = Estado::novo(false, true);
        crate::amostra::por(&mut s);
        let (canais, sons) = (s.canais.clone(), s.saidas.len());
        for p in [Painel::Relogio, Painel::Uso, Painel::Bandeja, Painel::Excesso, Painel::Barra, Painel::Sistema, Painel::Iniciar] {
            s.abrir_painel(p);
            s.soltar_painel();
        }
        assert!(!canais.is_empty() && s.canais.len() == canais.len() && s.musica.is_some());
        s.abrir_painel(Painel::Rapido);
        s.fechar_painel();
        assert!(s.fechando && s.musica.is_some(), "enquanto some, ainda se vê");
        s.soltar_painel();
        assert!(!s.fechando && s.painel.is_none() && s.mudou);
        assert!(s.canais.is_empty() && s.musica.is_none() && s.capa.is_none());
        assert_eq!(s.saidas.len(), sons);
        s.do_programa.insert("a".into(), Default::default());
        s.do_programa.insert("b".into(), Default::default());
        s.abrir_painel(Painel::Programa("a".into()));
        s.soltar_painel();
        assert!(!s.do_programa.contains_key("a") && s.do_programa.contains_key("b"));
        // Sem painel não há o que soltar, nem por que redesenhar.
        s.mudou = false;
        s.soltar_painel();
        assert!(!s.mudou);
    }
    #[test]
    fn as_areas_sao_da_faixa_ou_do_windows() {
        let mut s = novo();
        s.areas_do_windows = Areas { nomes: vec!["Casa".into(), String::new()], atual: 1 };
        assert!(s.por_areas(None));
        assert!(!s.por_areas(None), "nada mudou");
        assert!(s.por_areas(Some((3, 2))) && s.rolaveis);
        assert_eq!((s.areas.nomes.len(), s.areas.atual), (3, 2));
        assert!(!s.por_areas(Some((3, 2))) && s.por_areas(Some((3, 0))));
        assert!(s.por_areas(None) && !s.rolaveis);
        assert_eq!(s.areas, s.areas_do_windows, "os nomes dados voltam");
    }
    #[test]
    fn o_menu_tem_ate_doze() {
        let muitos = |p: &str, n: usize| (0..n).map(|i| e(&format!("{p}{i}"))).collect::<Vec<_>>();
        let mut s = novo();
        s.do_windows = [vec![e("b")], muitos("w", 20)].concat();
        let chaves = |s: &Estado| s.do_menu().iter().map(|x| x.chave.clone()).collect::<Vec<_>>();
        let l = chaves(&s);
        assert_eq!((l.len(), &l[..4]), (12, &["a", "b", "c", "w0"].map(String::from)[..]), "os da barra primeiro, sem repetir");
        // Cheio, o novo toma o lugar do último: quem pediu para fixar tem de ver o resultado.
        s.fixar_no_menu(&e("novo"), true);
        let l2 = chaves(&s);
        assert_eq!((l2.len(), &l2[..11], l2[11].as_str()), (12, &l[..11], "novo"));
        s.fixar_no_menu(&e("novo"), true);
        assert_eq!(chaves(&s), l2, "fixar de novo não muda nada");
        s.fixar_no_menu(&e("a"), false);
        assert!(!s.no_menu("a") && s.no_menu("novo") && chaves(&s).len() == 11);
        assert!(matches!(s.acoes.last(), Some(Acao::Guardar("FixadosMenu", _))));
        // Tirar todos é uma escolha: não volta ao que o Windows tem.
        s.por_no_menu(vec![]);
        assert!(s.do_menu().is_empty());
    }
    #[test]
    fn o_escolhido_segue_o_item() {
        let mut s = novo();
        s.por_janelas((1..=5).map(|i| j(i, "a", i as usize)).collect(), 1);
        s.abrir_lancador(Modo::Janelas);
        let qual = |s: &Estado| s.iniciar.itens.get(s.iniciar.escolhido).map(|i| i.chave());
        s.iniciar.escolhido = 3;
        let antes = qual(&s);
        let sem = |s: &mut Estado, h: isize| {
            let l = s.janelas.iter().filter(|x| x.h != h).cloned().collect();
            s.por_janelas(l, 0);
            s.juntar_busca();
        };
        // Some um de antes: o escolhido anda com a lista.
        let crate::telas::busca::Item::Janela(primeira, _) = s.iniciar.itens[0].clone() else { panic!() };
        sem(&mut s, primeira.h);
        assert_eq!((qual(&s), s.iniciar.escolhido), (antes, 2));
        // Some o próprio, e depois todos: nunca aponta para fora.
        while !s.janelas.is_empty() {
            let crate::telas::busca::Item::Janela(x, _) = s.iniciar.itens[s.iniciar.escolhido].clone() else { panic!() };
            sem(&mut s, x.h);
            assert!(s.iniciar.escolhido < s.iniciar.itens.len().max(1));
        }
        assert_eq!(s.iniciar.escolhido, 0);
    }
    /// Cada ícone à vista está em um lugar só: na barra ou atrás da seta.
    #[test]
    fn nenhum_icone_da_bandeja_se_perde() {
        let mut s = Estado::novo(false, true);
        crate::amostra::por(&mut s);
        let chaves: Vec<String> = s.bandeja.icones.iter().map(|i| i.chave.clone()).collect();
        for (n, c) in chaves.iter().enumerate() {
            for sim in [true, false, true] {
                s.por_na_barra(c, sim);
                let (a, b) = s.icones_da_bandeja();
                let mut todos = [a.clone(), b].concat();
                todos.sort_unstable();
                let vistos: Vec<usize> = (0..s.bandeja.icones.len()).filter(|i| !s.bandeja.icones[*i].oculto && s.bandeja.icones[*i].imagem.is_some()).collect();
                assert_eq!(todos, vistos);
                if vistos.contains(&n) {
                    assert_eq!(a.contains(&n), sim, "{c}");
                }
            }
        }
    }
}
