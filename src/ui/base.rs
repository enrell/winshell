//! Medidas e cores. Tudo em pixels lógicos: a escala da tela é aplicada na hora de desenhar.
use std::hash::{Hash, Hasher};

/// Retângulo: posição, largura e altura.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ret { pub x: f32, pub y: f32, pub l: f32, pub a: f32 }

pub const fn ret(x: f32, y: f32, l: f32, a: f32) -> Ret { Ret { x, y, l, a } }

impl Ret {
    pub fn direita(&self) -> f32 { self.x + self.l }
    pub fn base(&self) -> f32 { self.y + self.a }
    pub fn meio(&self) -> (f32, f32) { (self.x + self.l / 2.0, self.y + self.a / 2.0) }
    pub fn vazio(&self) -> bool { self.l <= 0.0 || self.a <= 0.0 }
    pub fn contem(&self, (x, y): (f32, f32)) -> bool { x >= self.x && y >= self.y && x < self.direita() && y < self.base() }
    /// Encolhe os quatro lados. Valor negativo aumenta.
    pub fn recuar(&self, d: f32) -> Ret { self.recuar_xy(d, d) }
    pub fn recuar_xy(&self, dx: f32, dy: f32) -> Ret { ret(self.x + dx, self.y + dy, (self.l - 2.0 * dx).max(0.0), (self.a - 2.0 * dy).max(0.0)) }
    pub fn mover(&self, dx: f32, dy: f32) -> Ret { ret(self.x + dx, self.y + dy, self.l, self.a) }
    /// Um retângulo deste tamanho, centrado aqui.
    pub fn centro(&self, l: f32, a: f32) -> Ret { ret(self.x + (self.l - l) / 2.0, self.y + (self.a - a) / 2.0, l, a) }
    /// Aumenta ou diminui a partir do meio.
    pub fn escalar(&self, e: f32) -> Ret { self.centro(self.l * e, self.a * e) }
    pub fn cruza(&self, o: &Ret) -> Option<Ret> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let r = ret(x, y, self.direita().min(o.direita()) - x, self.base().min(o.base()) - y);
        (!r.vazio()).then_some(r)
    }
    pub fn misturar(&self, o: &Ret, t: f32) -> Ret { let m = |a: f32, b: f32| a + (b - a) * t; ret(m(self.x, o.x), m(self.y, o.y), m(self.l, o.l), m(self.a, o.a)) }
    /// Corta uma faixa do topo e devolve a faixa. O que sobra continua em `self`.
    pub fn topo(&mut self, a: f32) -> Ret { let a = a.min(self.a).max(0.0); let r = ret(self.x, self.y, self.l, a); self.y += a; self.a -= a; r }
    /// Corta uma faixa de baixo.
    pub fn baixo(&mut self, a: f32) -> Ret { let a = a.min(self.a).max(0.0); self.a -= a; ret(self.x, self.y + self.a, self.l, a) }
    /// Corta uma faixa da esquerda.
    pub fn esq(&mut self, l: f32) -> Ret { let l = l.min(self.l).max(0.0); let r = ret(self.x, self.y, l, self.a); self.x += l; self.l -= l; r }
    /// Corta uma faixa da direita.
    pub fn dir(&mut self, l: f32) -> Ret { let l = l.min(self.l).max(0.0); self.l -= l; ret(self.x + self.l, self.y, l, self.a) }
    /// Mantém o retângulo dentro de `area`, movendo sem mudar o tamanho.
    pub fn prender(&self, area: &Ret) -> Ret {
        let x = self.x.min(area.direita() - self.l).max(area.x);
        let y = self.y.min(area.base() - self.a).max(area.y);
        ret(x, y, self.l, self.a)
    }
}

/// Cor com transparência, de 0 a 1 em cada parte.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cor { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }

impl Cor {
    /// `Cor::hex(0xffd21f)`.
    pub const fn hex(v: u32) -> Cor { Cor { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 } }
    pub fn para_hex(&self) -> u32 { let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32; c(self.r) << 16 | c(self.g) << 8 | c(self.b) }
    pub const fn alfa(self, a: f32) -> Cor { Cor { a, ..self } }
    /// Mistura as cores como elas estão no tema em uso.
    pub fn misturar(self, o: Cor, t: f32) -> Cor { self.do_tema().mescla(o.do_tema(), t) }
    /// Esta cor no tema em uso. Quem pinta já faz isto; só é preciso ao entregar a cor ao Windows.
    pub fn do_tema(self) -> Cor { super::temas::trocar(self) }
    /// A mesma cor, igual em todos os temas: para amostras. A diferença não chega a mudar um pixel.
    pub fn fixa(self) -> Cor { Cor { r: self.r + 1e-4, ..self } }
    pub(super) fn mescla(self, o: Cor, t: f32) -> Cor { let t = t.clamp(0.0, 1.0); let m = |a: f32, b: f32| a + (b - a) * t; Cor { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) } }
    fn luz(&self) -> f32 { let c = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }; 0.2126 * c(self.r) + 0.7152 * c(self.g) + 0.0722 * c(self.b) }
    /// Contraste entre duas cores opacas, como a WCAG mede (1 a 21).
    pub fn contraste(&self, o: &Cor) -> f32 { self.do_tema().razao(o.do_tema()) }
    pub(super) fn razao(self, o: Cor) -> f32 { let (a, b) = (self.luz(), o.luz()); (a.max(b) + 0.05) / (a.min(b) + 0.05) }
    /// Desenho sobre outra cor. Nos temas de cores claras, o branco vira preto e as outras escurecem até aparecer.
    pub fn sobre(self, fundo: Cor) -> Cor {
        if super::temas::atual() == 0 || self.contraste(&fundo) >= 2.8 { return self; } if self == BRANCO || self == TINTA { return fundo.tinta(); }
        (1..8).map(|i| self.misturar(TINTA, i as f32 * 0.1)).find(|c| c.contraste(&fundo) >= 2.8).unwrap_or(fundo.tinta())
    }
    /// Como o Windows guarda uma cor: azul, verde e vermelho.
    pub fn para_windows(self) -> u32 { let x = self.do_tema().para_hex(); (x & 0xFF) << 16 | x & 0xFF00 | x >> 16 & 0xFF }
    /// Preto ou branco: o que lê melhor por cima desta cor.
    pub fn tinta(&self) -> Cor { if self.contraste(&TINTA) >= self.contraste(&BRANCO) { TINTA } else { BRANCO } }
}

pub const BRANCO: Cor = Cor::hex(0xffffff);
/// Quase preto, para textos sobre cor.
pub const TINTA: Cor = Cor::hex(0x0c0c0f);
pub const AMARELO: Cor = Cor::hex(0xffd21f);
pub const CORAL: Cor = Cor::hex(0xff5a5f);
pub const AZUL: Cor = Cor::hex(0x4c8dff);
pub const VERDE: Cor = Cor::hex(0x2ee59d);
pub const VIOLETA: Cor = Cor::hex(0xa97bff);
pub const LARANJA: Cor = Cor::hex(0xff8f2b);
pub const MARINHO: Cor = Cor::hex(0x1b2a6b);
/// Paleta para escolher ou distribuir cores, com o nome de cada uma.
pub const PALETA: [(&str, Cor); 6] = [(marca!("Yellow"), AMARELO), (marca!("Coral"), CORAL), (marca!("Blue"), AZUL), (marca!("Green"), VERDE), (marca!("Violet"), VIOLETA), (marca!("Orange"), LARANJA)];

/// Identifica uma peça entre um quadro e outro. Precisa ser igual em todo quadro e única na janela.
pub type Id = u64;
/// `id("salvar")` ou `id(("linha", i))`.
pub fn id(t: impl Hash) -> Id { let mut h = std::collections::hash_map::DefaultHasher::new(); t.hash(&mut h); h.finish() | 1 }

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn cortes() {
        let mut r = ret(0.0, 0.0, 100.0, 50.0);
        assert_eq!(r.topo(10.0), ret(0.0, 0.0, 100.0, 10.0)); assert_eq!(r.baixo(5.0), ret(0.0, 45.0, 100.0, 5.0));
        assert_eq!(r.esq(20.0), ret(0.0, 10.0, 20.0, 35.0)); assert_eq!(r.dir(30.0), ret(70.0, 10.0, 30.0, 35.0)); assert_eq!(r, ret(20.0, 10.0, 50.0, 35.0));
        assert_eq!(r.topo(999.0).a, 35.0); assert!(r.vazio());
        assert_eq!(ret(90.0, 90.0, 50.0, 50.0).prender(&ret(0.0, 0.0, 100.0, 100.0)), ret(50.0, 50.0, 50.0, 50.0));
        assert!(ret(0.0, 0.0, 5.0, 5.0).cruza(&ret(5.0, 0.0, 5.0, 5.0)).is_none());
    }
    #[test] fn texto_legivel_sobre_toda_a_paleta() { for (n, c) in PALETA { assert!(c.contraste(&c.tinta()) >= 4.5, "{n}"); assert_eq!(Cor::hex(c.para_hex()), c); } assert_eq!(MARINHO.tinta(), BRANCO); }
}
