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

/// O texto até o zero do fim, com ele: depois vem a sobra da memória do outro programa, que muda a cada cópia.
fn ate_o_zero(d: &[u8], letra: usize) -> &[u8] {
    d.chunks_exact(letra).position(|c| c.iter().all(|b| *b == 0)).map_or(d, |n| &d[..(n + 1) * letra])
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
                ate_o_zero(self.pega(TEXTO)?, 2)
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
            h.extend_from_slice(&sha256(ate_o_zero(d, 1)));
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
    // JPEG e PNG dentro de uma imagem dessas são só para impressoras: para a tela o Windows não os abre, e confia no tamanho que eles dizem ter.
    if matches!(d[16], 4 | 5) {
        return None;
    }
    let e = (max_l as f64 / l as f64).min(max_a as f64 / a as f64).min(1.0);
    let (nl, na) = (((l as f64 * e).round() as u32).max(1), ((a as f64 * e).round() as u32).max(1));
    // O GDI exige o cabeçalho alinhado; um Vec<u32> garante isso.
    let mut cab: Vec<u32> = d[..ini].chunks(4).map(|c| u32::from_le_bytes(std::array::from_fn(|i| c.get(i).copied().unwrap_or(0)))).collect();
    // O tamanho dos pontos é o que veio, não o que o programa disse: sem ele, uma imagem comprimida sai com outra cor.
    cab[5] = (d.len() - ini).try_into().ok()?;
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
    /// Cabeçalho de `tam` bytes: nos maiores as máscaras vão dentro dele.
    fn cab(tam: u32, (l, a): (i32, i32), bits: u32, comp: u32, cores: u32, mascaras: &[u32]) -> Vec<u8> {
        let mut d: Vec<u8> = [tam, l as u32, a as u32, 1 | bits << 16, comp, 0, 0, 0, cores, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        d.extend(mascaras.iter().flat_map(|v| v.to_le_bytes()));
        d.resize(d.len().max(tam as usize), 0);
        d
    }
    /// A memória acaba em uma página proibida: ler um byte além do fim derruba o teste em vez de passar calado.
    fn no_fim(d: &[u8]) -> &'static [u8] {
        use windows::Win32::System::Memory::*;
        const PAGINA: usize = 4096;
        let n = d.len().div_ceil(PAGINA) * PAGINA;
        // SAFETY: `n` bytes nossos e mais uma página, que só existe para ser proibida. Nunca são devolvidos ao Windows, então valem até o fim.
        unsafe {
            let p = VirtualAlloc(None, n + PAGINA, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as *mut u8;
            assert!(!p.is_null());
            VirtualProtect(p.add(n) as _, PAGINA, PAGE_NOACCESS, &mut PAGE_PROTECTION_FLAGS(0)).unwrap();
            let i = p.add(n - d.len());
            i.copy_from_nonoverlapping(d.as_ptr(), d.len());
            std::slice::from_raw_parts(i, d.len())
        }
    }
    /// Uma cor só em cada jeito de guardar os pontos: se o começo deles for contado errado, a cor sai outra.
    #[test]
    fn imagens_de_todo_tipo() {
        let t = (16, 8);
        let juntar = |partes: &[&[u8]]| partes.concat();
        let paleta = |n: usize, qual: usize| (0..n).flat_map(|i| if i == qual { [10, 20, 30, 0] } else { [200, 200, 200, 0] }).collect::<Vec<u8>>();
        let pontos = |p: &[u8], n: usize| p.iter().copied().cycle().take(n).collect::<Vec<u8>>();
        let linha = [16u8, 2, 0, 0];
        for (nome, d, cor) in [
            ("1 bit", juntar(&[&cab(40, t, 1, 0, 0, &[]), &paleta(2, 1), &pontos(&[0xFF], 4 * 8)]), [10, 20, 30]),
            ("4 bits com 3 cores", juntar(&[&cab(40, t, 4, 0, 3, &[]), &paleta(3, 2), &pontos(&[0x22], 8 * 8)]), [10, 20, 30]),
            ("8 bits", juntar(&[&cab(40, t, 8, 0, 0, &[]), &paleta(256, 200), &pontos(&[200], 16 * 8)]), [10, 20, 30]),
            ("8 bits comprimida", juntar(&[&cab(40, t, 8, 1, 0, &[]), &paleta(256, 2), &linha.repeat(8), &[0, 1]]), [10, 20, 30]),
            ("16 bits", juntar(&[&cab(40, t, 16, 0, 0, &[]), &pontos(&[0x00, 0x7C], 32 * 8)]), [0, 0, 255]),
            ("16 bits com máscaras", juntar(&[&cab(40, t, 16, 3, 0, &[0xF800, 0x07E0, 0x001F]), &pontos(&[0xE0, 0x07], 32 * 8)]), [0, 255, 0]),
            ("24 bits de cima para baixo", juntar(&[&cab(40, (16, -8), 24, 0, 0, &[]), &pontos(&[10, 20, 30], 48 * 8)]), [10, 20, 30]),
            ("32 bits com máscaras trocadas", juntar(&[&cab(40, t, 32, 3, 0, &[0xFF, 0xFF00, 0xFF_0000]), &pontos(&[30, 20, 10, 0], 64 * 8)]), [10, 20, 30]),
            ("cabeçalho V4", juntar(&[&cab(108, t, 32, 3, 0, &[0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]), &pontos(&[10, 20, 30, 255], 64 * 8)]), [10, 20, 30]),
            ("cabeçalho V5", juntar(&[&cab(124, t, 32, 3, 0, &[0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]), &pontos(&[10, 20, 30, 255], 64 * 8)]), [10, 20, 30]),
        ] {
            let p = reduzir(no_fim(&d), 8, 8).unwrap_or_else(|| panic!("{nome}"));
            assert_eq!((p.l, p.a), (8, 4), "{nome}");
            // Com 5 ou 6 bits por cor, o máximo dela não chega a 255.
            assert!(p.dados.chunks_exact(4).all(|c| c[3] == 255 && c.iter().zip(cor).all(|(a, b)| a.abs_diff(b) < 8)), "{nome}: {:?}", &p.dados[..4]);
            let m = Copia(vec![(IMAGEM.into(), d)]).meta("", 1).unwrap();
            assert_eq!((m.tipo, m.largura, m.altura), (Tipo::Imagem, 16, 8), "{nome}");
        }
    }
    /// O tamanho, as cores e a compressão vêm de outro programa e podem mentir: no máximo a miniatura não sai.
    #[test]
    fn imagens_que_mentem() {
        let t = (64, 64);
        let com = |mut c: Vec<u8>, tam: u32, n: usize| {
            c[20..24].copy_from_slice(&tam.to_le_bytes());
            c.resize(c.len() + n, 0x80);
            c
        };
        let mut casos = vec![com(cab(40, t, 8, 0, u32::MAX, &[]), 0, 1024 + 64 * 64), com(cab(40, t, 32, 0, u32::MAX, &[]), 0, 1024 + 256 * 64)];
        for tam in [0, 4, 500, 100_000, u32::MAX] {
            casos.push(com(cab(40, (4096, 4096), 8, 1, 0, &[]), tam, 1024 + 4));
            casos.extend([4, 5, 7].map(|comp| com(cab(40, t, if comp == 7 { 8 } else { 0 }, comp, 0, &[]), tam, 1024 + 500)));
            casos.push(com(cab(40, t, 32, 6, 0, &[]), tam, 16 + 256 * 64));
        }
        for d in casos {
            let _ = reduzir(no_fim(&d), 72, 72);
            // Nem cortada em qualquer lugar do cabeçalho.
            for n in (0..d.len().min(200)).step_by(3) {
                assert!(reduzir(no_fim(&d[..n]), 72, 72).is_none_or(|p| p.l <= 72 && p.a <= 72));
            }
        }
        // Uma linha de um milhão de pontos ainda cabe.
        let d = com(cab(40, (1_000_000, 1), 1, 0, 2, &[]), 0, 8 + 125_000);
        assert_eq!(reduzir(no_fim(&d), 72, 72).map(|p| (p.l, p.a)), Some((72, 1)));
    }
    /// Alguns programas entregam mais memória do que o texto ocupa, com sobras que mudam a cada cópia.
    #[test]
    fn a_sobra_depois_do_texto_nao_conta() {
        let com = |texto: &str, sobra: &[u8], html: &[u8]| {
            let mut c = Copia::de_texto(texto);
            c.0[0].1.extend(sobra);
            c.0.push(("HTML Format".into(), html.into()));
            c.meta("", 1).unwrap().hash
        };
        let igual = com("o mesmo", b"", b"<b>\0");
        for (sobra, html) in [(&b"ABCD"[..], &b"<b>\0"[..]), (b"\0\0", b"<b>\0lixo"), (b"x", b"<b>\0\0")] {
            assert_eq!(com("o mesmo", sobra, html), igual, "{sobra:?} {html:?}");
        }
        for outra in [com("o mesm", b"", b"<b>\0"), com("o mesmo!", b"", b"<b>\0"), com("o mesmo", b"", b"<i>\0"), com("o mesmo", b"", b"\0")] {
            assert_ne!(outra, igual);
        }
        // Dito pela versão 0.6: um texto comum continua com a mesma conta, senão a última cópia se repetiria na lista.
        let d = Copia::de_texto("oi").0.remove(0).1;
        assert_eq!(Copia::de_texto("oi").meta("", 1).unwrap().hash, sha256(&sha256(&d)));
    }
    #[test]
    fn textos_estranhos() {
        let c = |u: &[u16]| Copia(vec![(TEXTO.into(), u.iter().flat_map(|u| u.to_le_bytes()).collect())]);
        let meta = |c: &Copia| c.meta("", 1).map(|m| (m.total, m.resumo));
        assert_eq!(meta(&c(&[97, 0, 98, 0])), Some((1, "a".into())), "acaba no primeiro zero");
        assert_eq!(meta(&c(&[97, 98])), Some((2, "ab".into())), "sem o zero do fim");
        assert_eq!(meta(&c(&[97, 0xD83D, 98, 0])), Some((3, "a\u{FFFD}b".into())), "metade de um emoji");
        assert_eq!((meta(&c(&[0])), meta(&c(&[]))), (None, None), "nada copiado");
        let mut impar = c(&[97, 98]);
        impar.0[0].1.push(1);
        assert_eq!(meta(&impar), Some((2, "ab".into())));
        // O resumo corta entre letras, e o total conta todas.
        let grande = Copia::de_texto(&"é😀".repeat(20_000)).meta("", 1).unwrap();
        assert_eq!((grande.total, grande.resumo.len()), (40_000, RESUMO / 6 * 6 + 2));
        assert!(grande.resumo.ends_with('é'));
    }
    /// O que vem do disco pode estar cortado ou trocado em qualquer lugar.
    #[test]
    fn pacotes_estragados() {
        let c = imagem(3, 9, 7);
        let m = c.meta(r"C:\a\b.exe", 5).unwrap();
        let (b, e) = (m.empacotar(), c.empacotar().unwrap());
        assert_eq!(Meta::desempacotar(&b), Some((m, &[][..])));
        for i in 0..b.len() {
            assert!(Meta::desempacotar(&b[..i]).is_none(), "resumo cortado em {i}");
            let mut b = b.clone();
            b[i] ^= 0xFF;
            let _ = Meta::desempacotar(&b);
        }
        for i in 0..e.len() {
            assert_ne!(Copia::desempacotar(&e[..i]).as_ref(), Some(&c), "cópia cortada em {i}");
            let mut e = e.clone();
            e[i] ^= 0xFF;
            let _ = Copia::desempacotar(&e);
        }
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
