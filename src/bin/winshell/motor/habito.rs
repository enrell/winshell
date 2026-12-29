//! O que você mais abre, e o que escolhe depois de digitar cada texto. É o que põe o seu programa na frente do que só tem o nome parecido.
//! Fica nas preferências, só neste PC. Só lógica.
use std::{cmp::Ordering, collections::HashMap};

/// Em quantos dias uma abertura passa a valer metade: o que você largou desce sozinho.
const METADE: f32 = 14.0;
const PROGRAMAS: usize = 150;
const ESCOLHAS: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uso {
    pontos: f32,
    /// O dia em que foi contado, desde 1970.
    dia: i64,
}
impl Uso {
    fn em(self, hoje: i64) -> f32 {
        self.pontos * 0.5f32.powf((hoje - self.dia).max(0) as f32 / METADE)
    }
    fn mais_um(&mut self, hoje: i64) {
        *self = Uso { pontos: self.em(hoje) + 1.0, dia: hoje };
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Habito {
    usos: HashMap<String, Uso>,
    /// O texto digitado, já simplificado, e o item que você abriu.
    escolhas: HashMap<(String, String), Uso>,
}
impl Habito {
    pub fn abriu(&mut self, item: &str, hoje: i64) {
        self.usos.entry(item.into()).or_default().mais_um(hoje);
    }
    pub fn escolheu(&mut self, texto: &str, item: &str, hoje: i64) {
        self.escolhas.entry((texto.into(), item.into())).or_default().mais_um(hoje);
    }
    /// Aberturas recentes: uma de hoje vale 1, uma de duas semanas atrás vale metade.
    pub fn uso(&self, item: &str, hoje: i64) -> f32 {
        self.usos.get(item).map_or(0.0, |u| u.em(hoje))
    }
    /// Quantas vezes este texto levou a este item. Um pedaço do texto, ou ele com mais letras, conta pela metade.
    pub fn escolha(&self, texto: &str, item: &str, hoje: i64) -> f32 {
        let perto = |t: &str| t.starts_with(texto) || t.chars().count() >= 2 && texto.starts_with(t);
        self.escolhas
            .iter()
            .filter(|((_, i), _)| i == item)
            .map(|((t, _), u)| if t == texto { u.em(hoje) } else if perto(t) { u.em(hoje) / 2.0 } else { 0.0 })
            .fold(0.0, f32::max)
    }

    // Guardar --------------------------------------------------------------------------------------------------------------
    /// Uma linha por item: pontos, dia, item e, nas escolhas, o texto. Os menos usados ficam de fora.
    pub fn para_texto(&self, hoje: i64) -> String {
        let limpo = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let mut l: Vec<(f32, String)> = self.usos.iter().map(|(i, u)| (u.em(hoje), format!("{:.2}\t{}\t{}", u.pontos, u.dia, limpo(i)))).collect();
        let mut e: Vec<(f32, String)> =
            self.escolhas.iter().map(|((t, i), u)| (u.em(hoje), format!("{:.2}\t{}\t{}\t{}", u.pontos, u.dia, limpo(i), limpo(t)))).collect();
        for (v, max) in [(&mut l, PROGRAMAS), (&mut e, ESCOLHAS)] {
            v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal).then_with(|| a.1.cmp(&b.1)));
            v.truncate(max);
        }
        l.into_iter().chain(e).map(|x| x.1).collect::<Vec<_>>().join("\n")
    }
    pub fn de_texto(s: &str) -> Habito {
        let mut h = Habito::default();
        for l in s.lines() {
            let mut c = l.split('\t');
            let (Some(Ok(pontos)), Some(Ok(dia)), Some(item)) = (c.next().map(str::parse::<f32>), c.next().map(str::parse), c.next()) else { continue };
            if !pontos.is_finite() || pontos <= 0.0 || item.is_empty() {
                continue;
            }
            let u = Uso { pontos, dia };
            match c.next() {
                Some(t) => h.escolhas.insert((t.into(), item.into()), u),
                None => h.usos.insert(item.into(), u),
            };
        }
        h
    }
    /// O formato antigo: só a contagem e o item.
    pub fn de_contagem(s: &str, hoje: i64) -> Habito {
        let usos = s.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, i)| Some((i.to_string(), Uso { pontos: n.parse::<u32>().ok()? as f32, dia: hoje })));
        Habito { usos: usos.collect(), ..Default::default() }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn o_que_voce_largou_desce() {
        let mut h = Habito::default();
        for _ in 0..8 {
            h.abriu("antigo", 0);
        }
        h.abriu("novo", 60);
        h.abriu("novo", 60);
        assert_eq!(h.uso("antigo", 0), 8.0);
        assert!((h.uso("antigo", 14) - 4.0).abs() < 0.01);
        assert!(h.uso("novo", 60) > h.uso("antigo", 60));
        assert_eq!(h.uso("nunca", 60), 0.0);
    }
    #[test]
    fn lembra_o_texto_e_os_parecidos() {
        let mut h = Habito::default();
        h.escolheu("mouse", "lan", 5);
        h.escolheu("mouse", "lan", 5);
        assert_eq!(h.escolha("mouse", "lan", 5), 2.0);
        assert_eq!(h.escolha("mou", "lan", 5), 1.0);
        assert_eq!(h.escolha("mouse x", "lan", 5), 1.0);
        assert_eq!((h.escolha("casa", "lan", 5), h.escolha("mouse", "outro", 5)), (0.0, 0.0));
    }
    #[test]
    fn guarda_e_le() {
        let mut h = Habito::default();
        h.abriu("a", 3);
        h.escolheu("x y", "a", 4);
        assert_eq!(Habito::de_texto(&h.para_texto(4)), h);
        assert_eq!(Habito::de_texto("lixo\n\nNaN\t1\ta\n-1\t1\ta\n1\tx\ta\n1\t1\t"), Habito::default());
        assert_eq!(Habito::de_contagem("7\tb\nlixo", 9).uso("b", 9), 7.0);
        for i in 0..400 {
            h.abriu(&format!("p{i}"), 4);
        }
        assert_eq!(Habito::de_texto(&h.para_texto(4)).usos.len(), PROGRAMAS);
    }
}
