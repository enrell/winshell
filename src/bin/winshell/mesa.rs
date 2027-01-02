//! A área de trabalho dos testes: um fundo, a barra e o que estiver aberto, desenhados pelas mesmas funções da barra de verdade.
//! Nada aqui procura a barra em uso, esconde a do Windows ou mexe em algo: as ações são só anotadas.
use crate::{
    acao::Acao,
    amostra,
    estado::Estado,
    telas::{self, previas},
};
use winshell::ui::*;

pub struct Mesa {
    pub e: Estado,
    /// A imagem de `--fundo`, no lugar do desenho.
    fundo: Option<Imagem>,
    /// O que as telas pediram, na ordem. Só os testes leem.
    #[cfg_attr(not(test), allow(dead_code))]
    pub feitas: Vec<Acao>,
}
impl Mesa {
    pub fn nova(e: Estado) -> Mesa {
        Mesa { e, fundo: None, feitas: vec![] }
    }
}
impl App for Mesa {
    fn quadro(&mut self, q: &mut Quadro) {
        let e = &mut self.e;
        e.agora = q.agora;
        e.ap = q.t.ap;
        e.receber();
        match &self.fundo {
            Some(i) => {
                q.d.imagem(i, q.area, Ajuste::Cobrir, 0.0, 1.0);
            }
            None => fundo(q),
        }
        e.monitor = (q.area.l, q.area.a);
        // De verdade cada coisa tem a janela dela: um clique no resto da tela fecha o painel, e com ele aberto o teclado não é da barra.
        if q.tocar(id("mesa"), q.area, Papel::Area, "").apertou {
            e.fechar_painel();
        }
        if e.painel.is_some() {
            e.teclado = false;
        }
        let esconde = q.mola(id("barra desce"), !e.visivel as u8 as f32, telas::CRESCE);
        if e.visao.is_some() {
            telas::visao::desenhar(q, e);
        }
        telas::barra::desenhar(q, e, (0.0, 0.0), esconde);
        if e.mac() {
            let some = q.mola(id("doca desce"), !e.doca_visivel as u8 as f32, telas::CRESCE);
            telas::doca::desenhar(q, e, (0.0, 0.0), some);
        }
        previas::desenhar(q, e, (0.0, 0.0));
        if let Some(p) = e.painel.clone() {
            let t = telas::tamanho(q, e, &p);
            let r = telas::lugar(e, &p, t);
            telas::painel_aberto(q, e, r);
        }
        for a in std::mem::take(&mut e.acoes) {
            q.depois(a.nome(), |_| {});
            // O único pedido com resposta. Nos roteiros a área de transferência é de mentira.
            if let Acao::Copiar(t) = &a {
                let deu = janela::copiar(t);
                e.copiou(deu);
            }
            self.feitas.push(a);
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
        if a == "--mac" {
            e.modo = winshell::rolagem::Modo::Mac;
            e.barra = winshell::barra::Barra::do_mac();
        }
        if a == "--visao" {
            let r = |x, y, l, a| ret(x, y, l, a);
            let l = vec![(1, r(80.0, 90.0, 760.0, 520.0)), (2, r(420.0, 160.0, 700.0, 500.0)), (3, r(200.0, 240.0, 520.0, 420.0)), (5, r(640.0, 70.0, 560.0, 340.0)), (6, r(30.0, 380.0, 380.0, 300.0))];
            e.visao = Some(crate::estado::Visao::nova(l, 1, false));
        }
        if a == "--escondida" {
            e.visivel = false;
        }
    }
    let fundo = args.iter().position(|a| a == "--fundo").and_then(|i| args.get(i + 1)).and_then(|p| imagem::abrir_arquivo(std::path::Path::new(p), Some(1920)).ok()?.para_tela().ok());
    let mut m = Mesa { fundo, ..Mesa::nova(e) };
    let f = roteiro::correr(
        Opcoes { classe: "WinshellMesa", titulo: "", l: 1280.0, a: 800.0, tipo: Tipo::Flutuante { foco: true }, ..Default::default() },
        &mut m,
        roteiro,
    );
    drop(m);
    janela::encerrar();
    f
}
