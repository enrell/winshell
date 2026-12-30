//! O lado de cá do motor: abre o processo dele, manda o som e recebe o texto. Nada aqui faz a tela esperar. Sem `unsafe`.
use crate::canal::{Pedido, Resposta};
use std::{
    io::{BufReader, BufWriter},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc::{channel, Sender},
};

const SEM_JANELA: u32 = 0x0800_0000;

pub enum Noticia {
    Chegou(Resposta),
    /// O processo acabou, por conta própria ou não.
    Saiu,
}
pub struct Servidor {
    filho: Child,
    tx: Sender<Pedido>,
}
impl Servidor {
    /// `avisar` é chamada em outra linha de execução a cada notícia.
    pub fn abrir(so_processador: bool, avisar: impl Fn(Noticia) + Send + 'static) -> std::io::Result<Servidor> {
        let como: &[&str] = if so_processador { &["--motor", "--processador"] } else { &["--motor"] };
        let mut filho = Command::new(std::env::current_exe()?).args(como).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(SEM_JANELA).spawn()?;
        let (Some(entra), Some(sai)) = (filho.stdin.take(), filho.stdout.take()) else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        let (tx, rx) = channel::<Pedido>();
        // Fechar a entrada, ao soltar `tx`, é o jeito de mandar o motor embora.
        std::thread::spawn(move || {
            let mut w = BufWriter::new(entra);
            while let Ok(p) = rx.recv() {
                if p.escrever(&mut w).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut r = BufReader::new(sai);
            while let Ok(Some(p)) = Resposta::ler(&mut r) {
                avisar(Noticia::Chegou(p));
            }
            avisar(Noticia::Saiu);
        });
        Ok(Servidor { filho, tx })
    }
    /// Para o microfone mandar o som direto, sem passar pela tela.
    pub fn canal(&self) -> Sender<Pedido> {
        self.tx.clone()
    }
    pub fn pedir(&self, p: Pedido) -> bool {
        self.tx.send(p).is_ok()
    }
    pub fn vivo(&mut self) -> bool {
        matches!(self.filho.try_wait(), Ok(None))
    }
    /// Não respondeu: encerra à força.
    pub fn matar(&mut self) {
        let _ = self.filho.kill();
        let _ = self.filho.wait();
    }
}
