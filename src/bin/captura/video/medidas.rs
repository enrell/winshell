//! As medidas do vídeo: que pedaço da tela se grava, o tamanho do arquivo e quantos bits por segundo. Só contas.

/// Acima disto o Instagram não aceita e o arquivo só incha.
pub const LADO_MAIOR: u32 = 1920;
pub const LADO_MENOR: u32 = 1200;
/// Menos que isto, alguns codificadores recusam.
pub const LADO_MINIMO: u32 = 128;
/// O X aceita de 1:3 a 3:1.
pub const PROPORCAO: u32 = 3;
/// Dentro da faixa de todos (23 a 60) e leve para gravar.
pub const QUADROS: u32 = 30;

/// O quadro do arquivo e o que vai nele. Tudo par: a cor vem em blocos de dois por dois.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medidas {
    /// Tamanho do quadro.
    pub l: u32,
    pub a: u32,
    /// O pedaço usado da área escolhida, a partir do canto dela.
    pub ol: u32,
    pub oa: u32,
    /// Onde esse pedaço fica no quadro, já encolhido; o resto é preto.
    pub x: u32,
    pub y: u32,
    pub dl: u32,
    pub da: u32,
}

/// Para uma área escolhida de `l` por `a` pixels.
pub fn medidas(l: u32, a: u32) -> Medidas {
    let (l, a) = (l.max(1), a.max(1));
    let e = (LADO_MAIOR as f64 / l.max(a) as f64).min(LADO_MENOR as f64 / l.min(a) as f64).min(1.0);
    let par = |v: f64| ((v.round() as u32) / 2 * 2).max(2);
    let (dl, da) = (par(l as f64 * e), par(a as f64 * e));
    // Sem encolher, um lado ímpar perde o último pixel em vez de ser esticado, o que borraria as letras.
    let (ol, oa) = if e == 1.0 { (dl.min(l), da.min(a)) } else { (l, a) };
    let mut q = (dl.max(LADO_MINIMO), da.max(LADO_MINIMO));
    q.1 = q.1.max(q.0.div_ceil(PROPORCAO));
    q.0 = q.0.max(q.1.div_ceil(PROPORCAO));
    let (ql, qa) = (q.0.next_multiple_of(2), q.1.next_multiple_of(2));
    Medidas { l: ql, a: qa, ol, oa, x: (ql - dl) / 4 * 2, y: (qa - da) / 4 * 2, dl, da }
}

/// Bits por segundo da imagem: o bastante para as letras ficarem nítidas, sem arquivo gigante. 1080p sai a uns 6 milhões.
pub fn taxa(l: u32, a: u32) -> u32 {
    (l as u64 * a as u64 * QUADROS as u64 / 10).clamp(1_500_000, 12_000_000) as u32
}

/// "0:07", "12:03", "1:02:09".
pub fn duracao(segundos: u64) -> String {
    let (h, m, s) = (segundos / 3600, segundos / 60 % 60, segundos % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn vale(m: Medidas) {
        assert!(m.l % 2 == 0 && m.a % 2 == 0 && m.x % 2 == 0 && m.y % 2 == 0 && m.dl % 2 == 0 && m.da % 2 == 0, "{m:?}");
        assert!(m.x + m.dl <= m.l && m.y + m.da <= m.a, "{m:?}");
        assert!(m.l >= LADO_MINIMO && m.a >= LADO_MINIMO, "{m:?}");
        assert!(m.l <= m.a * PROPORCAO && m.a <= m.l * PROPORCAO, "{m:?}");
        assert!(m.l.max(m.a) <= LADO_MAIOR && m.l.min(m.a) <= LADO_MENOR, "{m:?}");
    }
    #[test]
    fn a_tela_comum_fica_como_esta() {
        let m = medidas(1920, 1080);
        assert_eq!((m.l, m.a, m.ol, m.oa, m.x, m.y, m.dl, m.da), (1920, 1080, 1920, 1080, 0, 0, 1920, 1080));
        assert_eq!(taxa(m.l, m.a), 6_220_800);
    }
    #[test]
    fn telas_grandes_encolhem_mantendo_a_proporcao() {
        for (l, a, quer) in [(3840, 2160, (1920, 1080)), (2560, 1440, (1920, 1080)), (2560, 1600, (1920, 1200)), (1440, 2560, (1080, 1920)), (1920, 1200, (1920, 1200))] {
            let m = medidas(l, a);
            vale(m);
            assert_eq!((m.l, m.a, m.ol, m.oa), (quer.0, quer.1, l, a));
        }
    }
    #[test]
    fn lado_impar_perde_um_pixel_em_vez_de_esticar() {
        let m = medidas(641, 479);
        assert_eq!((m.ol, m.oa, m.dl, m.da, m.l, m.a), (640, 478, 640, 478, 640, 478));
    }
    #[test]
    fn faixas_finas_e_pedacos_minusculos_ganham_bordas_pretas() {
        let faixa = medidas(1200, 100);
        vale(faixa);
        assert_eq!((faixa.l, faixa.a, faixa.dl, faixa.da, faixa.x, faixa.y), (1200, 400, 1200, 100, 0, 150));
        let coluna = medidas(100, 900);
        vale(coluna);
        assert_eq!((coluna.l, coluna.a, coluna.x), (300, 900, 100));
        let pingo = medidas(1, 1);
        vale(pingo);
        assert_eq!((pingo.l, pingo.a, pingo.ol, pingo.oa), (128, 128, 1, 1));
        // Nenhuma medida possível escapa das regras.
        for l in [1, 2, 3, 63, 128, 129, 500, 1919, 1921, 5120, 7680] {
            for a in [1, 2, 31, 127, 300, 1079, 1201, 2160, 4320] {
                vale(medidas(l, a));
            }
        }
    }
    #[test]
    fn a_taxa_tem_piso_e_teto() {
        assert_eq!((taxa(128, 128), taxa(8000, 8000)), (1_500_000, 12_000_000));
    }
    #[test]
    fn tempo_escrito() {
        assert_eq!([duracao(0), duracao(7), duracao(723), duracao(3729)], ["0:00", "0:07", "12:03", "1:02:09"]);
    }
}
