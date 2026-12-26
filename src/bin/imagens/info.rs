//! O que se sabe da foto: data, câmera, exposição, lugar e espaço de cor. Só entra o que o arquivo diz.
//! `unsafe` aqui: leitura de metadados do WIC e conversão de datas do Windows.
// Os identificadores do WIC vêm com os nomes que a Microsoft deu.
#![allow(non_upper_case_globals)]
use windows::{core::*, Win32::{Foundation::{FILETIME, SYSTEMTIME}, Graphics::Imaging::*, System::{Com::StructuredStorage::*, Time::*}}};

use crate::ler::{nome_do_perfil, perfis, Aberta};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub formato: &'static str,
    pub medida: (u32, u32),
    pub bits: u32,
    pub quadros: u32,
    pub tirada: Option<Data>,
    pub camera: Option<String>,
    pub lente: Option<String>,
    pub tempo: Option<f64>,
    pub abertura: Option<f64>,
    pub focal: Option<f64>,
    pub iso: Option<u32>,
    pub local: Option<(f64, f64)>,
    pub espaco: Option<String>,
}
/// Ano, mês, dia, hora e minuto, já no horário local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Data(pub u16, pub u16, pub u16, pub u16, pub u16);

struct Metadados(IWICMetadataQueryReader);
impl Metadados {
    fn ler(&self, n: &str) -> Option<PROPVARIANT> {
        let mut v = PROPVARIANT::default();
        unsafe { self.0.GetMetadataByName(&HSTRING::from(n), &mut v) }.ok()?;
        Some(v)
    }
    /// Um campo EXIF pelo número, em JPEG e nos formatos parecidos com TIFF.
    fn exif(&self, n: u16) -> Option<PROPVARIANT> { ["/app1/ifd/exif", "/ifd/exif"].iter().find_map(|r| self.ler(&format!("{r}/{{ushort={n}}}"))) }
    fn texto(&self, n: &str) -> Option<String> { self.ler(n).and_then(limpo) }
    fn real(&self, n: &str) -> Option<f64> { self.ler(n).and_then(|v| f64::try_from(&v).ok()).filter(|v| v.is_finite() && *v > 0.0) }
    /// `n` é o campo do GPS no EXIF: 2 é a latitude e 4 a longitude; o anterior diz o lado (N, S, L ou O).
    fn graus(&self, n: u16) -> Option<f64> {
        let gps = |n: u16| ["/app1/ifd/gps", "/ifd/gps"].iter().find_map(|r| self.ler(&format!("{r}/{{ushort={n}}}")));
        let (v, mut g, mut t) = (gps(n)?, [0u64; 3], 0);
        // Cada valor é uma fração: numerador na metade de baixo, denominador na de cima.
        unsafe { PropVariantToUInt64Vector(&v, &mut g, &mut t) }.ok()?;
        let g: Vec<f64> = g.iter().take(t as usize).map(|v| {
            let (n, d) = (*v as u32, (*v >> 32) as u32);
            if d == 0 { 0.0 } else { n as f64 / d as f64 }
        }).collect();
        graus(&g, &gps(n - 1).and_then(limpo)?)
    }
}
fn limpo(v: PROPVARIANT) -> Option<String> {
    let t = String::from_utf16_lossy(&BSTR::try_from(&v).ok()?);
    let t = t.trim_matches(['\0', ' ']).trim().to_string();
    (!t.is_empty()).then_some(t)
}
fn graus(g: &[f64], lado: &str) -> Option<f64> {
    let v = g.iter().zip([1.0, 60.0, 3600.0]).map(|(v, d)| v / d).sum::<f64>();
    if g.is_empty() || !v.is_finite() || v > 180.0 { return None; }
    Some(if lado.starts_with(['S', 's', 'W', 'w']) { -v } else { v })
}

pub fn ler(f: &Aberta) -> Info {
    let mut i = Info { formato: formato(&f.formato), medida: f.medida, bits: f.bits, quadros: f.quadros, ..Default::default() };
    i.espaco = {
        let v = perfis(&f.quadro);
        let mut nomes: Vec<String> = v.iter().flatten().filter_map(nome_do_perfil).collect();
        (!nomes.is_empty()).then(|| nomes.swap_remove(0))
    };
    let Ok(m) = (unsafe { f.quadro.GetMetadataQueryReader() }).map(Metadados) else { return i };
    i.tirada = m.exif(36867).or_else(|| m.exif(36868)).and_then(limpo).and_then(|t| data_exif(&t));
    i.camera = camera(m.texto("System.Photo.CameraManufacturer"), m.texto("System.Photo.CameraModel"));
    i.lente = m.exif(42036).and_then(limpo).or_else(|| m.texto("System.Photo.LensModel"));
    i.tempo = m.real("System.Photo.ExposureTime");
    i.abertura = m.real("System.Photo.FNumber");
    i.focal = m.real("System.Photo.FocalLength");
    i.iso = m.ler("System.Photo.ISOSpeed").and_then(|v| u32::try_from(&v).ok()).filter(|v| *v > 0);
    i.local = m.graus(2).zip(m.graus(4)).filter(|l| l.0.abs() <= 90.0 && *l != (0.0, 0.0));
    i
}
pub fn formato(g: &GUID) -> &'static str {
    match *g {
        GUID_ContainerFormatJpeg => "JPEG", GUID_ContainerFormatPng => "PNG", GUID_ContainerFormatGif => "GIF", GUID_ContainerFormatBmp => "BMP",
        GUID_ContainerFormatTiff => "TIFF", GUID_ContainerFormatIco => t!("Icon"),
        GUID_ContainerFormatWebp => "WebP", GUID_ContainerFormatHeif => "HEIF", GUID_ContainerFormatWmp => "JPEG XR",
        GUID_ContainerFormatDds => "DDS", GUID_ContainerFormatRaw | GUID_ContainerFormatAdng => "RAW", _ => "",
    }
}
/// Muitas marcas já vêm repetidas no modelo: "Canon Canon EOS R6".
fn camera(marca: Option<String>, modelo: Option<String>) -> Option<String> {
    match (marca, modelo) {
        (Some(a), Some(b)) => {
            let primeira = a.split_whitespace().next().unwrap_or(&a).to_lowercase();
            Some(if b.to_lowercase().starts_with(&primeira) { b } else { format!("{a} {b}") })
        }
        (a, b) => b.or(a),
    }
}
/// "2026:12:24 18:20:05", como as câmeras gravam.
fn data_exif(t: &str) -> Option<Data> {
    let n: Vec<u16> = t.split([':', ' ', '-', 'T', '/']).map_while(|p| p.trim_matches('\0').get(..p.len().min(4))?.parse().ok()).collect();
    let d = Data(*n.first()?, *n.get(1)?, *n.get(2)?, n.get(3).copied().unwrap_or(0), n.get(4).copied().unwrap_or(0));
    (d.0 > 1800 && (1..=12).contains(&d.1) && (1..=31).contains(&d.2) && d.3 < 24 && d.4 < 60).then_some(d)
}
/// Data de um arquivo, no horário local.
pub fn data_do_arquivo(v: u64) -> Option<Data> {
    if v == 0 { return None; }
    let (f, mut u, mut l) = (FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 }, SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe { FileTimeToSystemTime(&f, &mut u).ok()?; SystemTimeToTzSpecificLocalTime(None, &u, &mut l).ok()?; }
    Some(Data(l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute))
}

const MESES: [&str; 12] = [marca!("January"), marca!("February"), marca!("March"), marca!("April"), marca!("May"), marca!("June"), marca!("July"), marca!("August"), marca!("September"), marca!("October"), marca!("November"), marca!("December")];
impl std::fmt::Display for Data {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&tf!("{mes} {dia}, {ano}, {hora}", dia = self.2, mes = t!(MESES[(self.1 as usize).clamp(1, 12) - 1]), ano = self.0, hora = format_args!("{}:{:02}", self.3, self.4)))
    }
}

/// Número com vírgula e sem zeros sobrando.
pub fn decimal(v: f64, casas: usize) -> String {
    let t = format!("{v:.casas$}");
    let t = if casas > 0 { t.trim_end_matches('0').trim_end_matches('.') } else { &t };
    winshell::idioma::decimal(t)
}
/// Tamanho como o Explorador mostra: "5,4 MB".
pub fn tamanho(b: u64) -> String {
    if b == 1 { return "1 byte".into(); }
    if b < 1024 { return format!("{b} bytes"); }
    let (mut v, mut u) = (b as f64 / 1024.0, 0);
    while v >= 999.5 && u < 3 { v /= 1024.0; u += 1; }
    format!("{} {}", decimal(v, if v < 10.0 { 2 } else if v < 100.0 { 1 } else { 0 }), ["KB", "MB", "GB", "TB"][u])
}
pub fn milhares(v: u64) -> String {
    let t = v.to_string();
    let mut r = String::new();
    for (i, c) in t.chars().enumerate() { if i > 0 && (t.len() - i) % 3 == 0 { r.push(winshell::idioma::separadores().0); } r.push(c); }
    r
}
pub fn exposicao(t: f64) -> String { if t < 0.3 { format!("1/{} s", (1.0 / t).round()) } else { format!("{} s", decimal(t, 1)) } }
pub fn coordenadas((a, o): (f64, f64)) -> String {
    format!("{}° {}, {}° {}", decimal(a.abs(), 5), if a < 0.0 { "S" } else { "N" }, decimal(o.abs(), 5), if o < 0.0 { t!("W") } else { t!("E") })
}

#[cfg(test)]
mod testes {
    use super::*;
    fn fracoes(v: &[(u32, u32)]) -> PROPVARIANT {
        let v: Vec<u64> = v.iter().map(|(n, d)| *n as u64 | (*d as u64) << 32).collect();
        unsafe { InitPropVariantFromUInt64Vector(Some(&v)) }.unwrap()
    }
    use crate::ler::{abrir, testes::{gravar, quadrantes, texto, Pasta}};
    #[test]
    fn numeros_em_portugues() {
        assert_eq!(
            [tamanho(0), tamanho(1), tamanho(1023), tamanho(1536), tamanho(5_662_310), tamanho(1_048_000), tamanho(3 << 30)],
            ["0 bytes", "1 byte", "1023 bytes", "1,5 KB", "5,4 MB", "1 MB", "3 GB"]
        );
        assert_eq!([exposicao(0.004), exposicao(1.0 / 3.0), exposicao(2.5), exposicao(30.0)], ["1/250 s", "0,3 s", "2,5 s", "30 s"]);
        assert_eq!(milhares(12345678), "12.345.678");
        assert_eq!(milhares(999), "999");
        assert_eq!(coordenadas((-23.5505, -46.63331)), "23,5505° S, 46,63331° O");
        assert_eq!(Data(2026, 12, 24, 18, 5).to_string(), "24 de dezembro de 2026, 18:05");
    }
    #[test]
    fn datas_das_cameras() {
        assert_eq!(data_exif("2026:12:24 18:20:05"), Some(Data(2026, 12, 24, 18, 20)));
        assert_eq!(data_exif("2026:12:24"), Some(Data(2026, 12, 24, 0, 0)));
        for r in ["", "0000:00:00 00:00:00", "    :  :     ", "2026:13:01 10:00:00", "abc"] { assert_eq!(data_exif(r), None, "{r}"); }
    }
    #[test]
    fn nomes_de_camera() {
        let s = |t: &str| Some(t.to_string());
        assert_eq!(camera(s("Canon"), s("Canon EOS R6")), s("Canon EOS R6"));
        assert_eq!(camera(s("Apple"), s("iPhone 17")), s("Apple iPhone 17"));
        assert_eq!(camera(s("NIKON CORPORATION"), s("NIKON Z 6")), s("NIKON Z 6"));
        assert_eq!(camera(None, s("X")), s("X"));
        assert_eq!(camera(None, None), None);
    }
    #[test]
    fn graus_com_sinal() {
        assert_eq!(graus(&[23.0, 30.0, 0.0], "S"), Some(-23.5));
        assert_eq!(graus(&[10.5], "E"), Some(10.5));
        assert_eq!(graus(&[], "N"), None);
        assert_eq!(graus(&[f64::NAN], "N"), None);
    }
    #[test]
    fn le_o_que_a_camera_gravou() {
        let d = Pasta::nova("info"); let p = d.0.join("f.jpg");
        gravar(
            &p, &GUID_ContainerFormatJpeg, &[quadrantes(32, 16)], &[
                ("/app1/ifd/exif/{ushort=36867}", texto("2026:12:24 18:20:05")), ("System.Photo.CameraManufacturer", texto("Fujifilm")),
                ("System.Photo.CameraModel", texto("X-T5")), ("/app1/ifd/exif/{ushort=33437}", PROPVARIANT::from((10u64 << 32) | 28)),
                ("/app1/ifd/exif/{ushort=33434}", PROPVARIANT::from((250u64 << 32) | 1)),
                ("/app1/ifd/exif/{ushort=34855}", PROPVARIANT::from(200u16)), ("/app1/ifd/exif/{ushort=37386}", PROPVARIANT::from((1u64 << 32) | 35)),
                ("/app1/ifd/exif/{ushort=42036}", texto("XF35mm")), ("/app1/ifd/exif/{ushort=40961}", PROPVARIANT::from(1u16)),
            ("/app1/ifd/gps/{ushort=1}", texto("S")), ("/app1/ifd/gps/{ushort=2}", fracoes(&[(23, 1), (33, 1), (0, 1)])),
            ("/app1/ifd/gps/{ushort=3}", texto("W")), ("/app1/ifd/gps/{ushort=4}", fracoes(&[(46, 1), (75, 2), (0, 1)]))]);
        let l = ler(&abrir(&p, None).unwrap()).local.unwrap(); assert!((l.0 + 23.55).abs() < 1e-9 && (l.1 + 46.625).abs() < 1e-9, "{l:?}");
        let i = ler(&abrir(&p, None).unwrap());
        assert_eq!((i.formato, i.medida, i.tirada, i.camera.as_deref(), i.lente.as_deref()), (
            "JPEG", (32, 16), Some(Data(2026, 12, 24, 18, 20)), Some("Fujifilm X-T5"), Some("XF35mm")
        ));
        assert_eq!(
            (i.iso, i.abertura, i.focal, i.tempo.map(exposicao).as_deref(), i.espaco.as_deref(), i.local),
            (Some(200), Some(2.8), Some(35.0), Some("1/250 s"), Some("sRGB"), Some((-23.55, -46.625)))
        );
        // Sem metadados, nada é inventado.
        let q = d.0.join("n.bmp");
        gravar(&q, &GUID_ContainerFormatBmp, &[quadrantes(8, 8)], &[]);
        let i = ler(&abrir(&q, None).unwrap());
        assert_eq!((i.camera, i.iso, i.tirada, i.formato), (None, None, None, "BMP"));
    }
}
