//! Testes de tela: na memória, com `--roteiro`, ou com a janela de verdade fora da área visível, com `--roteiro x --ensaio`.
//! Usam sempre os dados de exemplo: o histórico de quem usa o PC não é aberto.
use crate::{amostra, central, estado::Estado, tela};
use std::time::Instant;
use windows::core::*;
use winshell::ui::{medidas::*, *};

struct Mesa(Estado);
impl App for Mesa {
    fn quadro(&mut self, q: &mut Quadro) {
        let e = &mut self.0;
        e.agora = q.agora;
        let a = q.area;
        q.d.ret(a, MARINHO);
        q.d.circulo((a.l * 0.8, a.a * 0.3), a.a * 0.2, CORAL);
        q.d.ret(ret(0.0, a.a * 0.7, a.l, a.a * 0.3), VIOLETA);
        if e.aberto {
            tela::painel(q, e, a.centro(tela::LARGURA.min(a.l - 16.0), tela::ALTURA.min(a.a - 16.0)));
        }
        for a in std::mem::take(&mut e.acoes) {
            q.depois(a.nome(), |_| {});
        }
        if std::mem::take(&mut e.mudou) {
            q.animar();
        }
    }
}
pub fn correr(args: &[String]) -> Result<()> {
    if args.iter().any(|a| a == "--ensaio") {
        return janelas();
    }
    let _ = winshell::tela::iniciar();
    let mut e = Estado::novo(true);
    amostra::por(&mut e);
    for a in args.windows(2).filter(|a| a[0] == "--caso") {
        amostra::caso(&mut e, &a[1]);
    }
    let falha = e.falha.take();
    e.abrir();
    e.falha = falha;
    e.vendo_programas = args.iter().any(|a| a == "--programas");
    let mut m = Mesa(e);
    let r = roteiro::pedido().unwrap_or_default();
    let f = roteiro::correr(Opcoes { l: 1280.0, a: 800.0, tipo: Tipo::Flutuante { foco: true }, ..Default::default() }, &mut m, &r);
    drop(m);
    janela::encerrar();
    f
}
fn janelas() -> Result<()> {
    println!("no começo: {} KB", memoria());
    let c = central::nova(w!("WinshellCopiasEnsaio"), true, true)?;
    c.com(amostra::por);
    passar(500);
    println!("à espera: {} KB", memoria());
    for i in 0..20 {
        let t = Instant::now();
        c.com(|e| e.alternar());
        c.cumprir();
        let ms = t.elapsed().as_millis();
        passar(if i == 0 { 900 } else { 250 });
        if i == 0 {
            match c.painel.get() {
                Some(p) => println!("aberto em {ms} ms, {:?}, à mostra {}, {} KB", p.lugar(), p.visivel(), memoria()),
                None => println!("NÃO ABRIU"),
            }
            let g = gasto();
            passar(3000);
            println!("aberto e parado: {:.1} ms de processador em 3 s", gasto() - g);
        }
        c.com(|e| e.alternar());
        c.cumprir();
        passar(500);
        if i == 0 || i == 19 {
            println!("fechado {}: {}, {} KB", i + 1, c.painel.get().is_none(), memoria());
        }
    }
    let g = gasto();
    passar(3000);
    println!("à espera: {:.1} ms de processador em 3 s", gasto() - g);
    central::acabar();
    Ok(())
}
