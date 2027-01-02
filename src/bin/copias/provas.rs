//! O painel inteiro na memória, com um serviço de mentira (`amostra`): o que se vê e o que se pede a cada gesto. O histórico de verdade não é aberto.
use crate::{
    amostra,
    ensaio::Mesa,
    estado::Estado,
    servico::{Chegou, Linha, Situacao},
};
use std::sync::Arc;
use winshell::{
    copias::{item::Meta, permissoes::Regra},
    ui::{roteiro::Palco, *},
};

/// O palco vem por último porque a placa de vídeo sai depois do programa.
struct Painel {
    m: Mesa,
    p: Palco,
}
impl Painel {
    fn novo(caso: &str) -> Painel {
        Painel::em(caso, 1280.0, 800.0)
    }
    fn em(caso: &str, l: f32, a: f32) -> Painel {
        let mut p = Palco::novo(Opcoes { l, a, tipo: Tipo::Flutuante { foco: true }, ..Default::default() });
        let mut e = Estado::novo(true);
        amostra::por(&mut e);
        if !caso.is_empty() {
            amostra::caso(&mut e, caso);
        }
        // O que se copiou pode estar em qualquer idioma. Alguns nomes do exemplo são também palavras do programa: aqui são trocados.
        for i in &mut e.itens {
            let sem = |t: &str| t.replace("Code.exe", "Zeta.exe").replace("notepad.exe", "Zeta.exe").replace("List:", "Zeta:");
            *i = Arc::new(Linha::nova(i.id, Arc::new(Meta { origem: sem(&i.meta.origem), resumo: sem(&i.meta.resumo), ..(*i.meta).clone() })));
        }
        p.da_pessoa = e.itens.iter().flat_map(|i| [i.titulo.clone(), i.meta.resumo.clone()]).collect();
        e.abrir();
        let mut x = Painel { m: Mesa(e), p };
        x.mandar("assenta");
        x
    }
    #[track_caller]
    fn mandar(&mut self, r: &str) {
        self.p.mandar(&mut self.m, r);
    }
    fn e(&mut self) -> &mut Estado {
        &mut self.m.0
    }
    fn chega(&mut self, c: Chegou) {
        self.e().chegou(c);
        self.mandar("assenta");
    }
    #[track_caller]
    fn sem_defeitos(&self, onde: &str) {
        assert!(self.p.defeitos().is_empty(), "{onde}: {:#?}", self.p.defeitos());
    }
    /// Este texto está à vista.
    fn le(&self, t: &str) -> bool {
        self.p.textos().contains(&t)
    }
    fn titulos(&mut self) -> Vec<String> {
        self.e().achados.iter().map(|i| i.titulo.clone()).collect()
    }
}
const CASOS: [&str; 7] = ["", "vazio", "nomes", "uso", "codigo", "parada", "erro"];

#[test]
fn abre_em_todo_caso() {
    std::thread::scope(|s| {
        for caso in CASOS {
            s.spawn(move || {
                // Cabe também em uma tela pequena, onde some o lado da prévia.
                for (l, a) in [(1280.0, 800.0), (640.0, 480.0)] {
                    let mut x = Painel::em(caso, l, a);
                    x.sem_defeitos(&format!("{caso:?} {l}"));
                    assert!(x.p.tem(t!("Who reads what you copy")) == (x.e().situacao == Situacao::Pronta), "{caso}");
                    if x.e().situacao == Situacao::Pronta {
                        x.mandar(&format!("clique_em {}; assenta", t!("Who reads what you copy")));
                        x.sem_defeitos(&format!("programas, {caso:?} {l}"));
                        // Esc volta; outro Esc fecha.
                        x.mandar("tecla esc; assenta");
                        assert!(!x.e().vendo_programas && x.e().aberto);
                    }
                    x.mandar("tecla esc; assenta");
                    assert!(!x.e().aberto, "{caso} {l}: Esc não fechou");
                }
            });
        }
    });
}
#[test]
fn escolher_buscar_e_apagar() {
    let mut x = Painel::novo("");
    let n = x.titulos().len();
    x.mandar("texto cargo; assenta");
    assert_eq!(x.titulos(), ["cargo test --locked"]);
    x.mandar("tecla esc; assenta");
    assert_eq!(x.titulos().len(), n, "Esc limpa a busca antes de fechar");
    x.mandar("tecla baixo; tecla baixo; tecla cima; assenta");
    assert_eq!(x.e().escolhido, 1);
    // Shift+Delete pergunta; só o segundo apaga, e só o escolhido.
    let fora = x.titulos()[1].clone();
    x.mandar("tecla shift+delete; assenta");
    assert!(x.titulos().len() == n && x.p.tem(t!("Delete it")));
    x.mandar("tecla shift+delete; assenta");
    assert!(x.titulos().len() == n - 1 && !x.titulos().contains(&fora));
    // Quem perguntou e demorou, pergunta de novo.
    x.mandar("tecla shift+delete; passa 3500; tecla shift+delete; assenta");
    assert_eq!(x.titulos().len(), n - 1);
    x.p.pedidos.clear();
    x.mandar("tecla ctrl+enter; assenta");
    assert!(x.p.pedidos.contains(&"usar só o texto") && !x.e().aberto, "{:?}", x.p.pedidos);
}
#[test]
fn sem_o_codigo() {
    let mut x = Painel::novo("codigo");
    // Um código errado continua no campo, para consertar.
    x.mandar("texto 0123-45; tecla enter; assenta");
    assert_eq!((x.e().situacao.clone(), x.e().campo.texto().to_string()), (Situacao::PrecisaCodigo { errado: true }, "0123-45".into()));
    assert!(x.le(t!("This code doesn't open the history")));
    // Primeiro explica, e Esc volta sem fazer nada.
    x.mandar(&format!("clique_em {}; assenta", t!("I don't have the code")));
    assert!(x.le(t!("Start a new history?")) && !x.p.pedidos.contains(&"começar outro histórico"));
    x.sem_defeitos("começar outro");
    x.mandar("tecla esc; assenta");
    assert!(x.e().aberto && x.p.tem(t!("Open with the code")));
    x.mandar(&format!("clique_em {}; assenta; clique_em {}; assenta", t!("I don't have the code"), t!("Start a new history")));
    assert!(x.p.pedidos.contains(&"começar outro histórico"));
    assert!(x.e().situacao == Situacao::Pronta && x.le(t!("Nothing copied yet")));
    // Não deu: o aviso aparece ali mesmo.
    let mut x = Painel::novo("codigo");
    x.chega(Chegou::Falhou("disco cheio".into()));
    assert!(x.le("disco cheio"));
}
#[test]
fn a_falha_espera_ser_vista() {
    let mut x = Painel::novo("");
    x.mandar("tecla esc; assenta");
    assert!(!x.e().aberto);
    let a_vista = |x: &Painel| x.le("não guardei");
    // Com o painel fechado, o tempo passa e o aviso não.
    x.chega(Chegou::Perdida("não guardei".into()));
    x.mandar("passa 20000");
    x.e().abrir();
    x.mandar("assenta");
    assert!(a_vista(&x), "a falha sumiu ao abrir");
    x.mandar("passa 7000");
    assert!(a_vista(&x));
    x.mandar("passa 2000");
    assert!(!a_vista(&x) && x.e().falha.is_none(), "sai sozinha");
    // Vista uma vez, não volta ao reabrir. Uma cópia guardada também a tira.
    x.chega(Chegou::Perdida("não guardei".into()));
    x.mandar("tecla esc; assenta");
    x.e().abrir();
    x.mandar("assenta");
    assert!(!a_vista(&x));
    // Na vista dos programas ela também aparece.
    x.mandar(&format!("clique_em {}; assenta", t!("Who reads what you copy")));
    x.chega(Chegou::Falhou("não guardei".into()));
    assert!(a_vista(&x));
}
#[test]
fn avisos_de_falha_cabem() {
    let e = "There is not enough space on the disk. (os error 112)";
    for m in [
        t!("The last copy wasn't saved: another program kept the clipboard busy.").to_string(),
        t!("Another program is using the clipboard. Try again.").into(),
        tf!("The last copy wasn't saved: {e}", e),
    ] {
        let mut x = Painel::novo("");
        x.p.da_pessoa.push(m.clone());
        x.chega(Chegou::Perdida(m.clone()));
        assert!(x.le(&m) && !m.contains('{'), "{m}");
        assert!(!x.p.cortados().contains(&m.as_str()), "cortado: {m}");
    }
}
#[test]
fn liberar_quem_nao_se_identifica() {
    let mut x = Painel::novo("");
    x.mandar(&format!("clique_em {}; assenta", t!("Who reads what you copy")));
    let nome = t!("Unidentified program");
    assert!(x.le(nome));
    x.mandar(&format!("clique_em {}; assenta", tf!("{nome} can read on its own", nome)));
    assert!(x.e().programas.contains(&(String::new(), Regra::Permitido)), "{:?}", x.e().programas);
    // Sem ninguém assim, a linha não existe.
    let mut x = Painel::novo("vazio");
    x.mandar(&format!("clique_em {}; assenta", t!("Who reads what you copy")));
    assert!(!x.le(nome));
}
/// Depois de se atualizar, o programa muda de pasta: continua em uma linha só, com a escolha que você fez.
#[test]
fn a_versao_nova_e_o_mesmo_programa() {
    let mut x = Painel::novo("vazio");
    x.e().programas = vec![(r"C:\Discord\app-1.0.1\Discord.exe".into(), Regra::Barrado)];
    x.e().tentaram = [(r"C:\Discord\app-1.0.2\Discord.exe".into(), 2), (r"C:\Discord\app-1.0.3\Discord.exe".into(), 3)].into();
    x.mandar(&format!("clique_em {}; assenta", t!("Who reads what you copy")));
    assert_eq!(x.p.textos().iter().filter(|t| **t == "Discord").count(), 1);
    let vezes = tf!("{} times"; 5);
    assert!(x.le(&tf!("Tried to read {vezes} and was blocked", vezes)), "{:?}", x.p.textos());
}
/// Gestos ao acaso sobre o serviço de mentira, que não toca em nada. Nenhum estado trava o painel nem deixa texto cortado onde não devia.
#[test]
fn macaco() {
    std::thread::scope(|s| {
        for (i, caso) in CASOS.into_iter().enumerate() {
            s.spawn(move || {
                let mut x = Painel::novo(caso);
                for volta in 0..6 {
                    x.p.macaco(&mut x.m, (i * 10 + volta) as u32, 60);
                    // Ele pode fechar o painel, e o serviço fala a qualquer hora.
                    let (id, servico) = (x.e().itens.first().map_or(0, |i| i.id), volta % 3);
                    match servico {
                        0 => x.chega(Chegou::Largada(id)),
                        1 => x.chega(Chegou::Perdida("não guardei".into())),
                        _ => x.chega(Chegou::Situacao(Situacao::Pronta)),
                    }
                    x.e().abrir();
                    x.mandar("assenta");
                    assert!(x.e().aberto && !x.p.nomes().is_empty(), "{caso} {volta}");
                    let e = x.e();
                    assert!(e.achados.is_empty() || e.escolhido < e.achados.len());
                }
                // No fim, ainda se cola.
                x.p.pedidos.clear();
                if !x.titulos().is_empty() && x.e().situacao == Situacao::Pronta {
                    x.mandar("tecla enter; assenta");
                    assert!(x.p.pedidos.contains(&"usar cópia") && !x.e().aberto, "{caso}: {:?}", x.p.pedidos);
                }
            });
        }
    });
}
#[test]
fn miniatura_largada_e_pedida_de_novo() {
    let mut x = Painel::novo("");
    let id = x.e().itens.iter().find(|i| i.meta.largura > 0).unwrap().id;
    assert!(matches!(x.e().minis.get(&id), Some(Some(_))), "à vista, já foi pedida");
    // Como se ainda esperasse a vez, e a perdesse.
    x.e().minis.insert(id, None);
    x.mandar("assenta");
    assert!(matches!(x.e().minis.get(&id), Some(None)), "pedir a cada quadro encheria a fila");
    x.chega(Chegou::Largada(id));
    assert!(matches!(x.e().minis.get(&id), Some(Some(_))));
}
