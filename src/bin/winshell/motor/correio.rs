//! O caminho das linhas de execução de trabalho até a tela: um canal com as novidades e um toque para acordá-la.
use super::{aparelhos::*, avisos::*, indice::Achado, midia::Musica, recentes::Recente, som::*, Entrada};
use std::sync::{
    atomic::{AtomicIsize, Ordering::Relaxed},
    mpsc::Sender,
    Arc,
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::PostMessageW};
use winshell::ui::Pixels;

pub enum Novidade {
    Catalogo(Vec<Entrada>),
    /// Aplicativos presos na barra do Windows, só para a primeira vez.
    DoWindows(Vec<Entrada>),
    /// `None`: o Windows não tem ícone para isso.
    Icone {
        alvo: String,
        grande: u8,
        px: Option<Pixels>,
    },
    Nome {
        chave: String,
        nome: String,
    },
    DoPrograma {
        chave: String,
        lista: Vec<Recente>,
    },
    Arquivos {
        vez: u64,
        lista: Vec<Achado>,
    },
    Som(Option<Volume>),
    Canais(Vec<Canal>),
    Saidas(Vec<Saida>),
    Rede(Rede),
    Radios(Vec<Radio>),
    Brilho(Option<f32>),
    LuzNoturna(Option<bool>),
    Musica(Option<Musica>),
    Avisos(Acesso, Vec<Aviso>),
    Areas(super::areas::Areas),
    Uso {
        processador: u8,
        memoria: u8,
    },
    /// O painel de uso está aberto e chegou mais uma medida.
    Detalhe(Box<super::uso::Detalhe>),
    Plugin {
        chave: String,
        saida: winshell::plugins::Saida,
    },
    Usuario {
        nome: String,
        foto: Option<Pixels>,
    },
}

/// Mensagem que acorda a janela central. O número fica longe dos usados pela base e pelo motor.
pub const CHEGOU: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 40;
#[derive(Clone)]
pub struct Correio {
    tx: Sender<Novidade>,
    h: Arc<AtomicIsize>,
}
impl Correio {
    pub fn novo(tx: Sender<Novidade>) -> Correio {
        Correio { tx, h: Default::default() }
    }
    /// Quem acordar. Sem janela (nos testes com roteiro) as novidades só esperam no canal.
    pub fn entregar_em(&self, h: HWND) {
        self.h.store(h.0 as isize, Relaxed);
        self.tocar();
    }
    fn tocar(&self) {
        let h = self.h.load(Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as _)), CHEGOU, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// `false` quando a tela já acabou.
    pub fn mandar(&self, n: Novidade) -> bool {
        let ok = self.tx.send(n).is_ok();
        if ok {
            self.tocar();
        }
        ok
    }
}
