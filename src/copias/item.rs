//! Conteúdo de uma cópia: os formatos originais (texto, HTML, imagem…) e um resumo para a lista.
//! `unsafe` aqui: só para desenhar a imagem reduzida, com o cabeçalho já conferido.
use super::cripto::{comprimir, descomprimir, sha256};
use crate::ui::Pixels;
use windows::Win32::Graphics::Gdi::*;

pub const TEXTO: &str = "#13";
pub const IMAGEM: &str = "#8";
/// Quanto do texto fica na memória para mostrar e buscar. O resto continua no disco, inteiro.
pub const RESUMO: usize = 64 * 1024;

/// Formatos na ordem original. Os padrões do Windows são "#número"; os outros, pelo nome.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copia(pub Vec<(String, Vec<u8>)>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tipo {
    Texto,
    Imagem,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    /// Milissegundos desde 1970.
    pub quando: u64,
    /// O executável de onde veio. Vazio: não se sabe.
    pub origem: String,
    pub tipo: Tipo,
    pub largura: u32,
    pub altura: u32,
    /// Letras, no texto; bytes, na imagem.
    pub total: u64,
    pub resumo: String,
    pub hash: [u8; 32],
}

fn p32(o: &mut Vec<u8>, n: u32) {
    o.extend_from_slice(&n.to_le_bytes());
}
fn pbytes(o: &mut Vec<u8>, b: &[u8]) {
    p32(o, b.len() as u32);
    o.extend_from_slice(b);
}
struct Leitor<'a>(&'a [u8]);
impl<'a> Leitor<'a> {
    fn n(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = b;
        Some(a)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.n(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.n(8)?.try_into().ok()?))
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.n(n)
    }
    fn texto(&mut self) -> Option<String> {
        Some(String::from_utf8_lossy(self.bytes()?).into_owned())
    }
}

impl Copia {
    pub fn de_texto(s: &str) -> Self {
        Copia(vec![(TEXTO.into(), s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())])
    }
    pub fn pega(&self, nome: &str) -> Option<&[u8]> {
        self.0.iter().find(|f| f.0 == nome).map(|f| f.1.as_slice())
    }
    pub fn texto(&self) -> Option<String> {
        let u: Vec<u16> = self.pega(TEXTO)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&u))
    }
    /// Só o texto, sem a formatação. Uma imagem continua como é.
    pub fn sem_formato(mut self) -> Self {
        if self.pega(TEXTO).is_some() {
            self.0.retain(|f| f.0 == TEXTO);
        }
        self
    }
    pub fn empacotar(&self) -> Option<Vec<u8>> {
        let mut o = vec![];
        p32(&mut o, self.0.len() as u32);
        for (n, d) in &self.0 {
            pbytes(&mut o, n.as_bytes());
            pbytes(&mut o, d);
        }
        comprimir(&o)
    }
    pub fn desempacotar(b: &[u8]) -> Option<Self> {
        let b = descomprimir(b)?;
        let mut l = Leitor(&b);
        let n = l.u32()?;
        (0..n).map(|_| Some((l.texto()?, l.bytes()?.to_vec()))).collect::<Option<_>>().map(Copia)
    }
    /// Resumo da cópia, ou `None` se não há texto nem imagem.
    pub fn meta(&self, origem: &str, quando: u64) -> Option<Meta> {
        let mut m =
            Meta { quando, origem: origem.into(), tipo: Tipo::Texto, largura: 0, altura: 0, total: 0, resumo: String::new(), hash: [0; 32] };
        let base = match self.texto().filter(|t| !t.is_empty()) {
            Some(t) => {
                m.total = t.chars().count() as u64;
                let corte = (0..=t.len().min(RESUMO)).rev().find(|i| t.is_char_boundary(*i)).unwrap_or(0);
                m.resumo = t[..corte].into();
                self.pega(TEXTO)?
            }
            None => {
                let d = self.pega(IMAGEM)?;
                (m.largura, m.altura, _) = dib(d)?;
                (m.tipo, m.total) = (Tipo::Imagem, d.len() as u64);
                d
            }
        };
        // O mesmo texto com outra formatação é outra cópia.
        let mut h = sha256(base).to_vec();
        for d in ["HTML Format", "Rich Text Format"].iter().filter_map(|f| self.pega(f)) {
            h.extend_from_slice(&sha256(d));
        }
        m.hash = sha256(&h);
        Some(m)
    }
}
impl Meta {
    pub fn empacotar(&self) -> Vec<u8> {
        let mut o = self.quando.to_le_bytes().to_vec();
        pbytes(&mut o, self.origem.as_bytes());
        o.push((self.tipo == Tipo::Imagem) as u8);
        p32(&mut o, self.largura);
        p32(&mut o, self.altura);
        o.extend_from_slice(&self.total.to_le_bytes());
        pbytes(&mut o, self.resumo.as_bytes());
        o.extend_from_slice(&self.hash);
        o
    }
    /// Devolve o resumo e o que vem depois dele (a cópia, quando está no mesmo registro).
    pub fn desempacotar(b: &[u8]) -> Option<(Self, &[u8])> {
        let mut l = Leitor(b);
        let m = Meta {
            quando: l.u64()?,
            origem: l.texto()?,
            tipo: if l.n(1)?[0] == 0 { Tipo::Texto } else { Tipo::Imagem },
            largura: l.u32()?,
            altura: l.u32()?,
            total: l.u64()?,
            resumo: l.texto()?,
            hash: l.n(32)?.try_into().ok()?,
        };
        Some((m, l.0))
    }
}

/// Largura, altura e início dos pontos de uma imagem copiada, com os tamanhos conferidos: ela vem de outro programa.
pub fn dib(d: &[u8]) -> Option<(u32, u32, usize)> {
    let u = |p: usize| Some(u32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?));
    let cab = u(0)? as usize;
    if !(40..=200).contains(&cab) {
        return None;
    }
    let (l, a) = (u(4)? as i32, (u(8)? as i32).checked_abs()?);
    let (bits, comp, usadas) = (u(12)? >> 16, u(16)?, u(32)? as usize);
    if l <= 0 || a <= 0 {
        return None;
    }
    let cores = if usadas > 0 { usadas.min(256) } else if bits <= 8 { 1 << bits } else { 0 };
    let mascaras = match comp {
        3 if cab == 40 => 12,
        6 if cab == 40 => 16,
        _ => 0,
    };
    let ini = cab + cores * 4 + mascaras;
    let linha = (l as usize).checked_mul(bits as usize)?.div_ceil(32) * 4;
    // Sem compressão, o tamanho tem de bater; nas outras (JPEG, PNG) quem lê é o decodificador.
    if matches!(comp, 0 | 3 | 6) && d.len() < ini.checked_add(linha.checked_mul(a as usize)?)? {
        return None;
    }
    (d.len() > ini).then_some((l as u32, a as u32, ini))
}
/// A imagem reduzida para caber em `max_l` × `max_a`.
pub fn reduzir(d: &[u8], max_l: u32, max_a: u32) -> Option<Pixels> {
    let (l, a, ini) = dib(d)?;
    let e = (max_l as f64 / l as f64).min(max_a as f64 / a as f64).min(1.0);
    let (nl, na) = (((l as f64 * e).round() as u32).max(1), ((a as f64 * e).round() as u32).max(1));
    // O GDI exige o cabeçalho alinhado; um Vec<u32> garante isso.
    let cab: Vec<u32> = d[..ini].chunks(4).map(|c| u32::from_le_bytes(std::array::from_fn(|i| c.get(i).copied().unwrap_or(0)))).collect();
    let alvo = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: nl as i32,
            biHeight: -(na as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: `dib` conferiu que os pontos cabem em `d`; o bitmap de destino tem nl × na pontos de 4 bytes.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut p = std::ptr::null_mut();
        let Ok(b) = CreateDIBSection(Some(dc), &alvo, DIB_RGB_COLORS, &mut p, None, 0) else {
            let _ = DeleteDC(dc);
            return None;
        };
        let antes = SelectObject(dc, b.into());
        SetStretchBltMode(dc, HALFTONE);
        let r = StretchDIBits(
            dc, 0, 0, nl as i32, na as i32, 0, 0, l as i32, a as i32, Some(d[ini..].as_ptr() as _), cab.as_ptr() as _, DIB_RGB_COLORS, SRCCOPY,
        );
        let _ = GdiFlush();
        let mut dados = std::slice::from_raw_parts(p as *const u8, (nl * na * 4) as usize).to_vec();
        SelectObject(dc, antes);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(dc);
        // O GDI não entende de transparência.
        dados.chunks_exact_mut(4).for_each(|c| c[3] = 255);
        (r != 0).then_some(Pixels { l: nl, a: na, dados })
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;
    /// Ruído de 32 bits: não comprime, então vai para "grandes".
    pub fn imagem(n: u32, l: u32, a: u32) -> Copia {
        let mut d: Vec<u8> = [40, l, a, 1 | 32 << 16, 0, l * a * 4, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut x = n.wrapping_mul(2_654_435_761) | 1;
        for _ in 0..l * a {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            d.extend_from_slice(&x.to_le_bytes());
        }
        Copia(vec![(IMAGEM.into(), d)])
    }
    #[test]
    fn imagem_que_mente_o_tamanho() {
        let d = imagem(1, 20, 10).0.remove(0).1;
        assert_eq!(dib(&d), Some((20, 10, 40)));
        assert_eq!(dib(&d[..d.len() - 1]), None);
        for (p, v) in [(4, 0u32), (4, u32::MAX), (8, 0), (8, i32::MIN as u32), (0, 12), (0, u32::MAX), (4, 0x7FFF_FFFF)] {
            let mut x = d.clone();
            x[p..p + 4].copy_from_slice(&v.to_le_bytes());
            assert_eq!(dib(&x), None, "{p} {v}");
        }
        assert_eq!(dib(&d[..30]), None);
    }
    #[test]
    fn reducao() {
        let mut d = imagem(1, 40, 20).0.remove(0).1;
        d[40..].chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&[10, 20, 30, 0]));
        let p = reduzir(&d, 10, 10).unwrap();
        assert_eq!((p.l, p.a), (10, 5));
        assert!(p.dados.chunks_exact(4).all(|c| c == [10, 20, 30, 255]));
        assert_eq!(reduzir(&d, 900, 900).map(|p| (p.l, p.a)), Some((40, 20)));
    }
    #[test]
    fn so_o_texto() {
        let mut c = Copia::de_texto("oi");
        c.0.push(("HTML Format".into(), b"<b>oi</b>".to_vec()));
        assert_eq!(c.clone().sem_formato(), Copia::de_texto("oi"));
        assert_eq!(Copia::desempacotar(&c.empacotar().unwrap()), Some(c));
        let i = imagem(2, 4, 4);
        assert_eq!(i.clone().sem_formato(), i);
    }
}
