//! Abrir e decodificar imagens com os decodificadores do Windows (WIC), fora da linha da janela.
//! `unsafe` aqui: chamadas COM do WIC com ponteiros que vivem durante a chamada; os tamanhos são conferidos antes.
// Os identificadores do WIC vêm com os nomes que a Microsoft deu.
#![allow(non_upper_case_globals)]
use std::{collections::HashSet, io::Read, path::Path, sync::OnceLock};
use windows::{core::*, Win32::{Foundation::*, Graphics::Imaging::*}};
use winshell::{nomes::largo, ui::{imagem::wic, Pixels}};

use crate::edicao::Giro;

/// Por que uma imagem não abriu, na língua de quem usa.
#[derive(Clone, Debug, PartialEq)]
pub enum Falha { Sumiu, SemPermissao, EmUso, Corrompido, SemCodec(Codec), NaoEImagem, Grande, Memoria, Vazio, Cancelada, Outra(String) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec { Heic, Avif, WebP, Jxl, Raw }

impl Codec {
    pub fn nome(self) -> &'static str {
        match self { Codec::Heic => "HEIC", Codec::Avif => "AVIF", Codec::WebP => "WebP", Codec::Jxl => "JPEG XL", Codec::Raw => "RAW" }
    }
    /// Página da extensão oficial da Microsoft na loja do Windows.
    pub fn loja(self) -> &'static str {
        match self {
            Codec::Heic => "ms-windows-store://pdp/?ProductId=9PMMSR1CGPWG", Codec::Avif => "ms-windows-store://pdp/?ProductId=9MVZQVXJBQ9V",
            Codec::WebP => "ms-windows-store://pdp/?ProductId=9PG2DK419DRG", Codec::Jxl => "ms-windows-store://pdp/?ProductId=9MZPRTH5C0TB",
            Codec::Raw => "ms-windows-store://pdp/?ProductId=9NCTDW2W1BH8",
        }
    }
}

impl Falha {
    pub fn titulo(&self) -> String {
        match self {
            Falha::Sumiu => t!("This image is no longer here").into(), Falha::SemPermissao => t!("No permission to open it").into(),
            Falha::EmUso => t!("Another program is using the file").into(),
            Falha::Corrompido => t!("The file is damaged").into(), Falha::SemCodec(c) => tf!("Windows has no reader for {}"; c.nome()),
            Falha::NaoEImagem => t!("This file isn't an image Windows can read").into(),
            Falha::Grande => t!("Image too big").into(), Falha::Memoria => t!("Not enough memory").into(), Falha::Vazio => t!("The file is empty").into(),
            Falha::Cancelada => t!("Canceled").into(), Falha::Outra(_) => t!("Couldn't open it").into(),
        }
    }
    pub fn texto(&self) -> String {
        match self {
            Falha::Sumiu => t!("It may have been moved, renamed or deleted, or the disk was removed.").into(),
            Falha::SemPermissao => t!("Windows doesn't let your account read this file.").into(),
            Falha::EmUso => t!("Close the other program and try again.").into(),
            Falha::Corrompido => t!("The content couldn't be read. The copy or download may have stopped halfway.").into(),
            Falha::SemCodec(c) => tf!("{} photos need a free extension from Microsoft. After installing it, come back and try again."; c.nome()),
            Falha::NaoEImagem => t!("You can open it with another program.").into(),
            Falha::Grande => t!("Its size is more than this computer can show.").into(),
            Falha::Memoria => t!("Close some programs and try again.").into(),
            Falha::Vazio => t!("It has zero bytes. The copy may have stopped at the start.").into(),
            Falha::Cancelada => String::new(),
            Falha::Outra(t) => t.clone(),
        }
    }
    /// Pode passar sem o arquivo mudar: outro programa o solta, o disco volta, a extensão é instalada.
    pub fn passageira(&self) -> bool { !matches!(self, Falha::Corrompido | Falha::NaoEImagem | Falha::Grande | Falha::Vazio) }
    pub fn de_io(e: &std::io::Error) -> Falha {
        match (e.kind(), e.raw_os_error()) {
            (std::io::ErrorKind::NotFound, _) | (_, Some(3 | 21 | 53 | 67 | 1167)) => Falha::Sumiu,
            (_, Some(32 | 33)) => Falha::EmUso,
            (std::io::ErrorKind::PermissionDenied, _) => Falha::SemPermissao,
            (std::io::ErrorKind::OutOfMemory, _) => Falha::Memoria,
            _ => Falha::Outra(sem_codigo(&e.to_string())),
        }
    }
    fn de_wic(e: &Error, codec: Option<Codec>) -> Falha {
        let c = e.code();
        // Algumas extensões só reclamam do que falta (HEVC, AV1) na hora de decodificar.
        let falta = [0xC00D5212u32, 0xC00D5213, 0xC00D36B4, 0x80040154].map(|x| HRESULT(x as i32));
        if c == WINCODEC_ERR_COMPONENTNOTFOUND || c == WINCODEC_ERR_UNKNOWNIMAGEFORMAT || c == WINCODEC_ERR_COMPONENTINITIALIZEFAILURE || falta.contains(&c) {
            return codec.map_or(Falha::Corrompido, Falha::SemCodec);
        }
        if c == E_OUTOFMEMORY { return Falha::Memoria; }
        if c == WINCODEC_ERR_IMAGESIZEOUTOFRANGE || c == WINCODEC_ERR_VALUEOUTOFRANGE { return Falha::Grande; }
        if c == E_ACCESSDENIED { return Falha::SemPermissao; }
        if c.0 as u32 >> 16 == 0x8007 { return Falha::de_io(&std::io::Error::from_raw_os_error(c.0 & 0xFFFF)); }
        Falha::Corrompido
    }
}
/// O Windows termina as mensagens com "(os error 5)", que não ajuda ninguém.
fn sem_codigo(t: &str) -> String { t.split(" (os error").next().unwrap_or(t).trim().to_string() }

/// O que os primeiros bytes dizem que o arquivo é, sem depender da extensão do nome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Miolo { Vazio, Codec(Codec), Imagem, Outro }
fn farejar(b: &[u8], ext: &str) -> Miolo {
    if b.is_empty() { return Miolo::Vazio; }
    if b.len() >= 12 && &b[4..8] == b"ftyp" {
        // A marca principal pode ser genérica; as compatíveis vêm logo depois.
        let marcas = b[8..].chunks_exact(4);
        for m in marcas {
            match m {
                b"avif" | b"avis" => return Miolo::Codec(Codec::Avif),
                b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" => return Miolo::Codec(Codec::Heic),
                b"crx " => return Miolo::Codec(Codec::Raw),
                _ => {}
            }
        }
        return if matches!(ext, "heic" | "heif" | "hif") { Miolo::Codec(Codec::Heic) } else { Miolo::Outro };
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") { return Miolo::Codec(Codec::WebP); }
    if b.starts_with(&[0xFF, 0x0A]) || b.starts_with(&[0, 0, 0, 0xC, b'J', b'X', b'L', b' ']) { return Miolo::Codec(Codec::Jxl); }
    if RAW.contains(&ext) { return Miolo::Codec(Codec::Raw); }
    let magias: [&[u8]; 10] = [&[0xFF, 0xD8, 0xFF], b"\x89PNG", b"GIF8", b"BM", b"II*\0", b"MM\0*", &[0, 0, 1, 0], &[0, 0, 2, 0], b"DDS ", b"II\xBC"];
    if magias.iter().any(|m| b.starts_with(m)) { Miolo::Imagem } else { Miolo::Outro }
}

const RAW: [&str; 25] = [
    "3fr", "ari", "arw", "bay", "cap", "cr2", "cr3", "crw", "dcr", "dng", "erf", "iiq", "k25", "kdc", "mef", "mos", "mrw", "nef", "nrw", "orf", "pef",
    "raf", "raw", "rw2", "srw"
];
/// Extensões que sempre entram na navegação: se faltar o codec, a tela explica em vez de esconder a foto.
const CONHECIDAS: [&str; 23] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "bmp", "dib", "gif", "tif", "tiff", "ico", "cur", "webp", "heic", "heif", "hif", "avif", "avifs", "jxl",
    "jxr", "wdp", "hdp", "dds"
];

/// Extensões de imagem, em minúsculas: as conhecidas mais as que os codecs instalados declaram.
pub fn extensoes() -> &'static HashSet<String> {
    static E: OnceLock<HashSet<String>> = OnceLock::new();
    E.get_or_init(|| {
        let mut s: HashSet<String> = CONHECIDAS.iter().chain(&RAW).map(|e| e.to_string()).collect();
        for e in dos_codecs().unwrap_or_default() { s.insert(e); }
        s
    })
}
fn dos_codecs() -> Result<Vec<String>> { unsafe {
    let lista = wic()?.CreateComponentEnumerator(WICDecoder.0 as u32, WICComponentEnumerateDefault.0 as u32)?;
    let mut v = vec![];
    loop {
        let (mut um, mut n) = ([None], 0);
        if lista.Next(&mut um, Some(&mut n)).is_err() || n == 0 { break; }
        let Some(info) = um[0].take().and_then(|u| u.cast::<IWICBitmapCodecInfo>().ok()) else { continue };
        let mut n = 0;
        let _ = info.GetFileExtensions(&mut [], &mut n);
        let mut b = vec![0u16; n.min(4096) as usize];
        if info.GetFileExtensions(&mut b, &mut n).is_ok() {
            v.extend(String::from_utf16_lossy(&b).trim_end_matches('\0').split(',').filter_map(|e| e.trim().strip_prefix('.').map(|e| e.to_lowercase())));
        }
    }
    Ok(v)
} }
pub fn extensao(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
pub fn e_imagem(p: &Path) -> bool { extensoes().contains(&extensao(p)) }

/// Um arquivo aberto, em uma de suas páginas.
pub struct Aberta {
    pub dec: IWICBitmapDecoder,
    pub quadro: IWICBitmapFrameDecode,
    /// Medida como se vê, já com o giro da câmera.
    pub medida: (u32, u32),
    /// Medida como está gravada.
    pub crua: (u32, u32),
    pub giro: Giro,
    pub quadros: u32,
    pub pagina: u32,
    pub formato: GUID,
    /// O formato dos pixels aceita transparência.
    pub alfa: bool,
    pub bits: u32,
    pub tons: u32,
    /// Cores que precisam de conversão para a tela.
    pub perfil: Option<IWICColorContext>,
    codec: Option<Codec>,
}

fn w(e: Error, c: Option<Codec>) -> Falha { Falha::de_wic(&e, c) }

/// Abre um arquivo. Sem `pagina`, escolhe a primeira; em um ícone, a maior.
pub fn abrir(p: &Path, pagina: Option<u32>) -> std::result::Result<Aberta, Falha> {
    let mut b = [0u8; 40];
    let mut f = std::fs::File::open(p).map_err(|e| if p.is_dir() { Falha::NaoEImagem } else { Falha::de_io(&e) })?;
    let n = f.read(&mut b).map_err(|e| Falha::de_io(&e))?;
    drop(f);
    let ext = extensao(p);
    let codec = match farejar(&b[..n], &ext) { Miolo::Vazio => return Err(Falha::Vazio), Miolo::Codec(c) => Some(c), _ => None };
    let dec = unsafe { wic().and_then(|w| w.CreateDecoderFromFilename(&largo(p), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)) };
    let dec = dec.map_err(|e| match Falha::de_wic(&e, codec) { Falha::Corrompido if !extensoes().contains(&ext) => Falha::NaoEImagem, f => f })?;
    quadro_de(dec, pagina, codec)
}
/// O mesmo arquivo, a partir do que já foi lido dele. Os leitores que vêm em extensões (RAW, HEIC) às vezes são escolhidos pelo nome: esses voltam ao
/// disco. `bytes` precisa continuar vivo enquanto a imagem estiver em uso.
pub fn abrir_lido(p: &Path, bytes: &[u8], pagina: Option<u32>) -> std::result::Result<Aberta, Falha> {
    if farejar(&bytes[..bytes.len().min(40)], &extensao(p)) == Miolo::Imagem { abrir_memoria(bytes, pagina) } else { abrir(p, pagina) }
}
/// O mesmo, com o conteúdo já na memória. `bytes` precisa continuar vivo enquanto a imagem estiver em uso.
pub fn abrir_memoria(bytes: &[u8], pagina: Option<u32>) -> std::result::Result<Aberta, Falha> { unsafe {
    // O Windows conta o tamanho em 32 bits.
    if bytes.len() > u32::MAX as usize { return Err(Falha::Grande); }
    let f = || -> Result<IWICBitmapDecoder> {
        let w = wic()?;
        let s = w.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        w.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
    };
    quadro_de(f().map_err(|e| w(e, None))?, pagina, None)
} }

fn quadro_de(dec: IWICBitmapDecoder, pagina: Option<u32>, codec: Option<Codec>) -> std::result::Result<Aberta, Falha> { unsafe {
    let quadros = dec.GetFrameCount().map_err(|e| w(e, codec))?.max(1);
    let formato = dec.GetContainerFormat().unwrap_or_default();
    let pagina = pagina.unwrap_or_else(|| if formato == GUID_ContainerFormatIco { maior_icone(&dec, quadros) } else { 0 }).min(quadros - 1);
    let quadro = dec.GetFrame(pagina).map_err(|e| w(e, codec))?;
    let (mut l, mut a) = (0, 0);
    quadro.GetSize(&mut l, &mut a).map_err(|e| w(e, codec))?;
    if l == 0 || a == 0 { return Err(Falha::Corrompido); }
    let giro = Giro::de_exif(winshell::ui::imagem::orientacao(&quadro));
    let (alfa, bits, tons) = formato_do_pixel(&quadro);
    Ok(Aberta { medida: giro.medida((l, a)), crua: (l, a), giro, quadros, pagina, formato, alfa, bits, tons, perfil: perfil_de(&quadro), dec, quadro, codec })
} }
/// Em um arquivo .ico, a versão de maior área e, entre iguais, a de mais cores.
fn maior_icone(dec: &IWICBitmapDecoder, n: u32) -> u32 { unsafe {
    let valor = |i: u32| {
        let Ok(q) = dec.GetFrame(i) else { return (0, 0) };
        let (mut l, mut a) = (0u32, 0u32);
        let _ = q.GetSize(&mut l, &mut a);
        (l as u64 * a as u64, formato_do_pixel(&q).1)
    };
    (0..n).rev().max_by_key(|i| valor(*i)).unwrap_or(0)
} }
/// Se tem transparência, quantos bits por pixel e quantos deles são da cor que tem mais.
fn formato_do_pixel(q: &IWICBitmapFrameDecode) -> (bool, u32, u32) { unsafe {
    let f = || -> Result<(bool, u32, u32)> {
        let w = wic()?;
        let i: IWICPixelFormatInfo2 = w.CreateComponentInfo(&q.GetPixelFormat()?)?.cast()?;
        let paleta = || -> Result<bool> { let p = w.CreatePalette()?; q.CopyPalette(&p)?; Ok(p.HasAlpha()?.as_bool()) };
        let bits = i.GetBitsPerPixel()?;
        // Pela máscara de cada cor: dividir o total por elas erra quando sobra um byte sem uso, como nos BMP de 32 bits.
        let da_cor = |c| { let (mut m, mut n) = ([0u8; 32], 0); i.GetChannelMask(c, &mut m, &mut n).map(|_| m.iter().map(|b| b.count_ones()).sum::<u32>()) };
        let cores = i.GetChannelCount()?.max(1);
        let tons = (0..cores).filter_map(|c| da_cor(c).ok()).max().unwrap_or(bits / cores);
        Ok((i.SupportsTransparency()?.as_bool() || (bits <= 8 && paleta().unwrap_or(false)), bits, tons))
    };
    f().unwrap_or((true, 32, 8))
} }

/// Todos os perfis de cor gravados na página.
pub fn perfis(q: &IWICBitmapFrameDecode) -> Vec<Option<IWICColorContext>> { unsafe {
    let mut n = 0;
    if q.GetColorContexts(&mut [], &mut n).is_err() || n == 0 { return vec![]; }
    let Ok(w) = wic() else { return vec![] };
    let mut v: Vec<_> = (0..n.min(8)).filter_map(|_| w.CreateColorContext().ok().map(Some)).collect();
    if q.GetColorContexts(&mut v, &mut n).is_err() { return vec![]; }
    v
} }
/// O perfil que descreve as cores, se for diferente do comum da tela (sRGB).
fn perfil_de(q: &IWICBitmapFrameDecode) -> Option<IWICColorContext> {
    let v = perfis(q);
    let e_perfil = |c: &IWICColorContext| unsafe { c.GetType() }.is_ok_and(|t| t == WICColorContextProfile);
    let c = v.iter().flatten().find(|c| e_perfil(c)).or(v.iter().flatten().next())?;
    let nome = nome_do_perfil(c)?;
    (!nome.to_lowercase().contains("srgb")).then(|| c.clone())
}
/// Nome do espaço de cor, como "sRGB" ou "Display P3".
pub fn nome_do_perfil(c: &IWICColorContext) -> Option<String> { unsafe {
    match c.GetType().ok()? {
        WICColorContextExifColorSpace => match c.GetExifColorSpace().ok()? { 1 => Some("sRGB".into()), 2 => Some("Adobe RGB".into()), _ => None },
        WICColorContextProfile => {
            let mut n = 0;
            let _ = c.GetProfileBytes(&mut [], &mut n);
            let mut b = vec![0u8; n.min(8 << 20) as usize];
            c.GetProfileBytes(&mut b, &mut n).ok()?;
            descricao_icc(&b)
        }
        _ => None,
    }
} }
/// Lê a descrição dentro de um perfil ICC, nas versões 2 (texto simples) e 4 (com idiomas).
fn descricao_icc(b: &[u8]) -> Option<String> {
    let n32 = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    for i in 0..n32(128)?.min(200) {
        let e = 132 + i * 12;
        if b.get(e..e + 4)? != b"desc" { continue; }
        let t = n32(e + 4)?;
        let texto = match b.get(t..t + 4)? {
            b"desc" => { let n = n32(t + 8)?; String::from_utf8_lossy(b.get(t + 12..t.checked_add(12)?.checked_add(n)?)?).into_owned() }
            b"mluc" => {
                let (n, o) = (n32(t + 20)?, n32(t + 24)?);
                let u: Vec<u16> = b.get(
                    t.checked_add(o)?..t.checked_add(o)?.checked_add(n)?
                )?.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&u)
            }
            _ => return None,
        };
        let texto = texto.trim_matches(['\0', ' ']).to_string();
        return (!texto.is_empty()).then_some(texto);
    }
    None
}

/// Pixels decodificados e o que se notou no caminho.
#[derive(Clone, Debug, PartialEq)]
pub struct Lida { pub px: Pixels, /// O arquivo acaba antes da hora: o que falta ficou transparente.
    pub parcial: bool }

/// Medida que cabe em `teto` sem deformar.
pub fn reduzida((l, a): (u32, u32), teto: u32) -> (u32, u32) {
    if l.max(a) <= teto { return (l, a); }
    let e = teto as f64 / l.max(a) as f64;
    (((l as f64 * e).round() as u32).max(1), ((a as f64 * e).round() as u32).max(1))
}

impl Aberta {
    /// Outra página do mesmo arquivo, sem abrir de novo.
    pub fn outra(&self, pagina: u32) -> std::result::Result<Aberta, Falha> { quadro_de(self.dec.clone(), Some(pagina), self.codec) }
    /// Os pixels prontos para a tela: reduzidos para caber em `teto`, na posição certa, em sRGB e com a transparência aplicada.
    /// Lê em faixas e para assim que `parar` disser: trocar de foto não espera a anterior.
    pub fn para_tela(&self, teto: Option<u32>, parar: &dyn Fn() -> bool) -> std::result::Result<Lida, Falha> {
        let (l, a) = teto.map_or(self.crua, |t| reduzida(self.crua, t));
        let fonte = unsafe { self.fonte_de_tela(l, a) }.map_err(|e| w(e, self.codec))?;
        let mut r = self.copiar(&fonte, l, a, parar)?;
        if !self.giro.nenhum() { r.px = self.giro.aplicar(&r.px); }
        Ok(r)
    }
    /// Os pixels originais, sem aplicar a transparência: para gravar. Já na posição certa. As cores ficam como estão no arquivo, a não ser que o novo
    /// não tenha como levar o perfil delas: nesse caso vêm `em_srgb`, como aparecem na tela.
    pub fn para_gravar(&self, em_srgb: bool, parar: &dyn Fn() -> bool) -> std::result::Result<Lida, Falha> {
        let c = |e| w(e, self.codec);
        let fonte = self.quadro.cast().and_then(|q| match em_srgb {
            true => unsafe { self.converter_cores(&q, &GUID_WICPixelFormat32bppBGRA) },
            false => converter(&q, &GUID_WICPixelFormat32bppBGRA)
        }).map_err(c)?;
        let mut r = self.copiar(&fonte, self.crua.0, self.crua.1, parar)?;
        if !self.giro.nenhum() { r.px = self.giro.aplicar(&r.px); }
        Ok(r)
    }
    /// Tem mais tons por cor do que o que gravamos (16 bits, por exemplo): refazer o arquivo jogaria os outros fora.
    pub fn tons_a_mais(&self) -> bool { self.tons > 8 }
    unsafe fn fonte_de_tela(&self, l: u32, a: u32) -> Result<IWICBitmapSource> {
        let w = wic()?;
        let mut f: IWICBitmapSource = self.quadro.cast()?;
        // Com transparência ou paleta, reduzir antes de converter mancharia as bordas. Sem elas, reduzir primeiro deixa
        // o decodificador de JPEG pular a maior parte do trabalho.
        let antes = self.alfa || self.bits <= 8;
        if antes { f = self.converter_cores(&f, &GUID_WICPixelFormat32bppPBGRA)?; }
        if (l, a) != self.crua { let r = w.CreateBitmapScaler()?; r.Initialize(&f, l, a, WICBitmapInterpolationModeFant)?; f = r.cast()?; }
        if !antes { f = self.converter_cores(&f, &GUID_WICPixelFormat32bppPBGRA)?; }
        Ok(f)
    }
    unsafe fn converter_cores(&self, f: &IWICBitmapSource, para: &GUID) -> Result<IWICBitmapSource> {
        if let Some(p) = &self.perfil {
            // Um perfil estranho não impede a foto de abrir: nesse caso as cores ficam como estão gravadas.
            let g = || -> Result<IWICBitmapSource> {
                let w = wic()?;
                let tela = w.CreateColorContext()?;
                tela.InitializeFromExifColorSpace(1)?;
                let t = w.CreateColorTransformer()?;
                t.Initialize(f, p, &tela, &GUID_WICPixelFormat32bppBGRA)?;
                converter(&t.cast()?, para)
            };
            if let Ok(r) = g() { return Ok(r); }
        }
        converter(f, para)
    }
    fn copiar(&self, f: &IWICBitmapSource, l: u32, a: u32, parar: &dyn Fn() -> bool) -> std::result::Result<Lida, Falha> {
        let linha = (l as usize).checked_mul(4).ok_or(Falha::Grande)?;
        let total = linha.checked_mul(a as usize).filter(|t| *t < 1 << 33).ok_or(Falha::Grande)?;
        let mut dados: Vec<u8> = vec![];
        dados.try_reserve_exact(total).map_err(|_| Falha::Memoria)?;
        dados.resize(total, 0);
        let mut y = 0;
        let mut parcial = false;
        while y < a {
            if parar() { return Err(Falha::Cancelada); }
            let n = (a - y).min(64);
            let r = WICRect { X: 0, Y: y as i32, Width: l as i32, Height: n as i32 };
            let de = y as usize * linha;
            // SAFETY: o trecho passado tem exatamente `n` linhas de `linha` bytes, o que o retângulo pede.
            if let Err(e) = unsafe { f.CopyPixels(&r, linha as u32, &mut dados[de..de + n as usize * linha]) } {
                if y == 0 || e.code() == E_OUTOFMEMORY { return Err(w(e, self.codec)); }
                parcial = true;
                break;
            }
            y += n;
        }
        Ok(Lida { px: Pixels { l, a, dados }, parcial })
    }
    /// Uma versão pequena. Usa a que a câmera gravou dentro da foto, quando serve.
    pub fn mini(&self, lado: u32, parar: &dyn Fn() -> bool) -> std::result::Result<Pixels, Falha> {
        if let Some(p) = self.mini_gravada(lado) { return Ok(p); }
        self.para_tela(Some(lado), parar).map(|r| r.px)
    }
    fn mini_gravada(&self, lado: u32) -> Option<Pixels> {
        // Em fotos pequenas a economia não vale o risco de uma miniatura velha.
        if self.crua.0 as u64 * self.crua.1 as u64 <= 1_500_000 { return None; }
        let m = unsafe { self.quadro.GetThumbnail() }.ok()?;
        let p = winshell::ui::imagem::ler_fonte(&m, None).ok()?;
        // Muitas câmeras gravam em 4:3 com faixas pretas; essas não servem.
        let (k, r) = (self.crua.0 as f32 / self.crua.1 as f32, p.l as f32 / p.a as f32);
        if (p.l.max(p.a)) < lado * 3 / 4 || (k / r - 1.0).abs() > 0.02 { return None; }
        Some(if self.giro.nenhum() { p } else { self.giro.aplicar(&p) })
    }
}
fn converter(f: &IWICBitmapSource, para: &GUID) -> Result<IWICBitmapSource> {
    unsafe {
        if f.GetPixelFormat()? == *para { return Ok(f.clone()); }
        let c = wic()?.CreateFormatConverter()?;
        c.Initialize(f, para, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
        c.cast()
    }
}

/// Algum pixel deixa ver o fundo.
pub fn transparente(p: &Pixels) -> bool { p.dados.chunks_exact(4).any(|c| c[3] < 255) }

pub fn nunca() -> bool { false }

#[cfg(test)]
pub mod testes {
    use super::*;
    use crate::miolo::inteiro;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use std::path::PathBuf;

    /// Pasta de teste que some no fim.
    pub struct Pasta(pub PathBuf);
    impl Pasta {
        pub fn nova(n: &str) -> Pasta {
            let p = std::env::temp_dir().join(format!("winshell-imagens-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Pasta(p)
        }
    }
    /// Uma janela que acabou de fechar ainda pode ter uma linha terminando de ler um arquivo: insiste, e acusa se algo ficar para trás.
    impl Drop for Pasta { fn drop(&mut self) {
        for _ in 0..400 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() { return; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(std::thread::panicking(), "sobrou {}", self.0.display());
    } }
    impl Pasta {
        /// Uma pasta lá dentro cujo caminho passa das 260 letras que muitas funções do Windows aceitam.
        pub fn funda(&self) -> PathBuf {
            let mut p = self.0.clone();
            while p.as_os_str().len() < 280 { p.push("uma pasta de nome comprido"); }
            std::fs::create_dir_all(&p).unwrap();
            p
        }
    }

    /// Um trecho do arquivo que se recusa a ser lido ou gravado, como um setor ruim. Volta ao normal quando a guarda some.
    pub fn prender(p: &Path, de: u32, n: u32) -> std::fs::File {
        use std::os::windows::io::AsRawHandle;
        let f = std::fs::File::open(p).unwrap();
        unsafe { windows::Win32::Storage::FileSystem::LockFile(HANDLE(f.as_raw_handle()), de, 0, n, 0) }.unwrap();
        f
    }
    /// Grava uma imagem pelo WIC, com metadados.
    pub fn gravar(p: &Path, formato: &GUID, paginas: &[Pixels], meta: &[(&str, PROPVARIANT)]) { unsafe {
        let w = wic().unwrap(); let s = w.CreateStream().unwrap(); s.InitializeFromFilename(&HSTRING::from(p), 0x40000000).unwrap();
        let e = w.CreateEncoder(formato, std::ptr::null()).unwrap(); e.Initialize(&s, WICBitmapEncoderNoCache).unwrap();
        for px in paginas {
            let mut q = None;
            e.CreateNewFrame(&mut q, std::ptr::null_mut()).unwrap();
            let q = q.unwrap();
            q.Initialize(None).unwrap();
            q.SetSize(px.l, px.a).unwrap();
            let mut f = GUID_WICPixelFormat32bppBGRA;
            q.SetPixelFormat(&mut f).unwrap();
            if !meta.is_empty() { let m = q.GetMetadataQueryWriter().unwrap(); for (n, v) in meta { m.SetMetadataByName(&HSTRING::from(*n), v).unwrap(); } }
            let b = w.CreateBitmapFromMemory(px.l, px.a, &GUID_WICPixelFormat32bppBGRA, px.l * 4, &px.dados).unwrap();
            q.WriteSource(&converter(&b.cast().unwrap(), &f).unwrap(), std::ptr::null()).unwrap();
            q.Commit().unwrap();
        }
        e.Commit().unwrap();
    } }
    /// Grava pelo WIC no formato de pixel pedido, sem converter nada.
    pub fn gravar_cru(p: &Path, formato: &GUID, pf: GUID, medida: (u32, u32), passo: u32, b: &[u8]) { gravar_com_perfil(p, formato, pf, medida, passo, b, &[]); }
    /// O mesmo, com um perfil de cor.
    pub fn gravar_com_perfil(p: &Path, formato: &GUID, pf: GUID, (l, a): (u32, u32), passo: u32, b: &[u8], icc: &[u8]) { unsafe {
        let w = wic().unwrap(); let s = w.CreateStream().unwrap(); s.InitializeFromFilename(&HSTRING::from(p), 0x40000000).unwrap();
        let e = w.CreateEncoder(formato, std::ptr::null()).unwrap(); e.Initialize(&s, WICBitmapEncoderNoCache).unwrap();
        let mut q = None; e.CreateNewFrame(&mut q, std::ptr::null_mut()).unwrap(); let q = q.unwrap(); q.Initialize(None).unwrap(); q.SetSize(l, a).unwrap();
        let mut f = pf; q.SetPixelFormat(&mut f).unwrap(); assert_eq!(f, pf, "o formato não guarda estes pixels");
        if !icc.is_empty() { let c = w.CreateColorContext().unwrap(); c.InitializeFromMemory(icc).unwrap(); q.SetColorContexts(&[Some(c)]).unwrap(); }
        q.WritePixels(a, passo, &b[..(passo * a) as usize]).unwrap(); q.Commit().unwrap(); e.Commit().unwrap();
    } }
    /// Texto como o EXIF guarda, em bytes simples.
    pub fn texto(t: &str) -> PROPVARIANT { unsafe {
        use windows::Win32::System::{Com::CoTaskMemAlloc, Variant::VT_LPSTR};
        let m = CoTaskMemAlloc(t.len() + 1) as *mut u8; std::ptr::copy_nonoverlapping(t.as_ptr(), m, t.len()); *m.add(t.len()) = 0;
        let mut v = PROPVARIANT::default(); let d = &mut v.Anonymous.Anonymous; d.vt = VT_LPSTR; d.Anonymous.pszVal = PSTR(m); v
    } }
    /// Quatro quadrantes de cores fortes: vermelho, verde, azul e amarelo.
    pub fn quadrantes(l: u32, a: u32) -> Pixels {
        Pixels {
            l, a,
            dados: (0..a).flat_map(|y| (0..l).flat_map(move |x| match (x < l / 2, y < a / 2) {
                (true, true) => [0, 0, 255, 255],
                (false, true) => [0, 255, 0, 255],
                (true, false) => [255, 0, 0, 255],
                _ => [0, 255, 255, 255]
            })).collect()
        }
    }
    pub fn cor(p: &Pixels, x: u32, y: u32) -> [u8; 4] { let i = ((y * p.l + x) * 4) as usize; p.dados[i..i + 4].try_into().unwrap() }
    fn perto(a: [u8; 4], b: [u8; 4]) -> bool { a.iter().zip(b).all(|(x, y)| x.abs_diff(y) < 12) }

    #[test]
    fn percebe_arquivo_cortado() {
        let d = Pasta::nova("cortado");
        let p = d.0.join("foto");
        for (f, meta) in [(GUID_ContainerFormatJpeg, vec![("System.Photo.CameraManufacturer", texto("Fujifilm"))]), (GUID_ContainerFormatPng, vec![])] {
            gravar(&p, &f, &[quadrantes(200, 120)], &meta);
            let mut b = std::fs::read(&p).unwrap();
            assert!(inteiro(&b));
            for n in [10, 200, b.len() / 2, b.len() - 5] { assert!(!inteiro(&b[..n]), "{n}"); }
            // Um vídeo guardado depois da foto não engana.
            b.extend([7u8; 5000]); assert!(inteiro(&b));
        }
    }
    #[test]
    fn tons_a_mais_do_que_sabemos_gravar() {
        let d = Pasta::nova("tons"); let p = d.0.join("a");
        let (rgb, cinza) = ([1u8, 2, 3, 4, 5, 6].repeat(16), [1u8, 2].repeat(16));
        for (f, pf, l, b, sim) in [
            (GUID_ContainerFormatPng, GUID_WICPixelFormat48bppRGB, 24, &rgb, true), (GUID_ContainerFormatTiff, GUID_WICPixelFormat48bppRGB, 24, &rgb, true),
            (GUID_ContainerFormatPng, GUID_WICPixelFormat16bppGray, 8, &cinza, true), (GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, 12, &rgb, false),
            (GUID_ContainerFormatPng, GUID_WICPixelFormat8bppGray, 4, &cinza, false), (GUID_ContainerFormatBmp, GUID_WICPixelFormat16bppBGR555, 8, &cinza, false),
            (GUID_ContainerFormatTiff, GUID_WICPixelFormat32bppCMYK, 16, &rgb, false), (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, 16, &rgb, false),
            (GUID_ContainerFormatBmp, GUID_WICPixelFormat32bppBGR, 16, &rgb, false)
        ] { gravar_cru(&p, &f, pf, (4, 4), l, b); assert_eq!(abrir(&p, None).unwrap().tons_a_mais(), sim, "{pf:?}"); }
    }
    #[test]
    fn abre_reduz_e_gira_como_a_camera_mandou() {
        let d = Pasta::nova("ler"); let p = d.0.join("foto.jpg");
        for v in 1..=8u16 {
            gravar(&p, &GUID_ContainerFormatJpeg, &[quadrantes(64, 32)], &[("/app1/ifd/{ushort=274}", PROPVARIANT::from(v))]);
            let f = abrir(&p, None).unwrap();
            assert_eq!(f.medida, if v > 4 { (32, 64) } else { (64, 32) });
            let esperado = Giro::de_exif(v).aplicar(&quadrantes(64, 32));
            for teto in [None, Some(32)] {
                let r = f.para_tela(teto, &nunca).unwrap(); let k = if teto.is_some() { 2 } else { 1 };
                assert_eq!((r.px.l * k, r.px.a * k), f.medida); assert!(!r.parcial);
                for (x, y) in [(5, 5), (f.medida.0 - 6, 5), (5, f.medida.1 - 6)] {
                    assert!(perto(cor(&r.px, x / k, y / k), cor(&esperado, x, y)), "{v} {teto:?} {x},{y}");
                }
            }
        }
    }
    #[test]
    fn base_e_este_programa_giram_igual() {
        let d = Pasta::nova("base"); let p = d.0.join("foto.jpg");
        let mut diferentes = vec![];
        for v in 1..=8u16 {
            gravar(&p, &GUID_ContainerFormatJpeg, &[quadrantes(64, 32)], &[("/app1/ifd/{ushort=274}", PROPVARIANT::from(v))]);
            let a = winshell::ui::imagem::abrir_arquivo(&p, None).unwrap();
            let b = abrir(&p, None).unwrap().para_tela(None, &nunca).unwrap().px;
            if (a.l, a.a) != (b.l, b.a) || !perto(cor(&a, 5, 5), cor(&b, 5, 5)) { diferentes.push(v); }
        }
        // Se a base for corrigida ou mudar, este teste avisa.
        assert_eq!(diferentes, BASE_DIFERENTE);
    }
    const BASE_DIFERENTE: [u16; 0] = [];
    #[test]
    fn transparencia_e_paginas() {
        let d = Pasta::nova("paginas"); let p = d.0.join("a.png");
        gravar(&p, &GUID_ContainerFormatPng, &[Pixels { l: 2, a: 1, dados: vec![0, 0, 255, 128, 10, 20, 30, 255] }], &[]);
        let f = abrir(&p, None).unwrap();
        assert!(f.alfa);
        let r = f.para_tela(None, &nunca).unwrap().px;
        assert_eq!(cor(&r, 0, 0), [0, 0, 128, 128]);
        assert!(transparente(&r));
        assert_eq!(cor(&f.para_gravar(false, &nunca).unwrap().px, 0, 0), [0, 0, 255, 128]);
        let t = d.0.join("t.tif"); gravar(&t, &GUID_ContainerFormatTiff, &[quadrantes(10, 10), quadrantes(20, 30)], &[]);
        assert_eq!(abrir(&t, None).unwrap().quadros, 2);
        assert_eq!(abrir(&t, Some(1)).unwrap().medida, (20, 30));
        assert_eq!(abrir(&t, Some(99)).unwrap().pagina, 1);
    }
    #[test]
    fn falhas_com_nome_certo() {
        let d = Pasta::nova("falhas"); let em = |n: &str, b: &[u8]| { let p = d.0.join(n); std::fs::write(&p, b).unwrap(); abrir(&p, None).err() };
        assert_eq!(abrir(&d.0.join("nada.jpg"), None).err(), Some(Falha::Sumiu));
        assert_eq!(em("vazio.jpg", b""), Some(Falha::Vazio));
        assert_eq!(em("ruim.jpg", b"nao sou imagem"), Some(Falha::Corrompido));
        assert_eq!(em("nota.txt", b"texto comum"), Some(Falha::NaoEImagem));
        assert_eq!(abrir(&d.0, None).err(), Some(Falha::NaoEImagem));
        assert!(matches!(em("novo.jxl", &[0xFF, 0x0A, 1, 2, 3, 4]), Some(Falha::SemCodec(Codec::Jxl) | Falha::Corrompido)));
        // Um JPEG cortado no meio mostra o que der ou diz que está danificado, sem travar.
        let p = d.0.join("i.jpg");
        gravar(&p, &GUID_ContainerFormatJpeg, &[quadrantes(600, 600)], &[]);
        let b = std::fs::read(&p).unwrap();
        std::fs::write(&p, &b[..b.len() / 2]).unwrap();
        if let Ok(f) = abrir(&p, None) { match f.para_tela(None, &nunca) { Ok(r) => assert_eq!(r.px.l, 600), Err(e) => assert_eq!(e, Falha::Corrompido) } }
        for f in [
            Falha::Sumiu, Falha::SemPermissao, Falha::EmUso, Falha::Corrompido, Falha::SemCodec(Codec::Heic), Falha::NaoEImagem, Falha::Grande,
            Falha::Memoria, Falha::Vazio
        ] {
            assert!(!f.titulo().is_empty() && f.texto().ends_with('.'));
        }
    }
    #[test]
    fn farejar_pelo_conteudo() {
        assert_eq!(farejar(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic", "jpg"), Miolo::Codec(Codec::Heic));
        assert_eq!(farejar(b"\0\0\0\x18ftypmif1\0\0\0\0avifmif1", ""), Miolo::Codec(Codec::Avif));
        assert_eq!(farejar(b"RIFF\0\0\0\0WEBPVP8 ", ""), Miolo::Codec(Codec::WebP));
        assert_eq!(farejar(b"II*\0", "nef"), Miolo::Codec(Codec::Raw));
        assert_eq!(farejar(b"II*\0", "tif"), Miolo::Imagem);
        assert_eq!(farejar(b"<svg", "svg"), Miolo::Outro);
    }
    #[test]
    fn cancela_no_meio() {
        let d = Pasta::nova("cancela");
        let p = d.0.join("a.png");
        gravar(&p, &GUID_ContainerFormatPng, &[quadrantes(300, 2000)], &[]);
        let n = std::cell::Cell::new(0);
        assert_eq!(abrir(&p, None).unwrap().para_tela(None, &|| { n.set(n.get() + 1); n.get() > 3 }), Err(Falha::Cancelada)); assert_eq!(n.get(), 4);
    }
    #[test]
    fn icone_escolhe_o_maior() {
        // Dois quadros PNG dentro de um .ico.
        let d = Pasta::nova("ico");
        let png = |l: u32| { let p = d.0.join("q.png"); gravar(&p, &GUID_ContainerFormatPng, &[quadrantes(l, l)], &[]); std::fs::read(&p).unwrap() };
        let (a, b) = (png(16), png(64));
        let mut v = vec![0u8, 0, 1, 0, 2, 0];
        let mut em = 6 + 32;
        for (l, q) in [(16u8, &a), (64, &b)] {
            v.extend([l, l, 0, 0, 1, 0, 32, 0]);
            v.extend((q.len() as u32).to_le_bytes());
            v.extend((em as u32).to_le_bytes());
            em += q.len();
        }
        v.extend(&a);
        v.extend(&b);
        let p = d.0.join("x.ico");
        std::fs::write(&p, v).unwrap();
        let f = abrir(&p, None).unwrap(); assert_eq!((f.quadros, f.pagina, f.medida), (2, 1, (64, 64)));
    }
    #[test]
    fn perfil_icc() {
        let mut b = vec![0u8; 132];
        b[131] = 1;
        b.extend(b"desc");
        b.extend(144u32.to_be_bytes());
        b.extend(40u32.to_be_bytes());
        b.extend(b"desc\0\0\0\0");
        b.extend(11u32.to_be_bytes());
        b.extend(b"Display P3\0");
        assert_eq!(descricao_icc(&b).as_deref(), Some("Display P3"));
        assert_eq!(descricao_icc(&b[..150]), None);
        assert_eq!(descricao_icc(b"x"), None);
    }
    #[test]
    fn extensoes_conhecidas() {
        for e in ["jpg", "heic", "png", "nef", "webp", "gif"] { assert!(extensoes().contains(e), "{e}"); }
        assert!(e_imagem(Path::new("C:\\a\\FOTO.JPG")));
        assert!(!e_imagem(Path::new("a.txt")));
    }
    #[test]
    fn medida_reduzida() {
        assert_eq!(reduzida((6000, 4000), 1500), (1500, 1000));
        assert_eq!(reduzida((10, 20), 100), (10, 20));
        assert_eq!(reduzida((100_000, 1), 1000), (1000, 1));
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::{testes::*, *};
    use winshell::ui::medidas::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_imagens() {
        let d = Pasta::nova("medidas");
        let p = d.0.join("foto.jpg");
        gravar(&p, &GUID_ContainerFormatJpeg, &[quadrantes(6000, 4000)], &[]);
        cronometrar("Images: open a 24 MP photo", || abrir(&p, None).ok().unwrap().para_tela(Some(1920), &nunca).ok().unwrap().px.dados.len());
        cronometrar("Images: thumbnail of a 24 MP photo", || abrir(&p, None).ok().unwrap().mini(192, &nunca).ok().unwrap().dados.len());
    }
}
