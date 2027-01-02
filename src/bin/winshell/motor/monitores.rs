//! A conta entre monitores, sem perguntar nada ao Windows: qual é o do lado, onde a janela fica no outro e para onde vai a que não pode aparecer em nenhum.
//! As janelas arrumadas ficam no da barra, que começa no ponto zero; nos outros, todas são soltas.
use super::rolar::Caixa;

/// O que fica escondido passa da beirada por isto: a sombra de uma janela também aparece.
pub const ALEM: i32 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Monitor {
    pub tela: Caixa,
    /// Sem as barras.
    pub livre: Caixa,
    pub escala: f32,
}
/// O monitor daquele lado (-1 ou 1), contando da esquerda para a direita.
pub fn vizinho(todos: &[Monitor], de: &Monitor, lado: i32) -> Option<Monitor> {
    let mut v = todos.to_vec();
    v.sort_by_key(|m| (m.tela.x, m.tela.y));
    let i = v.iter().position(|m| m.tela == de.tela)?;
    v.get(i.checked_add_signed(lado as isize)?).copied()
}
/// O lugar de uma janela em outro monitor: no mesmo canto ou no mesmo meio, com o tamanho que a escala dele pede, e sempre cabendo.
pub fn levar(r: Caixa, de: &Monitor, para: &Monitor) -> Caixa {
    let k = para.escala / de.escala;
    let eixo = |x: i32, t: i32, (d, dt): (i32, i32), (p, pt): (i32, i32)| {
        let novo = ((t as f32 * k).round() as i32).clamp(1, pt.max(1));
        let parte = ((x - d) as f32 / (dt - t).max(1) as f32).clamp(0.0, 1.0);
        (p + ((pt - novo) as f32 * parte).round() as i32, novo)
    };
    let (d, p) = (de.livre, para.livre);
    let ((x, l), (y, a)) = (eixo(r.x, r.l, (d.x, d.l), (p.x, p.l)), eixo(r.y, r.a, (d.y, d.a), (p.y, p.a)));
    Caixa { x, y, l, a }
}
/// Foi levada de um lugar para outro, e não esticada. Em um monitor de outra escala o programa muda o próprio tamanho, na mesma proporção.
pub fn so_levada(era: Caixa, escala_era: f32, r: Caixa, escala: f32) -> bool {
    let k = escala / escala_era;
    let mesmo = |era: i32, t: i32| (era as f32 * k - t as f32).abs() <= if k == 1.0 { 2.0 } else { t as f32 * 0.05 };
    (r.x, r.y) != (era.x, era.y) && mesmo(era.l, r.l) && mesmo(era.a, r.a)
}
/// Quanto subir e quanto descer para uma janela do monitor da barra, de altura `tela`, não aparecer nem nele nem nos outros.
pub fn sumir(tela: i32, outros: &[Caixa]) -> (i32, i32) {
    let (topo, base) = outros.iter().fold((0, tela), |(t, b), o| (t.min(o.y), b.max(o.base())));
    (tela - topo + ALEM, base + ALEM)
}

#[cfg(test)]
pub mod testes {
    use super::*;
    fn m(x: i32, y: i32, l: i32, a: i32, escala: f32) -> Monitor {
        Monitor { tela: Caixa { x, y, l, a }, livre: Caixa { x, y: y + 36, l, a: a - 36 }, escala }
    }
    #[test]
    fn o_do_lado() {
        let (a, b, c) = (m(0, 0, 1920, 1080, 1.0), m(1920, -200, 2560, 1440, 1.5), m(-1280, 300, 1280, 1024, 1.0));
        let v = [a, b, c];
        assert_eq!((vizinho(&v, &a, 1), vizinho(&v, &a, -1)), (Some(b), Some(c)));
        assert_eq!((vizinho(&v, &b, 1), vizinho(&v, &c, -1), vizinho(&v, &c, 1)), (None, None, Some(a)));
        assert_eq!(vizinho(&[a], &a, 1), None);
        // O monitor que acabou de sair não é vizinho de ninguém.
        assert_eq!(vizinho(&[a, c], &b, -1), None);
        // Um em cima do outro: o de cima vem antes.
        let d = m(0, -1080, 1920, 1080, 1.0);
        assert_eq!((vizinho(&[a, d], &a, -1), vizinho(&[a, d], &a, 1)), (Some(d), None));
    }
    #[test]
    fn de_um_para_o_outro() {
        let (a, b) = (m(0, 0, 1920, 1080, 1.0), m(1920, -200, 2560, 1440, 1.0));
        let c = |x, y, l, a| Caixa { x, y, l, a };
        // Encostada nos cantos, e no meio.
        assert_eq!(levar(c(0, 36, 800, 600), &a, &b), c(1920, -164, 800, 600));
        assert_eq!(levar(c(1120, 480, 800, 600), &a, &b), c(3680, 640, 800, 600));
        assert_eq!(levar(c(560, 258, 800, 600), &a, &b), c(1920 + 880, -164 + 402, 800, 600));
        // Maior do que o outro monitor: fica do tamanho dele. Escondida ou meio de fora, chega inteira.
        assert_eq!(levar(c(1920, -164, 2560, 1404), &b, &a), c(0, 36, 1920, 1044));
        assert_eq!(levar(c(-500, 2000, 800, 600), &a, &b), c(1920, 640, 800, 600));
        // Com outra escala, o mesmo tamanho para os olhos.
        let b = Monitor { escala: 1.5, ..b };
        assert_eq!(levar(c(0, 36, 800, 600), &a, &b), c(1920, -164, 1200, 900));
    }
    /// Monitores e janelas ao acaso: ela chega sempre inteira, e quem volta encontra o lugar de onde saiu.
    #[test]
    fn vai_e_volta() {
        let mut s = 77u32;
        let mut sorte = |de: i32, ate: i32| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            de + ((s >> 16) % (ate - de) as u32) as i32
        };
        for _ in 0..20_000 {
            let a = m(0, 0, sorte(800, 4000), sorte(600, 2200), [1.0, 1.25, 1.5, 2.0][sorte(0, 4) as usize]);
            let b = m(sorte(-4000, 4000), sorte(-2200, 2200), sorte(800, 4000), sorte(600, 2200), [1.0, 1.25, 1.5, 2.0][sorte(0, 4) as usize]);
            let (l, h) = (sorte(150, a.livre.l), sorte(100, a.livre.a));
            let r = Caixa { x: sorte(0, a.livre.l - l + 1), y: 36 + sorte(0, a.livre.a - h + 1), l, a: h };
            let v = levar(r, &a, &b);
            assert!(v.x >= b.livre.x && v.y >= b.livre.y && v.direita() <= b.livre.direita() && v.base() <= b.livre.base(), "{r:?} {v:?} {b:?}");
            assert_eq!(levar(r, &a, &a), r);
            let (k, w) = (b.escala / a.escala, levar(v, &b, &a));
            // Com folga nos dois, a volta é exata, a menos do arredondamento.
            if l as f32 * k < b.livre.l as f32 * 0.9 && h as f32 * k < b.livre.a as f32 * 0.9 && l < a.livre.l * 9 / 10 && h < a.livre.a * 9 / 10 {
                let perto = |a: i32, b: i32| (a - b).abs() <= 24;
                assert!(perto(w.x, r.x) && perto(w.y, r.y) && perto(w.l, r.l) && perto(w.a, r.a), "{r:?} {w:?}");
            }
        }
    }
    #[test]
    fn levada_ou_esticada() {
        let c = |x, l, a| Caixa { x, y: 50, l, a };
        let era = c(100, 900, 700);
        assert!(so_levada(era, 1.0, c(400, 900, 700), 1.0) && so_levada(era, 1.0, c(400, 901, 699), 1.0));
        assert!(!so_levada(era, 1.0, era, 1.0) && !so_levada(era, 1.0, c(80, 920, 700), 1.0));
        // Passou para um monitor de outra escala: o programa cresce sozinho, e o terminal arredonda para letras inteiras.
        assert!(so_levada(era, 1.0, c(2400, 1350, 1050), 1.5) && so_levada(era, 1.0, c(2400, 1332, 1030), 1.5));
        assert!(!so_levada(era, 1.0, c(2400, 900, 700), 1.5));
    }
    #[test]
    fn some_de_todos() {
        assert_eq!(sumir(1080, &[]), (1140, 1140));
        let c = |x, y, l, a| Caixa { x, y, l, a };
        for outros in [vec![c(1920, 0, 1920, 1080)], vec![c(1920, -500, 2560, 1440), c(-1280, 400, 1280, 1024)], vec![c(0, -1440, 2560, 1440)], vec![c(200, 1080, 1280, 720)]] {
            let (sobe, desce) = sumir(1080, &outros);
            for (x, l) in [(0, 1920), (-900, 800), (1980, 950), (3000, 1900)] {
                let (acima, abaixo) = (c(x, 44 - sobe, l, 1036), c(x, 44 + desce, l, 1036));
                assert!(outros.iter().all(|o| !o.cruza(&acima) && !o.cruza(&abaixo)), "{outros:?}");
                assert!(acima.base() <= -ALEM && abaixo.y >= 1080 + ALEM);
            }
        }
    }
}
