//! Salvar: refaz a edição na resolução cheia, grava em um arquivo temporário na mesma pasta, confere e só então troca.
//! Se algo falhar no caminho, o original continua como estava.
//! `unsafe` aqui: codificadores do WIC e a troca de arquivos do Windows. Os trechos passados têm o tamanho pedido.
use std::{path::{Path, PathBuf}, sync::Arc};
use windows::{core::*, Win32::{Foundation::*, Graphics::Imaging::*, Storage::FileSystem::*, System::Com::StructuredStorage::*, System::Variant::VARIANT}};
use winshell::ui::{imagem::wic, Pixels};

use crate::{edicao::{aplicar_dono, por_faixas, Edicao, Giro}, ler::{abrir, nunca, perfis, transparente, Aberta, Falha}, lista::Foto};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato { Jpeg, Png, Tiff, Bmp }
impl Formato {
    pub const TODOS: [Formato; 4] = [Formato::Jpeg, Formato::Png, Formato::Tiff, Formato::Bmp];
    pub fn de_numero(n: u32) -> Formato { Formato::TODOS.get(n as usize).copied().unwrap_or(Formato::Jpeg) }
    pub fn nome(self) -> &'static str { match self { Formato::Jpeg => "JPEG", Formato::Png => "PNG", Formato::Tiff => "TIFF", Formato::Bmp => "BMP" } }
    pub fn extensao(self) -> &'static str { match self { Formato::Jpeg => "jpg", Formato::Png => "png", Formato::Tiff => "tif", Formato::Bmp => "bmp" } }
    pub fn de_extensao(e: &str) -> Option<Formato> {
        match e {
            "jpg" | "jpeg" | "jpe" | "jfif" => Some(Formato::Jpeg),
            "png" => Some(Formato::Png),
            "tif" | "tiff" => Some(Formato::Tiff),
            "bmp" | "dib" => Some(Formato::Bmp),
            _ => None
        }
    }
    fn guid(self) -> GUID {
        match self {
            Formato::Jpeg => GUID_ContainerFormatJpeg,
            Formato::Png => GUID_ContainerFormatPng,
            Formato::Tiff => GUID_ContainerFormatTiff,
            Formato::Bmp => GUID_ContainerFormatBmp
        }
    }
    fn de_guid(g: GUID) -> Option<Formato> { Formato::TODOS.into_iter().find(|f| f.guid() == g) }
}

/// De onde vêm os pixels: de um arquivo ou de uma imagem colada (com a transparência aplicada).
#[derive(Clone)]
pub enum Origem { Arquivo(PathBuf, Option<u32>), Memoria(Arc<Pixels>) }
pub struct Pedido { pub origem: Origem, pub edicao: Edicao, pub destino: PathBuf, pub formato: Formato, /// De 1 a 100, só no JPEG.
    pub qualidade: u32, /// Troca o arquivo original. Traz a data que ele tinha ao ser aberto, para não apagar uma mudança feita por outro programa.
    pub por_cima: Option<u64> }

/// Grava e devolve o arquivo novo, ou uma frase dizendo por que não deu.
pub fn gravar(p: &Pedido) -> std::result::Result<Foto, String> {
    if let Some(m) = p.por_cima {
        if Foto::de(&p.destino).map_err(|e| frase(&Falha::de_io(&e)))?.mudou != m {
            return Err(t!("Another program changed this file. Open it again before saving over it.").into());
        }
    }
    else if p.destino.exists() { return Err(t!("There's already a file with this name.").into()); }
    let pasta = p.destino.parent().filter(|d| d.is_dir()).ok_or(t!("The folder no longer exists."))?;
    let temp = Temporario(pasta.join(format!(".winshell-{:x}.tmp", winshell::ui::id((&p.destino, std::process::id(), std::time::SystemTime::now())))));
    let medida = escrever(p, &temp.0)?;
    // Só troca depois de reabrir e ver que está inteiro.
    let novo = abrir(&temp.0, None).map_err(|_| t!("The saved file couldn't be read back. Nothing was replaced."))?;
    if novo.medida != medida || novo.para_tela(Some(512), &nunca).map_or(true, |r| r.parcial) {
        return Err(t!("The saved file came out incomplete. Nothing was replaced.").into());
    }
    drop(novo);
    trocar(&temp.0, &p.destino, p.por_cima.is_some())?;
    Foto::de(&p.destino).map_err(|e| frase(&Falha::de_io(&e)))
}
/// O arquivo temporário some se a gravação não chegar ao fim.
struct Temporario(PathBuf);
impl Drop for Temporario { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

pub fn frase(f: &Falha) -> String {
    match f {
        Falha::SemPermissao => t!("Windows doesn't allow saving in this folder. Choose another.").into(),
        Falha::Outra(t) => t.clone(),
        f => format!("{}.", f.titulo())
    }
}
fn erro(e: Error) -> String {
    match WIN32_ERROR((e.code().0 & 0xFFFF) as u32) {
        ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL => t!("The disk is full.").into(),
        ERROR_WRITE_PROTECT => t!("The disk is write-protected.").into(),
        _ if e.code() == E_OUTOFMEMORY => frase(&Falha::Memoria),
        c if e.code().0 as u32 >> 16 == 0x8007 => frase(&Falha::de_io(&std::io::Error::from_raw_os_error(c.0 as i32))),
        _ => t!("Windows couldn't save in this format.").into(),
    }
}
fn trocar(temp: &Path, destino: &Path, por_cima: bool) -> std::result::Result<(), String> { unsafe {
    let (t, d) = (HSTRING::from(temp), HSTRING::from(destino));
    if !por_cima {
        return MoveFileExW(&t, &d, MOVEFILE_WRITE_THROUGH).map_err(
            |e| if e.code() == ERROR_ALREADY_EXISTS.to_hresult() { t!("There's already a file with this name.").into() } else { erro(e) }
        );
    }
    // Preserva permissões, atributos e a data de criação do original. Em discos que não sabem fazer isso, troca direto.
    match ReplaceFileW(&d, &t, PCWSTR::null(), REPLACE_FILE_FLAGS(0), None, None) {
        Ok(()) => Ok(()),
        Err(e) if [
            ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED, ERROR_INVALID_PARAMETER
        ].iter().any(|c| c.to_hresult() == e.code()) => MoveFileExW(&t, &d, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH).map_err(erro),
        Err(e) => Err(erro(e)),
    }
} }

/// Escreve em `temp` e devolve a medida que deve ter ficado.
fn escrever(p: &Pedido, temp: &Path) -> std::result::Result<(u32, u32), String> {
    let (mut px, fonte) = match &p.origem {
        Origem::Memoria(m) => (soltar_alfa(m), None),
        Origem::Arquivo(c, pagina) => {
            let f = abrir(c, *pagina).map_err(|f| frase(&f))?;
            // Girar um JPEG não precisa refazer a imagem: basta mudar a marca de posição.
            if p.formato == Formato::Jpeg && f.formato == GUID_ContainerFormatJpeg && p.edicao.so_giro() {
                let e = f.giro.depois(p.edicao.giro);
                if girar_sem_perda(&f, c, temp, e) { return Ok(p.edicao.medida(f.medida)); }
            }
            let lida = f.para_gravar(&nunca).map_err(|f| frase(&f))?;
            (lida, Some(f))
        }
    };
    let orig = (px.l, px.a);
    px = aplicar_dono(px, &p.edicao, orig, false);
    if let Some(t) = p.edicao.tamanho { if t != (px.l, px.a) { px = redimensionar(px, t, false).map_err(erro)?; } }
    let m = (px.l, px.a);
    codificar(px, p, fonte.as_ref(), temp).map_err(erro)?;
    Ok(m)
}
/// Desfaz a transparência multiplicada nas cores.
fn soltar_alfa(p: &Pixels) -> Pixels { let mut r = p.clone(); desmultiplicar(&mut r); r }
fn desmultiplicar(p: &mut Pixels) {
    let l = p.l as usize * 4;
    por_faixas(&mut p.dados, l, |_, f| for d in f.chunks_exact_mut(4) {
        let t = d[3] as u32;
        if t > 0 && t < 255 { for v in &mut d[..3] { *v = ((*v as u32 * 255 + t / 2) / t).min(255) as u8; } }
    });
}
fn multiplicar(p: &mut Pixels) {
    let l = p.l as usize * 4;
    por_faixas(&mut p.dados, l, |_, f| for d in f.chunks_exact_mut(4) {
        let t = d[3] as u32;
        if t < 255 { for v in &mut d[..3] { *v = ((*v as u32 * t + 127) / 255) as u8; } }
    });
}

/// Muda o tamanho com boa qualidade nos dois sentidos. `aplicada`: a transparência já está multiplicada nas cores.
pub fn redimensionar(mut p: Pixels, (l, a): (u32, u32), aplicada: bool) -> Result<Pixels> { unsafe {
    let alfa = !aplicada && transparente(&p);
    if alfa { multiplicar(&mut p); }
    let w = wic()?;
    let b = w.CreateBitmapFromMemory(p.l, p.a, &GUID_WICPixelFormat32bppPBGRA, p.l * 4, &p.dados)?;
    drop(std::mem::take(&mut p.dados));
    let r = w.CreateBitmapScaler()?;
    r.Initialize(&b, l, a, if l < p.l || a < p.a { WICBitmapInterpolationModeFant } else { WICBitmapInterpolationModeHighQualityCubic })?;
    let mut dados = vec![0u8; l as usize * a as usize * 4];
    r.CopyPixels(std::ptr::null(), l * 4, &mut dados)?;
    let mut n = Pixels { l, a, dados };
    if alfa { desmultiplicar(&mut n); }
    Ok(n)
} }

/// Junta com o branco, para formatos sem transparência.
fn sobre_branco(p: &mut Pixels) {
    let l = p.l as usize * 4;
    por_faixas(&mut p.dados, l, |_, f| for d in f.chunks_exact_mut(4) {
        let t = d[3] as u32;
        if t < 255 { for v in &mut d[..3] { *v = ((*v as u32 * t + 255 * (255 - t) + 127) / 255) as u8; } d[3] = 255; }
    });
}

fn opcao(b: &IPropertyBag2, nome: PCWSTR, v: VARIANT) -> Result<()> {
    let p = PROPBAG2 { pstrName: PWSTR(nome.0 as _), ..Default::default() };
    unsafe { b.Write(1, &p, &v) }
}

fn codificar(mut px: Pixels, p: &Pedido, fonte: Option<&Aberta>, temp: &Path) -> Result<()> { unsafe {
    let w = wic()?;
    let s = w.CreateStream()?;
    s.InitializeFromFilename(&HSTRING::from(temp), GENERIC_WRITE.0)?;
    let e = w.CreateEncoder(&p.formato.guid(), std::ptr::null())?;
    e.Initialize(&s, WICBitmapEncoderNoCache)?;
    let (mut q, mut b) = (None, None);
    e.CreateNewFrame(&mut q, &mut b)?;
    let q = q.ok_or(E_POINTER)?;
    if let Some(b) = &b {
        match p.formato {
            Formato::Jpeg => {
                opcao(b, w!("ImageQuality"), (p.qualidade.clamp(1, 100) as f32 / 100.0).into())?;
                if p.qualidade >= 90 { let _ = opcao(b, w!("JpegYCrCbSubsampling"), VARIANT::from(WICJpegYCrCbSubsampling444.0 as u8)); }
            }
            Formato::Tiff => { let _ = opcao(b, w!("TiffCompressionMethod"), VARIANT::from(WICTiffCompressionLZW.0 as u8)); }
            _ => {}
        }
    }
    q.Initialize(b.as_ref())?;
    q.SetSize(px.l, px.a)?;
    if let Some(f) = fonte {
        let (mut x, mut y) = (0.0, 0.0);
        if f.quadro.GetResolution(&mut x, &mut y).is_ok() && x > 0.0 {
            let g = f.giro.depois(p.edicao.giro);
            let _ = if g.deitado() { q.SetResolution(y, x) } else { q.SetResolution(x, y) };
        }
    }
    let alfa = transparente(&px);
    if alfa && matches!(p.formato, Formato::Jpeg | Formato::Bmp) { sobre_branco(&mut px); }
    let alfa = alfa && matches!(p.formato, Formato::Png | Formato::Tiff);
    let (pedido, bytes) = if alfa { (GUID_WICPixelFormat32bppBGRA, 4) } else { (GUID_WICPixelFormat24bppBGR, 3) };
    let mut aceito = pedido;
    q.SetPixelFormat(&mut aceito)?;
    if aceito != pedido { return Err(WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT.into()); }
    if let Some(f) = fonte {
        // As cores não foram convertidas: o perfil original continua valendo. Se for só a marca EXIF, ela vai nos metadados.
        let icc: Vec<_> = perfis(&f.quadro).into_iter().filter(|c| c.as_ref().is_some_and(
            |c| c.GetType().is_ok_and(|t| t == WICColorContextProfile) && rgb(c)
        )).take(1).collect();
        if !icc.is_empty() { let _ = q.SetColorContexts(&icc); }
        metadados(f, &q, p.formato, (px.l, px.a));
    }
    if p.formato == Formato::Jpeg { if let Ok(m) = miniatura(&px) { let _ = q.SetThumbnail(&m); } }
    escrever_linhas(&q, &px, bytes)?;
    q.Commit()?;
    e.Commit()
} }
/// O perfil descreve cores em vermelho, verde e azul, como os pixels que gravamos.
fn rgb(c: &IWICColorContext) -> bool {
    let mut n = 0;
    unsafe { let _ = c.GetProfileBytes(&mut [], &mut n); }
    if !(128..1 << 22).contains(&n) { return false; }
    let mut b = vec![0u8; n as usize];
    unsafe { c.GetProfileBytes(&mut b, &mut n) }.is_ok() && b[16..20] == *b"RGB "
}
fn escrever_linhas(q: &IWICBitmapFrameEncode, px: &Pixels, bytes: usize) -> Result<()> {
    let linha = px.l as usize * 4;
    // As linhas de 24 bits ocupam múltiplos de 4 bytes.
    let passo = (px.l as usize * bytes).div_ceil(4) * 4;
    let mut faixa = vec![];
    for t in px.dados.chunks(linha * 64) {
        let n = t.len() / linha;
        let b: &[u8] = if bytes == 4 { t } else {
            faixa.clear();
            faixa.resize(passo * n, 0);
            for (d, o) in faixa.chunks_exact_mut(passo).zip(t.chunks_exact(linha)) {
                for (d, o) in d.chunks_exact_mut(3).zip(o.chunks_exact(4)) { d.copy_from_slice(&o[..3]); }
            }
            &faixa
        };
        unsafe { q.WritePixels(n as u32, passo as u32, b)?; }
    }
    Ok(())
}
fn miniatura(px: &Pixels) -> Result<IWICBitmapSource> { unsafe {
    let (l, a) = crate::ler::reduzida((px.l, px.a), 160);
    let w = wic()?;
    // Só um recado para o Explorador: basta ler o que cabe em uma imagem pequena, sem copiar a grande.
    let k = (px.l.max(px.a) / 640).max(1);
    let (ml, ma) = ((px.l / k).max(1), (px.a / k).max(1));
    let mut m = Vec::with_capacity(ml as usize * ma as usize * 3 + 4);
    for y in 0..ma {
        for x in 0..ml { let i = (y as usize * k as usize * px.l as usize + x as usize * k as usize) * 4; m.extend_from_slice(&px.dados[i..i + 3]); }
    }
    let b = w.CreateBitmapFromMemory(ml, ma, &GUID_WICPixelFormat24bppBGR, ml * 3, &m)?;
    let r = w.CreateBitmapScaler()?;
    r.Initialize(&b, l, a, WICBitmapInterpolationModeFant)?;
    r.cast()
} }

/// Campos copiados um a um quando o formato muda: câmera, data, exposição e lugar.
const CAMPOS: [(&str, &[u16]); 3] = [
    ("", &[270, 271, 272, 305, 306, 315, 33432]),
    ("/exif", &[
        33434, 33437, 34850, 34855, 36867, 36868, 36880, 36881, 37377, 37378, 37379, 37380, 37381, 37383, 37384, 37385, 37386, 40961, 41985, 41986,
        41987, 41988, 41989, 41990, 42032, 42033, 42034, 42035, 42036
    ]),
    ("/gps", &[0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 29])
];
/// Leva os metadados para o arquivo novo. Uma falha aqui não impede de salvar: a foto importa mais.
fn metadados(f: &Aberta, q: &IWICBitmapFrameEncode, para: Formato, (l, a): (u32, u32)) { unsafe {
    let de = Formato::de_guid(f.formato);
    let raiz = |f: Option<Formato>| match f { Some(Formato::Jpeg) => "/app1/ifd", Some(Formato::Png | Formato::Bmp) => "", _ => "/ifd" };
    if de == Some(para) {
        if let (Ok(r), Ok(g)) = (f.quadro.cast::<IWICMetadataBlockReader>(), q.cast::<IWICMetadataBlockWriter>()) { let _ = g.InitializeFromBlockReader(&r); }
    }
    let Ok(g) = q.GetMetadataQueryWriter() else { return };
    let (rd, rp) = (raiz(de), raiz(Some(para)));
    if rp.is_empty() { return; }
    if de != Some(para) && !rd.is_empty() { if let Ok(r) = f.quadro.GetMetadataQueryReader() { for (sub, ns) in CAMPOS { for n in ns {
        let mut v = PROPVARIANT::default();
        let campo = format!("{sub}/{{ushort={n}}}");
        if r.GetMetadataByName(&HSTRING::from(format!("{rd}{campo}")), &mut v).is_ok() {
            let _ = g.SetMetadataByName(&HSTRING::from(format!("{rp}{campo}")), &v);
        }
    } } } }
    // Os pixels já foram gravados na posição certa e com a medida nova.
    let _ = g.SetMetadataByName(&HSTRING::from(format!("{rp}/{{ushort=274}}")), &PROPVARIANT::from(1u16));
    for (n, v) in [(40962, l), (40963, a)] { let _ = g.SetMetadataByName(&HSTRING::from(format!("{rp}/exif/{{ushort={n}}}")), &PROPVARIANT::from(v)); }
    if para == Formato::Jpeg { let _ = g.RemoveMetadataByName(w!("/app1/thumb")); }
} }

/// Copia o JPEG e muda só a marca de posição, sem comprimir de novo. Devolve falso se não der.
fn girar_sem_perda(f: &Aberta, de: &Path, temp: &Path, g: Giro) -> bool {
    std::fs::copy(de, temp).is_ok() && marcar(temp, g).is_ok() || copiar_quadro(f, temp, g).is_ok()
}
fn marcar(temp: &Path, g: Giro) -> Result<()> { unsafe {
    // A cópia herda "somente leitura" do original.
    let _ = SetFileAttributesW(&HSTRING::from(temp), FILE_ATTRIBUTE_NORMAL);
    let w = wic()?;
    let s = w.CreateStream()?;
    s.InitializeFromFilename(&HSTRING::from(temp), GENERIC_READ.0 | GENERIC_WRITE.0)?;
    let d = w.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnLoad)?;
    let e = w.CreateFastMetadataEncoderFromFrameDecode(&d.GetFrame(0)?)?;
    e.GetMetadataQueryWriter()?.SetMetadataByName(w!("/app1/ifd/{ushort=274}"), &PROPVARIANT::from(g.para_exif()))?;
    e.Commit()
} }
/// Sem lugar para a marca, o arquivo precisa ser refeito; o WIC repassa o JPEG sem decodificar quando recebe o quadro original.
fn copiar_quadro(f: &Aberta, temp: &Path, g: Giro) -> Result<()> { unsafe {
    let w = wic()?;
    let s = w.CreateStream()?;
    s.InitializeFromFilename(&HSTRING::from(temp), GENERIC_WRITE.0)?;
    let e = w.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
    e.Initialize(&s, WICBitmapEncoderNoCache)?;
    let mut q = None;
    e.CreateNewFrame(&mut q, std::ptr::null_mut())?;
    let q = q.ok_or(E_POINTER)?;
    q.Initialize(None)?;
    q.SetSize(f.crua.0, f.crua.1)?;
    let mut formato = f.quadro.GetPixelFormat()?;
    q.SetPixelFormat(&mut formato)?;
    if let (Ok(r), Ok(g)) = (f.quadro.cast::<IWICMetadataBlockReader>(), q.cast::<IWICMetadataBlockWriter>()) { g.InitializeFromBlockReader(&r)?; }
    q.GetMetadataQueryWriter()?.SetMetadataByName(w!("/app1/ifd/{ushort=274}"), &PROPVARIANT::from(g.para_exif()))?;
    q.WriteSource(&f.quadro, std::ptr::null())?;
    q.Commit()?;
    e.Commit()
} }

/// Um nome livre na pasta: "Foto.jpg", "Foto (2).jpg", "Foto (3).jpg"…
pub fn nome_livre(pasta: &Path, base: &str, ext: &str) -> String {
    (1..10_000).map(
        |n| if n == 1 { format!("{base}.{ext}") } else { format!("{base} ({n}).{ext}") }
    ).find(|n| !pasta.join(n).exists()).unwrap_or_else(|| format!("{base}.{ext}"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{edicao::Corte, info, ler::testes::{cor, gravar as amostra, quadrantes, texto, Pasta}};
    fn pedido(de: &Path, para: PathBuf, edicao: Edicao, formato: Formato) -> Pedido {
        Pedido { origem: Origem::Arquivo(de.into(), None), edicao, destino: para, formato, qualidade: 95, por_cima: None }
    }
    fn ler(p: &Path) -> Pixels { abrir(p, None).unwrap().para_tela(None, &nunca).unwrap().px }
    fn ruido(l: u32, a: u32) -> Pixels {
        let mut s = 7u32;
        Pixels {
            l, a,
            dados: (0..l * a).flat_map(|_| {
                s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
                [(s >> 16) as u8, (s >> 20) as u8, (s >> 24) as u8, 255]
            }).collect()
        }
    }
    fn girada() -> Edicao { let mut e = Edicao::default(); e.girar(Giro { quartos: 1, espelho: false }); e }
    fn limpa(d: &Pasta) { assert!(!std::fs::read_dir(&d.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp"))); }

    #[test]
    fn copia_exata_nos_formatos_sem_perda() {
        let d = Pasta::nova("gravar1"); let o = d.0.join("o.png"); amostra(&o, &GUID_ContainerFormatPng, &[quadrantes(21, 13)], &[]);
        let e = Edicao { corte: Some(Corte::de_lados(-8.5, -4.5, 5.5, 3.5)), saturacao: -0.4, ..girada() };
        let esperado = crate::edicao::aplicar(&quadrantes(21, 13), &e, (21, 13), false);
        for f in [Formato::Png, Formato::Tiff, Formato::Bmp] {
            let p = d.0.join(format!("c.{}", f.extensao()));
            let r = gravar(&pedido(&o, p.clone(), e, f)).unwrap();
            assert_eq!((r.nome.as_str(), ler(&p)), (p.file_name().unwrap().to_str().unwrap(), esperado.clone()));
        }
        // Sem confirmação não passa por cima de ninguém.
        assert_eq!(gravar(&pedido(&o, d.0.join("c.png"), e, Formato::Png)).err().unwrap(), "Já existe um arquivo com este nome."); limpa(&d);
    }
    #[test]
    fn por_cima_guarda_metadados_e_recusa_se_mudou() {
        let d = Pasta::nova("gravar2"); let o = d.0.join("o.jpg");
        amostra(&o, &GUID_ContainerFormatJpeg, &[quadrantes(64, 48)], &[
            ("/app1/ifd/{ushort=274}", PROPVARIANT::from(6u16)), ("/app1/ifd/{ushort=272}", texto("X-T5")),
            ("/app1/ifd/exif/{ushort=34855}", PROPVARIANT::from(400u16))
        ]);
        let antes = Foto::de(&o).unwrap(); let e = Edicao { corte: Some(Corte::de_lados(-20.0, -30.0, 20.0, 10.0)), ..Default::default() };
        assert!(gravar(&Pedido { por_cima: Some(antes.mudou + 1), ..pedido(&o, o.clone(), e, Formato::Jpeg) }).is_err());
        assert_eq!(Foto::de(&o).unwrap(), antes);
        let r = gravar(&Pedido { por_cima: Some(antes.mudou), ..pedido(&o, o.clone(), e, Formato::Jpeg) }).unwrap(); assert_eq!(r.criou, antes.criou);
        let f = abrir(&o, None).unwrap();
        let i = info::ler(&f);
        assert_eq!((f.medida, f.giro.nenhum(), i.camera.as_deref(), i.iso), ((40, 40), true, Some("X-T5"), Some(400)));
        let px = ler(&o);
        let esperado = crate::edicao::aplicar(&Giro::de_exif(6).aplicar(&quadrantes(64, 48)), &e, (48, 64), false);
        for (x, y) in [(4, 4), (35, 4), (4, 36), (35, 36)] {
            let (a, b) = (cor(&px, x, y), cor(&esperado, x, y));
            assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 14), "{x},{y} {a:?} {b:?}");
        }
        limpa(&d);
    }
    #[test]
    fn girar_jpeg_nao_perde_qualidade() {
        let d = Pasta::nova("gravar3"); let px = ruido(80, 56);
        for (n, meta) in [("com.jpg", vec![("/app1/ifd/{ushort=274}", PROPVARIANT::from(1u16))]), ("sem.jpg", vec![])] {
            let o = d.0.join(n); amostra(&o, &GUID_ContainerFormatJpeg, &[px.clone()], &meta); let antes = ler(&o); let foto = Foto::de(&o).unwrap();
            gravar(&Pedido { por_cima: Some(foto.mudou), ..pedido(&o, o.clone(), girada(), Formato::Jpeg) }).unwrap();
            assert_eq!(ler(&o), girada().giro.aplicar(&antes), "{n}");
        }
        limpa(&d);
    }
    #[test]
    fn metadados_mudam_de_formato_junto() {
        let d = Pasta::nova("gravar4");
        let o = d.0.join("o.jpg");
        amostra(&o, &GUID_ContainerFormatJpeg, &[quadrantes(32, 32)], &[
            ("/app1/ifd/{ushort=272}", texto("X-T5")), ("/app1/ifd/exif/{ushort=34855}", PROPVARIANT::from(800u16)),
            ("/app1/ifd/{ushort=274}", PROPVARIANT::from(3u16))
        ]);
        let t = d.0.join("t.tif");
        gravar(&pedido(&o, t.clone(), Edicao::default(), Formato::Tiff)).unwrap();
        let f = abrir(&t, None).unwrap();
        let i = info::ler(&f);
        assert_eq!((i.camera.as_deref(), i.iso, f.giro.nenhum()), (Some("X-T5"), Some(800), true));
        let j = d.0.join("j.jpg");
        gravar(&pedido(&t, j.clone(), Edicao::default(), Formato::Jpeg)).unwrap();
        assert_eq!(info::ler(&abrir(&j, None).unwrap()).iso, Some(800));
    }
    #[test]
    fn transparencia_vira_branco_no_jpeg_e_fica_no_png() {
        let d = Pasta::nova("gravar5");
        let mut px = quadrantes(32, 32);
        for c in px.dados.chunks_exact_mut(4) { c[3] = 0; }
        px.dados[3] = 128;
        let o = d.0.join("o.png");
        amostra(&o, &GUID_ContainerFormatPng, &[px.clone()], &[]);
        let j = d.0.join("j.jpg");
        gravar(&pedido(&o, j.clone(), Edicao::default(), Formato::Jpeg)).unwrap();
        assert!(cor(&ler(&j), 20, 20).iter().all(|v| *v > 250));
        let p = d.0.join("p.png");
        gravar(&pedido(&o, p.clone(), Edicao::default(), Formato::Png)).unwrap();
        assert_eq!(cor(&ler(&p), 0, 0), [0, 0, 128, 128]);
        assert_eq!(ler(&p).dados[7], 0);
    }
    #[test]
    fn tamanho_novo_e_imagem_colada() {
        let d = Pasta::nova("gravar6"); let p = d.0.join("p.png"); let e = Edicao { tamanho: Some((20, 10)), ..Default::default() };
        gravar(&Pedido {
            origem: Origem::Memoria(Arc::new(quadrantes(100, 50))), edicao: e, destino: p.clone(), formato: Formato::Png, qualidade: 90,
            por_cima: None
        }).unwrap();
        let r = ler(&p); assert_eq!((r.l, r.a, cor(&r, 2, 2), cor(&r, 17, 8)), (20, 10, [0, 0, 255, 255], [0, 255, 255, 255]));
        let g = redimensionar(quadrantes(10, 10), (40, 40), false).unwrap(); assert_eq!((g.l, cor(&g, 3, 3)), (40, [0, 0, 255, 255]));
    }
    #[test]
    fn falha_nao_mexe_em_nada() {
        let d = Pasta::nova("gravar7"); let o = d.0.join("o.jpg"); std::fs::write(&o, b"\xFF\xD8\xFFlixo").unwrap(); let f = Foto::de(&o).unwrap();
        assert!(gravar(&Pedido { por_cima: Some(f.mudou), ..pedido(&o, o.clone(), girada(), Formato::Jpeg) }).is_err());
        assert_eq!(std::fs::read(&o).unwrap(), b"\xFF\xD8\xFFlixo");
        limpa(&d);
        assert!(gravar(&pedido(&o, d.0.join("nao existe").join("a.jpg"), Edicao::default(), Formato::Jpeg)).is_err());
    }
    #[test]
    fn nomes_livres() {
        let d = Pasta::nova("gravar8");
        for n in ["Foto.jpg", "Foto (2).jpg", "Foto (3).jpg"] { assert_eq!(nome_livre(&d.0, "Foto", "jpg"), n); std::fs::write(d.0.join(n), "").unwrap(); }
    }
}
