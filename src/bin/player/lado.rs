//! A fila, à direita: o que toca agora e o que vem depois. Sem `unsafe`.
use crate::{
    acoes::Acao,
    fila::{nome, tipo, Tipo},
    prefs::Repetir,
    tela::Player,
};
use winshell::ui::*;

const LINHA: f32 = 44.0;
impl Player {
    pub fn lado(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        q.tocar(id("fundo da fila"), r, Papel::Area, "");
        q.recortar(r);
        // Desenhado sempre na largura final: o painel desliza, o texto não se aperta.
        let l = (q.area.l * 0.45).min(340.0);
        let r = ret(r.x, r.y, l, r.a);
        q.d.ret(r, t.solido);
        q.d.ret(ret(r.x, r.y, 1.0, r.a), t.divisa);
        let mut d = r.recuar_xy(16.0, 0.0);
        d.topo(14.0);
        let mut c = d.topo(40.0);
        if q.botao_icone(id("fechar fila"), c.dir(36.0).centro(36.0, 36.0), ic::FECHAR, t!("Close"), false).clicou {
            self.ver_fila = false;
        }
        let (rep, icone) = (self.prefs.repetir, c.dir(40.0).centro(36.0, 36.0));
        let n = match rep {
            Repetir::Nao => t!("Repeat: off"),
            Repetir::Tudo => t!("Repeat: everything"),
            Repetir::Um => t!("Repeat: this one"),
        };
        if q.botao_icone(id("repetir"), icone, ic::REPETIR, n, rep != Repetir::Nao).clicou {
            self.fazer(q, Acao::Repetir);
        }
        if rep == Repetir::Um {
            q.d.texto(icone, "1", &Estilo::novo(9.0).negrito().centro(), t.texto);
        }
        let e = c.dir(40.0).centro(36.0, 36.0);
        if self.fila.itens.len() > self.fila.atual + 2 {
            if q.botao_icone(id("embaralhar"), e, ic::EMBARALHAR, t!("Shuffle what's left"), false).clicou {
                self.fazer(q, Acao::Embaralhar);
            }
        } else {
            q.icone_apagado(e, ic::EMBARALHAR);
        }
        q.d.texto(c, t!("Queue"), &Estilo::novo(20.0).negrito(), t.texto);
        d.topo(10.0);
        if self.video() {
            let mut b = d.baixo(56.0);
            b.baixo(8.0);
            q.d.ret(ret(r.x, b.y, r.l, 1.0), t.divisa);
            if q.chave(id("seguir"), b, t!("Play the next one by itself"), self.prefs.seguir) {
                self.fazer(q, Acao::Seguir);
            }
            // Em uma janela estreita, em duas linhas.
            q.d.texto(ret(b.x, b.y, b.l - 64.0, b.a), t!("Play the next one by itself"), &Estilo { quebra: true, ..Estilo::novo(14.0) }, t.texto);
        }
        let v = d.recuar_xy(-8.0, 0.0);
        let k = id("fila rola");
        let n = self.fila.itens.len();
        let rola = q.rolar(k, v, n as f32 * LINHA + 8.0);
        // Ao abrir e ao trocar, o atual vem para a vista.
        let marca = q.mola_de(id("fila vista"), -1.0, self.fila.atual as f32, FIRME);
        if (marca - self.fila.atual as f32).abs() > 0.4 {
            q.mostrar_na_rolagem(k, self.fila.atual as f32 * LINHA - LINHA, LINHA * 3.0);
        }
        q.recortar(v);
        let ini = (rola / LINHA) as usize;
        let fim = (ini + (v.a / LINHA) as usize + 2).min(n);
        let mut vai = None;
        for i in ini..fim {
            let p = &self.fila.itens[i];
            let x = ret(v.x, v.y + i as f32 * LINHA - rola, v.l, LINHA - 2.0);
            let nome = nome(p);
            let s = q.tocar(id(("item", i)), x, Papel::Item, &nome);
            let atual = i == self.fila.atual;
            let tinta = q.fundo_linha(&s, atual);
            let mut d = x.recuar_xy(8.0, 0.0);
            let i_ = d.esq(28.0);
            if atual {
                q.d.icone(if self.tocando() { ic::PAUSAR } else { ic::TOCAR }, i_, 15.0, tinta);
            } else if s.sobre {
                q.d.icone(ic::TOCAR, i_, 15.0, tinta);
            } else {
                q.d.texto(i_, &(i + 1).to_string(), &Estilo::novo(13.0).centro(), t.fraco);
            }
            d.esq(6.0);
            let misto = tipo(p) == Some(Tipo::Som) && self.video();
            if misto {
                q.d.icone(ic::MUSICA, d.dir(24.0), 14.0, tinta);
            }
            q.d.texto(d, &nome, &if atual { Estilo::novo(14.0).forte() } else { Estilo::novo(14.0) }, tinta);
            q.marca_foco(&s, t.raio(8.0));
            if s.clicou {
                vai = Some(i);
            }
        }
        q.soltar();
        q.barra_rolagem(k, v);
        q.soltar();
        if let Some(i) = vai {
            self.fazer(q, if i == self.fila.atual { Acao::Tocar } else { Acao::Ir(i) });
            self.eco = None;
        }
    }
}
