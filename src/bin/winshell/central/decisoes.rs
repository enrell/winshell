//! O que a central decide, separado do que ela faz: contas sobre o estado, sem perguntar nada ao Windows. É o que os testes conferem.
use crate::{estado::Estado, telas::visao};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

/// A barra e o Dock que se escondem sozinhos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recolher {
    /// Não há o que esconder: a escolha é ficar à mostra, já está escondido ou há algo em tela cheia. Quem o trouxer de volta pergunta de novo.
    Nao,
    /// Está em uso: olha outra vez daqui a pouco. Assim ninguém precisa se lembrar de avisar que acabou.
    Depois,
    Ja,
}
fn recolher(pode: bool, em_uso: bool) -> Recolher {
    match (pode, em_uso) {
        (false, _) => Recolher::Nao,
        (true, true) => Recolher::Depois,
        (true, false) => Recolher::Ja,
    }
}
/// Uma janela que pisca segura a barra por uns segundos, para dar tempo de ver qual é.
fn chama(e: &Estado) -> bool {
    e.piscando.iter().any(|p| e.agora - p.1 < 4.0)
}
/// `usando`: o ponteiro está nela, ou algo nosso está sendo arrastado.
pub fn recolher_barra(e: &Estado, usando: bool) -> Recolher {
    recolher(e.ap.barra_esconde && e.visivel && !e.cheia, usando || chama(e) || e.painel.is_some() || e.previa.aberta || e.teclado || e.copias.aberto)
}
pub fn recolher_doca(e: &Estado, usando: bool) -> Recolher {
    let dele = e.de_baixo && e.painel.is_some() || e.previa.da_doca && e.previa.aberta || e.visao.is_some() || !e.pulando.is_empty();
    recolher(e.doca_cfg.esconde && e.doca_visivel && !e.cheia, usando || chama(e) || dele)
}

/// O que se vê das janelas agora. Com tudo fechado, só o título da que está na frente aparece: um programa lá atrás que troca o dele a cada
/// segundo não faz a barra se redesenhar.
pub fn vista(e: &Estado) -> impl PartialEq {
    let todas = e.painel.is_some() || e.previa.aberta || e.visao.is_some();
    let l = e.janelas.iter().map(|j| (j.h, j.chave.clone(), (todas || j.h == e.frente).then(|| j.titulo.clone()))).collect::<Vec<_>>();
    (e.frente, l)
}
/// Outro programa está na frente, e para nós o teclado ainda é daqui. `desde`: quando foi pedido; ele leva um instante para vir.
/// Um painel que ficou sem ele ainda serve ao mouse, e só fecha se você trocou de programa. Devolve se algo mudou.
pub fn largar_teclado(e: &mut Estado, desde: f64, trocou: bool) -> bool {
    if e.agora - desde <= 0.4 {
        return false;
    }
    let painel = trocou && e.painel.is_some() && !e.fechando;
    if painel {
        e.fechar_painel();
    }
    std::mem::take(&mut e.teclado) || painel
}

/// Win+Q com algo nosso na frente: fecha o que estiver aberto.
pub fn fechar_o_nosso(e: &mut Estado) {
    visao::sair(e, None);
    e.fechar_painel();
}
/// Outro monitor, tamanho ou escala: o que estava aberto foi feito para a tela de antes. Todas as janelas à mostra somem na hora, sem a volta:
/// elas já não estão onde foram vistas.
pub fn outra_tela(e: &mut Estado) {
    e.previa = Default::default();
    e.fechar_painel();
    e.visao = None;
    e.mudou = true;
}

/// O histórico de cópias e a voz são outros programas: a barra os abre, e os reabre se eles caírem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cuidado {
    Nada,
    Abrir,
    /// Caiu vezes demais: chega de insistir.
    Desistir,
}
/// Quantas vezes seguidas um deles foi aberto sem atender depois, e quando foi a última.
#[derive(Clone, Copy, Debug, Default)]
pub struct Aberto {
    vezes: u8,
    em: Option<Instant>,
}
impl Aberto {
    /// Acabou de ser aberto por um pedido seu: não conta como queda.
    pub fn agora() -> Aberto {
        Aberto { vezes: 0, em: Some(Instant::now()) }
    }
}
/// Quanto um deles pode levar para criar a janela que atende. Ao entrar no Windows o disco está ocupado.
const NASCE: Duration = Duration::from_secs(10);
/// `atende`: o recado chegou a ele.
pub fn cuidar(a: &Cell<Aberto>, atende: bool, agora: Instant) -> Cuidado {
    let Aberto { vezes, em } = a.get();
    if atende {
        a.set(Aberto::default());
        return Cuidado::Nada;
    }
    // Ainda está nascendo: abrir outro agora faria dois.
    if em.is_some_and(|t| agora.saturating_duration_since(t) < NASCE) {
        return Cuidado::Nada;
    }
    if vezes >= 3 {
        return Cuidado::Desistir;
    }
    a.set(Aberto { vezes: vezes + 1, em: Some(agora) });
    Cuidado::Abrir
}

#[cfg(all(test, debug_assertions))]
mod testes {
    use super::*;
    use crate::{
        acao::Acao,
        estado::{Painel, Previa, Visao},
    };
    fn que_se_esconde() -> Estado {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        e.ap.barra_esconde = true;
        e.doca_cfg.esconde = true;
        e.agora = 100.0;
        e
    }
    fn dois(e: &Estado) -> (Recolher, Recolher) {
        (recolher_barra(e, false), recolher_doca(e, false))
    }
    use Recolher::*;
    #[test]
    fn parada_se_esconde() {
        let mut e = que_se_esconde();
        assert_eq!(dois(&e), (Ja, Ja));
        assert_eq!((recolher_barra(&e, true), recolher_doca(&e, true)), (Depois, Depois), "o ponteiro está em cima");
        // Escondidas, não há o que esconder; fixas, também não.
        (e.visivel, e.doca_visivel) = (false, false);
        assert_eq!((recolher_barra(&e, true), recolher_doca(&e, true)), (Nao, Nao));
        let mut e = que_se_esconde();
        (e.ap.barra_esconde, e.doca_cfg.esconde) = (false, false);
        assert_eq!(dois(&e), (Nao, Nao));
    }
    /// Em tela cheia ninguém olha; ao sair dela, os dois voltam a poder se esconder, e é preciso perguntar de novo.
    #[test]
    fn tela_cheia_adia() {
        let mut e = que_se_esconde();
        e.cheia = true;
        assert_eq!(dois(&e), (Nao, Nao));
        e.cheia = false;
        assert_eq!(dois(&e), (Ja, Ja));
    }
    /// O que prende a barra e o Dock. Enquanto durar, a resposta é "depois", nunca "não": ninguém avisa quando acaba.
    #[test]
    fn em_uso_espera() {
        type Muda = fn(&mut Estado);
        let casos: [(&str, Muda, (Recolher, Recolher)); 10] = [
            ("painel da barra", |e| e.abrir_painel(Painel::Rapido), (Depois, Ja)),
            ("menu do Dock", |e| (e.painel, e.de_baixo) = (Some(Painel::Programa("nav".into())), true), (Depois, Depois)),
            ("prévia da barra", |e| e.previa = Previa { aberta: true, ..Default::default() }, (Depois, Ja)),
            ("prévia do Dock", |e| e.previa = Previa { aberta: true, da_doca: true, ..Default::default() }, (Depois, Depois)),
            ("prévia que ainda espera", |e| e.previa = Previa { chave: "nav".into(), da_doca: true, ..Default::default() }, (Ja, Ja)),
            ("teclado na barra", |e| e.teclado = true, (Depois, Ja)),
            ("painel do que você copiou", |e| e.copias.aberto = true, (Depois, Ja)),
            ("todas as janelas", |e| e.visao = Some(Visao::default()), (Ja, Depois)),
            ("programa abrindo", |e| e.pular("nav"), (Ja, Depois)),
            ("janela que acabou de piscar", |e| e.piscando = vec![(2, 97.0)], (Depois, Depois)),
        ];
        for (nome, muda, certo) in casos {
            let mut e = que_se_esconde();
            muda(&mut e);
            assert_eq!(dois(&e), certo, "{nome}");
        }
        // Quem pisca há tempos já foi visto.
        let mut e = que_se_esconde();
        e.piscando = vec![(2, 95.0)];
        assert_eq!(dois(&e), (Ja, Ja));
    }
    #[test]
    fn so_o_que_aparece_redesenha() {
        let mut e = que_se_esconde();
        let troca = |e: &mut Estado, h: isize, titulo: &str| {
            let antes = vista(e);
            let mut l = e.janelas.clone();
            l.iter_mut().find(|j| j.h == h).unwrap().titulo = titulo.into();
            let f = e.frente;
            assert!(e.por_janelas(l, f));
            antes != vista(e)
        };
        // A barra mostra o nome da que está na frente, e nenhum outro.
        assert!(troca(&mut e, 1, "Projects - 2"));
        assert!(!troca(&mut e, 5, "Terminal: 10%"));
        // Com a prévia, um painel ou todas as janelas à mostra, os outros também aparecem.
        e.previa.aberta = true;
        assert!(troca(&mut e, 5, "Terminal: 20%"));
        e.previa.aberta = false;
        e.abrir_painel(Painel::Iniciar);
        assert!(troca(&mut e, 5, "Terminal: 30%"));
        e.soltar_painel();
        e.visao = Some(Visao::default());
        assert!(troca(&mut e, 5, "Terminal: 40%"));
        e.visao = None;
        // Outra janela na frente, uma a menos, ou nada.
        for (l, f, muda) in [(e.janelas.clone(), 5, true), (e.janelas[1..].to_vec(), 5, true), (e.janelas[1..].to_vec(), 5, false)] {
            let antes = vista(&e);
            e.por_janelas(l, f);
            assert_eq!(antes != vista(&e), muda);
        }
    }
    #[test]
    fn teclado_que_nao_chegou() {
        let mut e = que_se_esconde();
        assert!(!largar_teclado(&mut e, 0.0, true), "nada nosso pediu o teclado");
        for trocou in [false, true] {
            e.teclado = true;
            assert!(!largar_teclado(&mut e, 99.8, trocou) && e.teclado, "ele ainda pode estar vindo");
            assert!(largar_teclado(&mut e, 99.0, trocou) && !e.teclado);
            assert!(!largar_teclado(&mut e, 99.0, trocou), "uma vez só");
        }
        e.abrir_painel(Painel::Rapido);
        assert!(!largar_teclado(&mut e, 99.8, true));
        assert!(!largar_teclado(&mut e, 99.0, false) && e.aberto(&Painel::Rapido), "o mouse ainda o usa");
        assert!(largar_teclado(&mut e, 99.0, true) && !e.aberto(&Painel::Rapido));
        assert!(!largar_teclado(&mut e, 99.0, true), "já está de saída");
    }
    #[test]
    fn win_q_fecha_o_que_for_nosso() {
        let mut e = que_se_esconde();
        e.visao = Some(Visao::default());
        fechar_o_nosso(&mut e);
        assert!(e.visao.as_ref().is_some_and(|v| v.fechando) && e.mudou);
        assert_eq!(e.acoes, [Acao::Devolver]);
        let mut e = que_se_esconde();
        e.abrir_painel(Painel::Uso);
        fechar_o_nosso(&mut e);
        assert!(e.fechando && e.visao.is_none() && e.acoes.is_empty());
    }
    #[test]
    fn outra_tela_nao_herda_nada_aberto() {
        let mut e = que_se_esconde();
        e.previa = Previa { aberta: true, chave: "nav".into(), ..Default::default() };
        e.visao = Some(Visao::default());
        outra_tela(&mut e);
        assert!(e.visao.is_none() && e.previa == Previa::default() && e.mudou);
        e.abrir_painel(Painel::Iniciar);
        outra_tela(&mut e);
        assert!(!e.aberto(&Painel::Iniciar) && e.fechando);
    }
    #[test]
    fn programa_que_cai_e_reaberto_tres_vezes() {
        let (a, t) = (Cell::new(Aberto::default()), Instant::now());
        let s = |n: u64| t + Duration::from_secs(n);
        // Nascendo, ele ainda não atende: uma rajada de avisos não abre o segundo.
        assert_eq!(cuidar(&a, false, s(0)), Cuidado::Abrir);
        for n in [0, 1, 5, 9] {
            assert_eq!(cuidar(&a, false, s(n)), Cuidado::Nada, "{n} s");
        }
        assert_eq!(cuidar(&a, false, s(60)), Cuidado::Abrir);
        assert_eq!(cuidar(&a, false, s(120)), Cuidado::Abrir);
        assert_eq!(cuidar(&a, false, s(180)), Cuidado::Desistir);
        assert_eq!(cuidar(&a, false, s(240)), Cuidado::Desistir);
        // Apareceu, mesmo que aberto à mão: a conta recomeça.
        assert_eq!(cuidar(&a, true, s(300)), Cuidado::Nada);
        assert_eq!(cuidar(&a, false, s(360)), Cuidado::Abrir);
        // Aberto agora por um atalho seu.
        a.set(Aberto::agora());
        assert_eq!(cuidar(&a, false, Instant::now()), Cuidado::Nada);
        assert_eq!(cuidar(&a, false, Instant::now() + NASCE), Cuidado::Abrir);
    }
}
