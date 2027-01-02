//! Liga a janela às linhas de execução. No modo de exemplo tudo acontece na memória, na hora.
use crate::*;
use std::sync::{
    atomic::AtomicBool,
    mpsc::{channel, Receiver, Sender},
    Arc,
};
use winshell::ui::*;

struct Fios {
    som: Sender<som::Pedido>,
    tela: Sender<monitor::Pedido>,
    brilho: Sender<brilho::Pedido>,
    rede: Sender<rede::Pedido>,
    wifi: Sender<wifi::Pedido>,
    radios: Sender<radios::Pedido>,
    partida: Sender<partida::Pedido>,
    pc: Sender<pc::Pedido>,
    visual: Sender<visual::Pedido>,
    padroes: Sender<padroes::Pedido>,
    janelas: Sender<janelas::Pedido>,
}
pub struct Motor {
    pub canal: Canal,
    rx: Receiver<Novidade>,
    fios: Option<Fios>,
    vez: ocupacao::Vez,
    #[cfg(debug_assertions)]
    falso: Option<exemplo::Falso>,
}
impl Motor {
    pub fn novo(modo: Modo, punho: Punho, figuras: &mut figuras::Figuras) -> Motor {
        let (tx, rx) = channel();
        let canal = Canal { tx, av: punho.avisador(), vivo: Arc::new(AtomicBool::new(true)) };
        let (ft, fr) = channel();
        figuras.tx = Some(ft);
        figuras::iniciar(&canal, fr);
        let mut m = Motor {
            canal,
            rx,
            fios: None,
            vez: Default::default(),
            #[cfg(debug_assertions)]
            falso: None,
        };
        #[cfg(debug_assertions)]
        if modo == Modo::Exemplo {
            let f = exemplo::Falso::novo();
            for n in f.tudo() {
                m.canal.mandar(n);
            }
            m.falso = Some(f);
            return m;
        }
        let _ = modo;
        let c = &m.canal;
        let f = Fios {
            som: {
                let (t, r) = channel();
                som::iniciar(c, t.clone(), r);
                t
            },
            tela: {
                let (t, r) = channel();
                c.rodar(move |c| monitor::laco(&mut monitor::TelasReais::default(), &r, c, std::time::Duration::from_secs(monitor::PRAZO as u64)));
                t
            },
            brilho: {
                let (t, r) = channel();
                c.rodar(move |c| brilho::laco(&mut brilho::Reais, &r, c));
                t
            },
            rede: {
                let (t, r) = channel();
                rede::iniciar(c, t.clone(), r);
                t
            },
            wifi: {
                let (t, r) = channel();
                wifi::iniciar(c, t.clone(), r);
                t
            },
            radios: {
                let (t, r) = channel();
                radios::iniciar(c, t.clone(), r);
                t
            },
            partida: {
                let (t, r) = channel();
                partida::iniciar(c, r);
                t
            },
            pc: {
                let (t, r) = channel();
                pc::iniciar(c, r);
                t
            },
            visual: {
                let (t, r) = channel();
                visual::iniciar(c, r);
                t
            },
            padroes: {
                let (t, r) = channel();
                padroes::iniciar(c, r);
                t
            },
            janelas: {
                let (t, r) = channel();
                janelas::iniciar(c, r);
                t
            },
        };
        m.fios = Some(f);
        m
    }
    pub fn novidade(&self) -> Option<Novidade> {
        self.rx.try_recv().ok()
    }
    /// Entrega o pedido a quem cuida dele. Uma linha de execução que terminou não derruba a janela: o pedido se perde e a tela fica como está.
    pub fn pedir(&mut self, a: &Acao) {
        #[cfg(debug_assertions)]
        if let Some(f) = &mut self.falso {
            for n in f.pedir(a) {
                self.canal.mandar(n);
            }
            return;
        }
        let Some(f) = &self.fios else { return };
        match a.clone() {
            Acao::Som(p) => {
                let _ = f.som.send(p);
            }
            Acao::Tela(p) => {
                let _ = f.tela.send(p);
            }
            Acao::Brilho(s, v) => {
                let _ = f.brilho.send(brilho::Pedido::Por(s, v));
            }
            Acao::LerBrilho(t) => {
                let _ = f.brilho.send(brilho::Pedido::Ler(t));
            }
            Acao::Rede(p) => {
                let _ = f.rede.send(p);
            }
            Acao::Wifi(p) => {
                let _ = f.wifi.send(p);
            }
            Acao::Radio(p) => {
                let _ = f.radios.send(p);
            }
            Acao::Partida(p) => {
                let _ = f.partida.send(p);
            }
            Acao::Visual(p) => {
                let _ = f.visual.send(p);
            }
            Acao::LerPc => {
                let _ = f.pc.send(pc::Pedido::Reler);
            }
            Acao::LerPadroes => {
                let _ = f.padroes.send(padroes::Pedido::Reler);
            }
            Acao::LerWindows => {
                let _ = f.janelas.send(janelas::Pedido::Reler);
            }
            Acao::Medir(Some((l, s))) => ocupacao::medir(&self.canal, &self.vez, l, s),
            Acao::Medir(None) => ocupacao::parar(&self.vez),
            _ => {}
        }
    }
}
impl Drop for Motor {
    fn drop(&mut self) {
        ocupacao::parar(&self.vez);
    }
}
impl Motor {
    /// A janela está fechando com uma mudança de tela sem resposta: volta antes de sair, para ninguém ficar sem imagem.
    pub fn desfazer_tela(&mut self) {
        self.pedir(&Acao::Tela(monitor::Pedido::Voltar));
        // Há monitores que levam alguns segundos para trocar de modo; o pedido de voltar só é lido depois disso.
        let fim = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while let Ok(n) = self.rx.recv_timeout(fim.saturating_duration_since(std::time::Instant::now())) {
            if matches!(n, Novidade::Confirmar(None)) {
                return;
            }
        }
    }
}
