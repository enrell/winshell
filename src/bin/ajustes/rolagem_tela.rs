//! Página Janelas: as janelas roláveis e as teclas delas. O palco é a própria faixa em miniatura: clicar em uma janela rola até ela.
use crate::{atalhos_tela::Qual, pecas::*, *};
use winshell::{
    atalhos::Fixo,
    rolagem::{self, Rolagem, LARGURAS, VAOS},
    ui::*,
};

pub struct Mesa {
    pub cfg: Rolagem,
    /// A janela do meio da miniatura.
    foco: usize,
    rolo: f32,
}
impl Default for Mesa {
    fn default() -> Self {
        Mesa { cfg: Rolagem::ler(), foco: 1, rolo: 0.0 }
    }
}
/// As da miniatura: cor e largura; `None` segue a escolhida para as novas.
const MINI: [(Cor, Option<f32>); 5] = [(CORAL, None), (AMARELO, None), (VIOLETA, Some(1.0 / 3.0)), (LARANJA, None), (VERDE, Some(0.5))];

/// Quanto a faixa rola para a coluna caber inteira, mexendo o mínimo.
fn rolar(rolo: f32, x: f32, l: f32, vao: f32, vista: f32) -> f32 {
    if l + 2.0 * vao >= vista { x - vao } else { rolo.clamp(x + l + vao - vista, x - vao) }
}

impl Ajustes {
    pub fn resumo_rolagem(&self) -> String {
        if self.rolagem.cfg.ligada { t!("Scrolling").into() } else { t!("Floating").into() }
    }
    /// O atalho e o menu da barra também ligam e desligam: lê de novo ao olhar a página.
    pub fn ler_rolagem(&mut self) {
        if self.modo == Modo::Real {
            self.rolagem.cfg = Rolagem::ler();
        }
    }
    fn gravar_rolagem(&self, q: &mut Quadro) {
        let c = self.rolagem.cfg;
        if self.modo == Modo::Real {
            q.depois("gravar janelas", move |_| {
                if escrita::permitido().is_ok() {
                    c.gravar();
                    rolagem::avisar();
                }
            });
        }
    }

    // Palco ----------------------------------------------------------------------------------------------------------
    pub fn palco_rolagem(&mut self, q: &mut Quadro, r: Ret) {
        let e = (r.a / 318.0).min(r.l / 760.0);
        let cfg = self.rolagem.cfg;
        let (largo, alto) = (352.0 * e, 198.0 * e);
        let tela = ret(r.meio().0 - largo / 2.0, r.meio().1 - alto / 2.0 + 14.0 * e, largo, alto);
        let on = q.liga(id("rolaveis"), cfg.ligada, FIRME).clamp(0.0, 1.0);
        let raio = q.t.raio(12.0) * e;
        q.d.caixa(tela.recuar(-6.0 * e), raio + 6.0 * e, TINTA);
        q.d.caixa(tela, raio, MARINHO);
        let barra = 14.0 * e;
        q.recortar(ret(tela.x, tela.y, tela.l, barra));
        q.d.caixa(ret(tela.x, tela.y, tela.l, barra * 2.0), raio, Cor::hex(0x131318));
        q.soltar();
        // As áreas, na barrinha: a da vez é a marca comprida.
        for i in 0..3 {
            let l = if i == 0 { 14.0 } else { 6.0 } * e;
            q.d.caixa(ret(tela.x + (10.0 + if i == 0 { 0.0 } else { 8.0 + 10.0 * i as f32 }) * e, tela.y + 5.0 * e, l, 4.0 * e), 2.0 * e, if i == 0 { AMARELO } else { BRANCO.alfa(0.4) });
        }
        let vao = q.mola(id("mini vao"), (cfg.vao as f32 * 0.42).max(1.0) * e, FIRME);
        let vista = ret(tela.x, tela.y + barra, tela.l, tela.a - barra);
        let mut x = vao;
        let casas: Vec<(f32, f32)> = MINI
            .iter()
            .enumerate()
            .map(|(i, (_, l))| {
                let p = l.unwrap_or(LARGURAS[cfg.largura].1);
                let l = q.mola(id(("mini l", i)), (vista.l - vao) * p - vao, FIRME);
                let c = (x, l);
                x += l + vao;
                c
            })
            .collect();
        let f = casas[self.rolagem.foco];
        self.rolagem.rolo = rolar(self.rolagem.rolo, f.0, f.1, vao, vista.l);
        let rolo = q.mola(id("mini rolo"), self.rolagem.rolo, FIRME);
        q.recortar(r);
        for (i, (cor, _)) in MINI.iter().enumerate() {
            let da_faixa = ret(vista.x + casas[i].0 - rolo, vista.y + vao, casas[i].1, vista.a - 2.0 * vao);
            // Desligadas: soltas, umas por cima das outras, como no Windows.
            let k = i as f32;
            let solta = ret(tela.x + (24.0 + 38.0 * k) * e, tela.y + barra + (10.0 + 15.0 * k) * e, 150.0 * e, 96.0 * e);
            let m = |a: f32, b: f32| a + (b - a) * on;
            let c = ret(m(solta.x, da_faixa.x), m(solta.y, da_faixa.y), m(solta.l, da_faixa.l), m(solta.a, da_faixa.a));
            let s = q.tocar(id(("mini", i)), c, Papel::Botao, &tf!("Window {} of the miniature"; i + 1));
            let fora = c.x < vista.x - 1.0 || c.direita() > vista.direita() + 1.0;
            let g = q.liga(id((s.id, "g")), s.sobre, SALTO).clamp(0.0, 1.0);
            // Fora da tela só resta o vulto dela.
            let v = q.mola(id((s.id, "v")), if fora && cfg.ligada { 0.32 } else { 1.0 }, FIRME).clamp(0.0, 1.0);
            let rj = q.t.raio(7.0) * e;
            q.d.caixa(c, rj, cor.alfa((v + 0.25 * g).min(1.0)));
            q.d.caixa(ret(c.x + 8.0 * e, c.y + 8.0 * e, (c.l * 0.4).min(46.0 * e), 5.0 * e), 2.5 * e, TINTA.alfa(0.7 * v));
            for n in 0..3 {
                let l = (c.l - 16.0 * e) * [1.0, 0.82, 0.6][n];
                let y = c.y + (24.0 + 11.0 * n as f32) * e;
                if y + 4.0 * e < c.base() - 6.0 * e {
                    q.d.caixa(ret(c.x + 8.0 * e, y, l, 4.0 * e), 2.0 * e, TINTA.alfa(0.22 * v));
                }
            }
            let uso = q.liga(id((s.id, "uso")), i == self.rolagem.foco && cfg.contorno && cfg.ligada, FIRME).clamp(0.0, 1.0);
            if uso > 0.01 {
                q.d.contorno(c.recuar(-1.5 * e), rj + 1.5 * e, BRANCO.alfa(uso), 2.5 * e);
            }
            q.marca_foco(&s, rj);
            if s.clicou {
                self.rolagem.foco = i;
            }
        }
        q.soltar();
    }

    // Linhas ---------------------------------------------------------------------------------------------------------
    pub fn linhas_rolagem(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let c = self.rolagem.cfg;
        let li = l.linha(q, "ligada", t!("Scrolling windows"), t!("Windows sit side by side on a strip that scrolls. Opening one never shrinks the others"), 54.0);
        if l.chave(q, &li, t!("Scrolling windows"), c.ligada) {
            self.rolagem.cfg.ligada = !c.ligada;
            self.gravar_rolagem(q);
        }
        self.linha_atalho(q, l, Qual::Fixo(Fixo::Rolaveis), t!("When off, each window goes back to where it was"));
        if !c.ligada {
            return;
        }
        let o = LARGURAS.map(|x| t!(x.0));
        let w = q.largura_segmentos(&o);
        let li = l.linha(q, "largura", t!("Width of new windows"), t!("After that, change each one with the keys or by pulling its edge"), w);
        if let Some(i) = l.segmentos(q, &li, &o, c.largura) {
            self.rolagem.cfg.largura = i;
            self.gravar_rolagem(q);
        }
        let o = VAOS.map(|x| t!(x.0));
        let w = q.largura_segmentos(&o);
        let li = l.linha(q, "vao", t!("Space between them"), "", w);
        let atual = VAOS.iter().position(|v| v.1 >= c.vao).unwrap_or(VAOS.len() - 1);
        if let Some(i) = l.segmentos(q, &li, &o, atual) {
            self.rolagem.cfg.vao = VAOS[i].1;
            self.gravar_rolagem(q);
        }
        let li = l.linha(q, "contorno", t!("Outline on the window in use"), t!("In your accent color"), 54.0);
        if l.chave(q, &li, t!("Outline on the window in use"), c.contorno) {
            self.rolagem.cfg.contorno = !c.contorno;
            self.gravar_rolagem(q);
        }
        for (nome, de, ate) in [(t!("Move around"), Fixo::Esquerda, Fixo::Abaixo), (t!("Carry the window"), Fixo::LevarEsquerda, Fixo::LevarAbaixo), (t!("Workspaces|short"), Fixo::AreaAcima, Fixo::LevarAreaAbaixo), (t!("Size"), Fixo::MaisEstreita, Fixo::Encher), (t!("Position"), Fixo::Centro, Fixo::Flutuar)] {
            l.grupo(q, nome, if de == Fixo::Esquerda { t!("Win goes; add Shift to carry the window along; add Ctrl to change the size") } else { "" });
            for f in Fixo::TODOS.into_iter().filter(|f| (de as usize..=ate as usize).contains(&(*f as usize))) {
                let sub = match f {
                    Fixo::Acima | Fixo::Abaixo => t!("At the end of the stack, goes to the next workspace"),
                    Fixo::LevarAcima | Fixo::LevarAbaixo => t!("Changes the order in the stack or, at its end, takes the column to the next workspace"),
                    Fixo::AreaAbaixo => t!("The last one is always empty"),
                    Fixo::MaisEstreita | Fixo::MaisLarga => t!("Hold to keep going"),
                    Fixo::MaisBaixa | Fixo::MaisAlta => t!("In a stack. Hold to keep going"),
                    Fixo::Largura => t!("One third, half, two thirds"),
                    Fixo::Encher => t!("Same as the maximize button"),
                    Fixo::Flutuar => t!("Once lifted, it returns to its old size and stays where you put it"),
                    _ => "",
                };
                self.linha_atalho(q, l, Qual::Fixo(f), sub);
            }
            if de == Fixo::AreaAcima {
                for (k, n, t) in [("areas-numeros", t!("Go straight to a workspace"), t!("Win + 1 to 9")), ("areas-levar", t!("Take the column straight there"), t!("Win + Shift + 1 to 9"))] {
                    let w = q.d.largura(t, &Estilo::novo(14.0).forte()) + 4.0;
                    let li = l.linha(q, k, n, "", w);
                    l.valor(q, &li, t);
                }
            }
        }
        l.recado(q, t!("Always floating: dialogs, windows with a fixed size or always on top, and programs opened as administrator."));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn rola_o_minimo() {
        assert_eq!(rolar(0.0, 100.0, 50.0, 8.0, 400.0), 0.0);
        assert_eq!(rolar(0.0, 500.0, 50.0, 8.0, 400.0), 158.0);
        assert_eq!(rolar(300.0, 8.0, 50.0, 8.0, 400.0), 0.0);
        assert_eq!(rolar(0.0, 408.0, 392.0, 8.0, 400.0), 400.0);
    }
}
