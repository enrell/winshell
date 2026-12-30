//! Testes de tela: na memória, com `--roteiro` e `--caso`, ou com a janela de verdade fora da área visível, com `--roteiro x --ensaio`.
//! Nem o microfone nem o motor são abertos.
use crate::{central, estado::Estado, tela};
use std::time::Instant;
use windows::core::*;
use winshell::{
    atalhos::Fixo,
    ui::{medidas::*, *},
};

fn por(e: &mut Estado, caso: &str) {
    e.comecar((caso == "toque").then(|| Fixo::DitarToque.padrao().map_or(String::new(), |c| c.nome())));
    match caso {
        "texto" => {
            e.ouvir(Some("pt".into()), t!("Speak, and the text goes where the cursor is.").into());
            e.nivel = 0.7;
        }
        "longo" => {
            e.ouvir(Some("pt".into()), format!("{0} {0} {0}", t!("Speak, and the text goes where the cursor is.")));
            e.nivel = 0.4;
        }
        "escrevendo" => {
            e.agora += 3.0;
            e.terminar();
        }
        "recado" => e.recado(t!("There was nowhere to type, so the text was copied")),
        _ => e.nivel = 0.5,
    }
}
struct Mesa(Estado);
impl App for Mesa {
    fn quadro(&mut self, q: &mut Quadro) {
        let e = &mut self.0;
        e.agora = q.agora;
        let a = q.area;
        q.d.ret(a, MARINHO);
        q.d.circulo((a.l * 0.8, a.a * 0.3), a.a * 0.2, CORAL);
        q.d.ret(ret(0.0, a.a * 0.7, a.l, a.a * 0.3), VIOLETA);
        if e.aberto() {
            let r = ret((a.l - tela::LARGURA.min(a.l - 48.0)) / 2.0, a.a - tela::ALTURA - 28.0, tela::LARGURA.min(a.l - 48.0), tela::ALTURA);
            if tela::faixa(q, e, r).is_none() {
                e.soltar();
            }
        }
    }
}
pub fn correr(args: &[String]) -> Result<()> {
    if args.iter().any(|a| a == "--ensaio") {
        return janelas();
    }
    let _ = winshell::tela::iniciar();
    let mut e = Estado::default();
    por(&mut e, args.iter().position(|a| a == "--caso").and_then(|i| args.get(i + 1)).map_or("", |c| c.as_str()));
    let mut m = Mesa(e);
    let r = roteiro::pedido().unwrap_or_default();
    let f = roteiro::correr(Opcoes { l: 900.0, a: 300.0, tipo: Tipo::Flutuante { foco: false }, ..Default::default() }, &mut m, &r);
    drop(m);
    janela::encerrar();
    f
}
fn janelas() -> Result<()> {
    println!("no começo: {} KB", memoria());
    let c = central::nova(w!("WinshellVozEnsaio"), true)?;
    passar(300);
    println!("à espera: {} KB", memoria());
    for i in 0..5 {
        let t = Instant::now();
        c.com(|e| por(e, "texto"));
        c.atualizar();
        let ms = t.elapsed().as_millis();
        passar(700);
        println!("aberta em {ms} ms, {} KB", memoria());
        c.com(Estado::fechar);
        c.atualizar();
        passar(500);
        if i == 4 {
            println!("fechada: {}, {} KB", c.com(|e| !e.aberto()) == Some(true), memoria());
        }
    }
    let g = gasto();
    passar(2000);
    println!("à espera: {:.1} ms de processador em 2 s", gasto() - g);
    central::acabar();
    Ok(())
}
