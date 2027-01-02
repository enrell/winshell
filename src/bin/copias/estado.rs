//! O que o programa do histórico sabe e o que o painel lembra enquanto está aberto.
use crate::servico::{self, Chegou, Jeito, Linha as Item, Pedido, Servico, Situacao};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicIsize, Ordering::Relaxed},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::Instant,
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
use winshell::{
    copias::{cofre, permissoes::Regra},
    oficina::Linha,
    procura::contem,
    programas,
    tempo::{self, Data, Momento},
    ui::{Campo, Imagem, Pixels},
};

/// O que chega das outras linhas de execução.
pub enum Novidade {
    Copias(Chegou),
    /// `None`: o programa não tem ícone.
    Icone(String, Option<Pixels>),
    Nome(String, String),
}
/// Mensagem que acorda a janela central.
pub const CHEGOU: u32 = WM_APP + 40;
#[derive(Clone)]
pub struct Correio {
    tx: Sender<Novidade>,
    h: Arc<AtomicIsize>,
}
impl Correio {
    pub fn entregar_em(&self, h: HWND) {
        self.h.store(h.0 as isize, Relaxed);
        self.tocar();
    }
    /// `unsafe` aqui: só põe uma mensagem na fila; sem janela (nos testes) as novidades esperam no canal.
    fn tocar(&self) {
        let h = self.h.load(Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as _)), CHEGOU, WPARAM(0), LPARAM(0));
            }
        }
    }
    pub fn mandar(&self, n: Novidade) {
        if self.tx.send(n).is_ok() {
            self.tocar();
        }
    }
}

/// O que mexe no Windows ou no histórico. Acontece depois do quadro, com o estado livre.
#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Pedir(Pedido),
    /// O teclado volta para a janela em que você estava.
    Devolver,
    Abrir(String),
}
impl Acao {
    /// O que o teste com roteiro escreve no lugar de fazer.
    pub fn nome(&self) -> &'static str {
        match self {
            Acao::Pedir(Pedido::Usar { so_texto: true, .. }) => "usar só o texto",
            Acao::Pedir(Pedido::Usar { .. }) => "usar cópia",
            Acao::Pedir(Pedido::Apagar(_)) => "apagar cópia",
            Acao::Pedir(Pedido::Programa(..)) => "permissão de leitura",
            Acao::Pedir(Pedido::Assumir) => "assumir o histórico",
            Acao::Pedir(Pedido::Recomecar) => "começar outro histórico",
            Acao::Pedir(_) => "pedido ao histórico",
            Acao::Devolver => "devolver o teclado",
            Acao::Abrir(_) => "abrir",
        }
    }
}
pub enum Icone {
    Esperando,
    Nenhum,
    Pronto(Imagem),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Filtro {
    #[default]
    Tudo,
    Textos,
    Links,
    Imagens,
}
impl Filtro {
    fn serve(self, j: Jeito) -> bool {
        match self {
            Filtro::Tudo => true,
            Filtro::Textos => matches!(j, Jeito::Texto | Jeito::Cor(_)),
            Filtro::Links => j == Jeito::Link,
            Filtro::Imagens => j == Jeito::Imagem,
        }
    }
}
/// A imagem do item escolhido.
#[derive(Default)]
pub enum Previa {
    #[default]
    Esperando,
    Pronta(Imagem),
    Danificada,
}
pub struct Estado {
    pub agora: f64,
    inicio: Instant,
    /// Dados de exemplo: nada é lido do PC.
    pub amostra: bool,
    pub escala: f32,
    pub correio: Correio,
    chegada: Receiver<Novidade>,
    oficina: Linha,
    pub acoes: Vec<Acao>,
    /// A janela precisa nascer, sumir ou se redesenhar.
    pub mudou: bool,
    pub aberto: bool,
    pub fechando: bool,
    pub icones: HashMap<String, Icone>,
    nomes: HashMap<String, String>,

    pub servico: Option<Servico>,
    pub situacao: Situacao,
    pub itens: Vec<Arc<Item>>,
    /// Quantas chegaram desde que o programa abriu.
    pub novas: u32,
    pub perdidos: usize,
    /// Falta uma parte do histórico, que outro programa segura agora.
    pub presos: bool,
    pub programas: Vec<(String, Regra)>,
    /// Quem tentou ler sozinho desde que o programa abriu, e quantas vezes.
    pub tentaram: HashMap<String, u32>,
    pub sem_nome: u32,
    pub guarda: bool,
    /// O que não deu certo, e desde quando está à vista: com o painel fechado, espera você abrir.
    pub falha: Option<(String, Option<f64>)>,
    /// Está na área de transferência, à espera de colar.
    pub colar: bool,
    pub pronto: bool,
    /// Pedida e ainda sem resposta.
    pub usando: bool,

    // O painel
    pub campo: Campo,
    pub focou: bool,
    pub filtro: Filtro,
    pub achados: Vec<Arc<Item>>,
    pub escolhido: usize,
    pub vendo_programas: bool,
    pub previa: Option<(u64, Previa)>,
    pub minis: HashMap<u64, Option<Imagem>>,
    /// Primeiro toque em Apagar: o item e quando.
    pub apagar: Option<(u64, f64)>,
    pub codigo: Option<String>,
    /// O histórico não abre, e você disse que não tem o código.
    pub sem_codigo: bool,
}
impl Estado {
    pub fn novo(amostra: bool) -> Estado {
        let (tx, chegada) = channel();
        Estado {
            agora: 0.0,
            inicio: Instant::now(),
            amostra,
            escala: 1.0,
            correio: Correio { tx, h: Default::default() },
            chegada,
            oficina: Linha::nova("leitura", true),
            acoes: vec![],
            mudou: false,
            aberto: false,
            fechando: false,
            icones: HashMap::new(),
            nomes: HashMap::new(),
            servico: None,
            situacao: Situacao::Ligando,
            itens: vec![],
            novas: 0,
            perdidos: 0,
            presos: false,
            programas: vec![],
            tentaram: HashMap::new(),
            sem_nome: 0,
            guarda: true,
            falha: None,
            colar: false,
            pronto: false,
            usando: false,
            campo: Campo::default(),
            focou: false,
            filtro: Filtro::Tudo,
            achados: vec![],
            escolhido: 0,
            vendo_programas: false,
            previa: None,
            minis: HashMap::new(),
            apagar: None,
            codigo: None,
            sem_codigo: false,
        }
    }
    pub fn passou(&self) -> f64 {
        self.inicio.elapsed().as_secs_f64()
    }
    pub fn agir(&mut self, a: Acao) {
        self.acoes.push(a);
    }
    /// Começa a guardar o que você copia.
    pub fn ligar(&mut self) {
        self.guarda = servico::guarda();
        let c = self.correio.clone();
        self.servico = Some(servico::ligar(move |x| c.mandar(Novidade::Copias(x))));
    }
    /// Lê o que chegou das outras linhas. `true` se algo à vista mudou.
    pub fn receber(&mut self) -> bool {
        let mut mudou = false;
        while let Ok(n) = self.chegada.try_recv() {
            mudou |= match n {
                Novidade::Copias(c) => self.chegou(c),
                Novidade::Icone(alvo, px) => {
                    self.icones.insert(alvo, px.and_then(|p| p.para_tela().ok()).map_or(Icone::Nenhum, Icone::Pronto));
                    self.aberto
                }
                Novidade::Nome(chave, nome) => {
                    self.nomes.insert(chave, nome);
                    self.aberto
                }
            };
        }
        mudou
    }
    pub fn pedir_icone(&mut self, alvo: &str) {
        if self.amostra {
            self.icones.insert(alvo.into(), Icone::Nenhum);
            return;
        }
        self.icones.insert(alvo.into(), Icone::Esperando);
        let (c, a, lado) = (self.correio.clone(), alvo.to_string(), (38.0 * self.escala).round() as i32);
        self.oficina.fazer(move || c.mandar(Novidade::Icone(a.clone(), programas::imagem(&a, lado))));
    }
    /// A placa de vídeo reiniciou: as imagens de antes não servem mais e são pedidas de novo.
    pub fn sem_imagens(&mut self) {
        self.icones.clear();
        self.previa = None;
        self.minis.clear();
    }
    /// O ícone ou o atalho: abre, ou fecha se já estiver aberto.
    pub fn alternar(&mut self) {
        if self.aberto && !self.fechando {
            self.fechar();
            self.agir(Acao::Devolver);
        } else {
            self.abrir();
        }
    }
    /// Começa a sair; a janela some no fim do movimento.
    pub fn fechar(&mut self) {
        if self.aberto && !self.fechando {
            self.fechando = true;
            self.mudou = true;
        }
    }
    pub fn atual(&self) -> Option<Arc<Item>> {
        self.achados.get(self.escolhido).cloned()
    }
    pub fn barradas(&self) -> u32 {
        self.tentaram.values().sum::<u32>() + self.sem_nome
    }
}
impl Estado {
    /// Pedidos de leitura, feitos no meio do quadro. O que muda algo vai por `Acao::Pedir`.
    pub fn ler(&mut self, p: Pedido) {
        if let Some(s) = &self.servico {
            s.pedir(p);
        } else {
            #[cfg(debug_assertions)]
            crate::amostra::responde(self, &p);
        }
    }
    pub fn pedir(&mut self, p: Pedido) {
        #[cfg(debug_assertions)]
        if self.amostra {
            crate::amostra::responde(self, &p);
        }
        self.agir(Acao::Pedir(p));
    }
    /// Põe o escolhido na área de transferência e, se pedido, cola onde você estava.
    pub fn usar(&mut self, so_texto: bool, colar: bool) {
        let Some(i) = self.atual() else { return };
        self.colar = colar;
        self.pronto = false;
        self.usando = !self.amostra;
        self.pedir(Pedido::Usar { id: i.id, so_texto });
        self.fechar();
        self.agir(Acao::Devolver);
    }
    /// Devolve se algo à vista mudou.
    pub fn chegou(&mut self, c: Chegou) -> bool {
        let aberto = self.aberto;
        let s = &mut *self;
        match c {
            Chegou::Situacao(x) => {
                (s.focou, s.sem_codigo) = (false, false);
                // Um código com uma letra trocada se conserta; não se digita tudo de novo.
                if x != (Situacao::PrecisaCodigo { errado: true }) {
                    s.campo.por("");
                }
                s.situacao = x;
            }
            Chegou::Todas { itens, perdidos, presos } => {
                (s.itens, s.perdidos, s.presos) = (itens, perdidos, presos);
                self.filtrar();
            }
            Chegou::Nova(l) => {
                s.itens.insert(0, l);
                s.novas = s.novas.wrapping_add(1);
                s.falha = None;
                if aberto {
                    self.filtrar();
                }
            }
            Chegou::Apagada(id) => {
                s.itens.retain(|i| i.id != id);
                s.minis.remove(&id);
                // Apagar o escolhido deixa a escolha no seguinte, para apagar vários em sequência.
                let (lugar, era) = (s.escolhido, s.atual().is_some_and(|i| i.id == id));
                self.filtrar();
                if era {
                    self.escolhido = lugar.min(self.achados.len().saturating_sub(1));
                }
            }
            Chegou::Programas(l) => s.programas = l,
            Chegou::Barrado(q) => {
                match q {
                    Some(e) => *s.tentaram.entry(e).or_default() += 1,
                    None => s.sem_nome += 1,
                }
                return aberto;
            }
            Chegou::Imagem { id, grande, px } => {
                let i = px.and_then(|p| p.para_tela().ok());
                if !grande {
                    s.minis.insert(id, i);
                } else if s.previa.as_ref().is_some_and(|p| p.0 == id) {
                    s.previa = Some((id, i.map_or(Previa::Danificada, Previa::Pronta)));
                }
                return aberto;
            }
            // Se ainda estiver à vista, o próximo desenho pede de novo.
            Chegou::Largada(id) => {
                s.minis.remove(&id);
                return aberto;
            }
            Chegou::Pronto => {
                s.pronto = true;
                s.usando = false;
                return false;
            }
            Chegou::Falhou(t) => {
                s.colar = false;
                // Você escolheu e o painel já saiu: ele volta para contar que não deu.
                if std::mem::take(&mut s.usando) {
                    self.abrir();
                }
                self.falha = Some((t, None));
            }
            // Nada a ver com o que você escolheu: se algo espera para ser colado, continua esperando.
            Chegou::Perdida(t) => s.falha = Some((t, None)),
            Chegou::Codigo(c) => {
                // O painel pode ter fechado nesse meio-tempo: o código não fica guardado à toa.
                s.codigo = Some(c).filter(|_| aberto);
            }
        }
        true
    }
    /// O texto, o filtro ou a lista mudaram. A escolha continua no mesmo item, se ele ainda estiver à vista.
    pub fn filtrar(&mut self) {
        let s = &mut *self;
        let alvo: Vec<String> = programas::simples(s.campo.texto()).split_whitespace().map(str::to_string).collect();
        let antes = s.atual().map(|i| i.id).filter(|_| s.escolhido > 0);
        let serve = |i: &&Arc<Item>| {
            let texto = if i.jeito == Jeito::Imagem { &i.titulo } else { &i.meta.resumo };
            s.filtro.serve(i.jeito) && alvo.iter().all(|a| contem(texto, a) || contem(winshell::copias::permissoes::nome(&i.meta.origem), a))
        };
        s.achados = s.itens.iter().filter(serve).cloned().collect();
        s.escolhido = antes.and_then(|a| s.achados.iter().position(|i| i.id == a)).unwrap_or(0);
        s.apagar = None;
    }
    pub fn abrir(&mut self) {
        self.soltar();
        (self.aberto, self.fechando, self.mudou) = (true, false, true);
        let s = &mut *self;
        s.campo.por("");
        (s.focou, s.filtro, s.escolhido, s.vendo_programas) = (false, Filtro::Tudo, 0, false);
        s.pronto = false;
        s.colar = false;
        self.filtrar();
        self.ler_nomes();
    }
    /// Pergunta ao Windows o nome dos programas à vista que ainda não se conhecem.
    fn ler_nomes(&mut self) {
        if self.amostra {
            return;
        }
        let s = &*self;
        let exes = s.itens.iter().take(80).map(|i| &i.meta.origem).chain(s.programas.iter().map(|p| &p.0)).chain(s.tentaram.keys());
        let mut l: Vec<String> = exes.filter(|e| !e.is_empty()).map(|e| e.to_lowercase()).filter(|e| !self.nomes.contains_key(e)).collect();
        l.sort();
        l.dedup();
        let c = self.correio.clone();
        self.oficina.fazer(move || {
            for chave in l {
                if let Some(nome) = programas::descricao(&chave) {
                    c.mandar(Novidade::Nome(chave, nome));
                }
            }
        });
    }
    /// Solta as imagens e o código: o painel aberto é que precisa deles.
    pub fn soltar(&mut self) {
        self.mudou |= self.aberto;
        (self.aberto, self.fechando) = (false, false);
        let s = &mut *self;
        s.campo.por("");
        s.previa = None;
        s.minis.clear();
        s.achados = vec![];
        s.codigo = None;
        s.sem_codigo = false;
        // Só sai o aviso que você já viu.
        s.falha.take_if(|f| f.1.is_some());
    }
    /// O aviso do que não deu certo, por 8 segundos a partir de quando aparece, e quanto falta para ele sair.
    pub fn avisar_falha(&mut self) -> Option<(String, f64)> {
        let agora = self.agora;
        let (m, vista) = self.falha.as_mut()?;
        let falta = 8.0 - (agora - *vista.get_or_insert(agora));
        if falta > 0.0 {
            return Some((m.clone(), falta));
        }
        self.falha = None;
        None
    }
    /// O nome de um executável: o que o fabricante deu; sem ele, o do arquivo.
    pub fn nome_do_programa(&self, exe: &str) -> String {
        if exe.is_empty() {
            return t!("Unidentified program").into();
        }
        let k = exe.to_lowercase();
        if let Some(n) = self.nomes.get(&k).filter(|n| !n.is_empty()) {
            return n.clone();
        }
        let a = winshell::copias::permissoes::nome(exe);
        let a = a.strip_suffix(".exe").or_else(|| a.strip_suffix(".EXE")).unwrap_or(a);
        let mut c = a.chars();
        c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
    }
}

/// `Agora`, `Há 5 min`, `Hoje, 14:03`, `Ontem, 14:03` ou `20 dez.`.
pub fn ha_quanto(quando: u64) -> String {
    let agora = cofre::agora();
    let m = |ms: u64| tempo::de_filetime(ms * 10_000 + 116_444_736_000_000_000);
    let (Some(q), Some(h)) = (m(quando), m(agora)) else { return String::new() };
    escrever((agora as i64 - quando as i64).div_euclid(60_000), q, h.data)
}
/// Negativo: veio depois de agora, porque o relógio do PC andou para trás. Até um minuto é só acerto de relógio; mais que isso, diz a data.
fn escrever(minutos: i64, q: Momento, hoje: Data) -> String {
    match minutos {
        -1 | 0 => t!("Just now").into(),
        n @ 1..60 => tf!("{n} min ago", n),
        _ if hoje.dias() - q.data.dias() == 1 => tf!("Yesterday, {}:{}"; format_args!("{:02}", q.hora), format_args!("{:02}", q.min)),
        _ => tempo::relativo(q, hoje),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn busca_sem_acento() {
        for (t, a, sim) in [
            ("Orçamento de AÇÃO", "acao", true),
            ("Orçamento", "orcamento", true),
            ("aab", "ab", true),
            ("abc", "", true),
            ("", "a", false),
            ("abc", "abcd", false),
            ("ab ac", "b a", true),
        ] {
            assert_eq!(contem(t, a), sim, "{t} {a}");
        }
    }
    #[test]
    fn quando() {
        let d = |dia| Data { ano: 2026, mes: 12, dia };
        let m = Momento { data: d(24), hora: 14, min: 3 };
        assert_eq!(escrever(0, m, d(24)), "Agora");
        assert_eq!(escrever(59, m, d(25)), "Há 59 min");
        assert_eq!(escrever(60, m, d(24)), "Hoje, 14:03");
        assert_eq!(escrever(600, m, d(25)), "Ontem, 14:03");
        assert_eq!(escrever(9000, m, d(31)), "24 dez.");
        // O relógio do PC andou para trás.
        assert_eq!([-1, -90].map(|n| escrever(n, m, d(24))), ["Agora", "Hoje, 14:03"]);
        assert_eq!(escrever(-9000, m, d(18)), "24 dez.");
        assert_eq!(escrever(-9000, Momento { data: Data { ano: 2031, ..d(24) }, ..m }, d(18)), "24 dez. 2031");
    }
    /// O idioma é do processo todo: em inglês, este teste roda em um só dele.
    #[cfg(debug_assertions)]
    #[test]
    fn ontem_em_ingles() {
        use std::os::windows::process::CommandExt;
        if std::env::var("WINSHELL_LANG").is_ok_and(|l| l == "en") {
            let d = |dia| Data { ano: 2026, mes: 12, dia };
            let l = [(0, 24), (60, 24), (600, 25), (9000, 31)].map(|(n, dia)| escrever(n, Momento { data: d(24), hora: 14, min: 3 }, d(dia)));
            return assert_eq!(l, ["Just now", "Today, 14:03", "Yesterday, 14:03", "Dec 24"]);
        }
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        // CREATE_NO_WINDOW
        c.args(["--exact", "estado::testes::ontem_em_ingles"]).env("WINSHELL_LANG", "en").creation_flags(0x0800_0000);
        let r = c.output().unwrap();
        let t = String::from_utf8_lossy(&r.stdout);
        assert!(r.status.success() && t.contains("1 passed"), "{t}");
    }
    #[cfg(debug_assertions)]
    #[test]
    fn uma_copia_perdida_nao_cancela_a_escolha() {
        let mut e = Estado::novo(true);
        crate::amostra::por(&mut e);
        for (c, continua) in [(Chegou::Perdida("x".into()), true), (Chegou::Falhou("x".into()), false)] {
            e.abrir();
            e.usar(false, true);
            e.soltar();
            e.usando = true;
            e.chegou(c);
            assert_eq!((e.colar, e.usando, e.aberto), (continua, continua, !continua));
            assert!(e.falha.is_some());
        }
    }
    #[cfg(debug_assertions)]
    #[test]
    fn filtro_e_escolha() {
        let mut e = Estado::novo(true);
        crate::amostra::por(&mut e);
        e.abrir();
        let n = e.achados.len();
        assert!(n >= 6 && n == e.itens.len());
        e.escolhido = 1;
        let id = e.atual().unwrap().id;
        // Uma cópia nova não tira a escolha do lugar.
        let nova = Arc::new(Item::nova(999, e.itens[0].meta.clone()));
        e.chegou(Chegou::Nova(nova));
        assert_eq!((e.escolhido, e.atual().unwrap().id), (2, id));
        e.chegou(Chegou::Apagada(id));
        assert!(e.achados.iter().all(|i| i.id != id));
        assert_eq!(e.escolhido, 2, "a escolha passa para o seguinte");
        e.filtro = Filtro::Imagens;
        e.filtrar();
        assert!(!e.achados.is_empty() && e.achados.iter().all(|i| i.jeito == Jeito::Imagem));
        e.filtro = Filtro::Tudo;
        e.campo.por("qqqq");
        e.filtrar();
        assert!(e.atual().is_none());
        e.usar(false, true);
        assert!(e.acoes.iter().all(|a| !matches!(a, Acao::Pedir(_))), "nada escolhido, nada a colar");
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    use winshell::{copias::item::Copia, ui::medidas::*};
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_historico() {
        let mut e = Estado::novo(true);
        let l = nomes(5000);
        e.itens = l
            .iter()
            .enumerate()
            .map(|(i, n)| Arc::new(Item::nova(i as u64, Arc::new(Copia::de_texto(&format!("{n}\n{}", l[(i * 7) % 5000].repeat(6))).meta(r"C:\x\app.exe", i as u64).unwrap()))))
            .collect();
        cronometrar("Clipboard: search 5,000 copies, four letters typed", || {
            for q in ["o", "or", "orc", "orca"] {
                e.campo.por(q);
                e.filtrar();
            }
            e.achados.len()
        });
    }
}
