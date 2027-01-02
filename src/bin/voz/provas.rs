//! A `Central` de verdade num mundo de mentira: nenhum microfone, motor, tecla, janela ou relógio é tocado. Cada ditado "fala" um número,
//! e o motor de mentira responde com os números que ouviu: assim se vê de quem é cada texto, e se algum se perdeu ou veio dobrado.
use super::*;
use crate::microfone::{ACABANDO, OUVINDO, PARADO};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU8, Ordering::Relaxed},
        mpsc::{Receiver, TryRecvError},
    },
    time::Duration,
};

struct Motor {
    avisar: Box<dyn Fn(Noticia) + Send>,
    rx: Receiver<Pedido>,
    so_processador: bool,
    /// O som do ditado aberto nele.
    aberto: Option<Vec<f32>>,
    pronto: bool,
    /// Ainda não respondeu a nada: abrindo, ou travado.
    parado: bool,
    saiu: bool,
}
struct Aparelho {
    entrega: Box<dyn FnMut(Som) + Send>,
    estado: Arc<AtomicU8>,
}
#[derive(Default)]
struct Falso {
    /// As teclas de falar estão no dedo.
    presas: Cell<bool>,
    sem_onde: Cell<bool>,
    sem_janela: Cell<bool>,
    /// O Esc está tomado.
    esc: Cell<bool>,
    /// Os motores novos nascem sem responder.
    trava: Cell<bool>,
    escrito: RefCell<String>,
    copiado: RefCell<Vec<String>>,
    /// O que foi escrito e copiado, na ordem.
    saida: RefCell<String>,
    relogios: RefCell<BTreeMap<usize, u32>>,
    motores: RefCell<Vec<Motor>>,
    aparelhos: RefCell<Vec<Aparelho>>,
    placa_falhou: Cell<u32>,
}
impl Mundo for Rc<Falso> {
    fn relogio(&self, _: HWND, qual: usize, ms: Option<u32>) {
        let mut r = self.relogios.borrow_mut();
        match ms {
            Some(ms) => r.insert(qual, ms),
            None => r.remove(&qual),
        };
    }
    fn pronto(&self, _: &Voz) -> bool {
        true
    }
    fn motor(&self, so_processador: bool, avisar: Box<dyn Fn(Noticia) + Send>) -> Option<Servidor> {
        let (s, rx) = Servidor::de_mentira();
        self.motores.borrow_mut().push(Motor { avisar, rx, so_processador, aberto: None, pronto: false, parado: self.trava.get(), saiu: false });
        Some(s)
    }
    fn placa_falhou(&self) {
        self.placa_falhou.set(self.placa_falhou.get() + 1);
    }
    fn microfone(&self, _: Option<String>, entrega: Box<dyn FnMut(Som) + Send>) -> Microfone {
        let (m, estado) = Microfone::de_mentira();
        self.aparelhos.borrow_mut().push(Aparelho { entrega, estado });
        m
    }
    fn livre(&self) -> bool {
        !self.presas.get()
    }
    fn segurando(&self, _: Combo) -> bool {
        self.presas.get()
    }
    fn esc(&self, _: HWND, sim: bool) {
        self.esc.set(sim);
    }
    fn tem_onde(&self) -> bool {
        !self.sem_onde.get()
    }
    fn escrever(&self, t: &str) -> bool {
        self.escrito.borrow_mut().push_str(t);
        self.saida.borrow_mut().push_str(t);
        true
    }
    fn copiar(&self, t: &str) -> bool {
        self.copiado.borrow_mut().push(t.into());
        self.saida.borrow_mut().push_str(&format!("{t} "));
        true
    }
    fn janela(&self, _: Opcoes, _: Faixa) -> Result<Punho> {
        if self.sem_janela.get() {
            return Err(E_FAIL.into());
        }
        Ok(Punho { h: HWND::default() })
    }
}
/// O que o motor de mentira entende de um som: os números falados, na ordem.
fn entender(som: &[f32]) -> String {
    let mut v: Vec<u32> = som.iter().map(|x| (x * 1000.0).round() as u32).filter(|n| *n > 0).collect();
    v.dedup();
    v.iter().map(|n| format!("n{n}")).collect::<Vec<_>>().join("+")
}

struct Mesa {
    c: Rc<Central>,
    f: Rc<Falso>,
}
impl Mesa {
    fn nova() -> Mesa {
        let f = Rc::new(Falso::default());
        Mesa { c: Central::em_um(Box::new(f.clone()), HWND::default(), false), f }
    }
    fn manda(&self, m: u32) {
        self.c.mensagem(m, 0);
    }
    fn fase(&self) -> Fase {
        self.c.fase()
    }
    fn passar(&self, s: f64) {
        let mut e = self.c.e.borrow_mut();
        e.nasceu = e.nasceu.checked_sub(Duration::from_secs_f64(s)).unwrap();
    }
    fn segurar(&self) {
        self.f.presas.set(true);
        self.manda(COMECAR);
    }
    fn soltar(&self) {
        self.f.presas.set(false);
        self.manda(TERMINAR);
    }
    fn tocar(&self) {
        self.manda(ALTERNAR);
    }
    /// O aparelho aberto entrega `s` segundos do número `n`.
    fn falar(&self, n: u32, s: f64) {
        for _ in 0..(s * 100.0).round() as usize {
            if let Some(a) = self.f.aparelhos.borrow_mut().last_mut().filter(|a| a.estado.load(Relaxed) != PARADO) {
                (a.entrega)(Som::Pedaco(vec![n as f32 / 1000.0; 160]));
            }
        }
        self.passar(s);
        self.manda(CHEGOU);
    }
    /// O microfone que estava acabando acaba.
    fn rabo(&self) {
        for a in self.f.aparelhos.borrow_mut().iter_mut().filter(|a| a.estado.load(Relaxed) == ACABANDO) {
            (a.entrega)(Som::Acabou);
            a.estado.store(PARADO, Relaxed);
        }
        self.manda(CHEGOU);
    }
    /// O microfone falha ou é desligado. A notícia fica na caixa até alguém olhar.
    fn sumir(&self) {
        for a in self.f.aparelhos.borrow_mut().iter_mut().filter(|a| a.estado.load(Relaxed) != PARADO) {
            (a.entrega)(Som::Falhou("sumiu".into()));
            a.estado.store(PARADO, Relaxed);
        }
    }
    /// O motor responde a tudo o que já recebeu.
    fn motor(&self) {
        for m in self.f.motores.borrow_mut().iter_mut().filter(|m| !m.saiu && !m.parado) {
            if !std::mem::replace(&mut m.pronto, true) {
                (m.avisar)(Noticia::Chegou(Resposta::Pronto));
            }
            loop {
                match m.rx.try_recv() {
                    Ok(Pedido::Comecar) => m.aberto = Some(vec![]),
                    Ok(Pedido::Audio(a)) => {
                        if let Some(d) = &mut m.aberto {
                            d.extend(a);
                        }
                    }
                    Ok(Pedido::Terminar) => {
                        if let Some(d) = m.aberto.take() {
                            (m.avisar)(Noticia::Chegou(Resposta::Texto("pt".into(), entender(&d))));
                        }
                    }
                    Ok(Pedido::Desistir) => m.aberto = None,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        m.saiu = true;
                        (m.avisar)(Noticia::Saiu);
                        break;
                    }
                }
            }
        }
        self.manda(CHEGOU);
    }
    /// O motor em uso acaba: por conta própria, depois de um tempo parado, ou no meio do trabalho.
    fn acabar_motor(&self, por_conta_propria: bool) {
        for m in self.f.motores.borrow_mut().iter_mut().filter(|m| !m.saiu) {
            m.saiu = true;
            if por_conta_propria {
                (m.avisar)(Noticia::Chegou(Resposta::Saindo));
            }
            (m.avisar)(Noticia::Saiu);
        }
        self.manda(CHEGOU);
    }
    /// Quantos motores já nasceram, e se o de agora é só com o processador.
    fn motores(&self) -> (usize, bool) {
        let m = self.f.motores.borrow();
        (m.len(), m.last().is_some_and(|m| m.so_processador))
    }
    /// Daqui a quanto o relógio vence.
    fn armado(&self, qual: usize) -> Option<u32> {
        self.f.relogios.borrow().get(&qual).copied()
    }
    /// O relógio vence, se estiver armado.
    fn toca(&self, qual: usize) -> bool {
        let armado = self.f.relogios.borrow().contains_key(&qual);
        if armado {
            self.c.mensagem(WM_TIMER, qual);
        }
        armado
    }
    /// Quantos microfones ainda ouvem, e quantos só esperam o rabo.
    fn microfones(&self) -> (usize, usize) {
        let a = self.f.aparelhos.borrow();
        let n = |e: u8| a.iter().filter(|a| a.estado.load(Relaxed) == e).count();
        (n(OUVINDO), n(ACABANDO))
    }
    /// Fora da fala e do fim dela não há microfone aberto, e com a faixa dizendo que ouve há um. O Esc só é nosso com ela ouvindo sem ninguém
    /// segurar nada.
    #[track_caller]
    fn conferir(&self) {
        let (ouvindo, acabando) = self.microfones();
        assert_eq!(ouvindo, (self.fase() == Fase::Ouvindo) as usize, "{:?}", self.fase());
        assert!(acabando <= 1 && ouvindo + acabando <= 1, "{ouvindo} {acabando}");
        assert_eq!(Some(self.f.esc.get()), self.c.com(|e| e.maos_livres()), "{:?}", self.fase());
    }
    /// Ditados terminados e ainda sem texto.
    fn esperando(&self) -> usize {
        self.c.pendentes.borrow().len()
    }
    fn escrito(&self) -> String {
        self.f.escrito.borrow().clone()
    }
}

#[test]
fn um_ditado() {
    let m = Mesa::nova();
    m.segurar();
    m.conferir();
    m.falar(1, 2.0);
    assert_eq!((m.fase(), m.escrito()), (Fase::Ouvindo, String::new()));
    m.soltar();
    // O fim da última palavra ainda entra.
    m.falar(2, 0.1);
    m.rabo();
    assert_eq!(m.fase(), Fase::Escrevendo);
    m.motor();
    assert_eq!((m.fase(), m.escrito()), (Fase::Parado, "n1+n2 ".into()));
    m.conferir();
    assert_eq!(m.microfones(), (0, 0));
    assert!(m.f.relogios.borrow().is_empty(), "{:?}", m.f.relogios.borrow());
}
/// Soltar e segurar de novo antes de o primeiro texto chegar: o texto espera você acabar, e o microfone continua sendo o da faixa.
#[test]
fn o_texto_chega_com_o_proximo_ditado_no_dedo() {
    let m = Mesa::nova();
    m.segurar();
    m.falar(1, 2.0);
    m.soltar();
    m.rabo();
    m.segurar();
    m.falar(2, 1.0);
    m.motor();
    // Bem mais do que as tentativas de um texto sem onde entrar.
    for i in 0..1000 {
        m.toca(DIGITAR);
        assert_eq!(m.fase(), Fase::Ouvindo, "na tentativa {i}");
        m.conferir();
    }
    assert!(m.escrito().is_empty() && m.f.copiado.borrow().is_empty());
    m.falar(2, 1.0);
    m.soltar();
    m.conferir();
    // As teclas subiram: o primeiro entra, e o segundo logo depois.
    assert!(m.toca(DIGITAR));
    assert_eq!(m.escrito(), "n1 ");
    m.rabo();
    m.motor();
    assert_eq!((m.fase(), m.escrito()), (Fase::Parado, "n1 n2 ".into()));
    assert_eq!(m.microfones(), (0, 0));
}
/// Com um toque nada está apertado, e a área de trabalho pode estar na frente: o aviso de que não há onde escrever não toma o lugar da faixa
/// enquanto ela ouve.
#[test]
fn sem_onde_escrever_enquanto_fala() {
    let m = Mesa::nova();
    m.tocar();
    m.falar(1, 2.0);
    m.tocar();
    m.rabo();
    m.tocar();
    m.f.sem_onde.set(true);
    m.motor();
    assert_eq!(m.fase(), Fase::Ouvindo);
    m.conferir();
    m.falar(2, 2.0);
    m.toca(DIGITAR);
    assert_eq!(m.fase(), Fase::Ouvindo);
    m.tocar();
    m.conferir();
    m.rabo();
    m.motor();
    m.toca(DIGITAR);
    assert!(matches!(m.fase(), Fase::Recado(_)), "{:?}", m.fase());
    // Uma cópia só, com os dois: a segunda não leva a primeira embora.
    assert_eq!(*m.f.copiado.borrow(), ["n1 n2"]);
    assert_eq!((m.escrito(), m.microfones()), (String::new(), (0, 0)));
}
/// Sem a faixa ninguém vê que o microfone está aberto: o ditado não começa.
#[test]
fn a_faixa_nao_abre() {
    let m = Mesa::nova();
    m.f.sem_janela.set(true);
    for tocando in [false, true] {
        if tocando {
            m.tocar();
        } else {
            m.segurar();
        }
        assert_eq!(m.fase(), Fase::Parado);
        m.conferir();
        m.falar(1, 1.0);
        m.soltar();
        m.motor();
        assert_eq!((m.escrito(), m.esperando(), m.microfones()), (String::new(), 0, (0, 0)));
    }
    // A janela voltou a abrir: tudo como antes.
    m.f.sem_janela.set(false);
    m.segurar();
    m.falar(2, 1.0);
    m.soltar();
    m.rabo();
    m.motor();
    assert_eq!(m.escrito(), "n2 ");
}
/// Um fone sem fio leva um segundo ou mais para abrir, e o que você diz nesse tempo se perde: a faixa só diz que ouve quando ouve.
#[test]
fn so_diz_que_ouve_quando_ouve() {
    let m = Mesa::nova();
    let ouve = || m.c.com(|e| e.ouve).unwrap();
    m.segurar();
    assert!(!ouve());
    m.passar(1.0);
    m.manda(CHEGOU);
    assert!(!ouve());
    m.falar(1, 0.1);
    assert!(ouve());
    m.falar(1, 1.0);
    m.soltar();
    m.rabo();
    m.segurar();
    assert!(!ouve(), "outro ditado, outro microfone");
}
/// O fone que desliga no meio da fala não leva o que já foi dito.
#[test]
fn o_microfone_some_no_meio() {
    let m = Mesa::nova();
    m.segurar();
    m.falar(1, 5.0);
    m.sumir();
    m.manda(CHEGOU);
    assert_eq!(m.fase(), Fase::Escrevendo);
    m.motor();
    // As teclas ainda estão no dedo.
    assert_eq!(m.escrito(), "");
    m.soltar();
    m.toca(DIGITAR);
    assert_eq!((m.fase(), m.escrito()), (Fase::Recado("sumiu".into()), "n1 ".into()));
    m.conferir();
    // Passado o aviso, tudo volta ao começo.
    assert!(m.toca(RECADO));
    m.segurar();
    m.falar(2, 1.0);
    m.soltar();
    m.rabo();
    m.motor();
    assert_eq!((m.fase(), m.escrito()), (Fase::Parado, "n1 n2 ".into()));
}
/// Sem nada que valha a pena escrever, só o aviso.
#[test]
fn o_microfone_some_logo_no_comeco() {
    for s in [0.0, 0.2] {
        let m = Mesa::nova();
        m.tocar();
        m.falar(1, s);
        m.sumir();
        m.manda(CHEGOU);
        assert_eq!(m.fase(), Fase::Recado("sumiu".into()), "{s}");
        m.conferir();
        m.motor();
        m.toca(DIGITAR);
        assert_eq!((m.escrito(), m.esperando()), (String::new(), 0));
        assert!(!m.toca(PRAZO));
    }
}
/// As teclas já subiram e o microfone nem chegou a abrir: não é "não ouvi nada", é o microfone.
#[test]
fn o_microfone_nao_abre_e_as_teclas_ja_subiram() {
    let m = Mesa::nova();
    m.segurar();
    m.passar(1.0);
    m.soltar();
    assert_eq!(m.fase(), Fase::Escrevendo);
    m.sumir();
    m.manda(CHEGOU);
    assert_eq!(m.fase(), Fase::Recado("sumiu".into()));
    assert_eq!(m.esperando(), 0);
    assert!(!m.toca(PRAZO));
    m.motor();
    assert_eq!(m.fase(), Fase::Recado("sumiu".into()));
}
/// A falha do microfone anterior ainda estava na fila quando as teclas desceram de novo: o de agora não tem nada com isso.
#[test]
fn a_falha_do_microfone_anterior() {
    let m = Mesa::nova();
    m.segurar();
    m.falar(1, 1.0);
    m.soltar();
    m.sumir();
    m.segurar();
    m.manda(CHEGOU);
    assert_eq!(m.fase(), Fase::Ouvindo);
    m.conferir();
    m.falar(2, 1.0);
    m.soltar();
    m.rabo();
    m.motor();
    m.toca(DIGITAR);
    assert_eq!(m.escrito(), "n1 n2 ");
}
/// Você desistiu com a falha ainda na fila: ela não conta mais, e o texto do ditado anterior continua a caminho.
#[test]
fn a_falha_de_um_ditado_jogado_fora() {
    let m = Mesa::nova();
    m.segurar();
    m.falar(1, 1.0);
    m.soltar();
    m.rabo();
    m.segurar();
    m.falar(2, 1.0);
    m.sumir();
    m.manda(DESISTIR);
    m.manda(CHEGOU);
    assert_eq!((m.fase(), m.esperando()), (Fase::Parado, 1));
    m.f.presas.set(false);
    m.motor();
    assert_eq!(m.escrito(), "n1 ");
}
/// O motor sai sozinho depois de um tempo parado. Se as teclas descem bem nessa hora, outro assume do começo da fala, sem culpar a placa
/// de vídeo.
#[test]
fn o_motor_ia_saindo_quando_voce_falou() {
    let m = Mesa::nova();
    m.segurar();
    m.falar(1, 1.0);
    m.acabar_motor(true);
    assert_eq!(m.fase(), Fase::Ouvindo);
    m.conferir();
    assert_eq!((m.motores(), m.f.placa_falhou.get()), ((2, false), 0));
    m.falar(2, 1.0);
    m.soltar();
    m.rabo();
    m.motor();
    assert_eq!((m.fase(), m.escrito()), (Fase::Parado, "n1+n2 ".into()));
    // Sem ninguém falando, ele só vai embora.
    m.acabar_motor(true);
    assert_eq!((m.motores().0, m.fase()), (2, Fase::Parado));
    m.segurar();
    assert_eq!(m.motores(), (3, false));
}
/// Caiu no meio, com dois ditados sem resposta e outro sendo falado: o motor seguinte recebe os três, na ordem, e só usa o processador.
#[test]
fn o_motor_cai_com_ditados_pendentes() {
    let m = Mesa::nova();
    for n in [1, 2] {
        m.segurar();
        m.falar(n, 1.0);
        m.soltar();
        m.rabo();
    }
    m.segurar();
    m.falar(3, 1.0);
    m.acabar_motor(false);
    assert_eq!((m.fase(), m.motores(), m.f.placa_falhou.get()), (Fase::Ouvindo, (2, true), 1));
    m.conferir();
    m.falar(4, 1.0);
    m.soltar();
    m.rabo();
    m.motor();
    assert_eq!((m.fase(), m.escrito()), (Fase::Parado, "n1 n2 n3+n4 ".into()));
    assert!(m.esperando() == 0 && m.armado(PRAZO).is_none());
}
/// Caiu de novo: desiste e diz, com o microfone fechado.
#[test]
fn o_motor_cai_duas_vezes() {
    let m = Mesa::nova();
    m.segurar();
    m.falar(1, 1.0);
    m.acabar_motor(false);
    m.falar(1, 1.0);
    m.acabar_motor(false);
    assert!(matches!(m.fase(), Fase::Recado(_)), "{:?}", m.fase());
    m.conferir();
    assert_eq!((m.esperando(), m.microfones(), m.motores().0), (0, (0, 0), 2));
    // O próximo ditado começa do zero.
    m.segurar();
    m.falar(2, 1.0);
    m.soltar();
    m.rabo();
    m.motor();
    assert_eq!(m.escrito(), "n2 ");
}
/// O relógio que declara o motor travado só corre a sério depois que ele abriu: carregar o modelo e compilar para a placa de vídeo pode
/// demorar na primeira vez.
#[test]
fn o_prazo_conta_de_quando_o_motor_abre() {
    let m = Mesa::nova();
    m.f.trava.set(true);
    m.segurar();
    m.falar(1, 8.0);
    m.soltar();
    m.rabo();
    assert!(m.armado(PRAZO).unwrap() >= 60_000, "{:?}", m.armado(PRAZO));
    (m.f.motores.borrow()[0].avisar)(Noticia::Chegou(Resposta::Pronto));
    m.manda(CHEGOU);
    assert_eq!(m.armado(PRAZO), Some(prazo(true, 8.0, false)));
    // Não respondeu: outro, só com o processador, com o dobro do tempo.
    m.toca(PRAZO);
    assert_eq!((m.fase(), m.motores(), m.f.placa_falhou.get()), (Fase::Escrevendo, (2, true), 1));
    (m.f.motores.borrow()[1].avisar)(Noticia::Chegou(Resposta::Pronto));
    m.manda(CHEGOU);
    assert_eq!(m.armado(PRAZO), Some(prazo(true, 8.0, true)));
    m.f.motores.borrow_mut()[1].parado = false;
    m.motor();
    assert_eq!((m.fase(), m.escrito()), (Fase::Parado, "n1 ".into()));
}
/// Gestos ao acaso, em qualquer ordem, com o microfone sumindo e o motor caindo: o microfone nunca fica aberto sem a faixa, e cada ditado
/// que valeu sai uma vez, na ordem.
#[test]
fn gestos_ao_acaso() {
    for semente in 1..=150u32 {
        let m = Mesa::nova();
        let mut x = semente.wrapping_mul(2_654_435_761) | 1;
        let mut dado = move |n: u32| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x % n
        };
        // O número do ditado em andamento, quanto som já houve nele, e os que têm de sair.
        let (mut n, mut falou, mut valem) = (0, 0.0, vec![]);
        for passo in 0..=80 {
            let (ouvia, antes) = (m.fase() == Fase::Ouvindo, m.f.aparelhos.borrow().len());
            let gesto = dado(14);
            match gesto {
                // No fim, tudo solto e com onde escrever.
                _ if passo == 80 => {
                    m.f.sem_onde.set(false);
                    m.passar(1.0);
                    m.soltar();
                }
                0 | 1 => m.segurar(),
                2 | 3 => m.soltar(),
                4 => m.tocar(),
                5 if dado(3) == 0 => m.manda(DESISTIR),
                6 | 7 if ouvia => {
                    let s = 0.1 + dado(5) as f64 * 0.1;
                    falou += s;
                    m.falar(n, s);
                }
                8 => m.rabo(),
                9 => m.motor(),
                10 => m.f.sem_onde.set(dado(2) == 0),
                // No rabo ele ainda entrega o que ouviu: só some de vez quem está ouvindo.
                11 if ouvia => {
                    m.sumir();
                    m.manda(CHEGOU);
                }
                // A segunda queda seguida desiste de tudo, e diz: aqui só se conta o que não pode se perder.
                12 if dado(2) == 0 => m.acabar_motor(dado(2) == 0 || m.c.refeito.get()),
                _ => {
                    m.toca([DIGITAR, RECADO, VIGIA][dado(3) as usize]);
                }
            }
            m.passar(0.05);
            m.conferir();
            if ouvia && m.fase() == Fase::Escrevendo && falou > 0.0 {
                valem.push(format!("n{n}"));
            }
            if gesto <= 4 && m.f.aparelhos.borrow().len() > antes {
                (n, falou) = (n + 1, 0.0);
            }
        }
        for _ in 0..3 {
            m.rabo();
            m.motor();
            m.toca(DIGITAR);
        }
        m.conferir();
        let saiu: Vec<String> = m.f.saida.borrow().split_whitespace().map(Into::into).collect();
        assert_eq!(saiu, valem, "semente {semente}");
        assert!(m.microfones() == (0, 0) && !m.toca(DIGITAR), "semente {semente}");
    }
}
