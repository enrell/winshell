//! A barrinha que fica no alto enquanto grava: o tempo, pausar, parar e descartar. Ela e a moldura em volta da área não saem no vídeo.
use crate::{
    cartao_video, tela,
    video::{
        self,
        gravador::{Comando, Recado},
        medidas,
        som::Aparelho,
    },
};
use std::{
    sync::mpsc::{channel, Receiver, Sender, TryRecvError},
    time::{Duration, Instant},
};
use windows::Win32::UI::WindowsAndMessaging::WM_ENDSESSION;
use winshell::ui::*;

const L: f32 = 318.0;
const A: f32 = 56.0;
/// Quanto tempo o "Descartar?" espera o segundo clique.
const CONFIRMA: f64 = 3.0;
/// Quanto o desligamento do Windows espera o vídeo ser fechado.
const ESPERA_AO_DESLIGAR: Duration = Duration::from_secs(20);

pub const OPCOES: Opcoes =
    Opcoes { classe: "WinshellCapturaGravando", titulo: "winshell", l: L, a: A, min: (0.0, 0.0), tipo: Tipo::Flutuante { foco: false }, lembrar: None, encerra: false, oculta: true, marca: None };

/// A barrinha: no alto da área livre do monitor, ou embaixo quando em cima ela cobriria a área gravada e embaixo não. Tudo em pixels da tela.
pub fn lugar(livre: Ret, area: Ret, l: f32, a: f32) -> Ret {
    let x = (livre.meio().0 - l / 2.0).round();
    let em_cima = ret(x, livre.y + 12.0, l, a);
    let embaixo = ret(x, livre.base() - a - 12.0, l, a);
    if em_cima.cruza(&area).is_some() && embaixo.cruza(&area).is_none() {
        embaixo
    } else {
        em_cima
    }
}

pub struct Gravando {
    comandos: Sender<Comando>,
    recados: Receiver<Recado>,
    moldura: Option<tela::Moldura>,
    /// Onde o cartão do vídeo aparece no fim.
    em: (f32, f32),
    segundos: u64,
    comecou: bool,
    pausada: bool,
    parando: bool,
    /// Até quando o "Descartar?" vale.
    confirma: Option<f64>,
    falta: Option<&'static str>,
    acabou: bool,
}

/// `area` e `monitor` em pixels da tela.
pub fn abrir(area: Ret, monitor: Ret, som_do_pc: bool, microfone: bool, destino: std::path::PathBuf) -> windows::core::Result<()> {
    let (comandos, ouvir) = channel();
    let (recados, chegam) = channel();
    let (livre, e) = tela::livre((monitor.meio().0, monitor.meio().1));
    let mut g = Gravando::novo(comandos, chegam, area.meio());
    // A moldura só faz sentido em um pedaço do monitor.
    if area != monitor {
        g.moldura = Some(tela::Moldura::nova(area, (2.0 * e).round() as i32, CORAL));
    }
    let p = winshell::ui::abrir(OPCOES, g)?;
    tela::fora_da_foto(p.h);
    p.por(tela::para_rect(lugar(livre, area, L * e, A * e)));
    p.mostrar(true);
    let avisa = p.avisador();
    let pedido = video::Pedido {
        monitor: tela::monitor_de(monitor.meio()),
        area: ((area.x - monitor.x).max(0.0) as u32, (area.y - monitor.y).max(0.0) as u32, area.l as u32, area.a as u32),
        som_do_pc,
        microfone,
        destino,
    };
    video::iniciar(pedido, ouvir, move |r| {
        let _ = recados.send(r);
        avisa.avisar();
    });
    Ok(())
}

impl Gravando {
    pub fn novo(comandos: Sender<Comando>, recados: Receiver<Recado>, em: (f32, f32)) -> Gravando {
        Gravando { comandos, recados, moldura: None, em, segundos: 0, comecou: false, pausada: false, parando: false, confirma: None, falta: None, acabou: false }
    }
    fn mandar(&mut self, c: Comando) {
        let _ = self.comandos.send(c);
    }
    fn parar(&mut self) {
        if !self.parando && !self.acabou {
            self.parando = true;
            self.mandar(Comando::Parar);
        }
    }
    fn receber(&mut self, q: &mut Quadro) {
        loop {
            let r = match self.recados.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => return,
                // A linha da gravação caiu sem dizer o fim.
                Err(TryRecvError::Disconnected) if !self.acabou => Recado::Falhou(t!("Couldn't start recording")),
                Err(TryRecvError::Disconnected) => return,
            };
            match r {
                Recado::Andando { segundos, .. } => (self.comecou, self.segundos) = (true, segundos),
                Recado::SemAparelho(d) => {
                    self.falta = Some(if d == Aparelho::Pc { t!("No PC sound") } else { t!("No microphone") });
                }
                fim => {
                    self.acabou = true;
                    self.moldura = None;
                    let em = self.em;
                    match fim {
                        Recado::Descartado => q.depois("descartado", |p| {
                            p.fechar();
                            tela::sair();
                        }),
                        Recado::Pronto(v) => q.depois("cartao", move |p| {
                            p.mostrar(false);
                            // Um cartão de foto que esteja na tela dá lugar a este.
                            tela::fechar_cartao();
                            if cartao_video::abrir(cartao_video::Conteudo::Video(v), em).is_err() {
                                tela::sair();
                            }
                            p.fechar();
                        }),
                        Recado::Falhou(m) => q.depois("falhou", move |p| {
                            p.mostrar(false);
                            tela::fechar_cartao();
                            if cartao_video::abrir(cartao_video::Conteudo::Erro(m), em).is_err() {
                                tela::sair();
                            }
                            p.fechar();
                        }),
                        Recado::Andando { .. } | Recado::SemAparelho(_) => {}
                    }
                }
            }
        }
    }
}

impl App for Gravando {
    fn quadro(&mut self, q: &mut Quadro) {
        self.receber(q);
        if self.confirma.is_some_and(|c| q.agora >= c) {
            self.confirma = None;
        }
        if let Some(c) = self.confirma {
            q.acordar_em(c - q.agora);
        }
        let t = q.t;
        let r = q.area;
        let raio = t.raio(14.0);
        q.vidro(r, raio);
        q.d.caixa(r, raio, t.solido);
        q.d.contorno(r, raio, t.borda, 1.0);
        let mut d = r.recuar(8.0);
        let parando = self.parando || self.acabou;

        // A bolinha: acesa e pulsando enquanto grava, apagada na pausa.
        let ponto = d.esq(28.0);
        let pulsa = self.comecou && !self.pausada && !parando && t.ap.movimento;
        let brilho = if pulsa { 0.65 + 0.35 * (q.agora as f32 * 3.0).sin().abs() } else { 1.0 };
        q.d.circulo(ponto.meio(), 6.0, if self.comecou && !self.pausada && !parando { CORAL.fixa().alfa(brilho) } else { t.apagado });
        if pulsa {
            q.acordar_em(0.1);
        }
        if parando || !self.comecou {
            let texto = if parando { t!("Saving…") } else { t!("Starting…") };
            q.d.texto(d.recuar_xy(8.0, 0.0), texto, &Estilo::novo(14.0).forte(), t.texto);
            return;
        }
        let mut tempo = d.esq(70.0);
        match self.falta {
            Some(f) => {
                q.d.texto(tempo.topo(24.0), &medidas::duracao(self.segundos), &Estilo::novo(16.0).negrito(), t.texto);
                q.d.texto(tempo, f, &Estilo::novo(10.0), t.fraco);
            }
            None => {
                q.d.texto(tempo, &medidas::duracao(self.segundos), &Estilo::novo(18.0).negrito(), t.texto);
            }
        }
        let jogar = d.dir(if self.confirma.is_some() { 92.0 } else { 36.0 });
        d.dir(6.0);
        if self.confirma.is_some() {
            if q.botao(id("descartar"), jogar, t!("Discard?"), Botao::Perigo) {
                self.confirma = None;
                self.parando = true;
                self.mandar(Comando::Descartar);
            }
        } else if q.botao_icone(id("descartar"), jogar, ic::FECHAR, t!("Discard"), false).clicou {
            self.confirma = Some(q.agora + CONFIRMA);
            q.acordar_em(CONFIRMA);
        }
        let pausa = d.esq(36.0).centro(36.0, 36.0);
        d.esq(6.0);
        let (icone, nome) = if self.pausada { (ic::TOCAR, t!("Resume")) } else { (ic::PAUSAR, t!("Pause")) };
        if q.botao_icone(id("pausa"), pausa, icone, nome, self.pausada).clicou {
            self.pausada = !self.pausada;
            self.mandar(if self.pausada { Comando::Pausar } else { Comando::Continuar });
        }
        // Parar guarda o vídeo: é a ação principal, na cor dela. Vermelho fica só para descartar.
        let parar = d.centro(d.l, 36.0);
        let s = q.tocar(id("parar"), parar, Papel::Botao, t!("Stop|recording"));
        let g = q.liga(id("parar sobre"), s.sobre, FIRME);
        q.d.caixa(parar, t.raio(9.0), t.destaque.misturar(BRANCO, 0.2 * g));
        let texto = t!("Stop|recording");
        let largura = q.d.largura(texto, &Estilo::novo(14.0).forte()) + 20.0;
        let mut c = parar.centro(largura.min(parar.l), parar.a);
        let quadrado = c.esq(12.0);
        q.d.caixa(quadrado.centro(11.0, 11.0), 2.0, t.no_destaque);
        c.esq(8.0);
        q.d.texto(c, texto, &Estilo::novo(14.0).forte(), t.no_destaque);
        q.marca_foco(&s, t.raio(9.0));
        q.dica(&s, t!("Win + Shift + R also stops"));
        if s.clicou {
            self.parar();
        }
    }
    /// Desligar ou sair da conta no meio de uma gravação: o programa só volta do aviso depois de o vídeo estar fechado,
    /// porque depois dele o Windows encerra tudo e um MP4 pela metade não toca.
    fn mensagem(&mut self, _: Punho, m: u32, w: usize, _: isize) -> Option<isize> {
        if m == WM_ENDSESSION && w != 0 && !self.acabou {
            self.parar();
            let ate = Instant::now() + ESPERA_AO_DESLIGAR;
            while let Ok(r) = self.recados.recv_timeout(ate.saturating_duration_since(Instant::now())) {
                if matches!(r, Recado::Pronto(_) | Recado::Falhou(_) | Recado::Descartado) {
                    break;
                }
            }
            self.acabou = true;
        }
        None
    }
    /// Fechar (ou Win + Shift + R de novo) para e guarda, nunca joga fora. A janela sai quando o arquivo estiver pronto.
    fn fechar(&mut self, _: Punho) -> bool {
        if self.acabou {
            return true;
        }
        self.parar();
        false
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::video::gravador::Pronto;
    use winshell::ui::roteiro::Palco;

    struct Cena {
        g: Gravando,
        p: Palco,
        manda: Sender<Recado>,
        comandos: Receiver<Comando>,
    }
    impl Cena {
        fn nova() -> Cena {
            let p = Palco::novo(OPCOES);
            let (comandos, ouvir) = channel();
            let (manda, recados) = channel();
            let g = Gravando::novo(comandos, recados, (100.0, 100.0));
            let mut c = Cena { g, p, manda, comandos: ouvir };
            c.mandar("assenta");
            c
        }
        #[track_caller]
        fn mandar(&mut self, r: &str) {
            self.p.mandar(&mut self.g, r);
        }
        fn andando(&mut self, segundos: u64) {
            self.manda.send(Recado::Andando { segundos }).unwrap();
            self.mandar("passa 100");
        }
        fn pedidos(&self, nome: &str) -> usize {
            self.p.pedidos.iter().filter(|p| **p == nome).count()
        }
        fn enviados(&mut self) -> Vec<Comando> {
            self.comandos.try_iter().collect()
        }
    }
    fn janela() -> Punho {
        Punho { h: Default::default() }
    }
    #[track_caller]
    fn limpa(c: &Cena) {
        assert!(c.p.defeitos().is_empty() && c.p.cortados().is_empty(), "{:#?} {:?}", c.p.defeitos(), c.p.cortados());
    }

    #[test]
    fn mostra_o_tempo_e_obedece_aos_botoes() {
        let mut c = Cena::nova();
        assert!(c.p.textos().contains(&t!("Starting…")), "{:?}", c.p.textos());
        limpa(&c);
        c.andando(65);
        assert!(c.p.textos().contains(&"1:05"));
        limpa(&c);
        c.mandar(&format!("clique_em {}; assenta", t!("Pause")));
        c.mandar(&format!("clique_em {}; assenta", t!("Resume")));
        assert_eq!(c.enviados(), [Comando::Pausar, Comando::Continuar]);
        c.mandar(&format!("clique_em {}; assenta", t!("Stop|recording")));
        assert!(c.p.textos().contains(&t!("Saving…")));
        // Parado uma vez: nem outro pedido de fechar manda de novo.
        assert!(!c.g.fechar(janela()));
        assert_eq!(c.enviados(), [Comando::Parar]);
        limpa(&c);
    }
    #[test]
    fn descartar_pergunta_antes() {
        let mut c = Cena::nova();
        c.andando(3);
        c.mandar(&format!("clique_em {}; assenta", t!("Discard")));
        assert_eq!(c.enviados(), []);
        limpa(&c);
        // Sem o segundo clique, a pergunta some sozinha.
        c.mandar("passa 3500; assenta");
        assert!(c.p.peca(t!("Discard?")).is_none());
        c.mandar(&format!("clique_em {}; assenta; clique_em {}", t!("Discard"), t!("Discard?")));
        assert_eq!(c.enviados(), [Comando::Descartar]);
        c.manda.send(Recado::Descartado).unwrap();
        c.mandar("passa 100");
        assert_eq!(c.pedidos("descartado"), 1);
        assert!(c.g.fechar(janela()));
    }
    #[test]
    fn fechar_a_barrinha_guarda_o_video() {
        let mut c = Cena::nova();
        c.andando(2);
        assert!(!c.g.fechar(janela()));
        assert_eq!(c.enviados(), [Comando::Parar]);
        let pronto = Pronto { arquivo: "x.mp4".into(), segundos: 2.0, bytes: 10, miniatura: Pixels { l: 1, a: 1, dados: vec![0; 4] }, parou_sozinho: None };
        c.manda.send(Recado::Pronto(Box::new(pronto))).unwrap();
        c.mandar("passa 100");
        assert_eq!(c.pedidos("cartao"), 1);
        assert!(c.g.fechar(janela()));
    }
    #[test]
    fn desligar_o_windows_espera_o_video_ficar_pronto() {
        let mut c = Cena::nova();
        c.andando(2);
        // O desligamento cancelado não para nada.
        assert_eq!(c.g.mensagem(janela(), WM_ENDSESSION, 0, 0), None);
        assert_eq!(c.enviados(), []);
        let (manda, comandos) = (c.manda.clone(), std::mem::replace(&mut c.comandos, channel().1));
        let gravacao = std::thread::spawn(move || {
            assert_eq!(comandos.recv(), Ok(Comando::Parar));
            manda.send(Recado::Andando { segundos: 3 }).unwrap();
            std::thread::sleep(Duration::from_millis(80));
            let pronto = Pronto { arquivo: "x.mp4".into(), segundos: 3.0, bytes: 10, miniatura: Pixels { l: 1, a: 1, dados: vec![0; 4] }, parou_sozinho: None };
            manda.send(Recado::Pronto(Box::new(pronto))).unwrap();
        });
        let antes = Instant::now();
        assert_eq!(c.g.mensagem(janela(), WM_ENDSESSION, 1, 0), None);
        assert!(antes.elapsed() >= Duration::from_millis(80), "voltou antes de o vídeo ficar pronto");
        gravacao.join().unwrap();
        assert!(c.g.fechar(janela()));
    }
    #[test]
    fn falhas_chegam_ao_cartao() {
        let mut c = Cena::nova();
        c.manda.send(Recado::SemAparelho(Aparelho::Microfone)).unwrap();
        c.andando(1);
        assert!(c.p.textos().contains(&t!("No microphone")));
        limpa(&c);
        c.manda.send(Recado::Falhou(t!("Nothing was recorded"))).unwrap();
        c.mandar("passa 100");
        assert_eq!(c.pedidos("falhou"), 1);
        // A linha da gravação caiu calada: também vira um aviso, e não uma barrinha parada para sempre.
        let mut c = Cena::nova();
        c.manda = channel().0;
        c.mandar("passa 100");
        assert_eq!(c.pedidos("falhou"), 1);
    }
    #[test]
    fn a_barrinha_nao_cobre_a_area() {
        let livre = ret(0.0, 0.0, 1920.0, 1032.0);
        assert_eq!(lugar(livre, ret(100.0, 300.0, 400.0, 200.0), 300.0, 56.0), ret(810.0, 12.0, 300.0, 56.0));
        // Área no alto: vai para baixo.
        assert_eq!(lugar(livre, ret(500.0, 0.0, 900.0, 300.0), 300.0, 56.0), ret(810.0, 964.0, 300.0, 56.0));
        // Tela inteira: não há onde fugir, e ela não sai no vídeo de qualquer jeito.
        assert_eq!(lugar(livre, livre, 300.0, 56.0).y, 12.0);
        // Em um segundo monitor, à esquerda, com coordenadas negativas.
        let livre = ret(-1280.0, 40.0, 1280.0, 984.0);
        assert_eq!(lugar(livre, ret(-1000.0, 500.0, 300.0, 300.0), 300.0, 56.0), ret(-790.0, 52.0, 300.0, 56.0));
    }
    #[test]
    fn o_macaco_nao_derruba_a_barrinha() {
        let mut c = Cena::nova();
        c.andando(5);
        c.p.macaco(&mut c.g, 3, 200);
    }
}
