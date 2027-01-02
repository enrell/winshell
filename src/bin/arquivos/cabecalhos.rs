//! Tamanho e data de uma foto lendo só o começo do arquivo. Abrir a imagem inteira para isso levaria cem vezes mais,
//! e a grade de fotos precisa do formato de todas para arrumar as fileiras. Dados estranhos dão `None`, nunca pânico.
use super::itens::longo;
use std::{fs::File, io::Read, path::Path};
use windows::Win32::{Foundation::*, System::Time::*};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Foto {
    pub l: u32,
    pub a: u32,
    /// Quando foi tirada, no tempo do Windows. 0: não diz.
    pub tirada: i64,
}
pub fn ler(p: &Path) -> Option<Foto> {
    let mut b = vec![0u8; 64 * 1024];
    let mut f = File::open(longo(p)).ok()?;
    let n = encher(&mut f, &mut b);
    b.truncate(n);
    // Uma miniatura grande dentro do JPEG empurra o tamanho para mais adiante.
    if n == 64 * 1024 && b.starts_with(&[0xff, 0xd8]) && jpeg(&b).is_none() {
        let mut resto = vec![0u8; 960 * 1024];
        let n = encher(&mut f, &mut resto);
        b.extend_from_slice(&resto[..n]);
    }
    de_bytes(&b)
}
fn encher(f: &mut File, b: &mut [u8]) -> usize {
    let mut n = 0;
    while n < b.len() {
        match f.read(&mut b[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    n
}
fn de_bytes(b: &[u8]) -> Option<Foto> {
    let be32 = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let le32 = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let le16 = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u32);
    let so = |l: u32, a: u32| (l > 0 && a > 0 && l < 200_000 && a < 200_000).then_some(Foto { l, a, tirada: 0 });
    if b.starts_with(&[0xff, 0xd8]) {
        return jpeg(b);
    }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return so(be32(16)?, be32(20)?);
    }
    if b.starts_with(b"GIF8") {
        return so(le16(6)?, le16(8)?);
    }
    if b.starts_with(b"BM") {
        return so(le32(18)?, (le32(22)? as i32).unsigned_abs());
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return match b.get(12..16)? {
            b"VP8X" => {
                let tres = |i: usize| b.get(i..i + 3).map(|x| u32::from_le_bytes([x[0], x[1], x[2], 0]) + 1);
                so(tres(24)?, tres(27)?)
            }
            b"VP8L" => {
                let v = le32(21)?;
                so((v & 0x3fff) + 1, (v >> 14 & 0x3fff) + 1)
            }
            b"VP8 " => so(le16(26)? & 0x3fff, le16(28)? & 0x3fff),
            _ => None,
        };
    }
    None
}
fn jpeg(b: &[u8]) -> Option<Foto> {
    let (mut giro, mut tirada) = (1, 0);
    let mut i = 2;
    loop {
        while *b.get(i)? == 0xff && *b.get(i + 1)? == 0xff {
            i += 1;
        }
        if *b.get(i)? != 0xff {
            return None;
        }
        let m = *b.get(i + 1)?;
        if m == 0x01 || (0xd0..=0xd8).contains(&m) {
            i += 2;
            continue;
        }
        let n = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        if n < 2 || m == 0xd9 || m == 0xda {
            return None;
        }
        if matches!(m, 0xc0..=0xcf) && !matches!(m, 0xc4 | 0xc8 | 0xcc) {
            let d = b.get(i + 5..i + 9)?;
            let (a, l) = (u16::from_be_bytes([d[0], d[1]]) as u32, u16::from_be_bytes([d[2], d[3]]) as u32);
            if l == 0 || a == 0 {
                return None;
            }
            // Giros de 5 a 8 deitam a foto: a largura vira altura.
            return Some(if giro >= 5 { Foto { l: a, a: l, tirada } } else { Foto { l, a, tirada } });
        }
        if m == 0xe1 {
            if let Some(e) = b.get(i + 4..(i + 2 + n).min(b.len())).and_then(|d| d.strip_prefix(b"Exif\0\0")) {
                (giro, tirada) = exif(e).unwrap_or((giro, tirada));
            }
        }
        i += 2 + n;
    }
}
/// Giro e data de um bloco EXIF. As distâncias vêm do arquivo, então cada leitura confere se cabe.
fn exif(e: &[u8]) -> Option<(u16, i64)> {
    let le = match e.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let n16 = |i: usize| e.get(i..i.checked_add(2)?).map(|x| if le { u16::from_le_bytes([x[0], x[1]]) } else { u16::from_be_bytes([x[0], x[1]]) });
    let n32 = |i: usize| {
        e.get(i..i.checked_add(4)?).map(|x| if le { u32::from_le_bytes([x[0], x[1], x[2], x[3]]) } else { u32::from_be_bytes([x[0], x[1], x[2], x[3]]) })
    };
    let marca = |ifd: usize, qual: u16| {
        let n = n16(ifd)? as usize;
        (0..n.min(512)).map(|k| ifd + 2 + k * 12).find(|i| n16(*i) == Some(qual)).map(|i| i + 8)
    };
    let ifd = n32(4)? as usize;
    let giro = marca(ifd, 0x112).and_then(n16).filter(|g| (1..=8).contains(g)).unwrap_or(1);
    let data = marca(ifd, 0x8769)
        .and_then(n32)
        .and_then(|s| marca(s as usize, 0x9003))
        .or_else(|| marca(ifd, 0x132))
        .and_then(n32)
        .and_then(|i| e.get(i as usize..(i as usize).checked_add(19)?))
        .and_then(data_exif);
    Some((giro, data.unwrap_or(0)))
}
/// "2026:12:24 21:03:10", no horário do lugar da foto.
fn data_exif(t: &[u8]) -> Option<i64> {
    let n = |a: usize, b: usize| std::str::from_utf8(t.get(a..b)?).ok()?.parse::<u16>().ok();
    let s =
        SYSTEMTIME { wYear: n(0, 4)?, wMonth: n(5, 7)?, wDay: n(8, 10)?, wHour: n(11, 13)?, wMinute: n(14, 16)?, wSecond: n(17, 19)?, ..Default::default() };
    if s.wYear < 1900 {
        return None;
    }
    let (mut u, mut f) = (SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        TzSpecificLocalTimeToSystemTime(None, &s, &mut u).ok()?;
        SystemTimeToFileTime(&u, &mut f).ok()?;
    }
    Some((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64)
}

#[cfg(test)]
mod testes {
    use super::{super::itens::local, *};
    fn com_exif() -> Vec<u8> {
        let mut e: Vec<u8> = b"MM\0*\0\0\0\x08\0\x02".to_vec();
        e.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
        e.extend([0x87, 0x69, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38]);
        e.extend([0, 0, 0, 0, 0, 1]);
        e.truncate(38);
        e.extend([0, 1, 0x90, 0x03, 0, 2, 0, 0, 0, 20, 0, 0, 0, 56, 0, 0, 0, 0]);
        e.extend(b"2026:12:24 21:03:10\0");
        let mut b = vec![0xff, 0xd8, 0xff, 0xe1];
        b.extend(((e.len() + 8) as u16).to_be_bytes());
        b.extend(b"Exif\0\0");
        b.extend(e);
        b.extend([0xff, 0xc0, 0, 17, 8, 0x02, 0x58, 0x03, 0x20, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        b
    }
    #[test]
    fn jpeg_girado_com_data() {
        let f = de_bytes(&com_exif()).unwrap();
        assert_eq!((f.l, f.a), (600, 800));
        let d = local(f.tirada);
        assert_eq!((d.ano, d.mes, d.dia, d.hora, d.min), (2026, 12, 24, 21, 3));
    }
    #[test]
    fn outros_formatos_e_lixo() {
        let mut p = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        p.extend([0, 0, 4, 0, 0, 0, 3, 0]);
        assert_eq!(de_bytes(&p), Some(Foto { l: 1024, a: 768, tirada: 0 }));
        assert_eq!(de_bytes(b"GIF89a\x10\0\x20\0"), Some(Foto { l: 16, a: 32, tirada: 0 }));
        // Cortar o arquivo em qualquer lugar, ou estragar qualquer byte, não pode derrubar o programa.
        let b = com_exif();
        for i in 0..b.len() {
            de_bytes(&b[..i]);
            for v in [0, 0x7f, 0xff] {
                let mut c = b.clone();
                c[i] = v;
                de_bytes(&c);
            }
        }
        assert_eq!(de_bytes(b""), None);
    }

    #[test]
    fn webp_e_bmp() {
        let webp = |tipo: &[u8], resto: &[u8]| [b"RIFF\0\0\0\0WEBP", tipo, b"\0\0\0\0", resto].concat();
        let f = |l, a| Some(Foto { l, a, tirada: 0 });
        // Com perda, sem perda, e o que tem cor transparente ou animação: cada um guarda a medida de um jeito.
        let perda = webp(b"VP8 ", &[0, 0, 0, 0x9d, 1, 0x2a, 0x80, 0x42, 0x58, 0x02]);
        assert_eq!(de_bytes(&perda), f(640, 600));
        let (l, a) = (1919u32, 1079u32);
        let sem = webp(b"VP8L", &[&[0x2f][..], &(l | a << 14 | 1 << 28).to_le_bytes()].concat());
        assert_eq!(de_bytes(&sem), f(1920, 1080));
        let estendido = webp(b"VP8X", &[16, 0, 0, 0, 0xff, 0x0f, 0, 0x37, 0x04, 0]);
        assert_eq!(de_bytes(&estendido), f(4096, 1080));
        assert_eq!(de_bytes(&webp(b"ALPH", &[0; 20])), None);
        // Altura negativa: a imagem está guardada de cima para baixo.
        let bmp = |l: i32, a: i32| [b"BM".to_vec(), vec![0; 16], l.to_le_bytes().to_vec(), a.to_le_bytes().to_vec()].concat();
        assert_eq!((de_bytes(&bmp(40, 30)), de_bytes(&bmp(40, -30))), (f(40, 30), f(40, 30)));
        for (l, a) in [(0, 30), (40, 0), (-1, 30), (40, i32::MIN), (i32::MAX, 30)] {
            assert_eq!(de_bytes(&bmp(l, a)), None, "{l} {a}");
        }
        for b in [perda, sem, estendido, bmp(40, -30)] {
            assert!((0..b.len()).all(|i| de_bytes(&b[..i]).is_none()), "um arquivo cortado não tem medida");
        }
    }
}
