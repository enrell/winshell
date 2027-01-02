//! Imagens: decodificar em qualquer linha de execução, mandar para a placa de vídeo só na da janela.
//! `unsafe` aqui: decodificadores do Windows (WIC) e do shell. Os tamanhos são conferidos antes de reservar memória.
use std::path::Path;
use windows::{core::*, Win32::{Foundation::{GENERIC_READ, HANDLE, SIZE, WINCODEC_ERR_BADIMAGE}, Graphics::{Direct2D::{Common::*, *}, Direct3D11::ID3D11Texture2D, Dxgi::IDXGISurface, Gdi::{DeleteObject, HBITMAP, HPALETTE}, Imaging::*}, System::Com::*, UI::{Shell::*, WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, HCURSOR, HICON, LR_DEFAULTCOLOR}}}};
use super::gpu;
use crate::nomes::largo;

/// Imagem na memória comum: BGRA com a transparência já aplicada. Pode passar de uma linha de execução para outra.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels { pub l: u32, pub a: u32, pub dados: Vec<u8> }
/// Imagem na placa de vídeo. Barata de clonar.
#[derive(Clone)]
pub struct Imagem { pub(super) b: ID2D1Bitmap1, pub l: f32, pub a: f32, pub(super) geracao: u32 }

/// Maior imagem aceita inteira: 16384 de lado é o limite da placa de vídeo.
pub const LADO_MAXIMO: u32 = 16384;

thread_local!(static WIC: std::cell::OnceCell<IWICImagingFactory> = const { std::cell::OnceCell::new() });
/// O decodificador desta linha de execução.
pub fn wic() -> Result<IWICImagingFactory> { WIC.with(|w| { if let Some(w) = w.get() { return Ok(w.clone()); } unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?; let _ = w.set(f.clone()); Ok(f) } }) }

/// Converte para BGRA, reduzindo para caber em `max` se for maior.
pub fn ler_fonte(f: &IWICBitmapSource, max: Option<u32>) -> Result<Pixels> { unsafe {
    let w = wic()?; let (mut l, mut a) = (0, 0); f.GetSize(&mut l, &mut a)?; if l == 0 || a == 0 { return Err(Error::from_hresult(WINCODEC_ERR_BADIMAGE)); }
    let teto = max.unwrap_or(LADO_MAXIMO).min(LADO_MAXIMO); let mut fonte = f.clone();
    if l.max(a) > teto { let e = teto as f64 / l.max(a) as f64; (l, a) = (((l as f64 * e).round() as u32).max(1), ((a as f64 * e).round() as u32).max(1)); let r = w.CreateBitmapScaler()?; r.Initialize(f, l, a, WICBitmapInterpolationModeFant)?; fonte = r.cast()?; }
    let c = w.CreateFormatConverter()?; c.Initialize(&fonte, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut dados = vec![0u8; l as usize * a as usize * 4]; c.CopyPixels(std::ptr::null(), l * 4, &mut dados)?; Ok(Pixels { l, a, dados })
} }
/// Abre um arquivo de imagem já na posição certa (respeita o giro gravado pela câmera).
pub fn abrir_arquivo(p: &Path, max: Option<u32>) -> Result<Pixels> { unsafe {
    let w = wic()?; let q = w.CreateDecoderFromFilename(&largo(p), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?; let giro = orientacao(&q);
    // Reduzir antes de girar custa muito menos que o contrário.
    let px = ler_fonte(&q.cast()?, max)?; if giro <= 1 { return Ok(px); }
    let b = w.CreateBitmapFromMemory(px.l, px.a, &GUID_WICPixelFormat32bppPBGRA, px.l * 4, &px.dados)?; let v = w.CreateBitmapFlipRotator()?;
    v.Initialize(&b, match giro { 2 => WICBitmapTransformFlipHorizontal, 3 => WICBitmapTransformRotate180, 4 => WICBitmapTransformFlipVertical, 5 => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0), 6 => WICBitmapTransformRotate90, 7 => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0), _ => WICBitmapTransformRotate270 })?;
    ler_fonte(&v.cast()?, None)
} }
/// Marca EXIF de orientação, de 1 a 8. 1 é "como está".
pub fn orientacao(q: &IWICBitmapFrameDecode) -> u16 { unsafe {
    let Ok(m) = q.GetMetadataQueryReader() else { return 1 };
    for n in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}"), w!("System.Photo.Orientation")] { let mut v = Default::default(); if m.GetMetadataByName(n, &mut v).is_ok() { if let Ok(o) = u16::try_from(&v) { if (1..=8).contains(&o) { return o; } } } } 1
} }
/// Miniatura ou ícone que o Windows mostraria para o caminho. Chame fora da linha da janela: pode demorar.
pub fn miniatura(p: &Path, lado: u32, so_icone: bool) -> Result<Pixels> { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(p), None)?;
    let b = i.GetImage(SIZE { cx: lado as i32, cy: lado as i32 }, if so_icone { SIIGBF_ICONONLY } else { SIIGBF_RESIZETOFIT })?; let r = de_hbitmap(b); let _ = DeleteObject(b.into()); r
} }
/// Só a miniatura de verdade, como a capa de um disco; erro quando só haveria o ícone. Chame fora da linha da janela.
pub fn capa(p: &Path, lado: u32) -> Result<Pixels> { unsafe {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(p), None)?;
    let b = i.GetImage(SIZE { cx: lado as i32, cy: lado as i32 }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)?; let r = de_hbitmap(b); let _ = DeleteObject(b.into()); r
} }
/// Copia um bitmap do Windows. Quem chamou continua dono dele.
pub fn de_hbitmap(b: HBITMAP) -> Result<Pixels> {
    let mut p: Pixels = unsafe { ler_fonte(&wic()?.CreateBitmapFromHBITMAP(b, HPALETTE::default(), WICBitmapUsePremultipliedAlpha)?.cast()?, None) }?;
    // Muitos programas entregam 32 bits sem preencher a transparência: tudo invisível quer dizer tudo opaco.
    if p.dados.chunks_exact(4).all(|c| c[3] == 0) { p.dados.chunks_exact_mut(4).for_each(|c| c[3] = 255); } aplicar_transparencia(&mut p); Ok(p)
}
/// Os ícones do Windows vêm com a cor pura; as miniaturas, já com a transparência aplicada, e nelas a cor nunca passa dela. Sem isto a beirada suave
/// de um ícone sairia com a cor cheia, serrilhada. A folga é o arredondamento de quem já aplicou.
fn aplicar_transparencia(p: &mut Pixels) {
    if !p.dados.chunks_exact(4).any(|c| c[0].max(c[1]).max(c[2]) > c[3].saturating_add(2)) { return; }
    for c in p.dados.chunks_exact_mut(4) { let t = c[3] as u32; for x in &mut c[..3] { *x = ((*x as u32 * t + 127) / 255) as u8; } }
}
/// Copia um ícone do Windows. Com `destruir`, libera o original.
pub fn de_hicon(i: HICON, destruir: bool) -> Result<Pixels> { unsafe { let r = wic().and_then(|w| w.CreateBitmapFromHICON(i)).and_then(|b| b.cast()).and_then(|b| ler_fonte(&b, None)); if destruir { let _ = DestroyIcon(i); } r } }

/// Lê de volta o que foi desenhado em uma área de memória.
pub(super) fn ler_de_volta(alvo: &ID2D1Bitmap1, copia: &ID2D1Bitmap1) -> Result<Pixels> { unsafe {
    copia.CopyFromBitmap(None, alvo, None)?; let m = copia.Map(D2D1_MAP_OPTIONS_READ)?; let t = copia.GetPixelSize(); let mut dados = Vec::with_capacity((t.width * t.height * 4) as usize);
    // Cada linha da placa pode ter uma sobra no fim; o bitmap mapeado tem `pitch` bytes por linha.
    for y in 0..t.height { dados.extend_from_slice(std::slice::from_raw_parts(m.bits.add((y * m.pitch) as usize), t.width as usize * 4)); } copia.Unmap()?; Ok(Pixels { l: t.width, a: t.height, dados })
} }
/// Uma textura feita por outra placa do mesmo adaptador, sem copiar: o que ela desenhar lá aparece aqui. Só na linha da janela.
pub fn de_outra_placa(h: HANDLE) -> Result<Imagem> { unsafe {
    let g = gpu::atual()?; let mut t: Option<ID3D11Texture2D> = None; g.d3d.OpenSharedResource(h, &mut t)?; let s: IDXGISurface = t.ok_or_else(Error::from_thread)?.cast()?;
    let b = g.ctx.CreateBitmapFromDxgiSurface(&s, Some(&D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { alphaMode: D2D1_ALPHA_MODE_IGNORE, ..gpu::FORMATO }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_NONE, colorContext: std::mem::ManuallyDrop::new(None) }))?;
    let t = b.GetPixelSize(); Ok(Imagem { b, l: t.width as f32, a: t.height as f32, geracao: g.geracao })
} }
/// Desenha em uma imagem na memória, em pixels de verdade. Só na linha da janela.
pub fn pintar(l: u32, a: u32, f: impl FnOnce(&super::Desenho)) -> Result<Pixels> {
    let (alvo, copia) = super::janela::memoria(l, a, 96.0)?; let d = super::janela::desenhista()?; d.comecar(&alvo, 96.0, false); f(&d); d.terminar()?; ler_de_volta(&alvo, &copia)
}
/// O ícone de um programa: desenho sobre uma peça colorida de cantos redondos.
pub fn marca(desenho: &str, cor: super::base::Cor, lado: u32) -> Result<Pixels> { marca_de(&[(desenho, cor.tinta())], cor, lado) }
/// O mesmo com uma cor em cada parte do desenho.
pub fn marca_de(partes: &[(&str, super::base::Cor)], fundo: super::base::Cor, lado: u32) -> Result<Pixels> {
    let (alvo, copia) = super::janela::memoria(lado, lado, 96.0)?; let d = super::janela::desenhista()?; d.comecar(&alvo, 96.0, false); let r = super::base::ret(0.0, 0.0, lado as f32, lado as f32);
    d.caixa(r, lado as f32 * 0.24, fundo); for (desenho, cor) in partes { d.icone_em(desenho, r, lado as f32 * 0.74, *cor, if lado < 24 { 2.8 } else { 2.3 }, 1.0); } d.terminar()?; ler_de_volta(&alvo, &copia)
}

impl Pixels {
    /// Ícone do Windows com estes pixels. Quem chama é o dono: libere com `DestroyIcon` se não for para a vida toda.
    pub fn para_hicon(&self) -> Result<HICON> { unsafe { CreateIconFromResourceEx(&self.recurso(vec![]), true, 0x0003_0000, self.l as i32, self.a as i32, LR_DEFAULTCOLOR) } }
    /// Ponteiro do mouse com estes pixels, que clica no ponto dado. Quem chama é o dono.
    pub fn para_cursor(&self, x: u32, y: u32) -> Result<HCURSOR> {
        let v = self.recurso([x as u16, y as u16].iter().flat_map(|n| n.to_le_bytes()).collect()); Ok(HCURSOR(unsafe { CreateIconFromResourceEx(&v, false, 0x0003_0000, self.l as i32, self.a as i32, LR_DEFAULTCOLOR) }?.0))
    }
    /// A imagem do jeito que os ícones e os ponteiros são guardados, depois do que já está em `v`.
    fn recurso(&self, mut v: Vec<u8>) -> Vec<u8> {
        let (l, a) = (self.l as usize, self.a as usize); v.reserve(40 + l * a * 4 + a * l.div_ceil(32) * 4); for n in [40u32, self.l, self.a * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { v.extend(n.to_le_bytes()); }
        // Ícones guardam as linhas de baixo para cima e a cor sem a transparência aplicada.
        for y in (0..a).rev() { for p in self.dados[y * l * 4..(y + 1) * l * 4].chunks_exact(4) { let t = p[3] as u32; let c = |x: u8| if t == 0 { 0 } else { (x as u32 * 255 / t).min(255) as u8 }; v.extend([c(p[0]), c(p[1]), c(p[2]), p[3]]); } } v.resize(v.len() + a * l.div_ceil(32) * 4, 0); v
    }
    /// Uma parte, já dentro dos limites.
    pub fn parte(&self, x: u32, y: u32, l: u32, a: u32) -> Pixels {
        let (x, y) = (x.min(self.l), y.min(self.a)); let (l, a) = (l.min(self.l - x), a.min(self.a - y)); let n = |x: u32| x as usize * 4;
        Pixels { l, a, dados: (y..y + a).flat_map(|y| { let i = y as usize * n(self.l) + n(x); &self.dados[i..i + n(l)] }).copied().collect() }
    }
    /// A mesma imagem em blocos de uma cor só. O que havia dentro de cada bloco se perde.
    pub fn em_blocos(&self, lado: u32) -> Pixels {
        let (l, a, lado) = (self.l as usize, self.a as usize, lado.max(1) as usize); let mut v = Pixels { l: self.l, a: self.a, dados: vec![0; self.dados.len()] };
        for by in (0..a).step_by(lado) { for bx in (0..l).step_by(lado) {
            let (fx, fy) = ((bx + lado).min(l), (by + lado).min(a)); let mut s = [0u32; 4]; for y in by..fy { for p in self.dados[(y * l + bx) * 4..(y * l + fx) * 4].chunks_exact(4) { for (s, c) in s.iter_mut().zip(p) { *s += *c as u32; } } }
            let n = ((fx - bx) * (fy - by)) as u32; let c = s.map(|s| (s / n) as u8); for y in by..fy { for p in v.dados[(y * l + bx) * 4..(y * l + fx) * 4].chunks_exact_mut(4) { p.copy_from_slice(&c); } }
        } } v
    }
    /// Manda para a placa de vídeo. Só na linha da janela.
    pub fn para_tela(&self) -> Result<Imagem> {
        if self.l == 0 || self.a == 0 || self.dados.len() < self.l as usize * self.a as usize * 4 { return Err(Error::from_hresult(WINCODEC_ERR_BADIMAGE)); }
        let g = gpu::atual()?; let b = unsafe { g.ctx.CreateBitmap(D2D_SIZE_U { width: self.l, height: self.a }, Some(self.dados.as_ptr() as _), self.l * 4, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: gpu::FORMATO, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_NONE, colorContext: std::mem::ManuallyDrop::new(None) })? };
        Ok(Imagem { b, l: self.l as f32, a: self.a as f32, geracao: g.geracao })
    }
    /// Grava em PNG.
    pub fn gravar_png(&self, p: &Path) -> Result<()> { unsafe {
        let w = wic()?; let s = w.CreateStream()?; s.InitializeFromFilename(&largo(p), 0x40000000)?; let e = w.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?; e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut q = None; e.CreateNewFrame(&mut q, std::ptr::null_mut())?; let q = q.ok_or_else(Error::from_thread)?; q.Initialize(None)?; q.SetSize(self.l, self.a)?; let mut f = GUID_WICPixelFormat32bppBGRA; q.SetPixelFormat(&mut f)?;
        let b = w.CreateBitmapFromMemory(self.l, self.a, &GUID_WICPixelFormat32bppPBGRA, self.l * 4, &self.dados)?; q.WriteSource(&b, std::ptr::null())?; q.Commit()?; e.Commit()
    } }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn beirada_dos_icones() {
        let mut p = Pixels { l: 3, a: 1, dados: vec![200, 100, 0, 128, 255, 255, 255, 255, 90, 90, 90, 0] }; aplicar_transparencia(&mut p); assert_eq!(p.dados, [100, 50, 0, 128, 255, 255, 255, 255, 0, 0, 0, 0]);
        // Já aplicada: fica como está, mesmo com o arredondamento de outro programa.
        let v = vec![129, 60, 0, 128, 0, 0, 0, 0]; let mut p = Pixels { l: 2, a: 1, dados: v.clone() }; aplicar_transparencia(&mut p); assert_eq!(p.dados, v);
    }
    #[test] fn parte_e_blocos() {
        let p = Pixels { l: 4, a: 2, dados: (0..8u8).flat_map(|i| [i * 10, 0, 0, 255]).collect() };
        let q = p.parte(2, 1, 9, 9); assert_eq!((q.l, q.a, q.dados[0], q.dados[4]), (2, 1, 60, 70));
        let b = p.em_blocos(2); assert_eq!((b.dados[0], b.dados[4], b.dados[8], b.dados[7]), (25, 25, 45, 255));
        let g = pintar(8, 4, |d| d.ret(super::super::ret(0.0, 0.0, 4.0, 4.0), super::super::BRANCO)).unwrap(); assert_eq!((g.l, g.a, g.dados[0], g.dados[7 * 4 + 3]), (8, 4, 255, 0));
    }
    #[test] fn grava_le_e_reduz() {
        let d = std::env::temp_dir().join(format!("winshell-img-{}.png", std::process::id())); let px = Pixels { l: 64, a: 32, dados: [31u8, 210, 255, 255].repeat(64 * 32) }; px.gravar_png(&d).unwrap();
        assert_eq!(abrir_arquivo(&d, None).unwrap(), px); let m = abrir_arquivo(&d, Some(16)).unwrap(); assert_eq!((m.l, m.a), (16, 8)); std::fs::write(&d, b"nao sou imagem").unwrap(); assert!(abrir_arquivo(&d, None).is_err()); std::fs::remove_file(d).unwrap();
        assert!(Pixels { l: 9, a: 9, dados: vec![0; 4] }.para_tela().is_err());
    }
}
