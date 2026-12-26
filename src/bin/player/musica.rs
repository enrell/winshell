//! Música: a capa grande sobre a cor dela, com o nome ao lado. Sem `unsafe`.
use crate::{
    acoes::Acao,
    controles::ALTO,
    tela::{Estado, Player},
};
use winshell::ui::*;

impl Player {
    pub fn musica(&mut self, q: &mut Quadro, r: Ret) {
        let chave = self.fila.qual().cloned();
        let fundo = self.fundo();
        // A cor nova cobre a antiga. A chave muda com a cor: a da capa chega um instante depois do arquivo.
        let v = q.mola_de(id(("fundo", &chave, fundo.para_hex())), 0.0, 1.0, LENTA).clamp(0.0, 1.0);
        q.d.ret(r, self.fundo_antes);
        q.d.ret(r, fundo.alfa(v));
        if v > 0.995 {
            self.fundo_antes = fundo;
        }
        if matches!(self.estado, Estado::Falhou(_)) {
            return;
        }
        let mut d = r;
        d.topo(64.0);
        d.baixo(ALTO + 16.0);
        let deitada = d.l > 640.0;
        let lado = if deitada { (d.a - 24.0).min(d.l * 0.42).min(460.0) } else { (d.a - 118.0).min(d.l - 64.0).min(360.0) }.max(0.0);
        let vao = 48.0;
        let (capa, texto) = if deitada {
            let l = (d.l - 96.0).min(lado + vao + 480.0);
            let mut c = d.centro(l, lado);
            let capa = c.esq(lado);
            c.esq(vao);
            (capa, c)
        } else {
            let mut c = d.centro(d.l - 48.0, lado + 118.0);
            let capa = c.topo(lado).centro(lado, lado);
            c.topo(18.0);
            (capa, c)
        };
        // Parada, a capa recua um pouco: dá para ver de longe que está em pausa.
        let e = q.mola(id("capa"), if self.tocando() { 1.0 } else { 0.93 }, SALTO);
        let entra = q.mola_de(id(("capa entra", &chave)), 0.0, 1.0, LENTA);
        let c = capa.escalar(e).mover(-24.0 * (1.0 - entra), 0.0);
        let raio = q.t.raio(20.0);
        if capa.l > 40.0 {
            let s = q.tocar(id("capa"), capa, Papel::Botao, if self.tocando() { t!("Pause") } else { t!("Play") });
            if s.clicou {
                self.fazer(q, Acao::Tocar);
                self.eco = None;
            }
            q.marca_foco(&s, raio);
            match &self.capa {
                Some(i) => {
                    q.d.imagem(i, c, Ajuste::Cobrir, raio, 1.0);
                }
                None => {
                    let cor = self.cor_do_nome().fixa();
                    q.d.caixa(c, raio, cor);
                    q.d.icone_em(ic::MUSICA, c, c.l * 0.42, TINTA.fixa(), 2.0, 1.0);
                }
            }
        }
        let branco = BRANCO.fixa();
        let nome = self.nome();
        let tam = if deitada { (lado * 0.105).clamp(24.0, 42.0) } else { 24.0 };
        let mut et = Estilo::novo(tam).negrito().linhas();
        let mut es = Estilo::novo(if deitada { 18.0 } else { 15.0 });
        if !deitada {
            (et, es) = (et.centro(), es.centro());
        }
        let at = q.d.altura(&nome, &et, texto.l).min(tam * 1.36 * if deitada { 3.0 } else { 1.0 });
        let linhas: Vec<&str> = [self.ficha.artista.as_str(), self.ficha.disco.as_str()].into_iter().filter(|t| !t.is_empty()).collect();
        let alto = at + 10.0 + linhas.len() as f32 * 28.0;
        let mut b = if deitada { texto.centro(texto.l, alto) } else { texto }.mover(24.0 * (1.0 - entra), 0.0);
        q.d.texto(b.topo(at), &nome, &et, branco);
        b.topo(10.0);
        b.a = b.a.max(alto);
        for (i, t) in linhas.iter().enumerate() {
            q.d.texto(b.topo(28.0), t, &if i == 0 { es.meio() } else { es }, branco.alfa(if i == 0 { 0.92 } else { 0.72 }));
        }
        if self.estado == Estado::Abrindo {
            self.esperando(q, ret(r.x, r.base() - ALTO - 40.0, r.l, 24.0));
        }
    }
}
