//! A janela do instalador na memória. Nada é instalado, baixado nem aberto: o que seria feito só fica anotado.
use super::Tela;
use crate::{
    novidade::Novidade,
    passos::Escolhas,
    trabalho::Pedido,
};
use std::cell::RefCell;
use winshell::{
    idioma::Idioma,
    ui::{roteiro::Palco, *},
};

thread_local!(static FEITO: RefCell<Vec<String>> = const { RefCell::new(vec![]) });
pub fn anotar(o_que: impl Into<String>) {
    FEITO.with_borrow_mut(|v| v.push(o_que.into()));
}
/// O pedido com as escolhas, na ordem: abrir com o Windows, abrir pastas, trocar os programas do Windows.
pub fn pedir(p: Pedido, e: Escolhas) {
    anotar(format!("{p:?} {}{}{}", e.iniciar as u8, e.pastas as u8, e.nativos as u8));
}
fn feito() -> Vec<String> {
    FEITO.take()
}

const CASOS: [&str; 11] = ["novo", "atualizar", "mudar", "remover", "removido", "antigo", "fazendo", "pronto", "aviso", "falhou", "recusado"];
fn tela(caso: &str) -> Tela {
    let mut t = Tela { pedido: Pedido::Instalar, completo: true, antes: None, escolhas: Escolhas::default(), andamento: Default::default(), serve: true, ja: false };
    match caso {
        "reinstalar" => t.antes = Some(env!("CARGO_PKG_VERSION").into()),
        "sem numero" => t.antes = Some(String::new()),
        c => t.exemplo(c),
    }
    t
}
fn palco(l: f32, a: f32) -> Palco {
    let mut p = Palco::novo(Opcoes { l, a, ..Default::default() });
    // O que o Windows diria, e o nome de cada idioma no próprio idioma.
    p.da_pessoa = vec![
        "taskmgr.exe already opens another program, so it was left alone.".into(),
        r"C:\Program Files\winshell\winshell.exe: There is not enough space on the disk. (os error 112)".into(),
    ];
    p.da_pessoa.extend(Idioma::TODOS.map(|i| i.nome().to_string()));
    p
}
#[track_caller]
fn sem_defeito(p: &Palco, onde: &str) {
    let (d, c) = (p.defeitos(), p.cortados());
    assert!(d.is_empty() && c.is_empty(), "{onde}: {d:?} {c:?}");
}

/// Todas as telas, no tamanho de abrir e no menor, em 100% e 150%.
#[test]
fn todas_as_telas_cabem() {
    for (l, a) in [(860.0, 560.0), (760.0, 540.0)] {
        let mut p = palco(l, a);
        for escala in ["1", "1.5"] {
            for caso in CASOS.into_iter().chain(["reinstalar", "sem numero"]) {
                p.mandar(&mut tela(caso), &format!("escala {escala}; assenta; passa 600; assenta"));
                sem_defeito(&p, &format!("{caso} {l}x{a} x{escala}"));
            }
        }
    }
    assert!(feito().is_empty());
}

#[test]
fn o_pedido_leva_o_que_a_pessoa_escolheu() {
    let (mut t, mut p) = (tela("novo"), palco(860.0, 560.0));
    p.mandar(&mut t, &format!("assenta; clique_em {}; assenta; clique_em {}; assenta", t!("Start with Windows"), t!("Replace Task Manager and Notepad")));
    assert!(feito().is_empty(), "mudar uma escolha não começa nada");
    p.mandar(&mut t, &format!("clique_em {}; assenta", t!("Install")));
    assert_eq!(feito(), ["Instalar 011"]);
}

#[test]
fn remover_pergunta_antes() {
    let (mut t, mut p) = (tela("atualizar"), palco(860.0, 560.0));
    p.mandar(&mut t, &format!("assenta; clique_em {}; assenta", t!("Remove")));
    assert!(feito().is_empty() && t.pedido == Pedido::Remover, "um clique só leva à pergunta");
    sem_defeito(&p, "a pergunta de remover");
    p.mandar(&mut t, &format!("clique_em {}; assenta", t!("Cancel")));
    assert!(feito().is_empty());
    p.mandar(&mut t, &format!("clique_em {}; assenta", t!("Remove")));
    assert_eq!(feito(), ["Remover 110"]);
}

#[test]
fn tentar_de_novo_repete_o_pedido_e_no_meio_dele_nao_fecha() {
    let (mut t, mut p) = (tela("falhou"), palco(860.0, 560.0));
    assert!(t.fechar(Punho { h: Default::default() }));
    p.mandar(&mut t, &format!("assenta; clique_em {}; assenta", t!("Try again")));
    assert_eq!(feito(), ["Instalar 110"]);
    assert!(!tela("fazendo").fechar(Punho { h: Default::default() }), "fechar no meio da troca deixaria o winshell pela metade");
}

#[test]
fn quem_ja_disse_sim_nao_responde_de_novo() {
    let (mut t, mut p) = (tela("atualizar"), palco(860.0, 560.0));
    t.ja = true;
    p.mandar(&mut t, "assenta; passa 500; assenta");
    assert_eq!(feito(), ["Instalar 110"], "uma vez só");
}

/// Num Windows antigo não há o que escolher.
#[test]
fn no_windows_antigo_so_da_para_fechar() {
    let (mut t, mut p) = (tela("antigo"), palco(860.0, 560.0));
    p.mandar(&mut t, "assenta");
    assert!(!p.tem(t!("Install")) && p.tem(t!("Close")));
}

#[test]
fn gestos_ao_acaso_nao_derrubam() {
    let mut p = palco(760.0, 540.0);
    for (i, caso) in CASOS.into_iter().enumerate() {
        p.macaco(&mut tela(caso), i as u32 + 1, 250);
    }
    feito();
}

fn novidade(caso: &str) -> Novidade {
    Novidade::nova(&["--caso".into(), caso.into()])
}

#[test]
fn a_janela_de_atualizacao_cabe_e_so_age_no_clique() {
    for (l, a) in [(860.0, 560.0), (760.0, 540.0)] {
        let mut p = palco(l, a);
        for caso in ["procurando", "achou", "baixando", "em-dia", "falhou"] {
            p.mandar(&mut novidade(caso), "assenta; passa 600; assenta");
            sem_defeito(&p, &format!("{caso} {l}x{a}"));
        }
    }
    assert!(feito().is_empty());
    let mut p = palco(860.0, 560.0);
    p.mandar(&mut Novidade::default(), "assenta; passa 300");
    assert_eq!(feito(), ["procurar"], "ao abrir procura, uma vez só");
    p.mandar(&mut novidade("achou"), &format!("assenta; clique_em {}; assenta", t!("Update")));
    assert_eq!(feito(), ["baixar 9.0.0"]);
    p.mandar(&mut novidade("achou"), &format!("assenta; clique_em {}; clique_em {}; assenta", t!("What's new"), t!("Skip this version")));
    assert!(feito().is_empty(), "abrir a página e pular não baixam nada");
    p.mandar(&mut novidade("falhou"), &format!("assenta; clique_em {}; assenta", t!("Try again")));
    assert_eq!(feito(), ["procurar"]);
}
