//! O movimento de tudo o que nasce da barra: cresce de cima, com vidro atrás e o canto redondo, e some pelo mesmo caminho.
use super::*;

/// O painel cresce rápido, com um fim macio.
pub const CRESCE: Jeito = Jeito { rigidez: 340.0, amortecimento: 34.0 };
/// Vão entre a barra e os painéis.
pub const VAO: f32 = 8.0;

/// Desenha `dentro` em `r`, crescendo ou, com `fechando`, sumindo. Devolve a área ocupada, ou `None` quando acabou de sumir.
/// `corta`: há algo por cima que não pode passar dos cantos.
pub fn crescer(q: &mut Quadro, chave: Id, r: Ret, fechando: bool, corta: bool, dentro: impl FnOnce(&mut Quadro, Ret)) -> Option<Ret> {
    crescer_de(q, chave, r, fechando, corta, false, dentro)
}
/// O mesmo, podendo nascer do pé da tela.
pub fn crescer_de(q: &mut Quadro, chave: Id, r: Ret, fechando: bool, corta: bool, de_baixo: bool, dentro: impl FnOnce(&mut Quadro, Ret)) -> Option<Ret> {
    let k = q
        .mola_de(id((chave, "cresce")), 0.0, if fechando { 0.0 } else { 1.0 }, if fechando { FIRME } else { CRESCE })
        .clamp(0.0, 1.0);
    if fechando && k < 0.03 {
        return None;
    }
    // O alto acompanha o conteúdo com mola; o topo não sai do lugar.
    let a = q.mola_de(id((chave, "alto")), r.a, r.a, CRESCE);
    let maior = a.max(r.a);
    let area = ret(r.x, if de_baixo { r.base() - maior } else { r.y }, r.l, maior);
    let r = ret(r.x, if de_baixo { r.base() - a } else { r.y }, r.l, a);
    let (lado, alto) = (r.x + r.l * 0.03 * (1.0 - k), r.a * (0.6 + 0.4 * k));
    let v = ret(lado, if de_baixo { r.base() - alto + VAO * (1.0 - k) } else { r.y - VAO * (1.0 - k) }, r.l * (0.94 + 0.06 * k), alto);
    let t = q.t;
    let raio = t.raio(18.0);
    let alfa = (k * 1.6).min(1.0);
    let anda = k < 0.999;
    let corta = anda || corta;
    if alfa > 0.5 {
        q.vidro(v, raio);
    }
    q.tocar(id("painel fundo"), r, Papel::Area, "");
    if corta {
        q.d.camada(v, raio, alfa);
    }
    q.d.caixa(v, raio, t.fundo);
    if anda {
        q.d.transformar((r.meio().0, if de_baixo { r.base() } else { r.y }), 0.94 + 0.06 * k, 0.0, (0.0, if de_baixo { 14.0 } else { -14.0 } * (1.0 - k)));
    }
    let janela = std::mem::replace(&mut q.area, r);
    q.recortar(r);
    dentro(q, r);
    q.soltar();
    q.area = janela;
    if anda {
        q.d.fim_transformar();
    }
    if corta {
        q.d.fim_camada();
    }
    q.d.contorno(v.recuar(0.5), raio, t.borda.alfa(t.borda.a * alfa), 1.0);
    Some(area)
}
