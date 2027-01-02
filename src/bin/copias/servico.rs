//! O histórico do que você copia, em linha própria: ela é a dona do cofre, ouve o porteiro e responde à tela por `avisar`. Ler e
//! gravar no disco só acontecem aqui.
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    core::*,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};
use winshell::{
    copias::{
        cofre::{agora, Cofre, Erro},
        item::{self, Copia, Meta, Tipo},
        pasta,
        permissoes::{chave, Permissoes, Regra},
        porteiro::{self, Evento, Perda},
    },
    tela::Preferencias,
    ui::Pixels,
};

const PROGRAMAS: &str = "programas.clip";

/// O que a cópia parece ser: decide a cor, a prévia e o filtro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Jeito {
    Texto,
    Link,
    Cor(u32),
    Imagem,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub id: u64,
    pub meta: Arc<Meta>,
    pub jeito: Jeito,
    pub titulo: String,
}
impl Linha {
    pub fn nova(id: u64, meta: Arc<Meta>) -> Linha {
        let (jeito, titulo) = if meta.tipo == Tipo::Imagem {
            (Jeito::Imagem, tf!("Image {} × {}"; meta.largura, meta.altura))
        } else {
            let t = meta.resumo.trim();
            let primeira = t.lines().next().unwrap_or("").trim().chars().take(160).collect::<String>();
            (jeito(t), if primeira.is_empty() { t!("Only spaces").into() } else { primeira })
        };
        Linha { id, meta, jeito, titulo }
    }
}
fn jeito(t: &str) -> Jeito {
    if let Some(h) = t.strip_prefix('#').filter(|h| matches!(h.len(), 3 | 6) && h.bytes().all(|b| b.is_ascii_hexdigit())) {
        let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
        return u32::from_str_radix(&h, 16).map_or(Jeito::Texto, Jeito::Cor);
    }
    let link = ["https://", "http://"].iter().any(|p| t.len() > p.len() && t.get(..p.len()).is_some_and(|i| i.eq_ignore_ascii_case(p)));
    if link && t.len() < 4096 && !t.contains(|c: char| c.is_whitespace() || c.is_control()) {
        Jeito::Link
    } else {
        Jeito::Texto
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Situacao {
    #[default]
    Ligando,
    Pronta,
    /// O guarda-clip, ou uma versão antiga da barra, está com o histórico aberto.
    EmUso,
    /// A chave não abre mais: só com o código de recuperação.
    PrecisaCodigo {
        errado: bool,
    },
    Parada(String),
}
/// O que chega à tela.
pub enum Chegou {
    Situacao(Situacao),
    /// Da mais nova para a mais antiga.
    Todas {
        itens: Vec<Arc<Linha>>,
        perdidos: usize,
        /// Falta uma parte, que outro programa segura agora.
        presos: bool,
    },
    Nova(Arc<Linha>),
    Apagada(u64),
    Programas(Vec<(String, Regra)>),
    Barrado(Option<String>),
    /// `None`: danificada.
    Imagem {
        id: u64,
        grande: bool,
        px: Option<Pixels>,
    },
    /// A miniatura perdeu a vez para outras mais novas: se ainda estiver à vista, peça de novo.
    Largada(u64),
    /// O que você escolheu já pode ser colado.
    Pronto,
    /// O que você pediu não deu certo.
    Falhou(String),
    /// Uma cópia não foi guardada.
    Perdida(String),
    Codigo(String),
}
/// O que a tela pede.
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Usar {
        id: u64,
        so_texto: bool,
    },
    Imagem {
        id: u64,
        grande: bool,
        l: u32,
        a: u32,
    },
    Apagar(u64),
    Programa(String, Regra),
    Codigo,
    Recuperar(String),
    Guardar(bool),
    /// Encerra o guarda-clip e assume o histórico dele. Em um histórico que não abriu, tenta de novo.
    Assumir,
    /// Sem o código: guarda o histórico que não abre ao lado, com outro nome, e começa um vazio.
    Recomecar,
}
enum Entra {
    Porteiro(Evento),
    Tela(Pedido),
}
#[derive(Clone)]
pub struct Servico {
    tx: Sender<Entra>,
}
impl Servico {
    pub fn pedir(&self, p: Pedido) {
        let _ = self.tx.send(Entra::Tela(p));
    }
}
/// Mais miniaturas do que isto não cabem à vista: as mais velhas já passaram.
const MINIS: usize = 16;
/// O que espera a vez. Tudo segue a ordem de chegada, menos as imagens, que ficam por último: cada uma é lida do disco inteira, e quem cola não
/// pode esperar por elas.
#[derive(Default)]
struct Fila {
    vez: VecDeque<Entra>,
    /// Só a última: quem passa rápido pela lista deixa as outras para trás.
    previa: Option<Pedido>,
    minis: Vec<(u64, Pedido)>,
}
impl Fila {
    /// Devolve a miniatura que perdeu a vez.
    fn entra(&mut self, x: Entra) -> Option<u64> {
        match x {
            Entra::Tela(p @ Pedido::Imagem { grande: true, .. }) => self.previa = Some(p),
            Entra::Tela(p @ Pedido::Imagem { id, .. }) => {
                self.minis.push((id, p));
                return (self.minis.len() > MINIS).then(|| self.minis.remove(0).0);
            }
            x => {
                // Escolher fecha o painel: ninguém mais vai ver as imagens.
                if matches!(x, Entra::Tela(Pedido::Usar { .. })) {
                    (self.previa, self.minis) = (None, vec![]);
                }
                self.vez.push_back(x);
            }
        }
        None
    }
    fn proxima(&mut self) -> Option<Entra> {
        self.vez.pop_front().or_else(|| self.previa.take().or_else(|| self.minis.pop().map(|m| m.1)).map(Entra::Tela))
    }
}
pub fn guarda() -> bool {
    Preferencias::abrir("Copias").and_then(|p| p.numero("Guardar")) != Some(0)
}
/// Um programa que lê cada cópia para levá-la a outro PC, escolhido em `Copias\Sincronizador` (o caminho do executável).
fn sincronizador() -> Option<String> {
    Preferencias::abrir("Copias")?.texto("Sincronizador").filter(|c| !c.is_empty())
}
fn sincroniza(exe: &str) -> bool {
    sincronizador().is_some_and(|c| chave(&c) == chave(exe))
}
/// A regra de quem você deixa ler.
pub fn liberar(exe: &str) -> Regra {
    if sincroniza(exe) {
        Regra::Monitor
    } else {
        Regra::Permitido
    }
}

/// Põe um item na área de transferência.
type Por = Box<dyn Fn(Copia)>;
/// O que o serviço usa do PC. Nos testes: uma pasta temporária, um porteiro de mentira e esperas curtas.
struct Fora {
    pasta: PathBuf,
    /// `None`: o Windows não deixou.
    porteiro: Box<dyn Fn(Arc<Mutex<Permissoes>>, Box<dyn Fn(Evento) + Send>) -> Option<Por> + Send>,
    /// De quanto em quanto tempo se tenta abrir de novo o que não abriu.
    abrir: Duration,
    /// E os arquivos que outro programa segura.
    reler: Duration,
}
/// Começa a guardar. Chame uma vez só: o porteiro fica com a área de transferência até o programa acabar.
pub fn ligar(avisar: impl Fn(Chegou) + Send + 'static) -> Servico {
    let porteiro = Box::new(|p, avisar| porteiro::iniciar(p, avisar).map(|c| Box::new(move |x| c.por(x)) as Por));
    ligar_com(Fora { pasta: pasta(), porteiro, abrir: Duration::from_secs(4), reler: Duration::from_secs(20) }, avisar)
}
fn ligar_com(fora: Fora, avisar: impl Fn(Chegou) + Send + 'static) -> Servico {
    let (tx, rx) = channel();
    let eu = Some(tx.clone());
    let _ = std::thread::Builder::new().name("copias".into()).spawn(move || Loja { fora, avisar: Box::new(avisar), rx, eu, codigo: None }.viver());
    Servico { tx }
}
struct Loja {
    fora: Fora,
    avisar: Box<dyn Fn(Chegou) + Send>,
    rx: Receiver<Entra>,
    /// O caminho de volta, para o porteiro. Ele fica com o único depois de abrir.
    eu: Option<Sender<Entra>>,
    codigo: Option<String>,
}
impl Loja {
    fn diz(&self, x: Chegou) {
        (self.avisar)(x);
    }
    fn viver(mut self) {
        let mut dita = Situacao::Ligando;
        loop {
            let r = match self.codigo.take() {
                Some(c) => Cofre::recuperar(&self.fora.pasta, &c),
                None => Cofre::abrir(&self.fora.pasta),
            };
            let s = match r {
                Ok(c) => {
                    if self.atender(c) {
                        return;
                    }
                    Situacao::Parada(t!("Windows didn't open the clipboard.").into())
                }
                Err(Erro::EmUso) => Situacao::EmUso,
                Err(Erro::PrecisaRecuperar) => Situacao::PrecisaCodigo { errado: false },
                Err(Erro::CodigoErrado) => Situacao::PrecisaCodigo { errado: true },
                Err(Erro::Disco(e)) => Situacao::Parada(e.to_string()),
            };
            if s != dita {
                dita = s;
                self.diz(Chegou::Situacao(dita.clone()));
            }
            if !self.esperar(&dita) {
                return;
            }
        }
    }
    /// Até valer a pena tentar abrir de novo. `false`: o programa acabou.
    fn esperar(&mut self, s: &Situacao) -> bool {
        loop {
            // Uma chave que não abre continua não abrindo; o resto pode se resolver sozinho.
            let sem_chave = matches!(s, Situacao::PrecisaCodigo { .. });
            let r = if sem_chave { self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { self.rx.recv_timeout(self.fora.abrir) };
            match r {
                Ok(Entra::Tela(Pedido::Recuperar(c))) => {
                    self.codigo = Some(c);
                    return true;
                }
                Ok(Entra::Tela(Pedido::Assumir)) => {
                    if *s == Situacao::EmUso {
                        encerrar_antigo();
                    }
                    return true;
                }
                Ok(Entra::Tela(Pedido::Recomecar)) if sem_chave => match Cofre::aposentar(&self.fora.pasta) {
                    Ok(_) => return true,
                    Err(e) => {
                        let e = if let Erro::Disco(e) = e { e.to_string() } else { t!("another program is using it").into() };
                        self.diz(Chegou::Falhou(tf!("Couldn't start a new history: {e}", e)));
                    }
                },
                Err(RecvTimeoutError::Timeout) => return true,
                Err(RecvTimeoutError::Disconnected) => return false,
                Ok(_) => {}
            }
        }
    }
    fn todas(&self, c: &Cofre) {
        let itens = c.entradas.iter().rev().map(|e| Arc::new(Linha::nova(e.id, e.meta.clone()))).collect();
        self.diz(Chegou::Todas { itens, perdidos: c.bytes_perdidos, presos: !c.presos.is_empty() });
    }
    /// Trabalha até o programa acabar. `false`: nem começou, porque o porteiro não abriu.
    fn atender(&mut self, mut cofre: Cofre) -> bool {
        let mut p = cofre.ler_extra(PROGRAMAS).map(|b| Permissoes::desempacotar(&b)).unwrap_or_default();
        // Na primeira vez, a sincronização escolhida já entra liberada.
        if let Some(s) = sincronizador().filter(|s| p.regra(s).is_none() && std::path::Path::new(s).is_file()) {
            p.definir(&s, Regra::Monitor);
            let _ = cofre.gravar_extra(PROGRAMAS, &p.empacotar());
        }
        let programas = p.lista();
        let p = Arc::new(Mutex::new(p));
        let eu = self.eu.clone();
        let avisar = Box::new(move |e| {
            if let Some(t) = &eu {
                let _ = t.send(Entra::Porteiro(e));
            }
        });
        let Some(porta) = (self.fora.porteiro)(p.clone(), avisar) else { return false };
        self.eu = None;
        self.diz(Chegou::Programas(programas));
        self.todas(&cofre);
        self.diz(Chegou::Situacao(Situacao::Pronta));
        let (mut guarda, mut fila) = (guarda(), Fila::default());
        loop {
            // Tudo o que já chegou entra na fila antes de se escolher o próximo.
            while let Ok(x) = self.rx.try_recv() {
                if let Some(id) = fila.entra(x) {
                    self.diz(Chegou::Largada(id));
                }
            }
            let Some(x) = fila.proxima() else {
                let r = if cofre.presos.is_empty() { self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { self.rx.recv_timeout(self.fora.reler) };
                match r {
                    Ok(x) => {
                        fila.entra(x);
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if cofre.reler() {
                            self.todas(&cofre);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return true,
                }
                continue;
            };
            match x {
                Entra::Porteiro(Evento::Pronto) => self.diz(Chegou::Pronto),
                Entra::Porteiro(Evento::NaoEntrou) => self.diz(Chegou::Falhou(t!("Another program is using the clipboard. Try again.").into())),
                Entra::Porteiro(Evento::Barrado(q)) => self.diz(Chegou::Barrado(q)),
                Entra::Porteiro(Evento::Perdida(p)) => {
                    if guarda {
                        self.diz(Chegou::Perdida(match p {
                            Perda::Ocupada => t!("The last copy wasn't saved: another program kept the clipboard busy.").into(),
                            Perda::Grande => t!("The last copy wasn't saved: it's too big.").into(),
                        }));
                    }
                }
                Entra::Porteiro(Evento::Copiado { copia, origem }) => {
                    if !guarda {
                        continue;
                    }
                    match cofre.guardar(&copia, &origem, agora()) {
                        Ok(Some(_)) => {
                            if let Some(e) = cofre.entradas.last() {
                                self.diz(Chegou::Nova(Arc::new(Linha::nova(e.id, e.meta.clone()))));
                            }
                        }
                        Ok(None) => {}
                        Err(e) => self.diz(Chegou::Perdida(tf!("The last copy wasn't saved: {e}", e))),
                    }
                }
                Entra::Tela(t) => self.pedido(t, &mut cofre, &p, &porta, &mut guarda),
            }
        }
    }
    fn pedido(&self, t: Pedido, cofre: &mut Cofre, p: &Mutex<Permissoes>, porta: &Por, guarda: &mut bool) {
        match t {
            Pedido::Usar { id, so_texto } => match cofre.ler(id) {
                Some(c) => porta(if so_texto { c.sem_formato() } else { c }),
                None => self.diz(Chegou::Falhou(t!("This item is damaged and can't be pasted.").into())),
            },
            Pedido::Imagem { id, grande, l, a } => {
                let px = cofre.ler(id).and_then(|c| item::reduzir(c.pega(item::IMAGEM)?, l, a));
                self.diz(Chegou::Imagem { id, grande, px });
            }
            Pedido::Apagar(id) => match cofre.apagar(id) {
                Ok(()) => self.diz(Chegou::Apagada(id)),
                Err(e) => self.diz(Chegou::Falhou(tf!("Couldn't delete it: {e}", e))),
            },
            Pedido::Programa(exe, r) => {
                let Ok(mut p) = p.lock() else { return };
                p.definir(&exe, r);
                if let Err(e) = cofre.gravar_extra(PROGRAMAS, &p.empacotar()) {
                    self.diz(Chegou::Falhou(tf!("This choice only lasts until you exit: {e}", e)));
                }
                self.diz(Chegou::Programas(p.lista()));
            }
            Pedido::Codigo => self.diz(Chegou::Codigo(cofre.codigo_recuperacao())),
            Pedido::Guardar(sim) => {
                *guarda = sim;
                if let Some(p) = Preferencias::abrir("Copias") {
                    p.gravar_numero("Guardar", sim as u32);
                }
            }
            Pedido::Recuperar(_) | Pedido::Assumir | Pedido::Recomecar => {}
        }
    }
}
/// O guarda-clip só se esconde com o pedido comum de fechar; esta é a mensagem com que ele se encerra e solta os arquivos.
fn encerrar_antigo() {
    unsafe {
        if let Ok(h) = FindWindowW(w!("GuardaClip"), None) {
            let _ = PostMessageW(Some(h), WM_DESTROY, WPARAM(0), LPARAM(0));
            for _ in 0..40 {
                if !IsWindow(Some(h)).as_bool() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use winshell::copias::item::Copia;
    #[test]
    fn jeitos() {
        assert_eq!(jeito("#ff5a5f"), Jeito::Cor(0xff5a5f));
        assert_eq!(jeito("#F80"), Jeito::Cor(0xff8800));
        for t in ["#ff5a5", "#gggggg", "# titulo", "#", "https://", "veja https://a.b", "https://a.b c", "ação", ""] {
            assert_eq!(jeito(t), Jeito::Texto, "{t}");
        }
        assert_eq!(jeito("HTTPS://exemplo.com/a?b=c"), Jeito::Link);
    }
    #[test]
    fn a_fila() {
        let imagem = |id, grande| Entra::Tela(Pedido::Imagem { id, grande, l: 9, a: 9 });
        let usar = |id| Entra::Tela(Pedido::Usar { id, so_texto: false });
        let copia = || Entra::Porteiro(Evento::Copiado { copia: Copia::de_texto("x"), origem: String::new() });
        let nome = |x: &Entra| match x {
            Entra::Tela(Pedido::Imagem { id, grande, .. }) => format!("{}{id}", if *grande { "previa " } else { "mini " }),
            Entra::Tela(Pedido::Usar { id, .. }) => format!("usar {id}"),
            Entra::Tela(Pedido::Guardar(s)) => format!("guardar {s}"),
            Entra::Porteiro(_) => "copia".into(),
            _ => "outro".into(),
        };
        let sai = |l: Vec<Entra>| {
            let mut f = Fila::default();
            let largadas: Vec<u64> = l.into_iter().filter_map(|x| f.entra(x)).collect();
            (std::iter::from_fn(|| f.proxima()).map(|x| nome(&x)).collect::<Vec<_>>(), largadas)
        };
        // Uma cópia não espera pelas imagens, e só a última prévia interessa.
        let (l, _) = sai(vec![imagem(1, false), imagem(2, true), imagem(3, false), imagem(4, true), copia()]);
        assert_eq!(l, ["copia", "previa 4", "mini 3", "mini 1"]);
        // Escolher larga as imagens; o que se pede depois vale.
        let (l, _) = sai(vec![imagem(1, false), imagem(2, true), copia(), usar(7), imagem(3, false)]);
        assert_eq!(l, ["copia", "usar 7", "mini 3"]);
        // O que muda o histórico não troca de ordem: copiar e desligar não é desligar e copiar.
        let (l, _) = sai(vec![copia(), Entra::Tela(Pedido::Guardar(false)), copia(), Entra::Tela(Pedido::Guardar(true))]);
        assert_eq!(l, ["copia", "guardar false", "copia", "guardar true"]);
        // Passar depressa por uma lista comprida: as mais velhas são largadas, uma vez cada.
        let (l, largadas) = sai((0..100).map(|i| imagem(i, false)).collect());
        assert_eq!((l.len(), l[0].as_str(), largadas), (MINIS, "mini 99", (0..100 - MINIS as u64).collect()));
    }

    /// O serviço de verdade em uma pasta temporária, com um porteiro de mentira.
    struct Banca {
        pasta: PathBuf,
        s: Option<Servico>,
        rx: Receiver<Chegou>,
        #[allow(clippy::type_complexity)]
        porteiro: Arc<Mutex<Option<Box<dyn Fn(Evento) + Send>>>>,
        postas: Arc<Mutex<Vec<Copia>>>,
        // A escolha de guardar fica nas preferências, que são do processo todo.
        _vez: std::sync::MutexGuard<'static, ()>,
    }
    static VEZ: Mutex<()> = Mutex::new(());
    impl Banca {
        /// `antes` prepara a pasta; o porteiro não abre nas primeiras `falhas` vezes.
        fn nova(nome: &str, falhas: u32, antes: impl FnOnce(&std::path::Path)) -> Self {
            let vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
            winshell::tela::preferencias_de_teste();
            let pasta = std::env::temp_dir().join(format!("winshell-servico-{}-{nome}", std::process::id())).join("copias");
            let _ = std::fs::remove_dir_all(pasta.parent().unwrap());
            antes(&pasta);
            let (tx, rx) = channel();
            let (porteiro, postas) = (Arc::new(Mutex::new(None)), Arc::new(Mutex::new(vec![])));
            let (p, v, falhas) = (porteiro.clone(), postas.clone(), Mutex::new(falhas));
            let abrir = Box::new(move |_, avisar: Box<dyn Fn(Evento) + Send>| {
                let mut f = falhas.lock().unwrap();
                if *f > 0 {
                    *f -= 1;
                    return None;
                }
                *p.lock().unwrap() = Some(avisar);
                let v = v.clone();
                Some(Box::new(move |c| v.lock().unwrap().push(c)) as Por)
            });
            let pouco = Duration::from_millis(30);
            let s = ligar_com(Fora { pasta: pasta.clone(), porteiro: abrir, abrir: pouco, reler: pouco }, move |c| {
                let _ = tx.send(c);
            });
            Banca { pasta, s: Some(s), rx, porteiro, postas, _vez: vez }
        }
        fn pedir(&self, p: Pedido) {
            self.s.as_ref().unwrap().pedir(p);
        }
        fn copia(&self, t: &str) {
            self.porteiro.lock().unwrap().as_ref().unwrap()(Evento::Copiado { copia: Copia::de_texto(t), origem: "x.exe".into() });
        }
        /// A primeira novidade que serve. O prazo é só para um teste que falha não ficar parado.
        fn espera<T>(&self, o_que: &str, f: impl Fn(Chegou) -> Option<T>) -> T {
            loop {
                match self.rx.recv_timeout(Duration::from_secs(20)) {
                    Ok(c) => {
                        if let Some(t) = f(c) {
                            return t;
                        }
                    }
                    Err(_) => panic!("não chegou: {o_que}"),
                }
            }
        }
        fn situacao(&self) -> Situacao {
            self.espera("a situação", |c| if let Chegou::Situacao(s) = c { Some(s) } else { None })
        }
        fn guardada(&self) -> Arc<Linha> {
            self.espera("a cópia", |c| if let Chegou::Nova(l) = c { Some(l) } else { None })
        }
        fn todas(&self) -> (Vec<String>, bool) {
            self.espera("a lista", |c| if let Chegou::Todas { itens, presos, .. } = c { Some((itens.iter().map(|i| i.titulo.clone()).collect(), presos)) } else { None })
        }
        /// O que o serviço responde a um pedido que sempre tem resposta: tudo o que foi pedido antes já aconteceu.
        fn ate_aqui(&self) -> Vec<Chegou> {
            self.pedir(Pedido::Codigo);
            let mut v = vec![];
            loop {
                match self.rx.recv_timeout(Duration::from_secs(20)) {
                    Ok(Chegou::Codigo(_)) => return v,
                    Ok(c) => v.push(c),
                    Err(_) => panic!("o serviço parou"),
                }
            }
        }
    }
    impl Drop for Banca {
        fn drop(&mut self) {
            self.porteiro.lock().unwrap_or_else(|e| e.into_inner()).take();
            self.s.take();
            // Sem quem peça, a linha do serviço acaba e larga a pasta.
            for _ in 0..200 {
                if std::fs::remove_dir_all(self.pasta.parent().unwrap()).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    fn com_itens(pasta: &std::path::Path, l: &[&str]) {
        let mut c = Cofre::abrir(pasta).unwrap();
        for (i, t) in l.iter().enumerate() {
            c.guardar(&Copia::de_texto(t), "", 1_800_000_000_000 + i as u64).unwrap();
        }
    }

    #[test]
    fn guarda_cola_e_apaga() {
        let b = Banca::nova("vida", 0, |_| {});
        assert_eq!(b.situacao(), Situacao::Pronta);
        b.copia("um");
        let um = b.guardada();
        assert_eq!(um.titulo, "um");
        b.pedir(Pedido::Usar { id: um.id, so_texto: false });
        b.ate_aqui();
        assert_eq!(b.postas.lock().unwrap().iter().map(|c| c.texto().unwrap()).collect::<Vec<_>>(), ["um"]);
        // Desligar vale para o que vem depois, e só.
        b.copia("dois");
        b.pedir(Pedido::Guardar(false));
        b.copia("três");
        b.porteiro.lock().unwrap().as_ref().unwrap()(Evento::Perdida(Perda::Grande));
        b.pedir(Pedido::Guardar(true));
        b.copia("quatro");
        let v = b.ate_aqui();
        let novas: Vec<&str> = v.iter().filter_map(|c| if let Chegou::Nova(l) = c { Some(l.titulo.as_str()) } else { None }).collect();
        assert_eq!(novas, ["dois", "quatro"]);
        assert!(!v.iter().any(|c| matches!(c, Chegou::Perdida(_))), "o que não seria guardado não se perdeu");
        for (p, certo) in [(Perda::Grande, "grande"), (Perda::Ocupada, "outro programa")] {
            b.porteiro.lock().unwrap().as_ref().unwrap()(Evento::Perdida(p));
            let m = b.espera("o aviso", |c| if let Chegou::Perdida(m) = c { Some(m) } else { None });
            assert!(m.contains(certo), "{m}");
        }
        b.pedir(Pedido::Apagar(um.id));
        b.espera("apagada", |c| matches!(c, Chegou::Apagada(i) if i == um.id).then_some(()));
        b.pedir(Pedido::Usar { id: um.id, so_texto: false });
        b.espera("a falha", |c| matches!(c, Chegou::Falhou(_)).then_some(()));
        b.porteiro.lock().unwrap().as_ref().unwrap()(Evento::NaoEntrou);
        b.espera("a falha", |c| matches!(c, Chegou::Falhou(_)).then_some(()));
    }
    #[test]
    fn sem_o_codigo_comeca_outro() {
        let b = Banca::nova("recomecar", 0, |p| {
            com_itens(p, &["velho"]);
            for k in ["chave.a", "chave.b"] {
                std::fs::write(p.join(k), b"de outra conta").unwrap();
            }
        });
        assert_eq!(b.situacao(), Situacao::PrecisaCodigo { errado: false });
        b.pedir(Pedido::Recuperar("errado".into()));
        assert_eq!(b.situacao(), Situacao::PrecisaCodigo { errado: true });
        b.pedir(Pedido::Recomecar);
        assert!(b.todas().0.is_empty());
        assert_eq!(b.situacao(), Situacao::Pronta);
        b.copia("novo");
        b.guardada();
        // O antigo está ao lado, inteiro. Pedir de novo, com tudo aberto, não faz nada.
        let velha = b.pasta.with_file_name("copias-old");
        assert_eq!(std::fs::read_dir(velha.join("historico")).unwrap().count(), 1);
        b.pedir(Pedido::Recomecar);
        b.ate_aqui();
        assert!(!b.pasta.with_file_name("copias-old2").exists());
    }
    #[test]
    fn arquivo_preso_volta_sozinho() {
        use std::os::windows::fs::OpenOptionsExt;
        let preso = std::cell::RefCell::new(None);
        let b = Banca::nova("preso", 0, |p| {
            com_itens(p, &["um", "dois"]);
            let arq = std::fs::read_dir(p.join("historico")).unwrap().next().unwrap().unwrap().path();
            *preso.borrow_mut() = Some(std::fs::OpenOptions::new().read(true).share_mode(0).open(arq).unwrap());
        });
        assert_eq!(b.todas(), (vec![], true));
        b.copia("três");
        b.guardada();
        preso.take();
        assert_eq!(b.todas(), (vec!["três".into(), "dois".into(), "um".into()], false));
    }
    #[test]
    fn o_que_nao_abre_tenta_de_novo_sozinho() {
        // O Windows não deixa o porteiro entrar nas primeiras vezes.
        let b = Banca::nova("porteiro", 3, |p| com_itens(p, &["um"]));
        assert!(matches!(b.situacao(), Situacao::Parada(_)));
        assert_eq!(b.todas().0, ["um"]);
        assert_eq!(b.situacao(), Situacao::Pronta);
        drop(b);
        // Outro programa está com o histórico, e depois sai.
        let outro = std::cell::RefCell::new(None);
        let b = Banca::nova("uso", 0, |p| *outro.borrow_mut() = Some(Cofre::abrir(p).unwrap()));
        assert_eq!(b.situacao(), Situacao::EmUso);
        outro.take();
        assert_eq!(b.situacao(), Situacao::Pronta);
    }
    #[test]
    fn titulos() {
        let l = |t: &str| Linha::nova(1, Arc::new(Copia::de_texto(t).meta("", 1).unwrap())).titulo;
        assert_eq!(l("\n\n   primeira linha  \nsegunda"), "primeira linha");
        assert_eq!(l("  \n "), "Só espaços");
        assert_eq!(l(&"é".repeat(500)).chars().count(), 160);
    }
}
