//! Desenhos pequenos que várias telas usam.
use winshell::ui::*;

/// Ícones que a base não tem, na mesma linguagem: caixa de 24 e traço redondo.
pub const TERMINAL: &str = "M4 5h16v14H4zM8 10l3 2.5L8 15M13 15h3";
pub const EJETAR: &str = "M6 14l6-8 6 8zM6 19h12";
pub const DESFIXAR: &str = "M9 4h6l-1 6 4 4H6l4-4zM12 14v6M4 4l16 16";

pub const E14: Estilo = Estilo::novo(14.0);
pub const E13: Estilo = Estilo::novo(13.0);
pub const E12: Estilo = Estilo::novo(12.0);

/// Roda de espera: três quadrados que se perseguem. Parada quando o movimento está desligado.
pub fn espera(q: &mut Quadro, r: Ret, tam: f32, cor: Cor) {
    let t = if q.t.ap.movimento { q.agora } else { 0.0 };
    let (cx, cy) = r.meio();
    for i in 0..3 {
        let f = ((t * 1.6 + i as f64 / 3.0) % 1.0) as f32;
        let s = (f * std::f32::consts::TAU).sin().abs();
        let l = tam * (0.16 + 0.12 * s);
        q.d.caixa(ret(cx - l + (i as f32 - 1.0) * tam * 0.42, cy - l, l * 2.0, l * 2.0), l * 0.5, cor.alfa(cor.a * (0.45 + 0.55 * s)));
    }
    if q.t.ap.movimento {
        q.animar();
    }
}
/// Nome comprido que perde o meio, não o fim: a extensão e o número final continuam visíveis.
pub fn encurtar(d: &Desenho, t: &str, e: &Estilo, l: f32) -> String {
    if d.largura(t, e) <= l {
        return t.into();
    }
    let v: Vec<char> = t.chars().collect();
    let fim = 9.min(v.len() / 3);
    let cauda: String = v[v.len() - fim..].iter().collect();
    // Procura pela metade: nomes de 250 letras não viram 250 medidas.
    let (mut a, mut b) = (0, v.len() - fim);
    while a < b {
        let m = (a + b).div_ceil(2);
        let s: String = v[..m].iter().collect::<String>() + "…" + &cauda;
        if d.largura(&s, e) <= l {
            a = m;
        } else {
            b = m - 1;
        }
    }
    v[..a].iter().collect::<String>().trim_end().to_string() + "…" + &cauda
}
/// Botão de ícone que pode estar apagado.
pub fn icone(q: &mut Quadro, chave: Id, r: Ret, i: &str, nome: &str, pode: bool, ligado: bool) -> bool {
    if !pode {
        q.icone_apagado(r, i);
        return false;
    }
    q.botao_icone(chave, r, i, nome, ligado).clicou
}
