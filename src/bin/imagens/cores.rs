//! O que se tira das cores da foto: o fundo da janela, as cores principais e o histograma. Só contas, sem `unsafe`.
use std::collections::HashMap;
use winshell::ui::{Cor, Pixels, BRANCO, TINTA};

/// Quantos pixels são olhados, no máximo. Mais que isso não muda o resultado.
const AMOSTRAS: usize = 60_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Cores {
    pub fundo: Cor,
    /// As mais presentes, da maior para a menor, com a parte da imagem que ocupam.
    pub paleta: Vec<(Cor, f32)>,
    /// Vermelho, verde, azul e luz, em 64 faixas, de 0 a 1.
    pub histograma: [[f32; 64]; 4],
}
impl Default for Cores { fn default() -> Self { Cores { fundo: NEUTRO, paleta: vec![], histograma: [[0.0; 64]; 4] } } }

/// Fundo enquanto não há imagem.
pub const NEUTRO: Cor = Cor::hex(0x1c1c22);

pub fn tirar(p: &Pixels) -> Cores {
    let total = p.l as usize * p.a as usize;
    if total == 0 || p.dados.len() < total * 4 { return Cores::default(); }
    // Um passo que não é múltiplo da largura espalha as amostras pela imagem.
    let mut passo = (total / AMOSTRAS).max(1);
    if passo > 1 && p.l as usize % passo == 0 { passo += 1; }
    let mut h = [[0f32; 64]; 4];
    let mut caixas: HashMap<u16, (f32, [f32; 3])> = HashMap::new();
    let mut n = 0f32;
    for v in p.dados.chunks_exact(4).step_by(passo) {
        let t = v[3] as f32 / 255.0;
        if t < 0.1 { continue; }
        // Volta à cor sem a transparência aplicada.
        let c = [v[2], v[1], v[0]].map(|x| (x as f32 / t).min(255.0));
        for (i, x) in c.iter().enumerate() { h[i][(*x as usize >> 2).min(63)] += t; }
        h[3][((0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) as usize >> 2).min(63)] += t;
        let k = (c[0] as u16 >> 4) << 8 | (c[1] as u16 >> 4) << 4 | c[2] as u16 >> 4;
        let e = caixas.entry(k).or_default();
        e.0 += t;
        for (s, x) in e.1.iter_mut().zip(c) { *s += x * t; }
        n += t;
    }
    if n <= 0.0 { return Cores::default(); }
    // A maior coluna vira 1; uma cor chapada não pode esconder as outras.
    let mut alturas: Vec<f32> = h.iter().flatten().copied().collect();
    alturas.sort_by(|a, b| b.total_cmp(a));
    let teto = alturas[4].max(alturas[0] * 0.12).max(1.0);
    for v in h.iter_mut().flatten() { *v = (*v / teto).min(1.0).sqrt(); }
    let paleta = juntar(caixas.into_values().map(|(q, s)| (s.map(|x| x / q), q / n)).collect());
    Cores { fundo: fundo_de(&paleta), paleta, histograma: h }
}

fn distancia(a: [f32; 3], b: [f32; 3]) -> f32 {
    // Aproxima a diferença que o olho percebe, melhor que a distância comum.
    let r = (a[0] + b[0]) / 2.0;
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    ((2.0 + r / 256.0) * d[0] * d[0] + 4.0 * d[1] * d[1] + (2.0 + (255.0 - r) / 256.0) * d[2] * d[2]).sqrt()
}

/// Junta tons parecidos e fica com até seis cores bem diferentes entre si.
fn juntar(mut v: Vec<([f32; 3], f32)>) -> Vec<(Cor, f32)> {
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0[0].total_cmp(&b.0[0])).then(a.0[1].total_cmp(&b.0[1])));
    let mut g: Vec<([f32; 3], f32)> = vec![];
    for (c, q) in v {
        match g.iter_mut().find(|(o, _)| distancia(*o, c) < 90.0) {
            // A primeira de cada grupo é a mais comum: ela manda no tom, para a cor copiada existir na foto.
            Some(o) => o.1 += q,
            None => g.push((c, q)),
        }
    }
    g.sort_by(|a, b| b.1.total_cmp(&a.1));
    g.retain(|x| x.1 >= 0.01);
    g.truncate(6);
    let soma: f32 = g.iter().map(|x| x.1).sum();
    g.into_iter().map(|(c, q)| (Cor { r: c[0].round() / 255.0, g: c[1].round() / 255.0, b: c[2].round() / 255.0, a: 1.0 }, q / soma.max(1e-6))).collect()
}

fn para_hsv(c: Cor) -> (f32, f32, f32) {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = max - min;
    let h = if d < 1e-5 {
        0.0
    } else if max == c.r {
        ((c.g - c.b) / d).rem_euclid(6.0)
    } else if max == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    };
    (h / 6.0, if max > 0.0 { d / max } else { 0.0 }, max)
}
/// Matiz, saturação e luminosidade, de 0 a 1.
fn de_hsl(h: f32, s: f32, l: f32) -> Cor {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let f = |k: f32| { let k = (k + h * 12.0).rem_euclid(12.0); l - c / 2.0 * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) };
    Cor { r: f(0.0), g: f(8.0), b: f(4.0), a: 1.0 }
}

/// Contraste mínimo do texto branco sobre o fundo.
pub const LEITURA: f32 = 7.0;
/// Contraste mínimo entre o fundo e as cápsulas quase pretas dos controles, para elas não sumirem.
pub const SEPARA: f32 = 1.12;

/// Um tom escuro da cor que mais marca a foto. Sempre legível com letras brancas e separado dos controles.
pub fn fundo_de(paleta: &[(Cor, f32)]) -> Cor {
    // Uma cor viva marca mais que um cinza do mesmo tamanho.
    let Some((c, _)) = paleta.iter().max_by(|a, b| {
        let p = |x: &(Cor, f32)| { let (_, s, v) = para_hsv(x.0); x.1 * (0.35 + s * v.max(0.3)) };
        p(a).total_cmp(&p(b))
    }) else { return NEUTRO };
    let (h, s, v) = para_hsv(*c);
    // Quase cinza fica quase cinza: não inventa cor em foto preto e branco.
    let s = (s * 6.0).min(1.0) * (0.22 + 0.7 * s);
    let mut l = 0.115 + 0.115 * v;
    let mut f = de_hsl(h, s, l);
    while f.contraste(&BRANCO) < LEITURA && l > 0.05 { l -= 0.005; f = de_hsl(h, s, l); }
    while f.contraste(&TINTA) < SEPARA && l < 0.3 { l += 0.005; f = de_hsl(h, s, l); }
    f
}

#[cfg(test)]
mod testes {
    use super::*;
    fn chapada(partes: &[(u32, usize)]) -> Pixels {
        let dados: Vec<u8> = partes.iter().flat_map(|(c, n)| [*c as u8, (*c >> 8) as u8, (*c >> 16) as u8, 255].repeat(*n)).collect();
        Pixels { l: (dados.len() / 4) as u32, a: 1, dados }
    }
    #[test]
    fn cores_principais_na_ordem() {
        let c = tirar(&chapada(&[(0xffd21f, 400), (0x4c8dff, 300), (0xffffff, 200), (0xff5a5f, 100)]));
        let hex: Vec<u32> = c.paleta.iter().map(|x| x.0.para_hex()).collect();
        assert_eq!(hex, [0xffd21f, 0x4c8dff, 0xffffff, 0xff5a5f]);
        assert!((c.paleta[0].1 - 0.4).abs() < 0.001);
        assert!((c.paleta.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 0.001);
    }
    #[test]
    fn fundo_legivel_em_qualquer_foto() {
        // Todas as cores em passos de 17, mais preto e branco puros: o texto branco sempre se lê e as cápsulas não somem.
        for r in (0..=255u32).step_by(17) { for g in (0..=255u32).step_by(17) { for b in (0..=255u32).step_by(17) {
            let f = fundo_de(&[(Cor::hex(r << 16 | g << 8 | b), 1.0)]);
            assert!(f.contraste(&BRANCO) >= LEITURA, "{r} {g} {b}: {:06x} {}", f.para_hex(), f.contraste(&BRANCO));
            assert!(f.contraste(&TINTA) >= SEPARA, "{r} {g} {b}: {:06x} {}", f.para_hex(), f.contraste(&TINTA));
            assert!([f.r, f.g, f.b].iter().all(|x| (0.0..=1.0).contains(x)));
        } } }
    }
    #[test]
    fn fundo_guarda_o_tom_da_foto() {
        let matiz = |c: u32| para_hsv(fundo_de(&[(Cor::hex(c), 1.0)])).0;
        for c in [0xffd21f, 0x7fd6ff, 0x2ee59d, 0xff5a5f, 0x1b2a6b] { assert!((matiz(c) - para_hsv(Cor::hex(c)).0).abs() < 0.01, "{c:x}"); }
        // Foto cinza não ganha cor.
        assert!(para_hsv(fundo_de(&[(Cor::hex(0x808080), 1.0)])).1 < 0.02);
        // Uma cor viva menor vence um cinza maior.
        assert!(para_hsv(fundo_de(&[(Cor::hex(0x9a9a9a), 0.55), (Cor::hex(0xff3020), 0.45)])).1 > 0.5);
    }
    #[test]
    fn hsl_confere() {
        for (h, s, l, hex) in [(0.0, 1.0, 0.5, 0xff0000), (1.0 / 3.0, 1.0, 0.5, 0x00ff00), (2.0 / 3.0, 1.0, 0.5, 0x0000ff), (0.5, 1.0, 0.25, 0x008080)] {
            assert_eq!(de_hsl(h, s, l).para_hex(), hex);
        }
    }
    #[test]
    fn transparente_e_vazia() {
        assert_eq!(tirar(&Pixels { l: 2, a: 2, dados: vec![0; 16] }), Cores::default());
        assert_eq!(tirar(&Pixels { l: 0, a: 0, dados: vec![] }), Cores::default());
        // Vermelho com metade da transparência conta como vermelho.
        assert_eq!(tirar(&Pixels { l: 1, a: 1, dados: vec![0, 0, 128, 128] }).paleta[0].0.para_hex(), 0xff0000);
    }
    #[test]
    fn histograma_vai_de_0_a_1() {
        let c = tirar(&chapada(&[(0x000000, 500), (0xffffff, 500)]));
        assert_eq!((c.histograma[0][0], c.histograma[0][63], c.histograma[0][30]), (1.0, 1.0, 0.0));
        assert!(c.histograma.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
    }
}
