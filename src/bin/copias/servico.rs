//! O histórico do que você copia, em linha própria: ela é a dona do cofre, ouve o porteiro e responde à tela por `avisar`. Ler e
//! gravar no disco só acontecem aqui.
use std::{
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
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
        item::{self, Meta, Tipo},
        pasta,
        permissoes::{Permissoes, Regra},
        porteiro::{self, Controle, Evento},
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
    /// O que você escolheu já pode ser colado.
    Pronto,
    Falhou(String),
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
    /// Encerra o guarda-clip e assume o histórico dele.
    Assumir,
}
enum Entra {
    Porteiro(Evento),
    Tela(Pedido),
}
#[derive(Clone)]
pub struct Servico {
    tx: Sender<Entra>,
}
/// A imagem que a tela mostra agora: quem passa rápido pela lista deixa as outras para trás.
static A_VISTA: AtomicU64 = AtomicU64::new(0);
impl Servico {
    pub fn pedir(&self, p: Pedido) {
        if let Pedido::Imagem { id, grande: true, .. } = p {
            A_VISTA.store(id, Relaxed);
        }
        let _ = self.tx.send(Entra::Tela(p));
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
    sincronizador().is_some_and(|c| c.eq_ignore_ascii_case(exe))
}
/// A regra de quem você deixa ler.
pub fn liberar(exe: &str) -> Regra {
    if sincroniza(exe) {
        Regra::Monitor
    } else {
        Regra::Permitido
    }
}

/// Começa a guardar. Chame uma vez só: o porteiro fica com a área de transferência até o programa acabar.
pub fn ligar(avisar: impl Fn(Chegou) + Send + 'static) -> Servico {
    let (tx, rx) = channel();
    let eu = tx.clone();
    let _ = std::thread::Builder::new().name("copias".into()).spawn(move || Loja { avisar: Box::new(avisar), rx, eu, codigo: None }.viver());
    Servico { tx }
}
struct Loja {
    avisar: Box<dyn Fn(Chegou) + Send>,
    rx: Receiver<Entra>,
    eu: Sender<Entra>,
    codigo: Option<String>,
}
impl Loja {
    fn diz(&self, x: Chegou) {
        (self.avisar)(x);
    }
    fn viver(mut self) {
        let mut dita = Situacao::Ligando;
        let cofre = loop {
            let r = match self.codigo.take() {
                Some(c) => Cofre::recuperar(&pasta(), &c),
                None => Cofre::abrir(&pasta()),
            };
            let s = match r {
                Ok(c) => break c,
                Err(Erro::EmUso) => Situacao::EmUso,
                Err(Erro::PrecisaRecuperar) => Situacao::PrecisaCodigo { errado: false },
                Err(Erro::CodigoErrado) => Situacao::PrecisaCodigo { errado: true },
                Err(Erro::Disco(e)) => Situacao::Parada(e.to_string()),
            };
            let espera = s == Situacao::EmUso;
            if s != dita {
                dita = s.clone();
                self.diz(Chegou::Situacao(s));
            }
            if !self.esperar(espera) {
                return;
            }
        };
        self.atender(cofre);
    }
    /// Até valer a pena tentar abrir de novo. `false`: o programa acabou.
    fn esperar(&mut self, em_uso: bool) -> bool {
        loop {
            // Só com o histórico na mão de outro programa se olha de tempos em tempos.
            let r = if em_uso { self.rx.recv_timeout(Duration::from_secs(4)) } else { self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match r {
                Ok(Entra::Tela(Pedido::Recuperar(c))) => {
                    self.codigo = Some(c);
                    return true;
                }
                Ok(Entra::Tela(Pedido::Assumir)) => {
                    if em_uso {
                        encerrar_antigo();
                    }
                    return true;
                }
                Err(RecvTimeoutError::Timeout) => return true,
                Err(RecvTimeoutError::Disconnected) => return false,
                Ok(_) => {}
            }
        }
    }
    fn atender(self, mut cofre: Cofre) {
        let linha = |e: &winshell::copias::cofre::Entrada| Arc::new(Linha::nova(e.id, e.meta.clone()));
        let mut p = cofre.ler_extra(PROGRAMAS).map(|b| Permissoes::desempacotar(&b)).unwrap_or_default();
        // Na primeira vez, a sincronização escolhida já entra liberada.
        if let Some(s) = sincronizador().filter(|s| p.regra(s).is_none() && std::path::Path::new(s).is_file()) {
            p.definir(&s, Regra::Monitor);
            let _ = cofre.gravar_extra(PROGRAMAS, &p.empacotar());
        }
        self.diz(Chegou::Programas(p.lista()));
        self.diz(Chegou::Todas { itens: cofre.entradas.iter().rev().map(linha).collect(), perdidos: cofre.bytes_perdidos });
        let p = Arc::new(Mutex::new(p));
        let eu = self.eu.clone();
        let Some(porta) = porteiro::iniciar(p.clone(), move |e| {
            let _ = eu.send(Entra::Porteiro(e));
        }) else {
            return self.diz(Chegou::Situacao(Situacao::Parada(t!("Windows didn't open the clipboard.").into())));
        };
        self.diz(Chegou::Situacao(Situacao::Pronta));
        let mut guarda = guarda();
        while let Ok(x) = self.rx.recv() {
            match x {
                Entra::Porteiro(Evento::Pronto) => self.diz(Chegou::Pronto),
                Entra::Porteiro(Evento::Barrado(q)) => self.diz(Chegou::Barrado(q)),
                Entra::Porteiro(Evento::Copiado { copia, origem }) => {
                    if !guarda {
                        continue;
                    }
                    match cofre.guardar(&copia, &origem, agora()) {
                        Ok(Some(_)) => {
                            if let Some(e) = cofre.entradas.last() {
                                self.diz(Chegou::Nova(linha(e)));
                            }
                        }
                        Ok(None) => {}
                        Err(e) => self.diz(Chegou::Falhou(tf!("The last copy wasn't saved: {e}", e))),
                    }
                }
                Entra::Tela(t) => self.pedido(t, &mut cofre, &p, &porta, &mut guarda),
            }
        }
    }
    fn pedido(&self, t: Pedido, cofre: &mut Cofre, p: &Mutex<Permissoes>, porta: &Controle, guarda: &mut bool) {
        match t {
            Pedido::Usar { id, so_texto } => match cofre.ler(id) {
                Some(c) => porta.por(if so_texto { c.sem_formato() } else { c }),
                None => self.diz(Chegou::Falhou(t!("This item is damaged and can't be pasted.").into())),
            },
            Pedido::Imagem { id, grande, l, a } => {
                if grande && A_VISTA.load(Relaxed) != id {
                    return;
                }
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
            Pedido::Recuperar(_) | Pedido::Assumir => {}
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
    fn titulos() {
        let l = |t: &str| Linha::nova(1, Arc::new(Copia::de_texto(t).meta("", 1).unwrap())).titulo;
        assert_eq!(l("\n\n   primeira linha  \nsegunda"), "primeira linha");
        assert_eq!(l("  \n "), "Só espaços");
        assert_eq!(l(&"é".repeat(500)).chars().count(), 160);
    }
}
