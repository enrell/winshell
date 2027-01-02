//! Encaixar uma janela solta em um lado, em um canto ou na tela toda. É a conta, sem tocar em janela nenhuma. Substitui o encaixe do
//! Windows, que fica desligado enquanto o winshell roda, nos jeitos em que as janelas são soltas.
use super::rolar::Caixa;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zona {
    Cheia,
    /// Da coluna e da linha: -1 é esquerda ou topo, 1 é direita ou base, 0 é o lado inteiro.
    Parte(i8, i8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pedido {
    Por(Zona),
    /// De volta ao tamanho de antes.
    Soltar,
    Minimizar,
    /// Só a altura toda, sem mudar de coluna.
    Esticar,
    /// Para o monitor daquele lado.
    Monitor(i8),
    Nada,
}
/// As teclas, na ordem do Windows: esquerda, cima, direita, baixo. De 4 em 4: sozinhas, com Alt e com Shift.
pub fn tecla(i: usize, agora: Option<Zona>) -> Pedido {
    use {Pedido::*, Zona::*};
    let (x, y) = [(-1, 0), (0, -1), (1, 0), (0, 1)][i % 4];
    match (i / 4, x, y) {
        // Com Alt, metades: é o jeito direto de chegar às de cima e de baixo.
        (1, x, y) => Por(Parte(x, y)),
        (2, 0, -1) => Esticar,
        (2, 0, _) => Soltar,
        (2, x, _) => Monitor(x),
        (_, 0, -1) => match agora {
            None | Some(Parte(0, -1)) => Por(Cheia),
            Some(Cheia) => Nada,
            Some(Parte(0, _)) => Soltar,
            Some(Parte(_, -1)) => Por(Cheia),
            Some(Parte(c, l)) => Por(Parte(c, l - 1)),
        },
        (_, 0, _) => match agora {
            None | Some(Parte(_, 1)) => Minimizar,
            Some(Cheia) | Some(Parte(0, _)) => Soltar,
            Some(Parte(c, l)) => Por(Parte(c, l + 1)),
        },
        (_, x, _) => match agora {
            None | Some(Cheia) => Por(Parte(x, 0)),
            Some(Parte(c, 0)) if c == -x => Soltar,
            Some(Parte(_, l)) => Por(Parte(x, l)),
        },
    }
}
/// O lugar de uma zona, com o mesmo espaço entre as janelas dos outros jeitos.
pub fn lugar(z: Zona, vista: Caixa, vao: i32) -> Caixa {
    let Zona::Parte(c, l) = z else { return vista };
    let eixo = |de: i32, total: i32, k: i8| {
        let livre = total - 2 * vao;
        let metade = (livre - vao) / 2;
        match k {
            0 => (de + vao, livre),
            -1 => (de + vao, metade),
            _ => (de + total - vao - (livre - vao - metade), livre - vao - metade),
        }
    };
    let ((x, l_), (y, a)) = (eixo(vista.x, vista.l, c), eixo(vista.y, vista.a, l));
    Caixa { x, y, l: l_, a }
}
/// A janela não aceita ficar tão pequena: cresce a partir da borda em que está, sem sair da tela.
pub fn com_minimo(r: Caixa, min: (i32, i32), vista: Caixa) -> Caixa {
    let (l, a) = (r.l.max(min.0), r.a.max(min.1));
    let volta = |x: i32, t: i32, de: i32, total: i32| x.min(de + total - t).max(de);
    Caixa { x: volta(r.x, l, vista.x, vista.l), y: volta(r.y, a, vista.y, vista.a), l, a }
}
/// Para onde vai a janela que você está arrastando, se soltar agora. Só as bordas da tela encaixam, e `tela` é a do monitor em que o ponteiro está.
pub fn na_borda((x, y): (i32, i32), tela: Caixa) -> Option<Zona> {
    if x < tela.x || x >= tela.direita() || y < tela.y || y >= tela.base() {
        return None;
    }
    let perto = |v: i32, de: i32, ate: i32| if v <= de + 1 { -1 } else if v >= ate - 2 { 1 } else { 0 };
    let (c, l) = (perto(x, tela.x, tela.direita()), perto(y, tela.y, tela.base()));
    let canto = |v: i32, de: i32, total: i32| if v < de + total / 8 { -1 } else if v >= de + total - total / 8 { 1 } else { 0 };
    match (c, l) {
        (0, -1) => Some(match canto(x, tela.x, tela.l) {
            0 => Zona::Cheia,
            c => Zona::Parte(c, -1),
        }),
        (0, _) => None,
        (c, _) => Some(Zona::Parte(c, canto(y, tela.y, tela.a))),
    }
}
/// Tirada do encaixe com o mouse, ela volta ao tamanho de antes, com o ponteiro na mesma altura e na mesma proporção da largura.
pub fn solta_no_ponteiro(r: Caixa, era: (i32, i32), (px, _): (i32, i32)) -> Caixa {
    let parte = (px - r.x) as f32 / r.l.max(1) as f32;
    Caixa { x: px - (parte.clamp(0.0, 1.0) * era.0 as f32) as i32, y: r.y, l: era.0, a: era.1 }
}

#[cfg(test)]
mod testes {
    use super::*;
    use Zona::*;
    const V: Caixa = Caixa { x: 0, y: 36, l: 1920, a: 1044 };
    const T: Caixa = Caixa { x: 0, y: 0, l: 1920, a: 1080 };
    #[test]
    fn as_partes_fecham_a_tela() {
        for vao in [0, 8, 14, 24, 25] {
            let p = |c, l| lugar(Parte(c, l), V, vao);
            let (e, d) = (p(-1, 0), p(1, 0));
            assert_eq!((e.x, d.x - e.direita(), 1920 - d.direita()), (vao, vao, vao));
            assert_eq!((p(0, -1).y - 36, p(0, 1).y - p(0, -1).base(), 1080 - p(0, 1).base()), (vao, vao, vao));
            let cantos = [p(-1, -1), p(1, -1), p(-1, 1), p(1, 1)];
            for (i, a) in cantos.iter().enumerate() {
                assert!(cantos[i + 1..].iter().all(|b| !a.cruza(b)));
            }
            assert_eq!(p(1, 1).direita(), d.direita());
        }
        assert_eq!(lugar(Cheia, V, 8), V);
        let r = com_minimo(lugar(Parte(1, 1), V, 8), (1200, 700), V);
        assert_eq!((r.l, r.a, r.direita(), r.base()), (1200, 700, 1920, 1080));
    }
    #[test]
    fn setas_passam_por_todas() {
        let t = |i, z| tecla(i, z);
        assert_eq!(t(0, None), Pedido::Por(Parte(-1, 0)));
        assert_eq!(t(1, Some(Parte(-1, 0))), Pedido::Por(Parte(-1, -1)));
        assert_eq!(t(2, Some(Parte(-1, -1))), Pedido::Por(Parte(1, -1)));
        assert_eq!(t(3, Some(Parte(1, -1))), Pedido::Por(Parte(1, 0)));
        assert_eq!(t(3, Some(Parte(1, 0))), Pedido::Por(Parte(1, 1)));
        assert_eq!((t(2, Some(Parte(-1, 0))), t(3, Some(Cheia)), t(3, None)), (Pedido::Soltar, Pedido::Soltar, Pedido::Minimizar));
        assert_eq!((t(1, None), t(1, Some(Cheia))), (Pedido::Por(Cheia), Pedido::Nada));
        // Win + Alt + setas: as quatro metades.
        let alt: Vec<_> = (4..8).map(|i| t(i, Some(Cheia))).collect();
        assert_eq!(alt, [(-1, 0), (0, -1), (1, 0), (0, 1)].map(|(c, l)| Pedido::Por(Parte(c, l))));
        assert_eq!((t(8, None), t(9, None), t(10, None), t(11, None)), (Pedido::Monitor(-1), Pedido::Esticar, Pedido::Monitor(1), Pedido::Soltar));
    }
    #[test]
    fn arrastar_ate_a_borda() {
        let n = |x, y| na_borda((x, y), T);
        assert_eq!((n(0, 500), n(1919, 500), n(900, 0)), (Some(Parte(-1, 0)), Some(Parte(1, 0)), Some(Cheia)));
        assert_eq!((n(0, 5), n(1919, 1070), n(30, 0)), (Some(Parte(-1, -1)), Some(Parte(1, 1)), Some(Parte(-1, -1))));
        assert_eq!((n(900, 1079), n(900, 500), n(6, 500)), (None, None, None));
        // Passou da borda: está em outro monitor.
        for (x, y) in [(2500, 500), (-500, 500), (900, -300), (1920, 0), (-1, 1079), (0, 1080)] {
            assert_eq!(n(x, y), None, "{x},{y}");
        }
        // E lá as bordas são as dele, inclusive a que ele divide com este.
        let outro = Caixa { x: 1920, y: -200, l: 2560, a: 1440 };
        let n = |x, y| na_borda((x, y), outro);
        assert_eq!((n(1920, 500), n(4479, 500), n(3000, -200), n(1919, 500)), (Some(Parte(-1, 0)), Some(Parte(1, 0)), Some(Cheia), None));
        // Ao acaso: o encaixe é no monitor do ponteiro, e a janela nunca entra em outro.
        let c = |x, y, l, a| Caixa { x, y, l, a };
        let todos = [T, outro, c(-1280, 300, 1280, 1024), c(0, 1080, 1920, 1200)];
        let (mut s, mut vezes) = (5u32, 0);
        for _ in 0..30_000 {
            let mut sorte = |de: i32, ate: i32| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                de + ((s >> 16) % (ate - de) as u32) as i32
            };
            let t = todos[sorte(0, 4) as usize];
            // Metade das vezes, perto de uma borda.
            let x = if sorte(0, 2) == 0 { [t.x, t.direita()][sorte(0, 2) as usize] + sorte(-3, 4) } else { sorte(-1400, 4600) };
            let y = sorte(-300, 2400);
            for m in todos {
                let Some(z) = na_borda((x, y), m) else { continue };
                vezes += 1;
                assert!(c(x, y, 1, 1).cruza(&m), "{x},{y} não está em {m:?}");
                let r = lugar(z, m, 8);
                assert!(r.cruza(&m) && todos.iter().all(|o| *o == m || !o.cruza(&r)), "{r:?}");
            }
        }
        assert!(vezes > 1000);
        let r = solta_no_ponteiro(Caixa { x: 100, y: 50, l: 1000, a: 900 }, (500, 400), (600, 60));
        assert_eq!(r, Caixa { x: 350, y: 50, l: 500, a: 400 });
    }
}
