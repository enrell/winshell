//! A área de trabalho dos testes: um fundo, a barra e o que estiver aberto, desenhados pelas mesmas funções da barra de verdade.
//! Nada aqui procura a barra em uso, esconde a do Windows ou mexe em algo: as ações são só anotadas.
use crate::{
    amostra,
    estado::Estado,
    telas::{self, previas},
};
use winshell::ui::*;

struct Mesa {
    e: Estado,
}
impl App for Mesa {
    fn quadro(&mut self, q: &mut Quadro) {
        let e = &mut self.e;
        e.agora = q.agora;
        e.ap = q.t.ap;
        e.receber();
        fundo(q);
        e.monitor = (q.area.l, q.area.a);
        let esconde = q.mola(id("barra desce"), !e.visivel as u8 as f32, telas::CRESCE);
        telas::barra::desenhar(q, e, (0.0, 0.0), esconde);
        previas::desenhar(q, e, (0.0, 0.0));
        if let Some(p) = e.painel.clone() {
            let t = telas::tamanho(q, e, &p);
            let r = telas::lugar(e, &p, t);
            telas::painel_aberto(q, e, r);
        }
        for a in std::mem::take(&mut e.acoes) {
            q.depois(a.nome(), |_| {});
        }
        if std::mem::take(&mut e.mudou) {
            q.animar();
        }
    }
}
/// O papel de parede da prévia, na proporção da tela.
fn fundo(q: &mut Quadro) {
    let a = q.area;
    let (x, y) = (a.l / 1280.0, a.a / 800.0);
    let p = |v: &[(f32, f32)]| v.iter().map(|p| (p.0 * x, p.1 * y)).collect::<Vec<_>>();
    q.d.ret(a, MARINHO);
    q.d.circulo((1010.0 * x, 220.0 * y), 170.0 * y, CORAL);
    q.d.poligono(&p(&[(0.0, 800.0), (0.0, 430.0), (280.0, 220.0), (610.0, 490.0), (860.0, 330.0), (1280.0, 610.0), (1280.0, 800.0)]), VERDE);
    q.d.poligono(&p(&[(0.0, 800.0), (0.0, 620.0), (320.0, 510.0), (740.0, 660.0), (1280.0, 550.0), (1280.0, 800.0)]), VIOLETA);
}
/// `--amostra` usa dados de exemplo; `--caso nome` prepara uma situação difícil; `--piscar` e `--teclado` ligam esses estados.
pub fn correr(roteiro: &str) -> windows::core::Result<()> {
    let _ = winshell::tela::iniciar();
    let args = argumentos();
    let amostra = args.iter().any(|a| a == "--amostra");
    let mut e = Estado::novo(false, amostra);
    if amostra {
        amostra::por(&mut e);
    } else {
        e.ligar();
        let mut r = crate::motor::janelas::Rastreador::default();
        let l = r.ler();
        let f = crate::motor::janelas::da_frente();
        e.por_janelas(l, f);
    }
    for (i, a) in args.iter().enumerate() {
        if a == "--caso" {
            if let Some(n) = args.get(i + 1) {
                amostra::caso(&mut e, n);
            }
        }
        if a == "--piscar" {
            e.piscando = vec![(5, 0.0)];
        }
        if a == "--teclado" {
            e.teclado = true;
        }
        if a == "--escondida" {
            e.visivel = false;
        }
    }
    let mut m = Mesa { e };
    let f = roteiro::correr(
        Opcoes { classe: "WinshellMesa", titulo: "", l: 1280.0, a: 800.0, tipo: Tipo::Flutuante { foco: true }, ..Default::default() },
        &mut m,
        roteiro,
    );
    drop(m);
    janela::encerrar();
    f
}
