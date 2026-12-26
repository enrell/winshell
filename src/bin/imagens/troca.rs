//! Área de transferência e arrastar para a janela. Só copia ou cola quando a pessoa manda.
//! `unsafe` aqui: memória global do Windows e COM. Cada bloco é conferido pelo tamanho que o próprio Windows informa.
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc}};
use windows::{
    core::*,
    Win32::{
        Foundation::*, Graphics::{Gdi::*, Imaging::*}, System::{Com::*, DataExchange::*, Memory::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::*
    }
};
use winshell::ui::{imagem::wic, Pixels};

use crate::ler::{abrir_memoria, nunca};

pub enum Colado { Arquivos(Vec<PathBuf>), Imagem(Pixels), Nada }

/// A área de transferência fica fechada para todo mundo enquanto isto existir.
struct Aberta;
impl Aberta {
    fn nova(h: HWND) -> Option<Aberta> {
        // Outro programa pode estar usando: tenta por um décimo de segundo.
        for i in 0..5 { if unsafe { OpenClipboard(Some(h)) }.is_ok() { return Some(Aberta); } std::thread::sleep(std::time::Duration::from_millis(10 * i)); }
        None
    }
}
impl Drop for Aberta { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }

fn png() -> u32 { unsafe { RegisterClipboardFormatW(w!("PNG")) } }
/// Copia um bloco de memória global.
fn bloco(h: HGLOBAL) -> Option<Vec<u8>> {
    unsafe {
        let n = GlobalSize(h);
        let p = GlobalLock(h) as *const u8;
        if p.is_null() { return None; }
        let v = std::slice::from_raw_parts(p, n).to_vec();
        let _ = GlobalUnlock(h);
        Some(v)
    }
}
/// Os caminhos dentro de um pacote de arquivos do Explorador.
fn arquivos(h: HDROP) -> Vec<PathBuf> { unsafe {
    use std::os::windows::ffi::OsStringExt;
    (0..DragQueryFileW(h, u32::MAX, None)).filter_map(|i| {
        let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
        let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
        (n > 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&b[..n])))
    }).collect()
} }

pub fn colar(h: HWND) -> Colado { unsafe {
    let Some(_a) = Aberta::nova(h) else { return Colado::Nada };
    if let Ok(d) = GetClipboardData(CF_HDROP.0 as u32) { let v = arquivos(HDROP(d.0)); if !v.is_empty() { return Colado::Arquivos(v); } }
    if let Some(p) = GetClipboardData(png()).ok().and_then(|d| bloco(HGLOBAL(d.0))).and_then(|b| de_png(&b)) { return Colado::Imagem(p); }
    if let Ok(d) = GetClipboardData(CF_BITMAP.0 as u32) { if let Some(p) = de_bitmap(HBITMAP(d.0)) { return Colado::Imagem(p); } }
    Colado::Nada
} }
fn de_png(b: &[u8]) -> Option<Pixels> { abrir_memoria(b, None).ok()?.para_tela(None, &nunca).ok().map(|r| r.px) }
/// Muitos programas deixam a transparência zerada sem querer: aqui ela é ignorada.
fn de_bitmap(b: HBITMAP) -> Option<Pixels> {
    unsafe {
        let f: IWICBitmapSource = wic().ok()?.CreateBitmapFromHBITMAP(b, HPALETTE::default(), WICBitmapIgnoreAlpha).ok()?.cast().ok()?;
        winshell::ui::imagem::ler_fonte(&f, None).ok()
    }
}

/// Uma imagem pronta para ser copiada, nos dois formatos que os programas entendem.
pub struct ParaCopiar { png: Vec<u8>, dib: Vec<u8> }
impl ParaCopiar { pub fn de(p: &Pixels) -> Option<ParaCopiar> { Some(ParaCopiar { png: em_png(p).ok()?, dib: em_dib(p) }) } }

fn em_png(p: &Pixels) -> Result<Vec<u8>> { unsafe {
    let w = wic()?;
    let s = SHCreateMemStream(None).ok_or(E_OUTOFMEMORY)?;
    let e = w.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
    e.Initialize(&s, WICBitmapEncoderNoCache)?;
    let mut q = None;
    e.CreateNewFrame(&mut q, std::ptr::null_mut())?;
    let q = q.ok_or(E_POINTER)?;
    q.Initialize(None)?;
    q.SetSize(p.l, p.a)?;
    let mut f = GUID_WICPixelFormat32bppBGRA;
    q.SetPixelFormat(&mut f)?;
    let b = w.CreateBitmapFromMemory(p.l, p.a, &GUID_WICPixelFormat32bppPBGRA, p.l * 4, &p.dados)?;
    q.WriteSource(&b, std::ptr::null())?;
    q.Commit()?;
    e.Commit()?;
    let mut n = STATSTG::default();
    s.Stat(&mut n, STATFLAG_NONAME)?;
    let mut v = vec![0u8; n.cbSize as usize];
    s.Seek(0, STREAM_SEEK_SET, None)?;
    let mut lidos = 0;
    s.Read(v.as_mut_ptr() as _, v.len() as u32, Some(&mut lidos)).ok()?;
    v.truncate(lidos as usize);
    Ok(v)
} }
/// O formato antigo do Windows: cabeçalho e linhas de baixo para cima, sobre branco porque não tem transparência.
fn em_dib(p: &Pixels) -> Vec<u8> {
    let (l, a) = (p.l as usize, p.a as usize);
    let passo = (l * 3).div_ceil(4) * 4;
    let mut v = Vec::with_capacity(40 + passo * a);
    for n in [40, p.l, p.a, 1 | 24 << 16, 0, (passo * a) as u32, 0, 0, 0, 0] { v.extend(n.to_le_bytes()); }
    for y in (0..a).rev() {
        let de = v.len();
        for c in p.dados[y * l * 4..(y + 1) * l * 4].chunks_exact(4) {
            let b = 255 - c[3];
            v.extend([c[0].saturating_add(b), c[1].saturating_add(b), c[2].saturating_add(b)]);
        }
        v.resize(de + passo, 0);
    }
    v
}
/// O pacote de arquivos que o Explorador entende.
fn pacote(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let mut v = vec![];
    for n in [20u32, 0, 0, 0, 1] { v.extend(n.to_le_bytes()); }
    for c in p.as_os_str().encode_wide().chain([0, 0]) { v.extend(c.to_le_bytes()); }
    v
}

fn por(formato: u32, b: &[u8]) -> Result<()> { unsafe {
    let h = GlobalAlloc(GMEM_MOVEABLE, b.len())?;
    let p = GlobalLock(h) as *mut u8;
    if p.is_null() { let _ = GlobalFree(Some(h)); return Err(E_OUTOFMEMORY.into()); }
    std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
    let _ = GlobalUnlock(h);
    // Se deu certo, a memória passa a ser do Windows; se não, continua nossa.
    SetClipboardData(formato, Some(HANDLE(h.0))).map(drop).inspect_err(|_| { let _ = GlobalFree(Some(h)); })
} }
pub fn copiar_imagem(h: HWND, c: &ParaCopiar) -> bool {
    unsafe {
        let Some(_a) = Aberta::nova(h) else { return false };
        if EmptyClipboard().is_err() { return false; }
        let a = por(png(), &c.png).is_ok();
        por(CF_DIB.0 as u32, &c.dib).is_ok() || a
    }
}
pub fn copiar_arquivo(h: HWND, p: &Path) -> bool { unsafe {
    let Some(_a) = Aberta::nova(h) else { return false };
    if EmptyClipboard().is_err() { return false; }
    // 1 é "copiar": colar no Explorador não move o original.
    let _ = por(RegisterClipboardFormatW(w!("Preferred DropEffect")), &1u32.to_le_bytes());
    por(CF_HDROP.0 as u32, &pacote(p)).is_ok()
} }

/// Recebe arquivos arrastados para a janela.
#[implement(IDropTarget)]
struct Alvo { em_cima: Arc<AtomicBool>, soltou: Box<dyn Fn(Vec<PathBuf>) + Send + Sync>, mudou: Box<dyn Fn() + Send + Sync>, serve: AtomicBool }
fn formato() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
impl Alvo {
    fn marcar(&self, sim: bool) { if self.em_cima.swap(sim, Relaxed) != sim { (self.mudou)(); } }
    /// Escreve a resposta ao programa de onde vem o arraste.
    fn responder(&self, e: *mut DROPEFFECT, sim: bool) { if !e.is_null() { unsafe { *e = if sim { *e & DROPEFFECT_COPY } else { DROPEFFECT_NONE }; } } }
}


#[allow(non_snake_case)]
impl IDropTarget_Impl for Alvo_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let sim = d.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&formato()) }.is_ok());
        self.serve.store(sim, Relaxed);
        self.marcar(sim);
        self.responder(e, sim);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> { self.responder(e, self.serve.load(Relaxed)); Ok(()) }
    fn DragLeave(&self) -> Result<()> { self.marcar(false); Ok(()) }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        self.marcar(false);
        let v = d.as_ref().and_then(|d| unsafe { d.GetData(&formato()) }.ok()).map(|mut m| unsafe {
            let v = arquivos(HDROP(m.u.hGlobal.0));
            ReleaseStgMedium(&mut m);
            v
        }).unwrap_or_default();
        self.responder(e, !v.is_empty());
        if !v.is_empty() { (self.soltou)(v); }
        Ok(())
    }
}
fn alvo(em_cima: Arc<AtomicBool>, mudou: impl Fn() + Send + Sync + 'static, soltou: impl Fn(Vec<PathBuf>) + Send + Sync + 'static) -> IDropTarget {
    Alvo { em_cima, soltou: Box::new(soltou), mudou: Box::new(mudou), serve: AtomicBool::new(false) }.into()
}
/// Passa a aceitar arquivos soltos na janela.
pub fn aceitar(h: HWND, em_cima: Arc<AtomicBool>, mudou: impl Fn() + Send + Sync + 'static, soltou: impl Fn(Vec<PathBuf>) + Send + Sync + 'static) {
    unsafe { if h.is_invalid() { return; } let _ = OleInitialize(None); let _ = RegisterDragDrop(h, &alvo(em_cima, mudou, soltou)); }
}
pub fn recusar(h: HWND) { unsafe { if !h.is_invalid() { let _ = RevokeDragDrop(h); } } }

#[cfg(test)]
mod testes {
    use super::*;
    use crate::ler::testes::{cor, quadrantes, Pasta};
    use std::sync::Mutex;
    #[test]
    fn png_e_dib_guardam_a_imagem() {
        let mut p = quadrantes(7, 5); p.dados[..4].copy_from_slice(&[0, 0, 100, 100]);
        let c = ParaCopiar::de(&p).unwrap();
        let v = de_png(&c.png).unwrap();
        assert_eq!((v.l, v.a, cor(&v, 0, 0), cor(&v, 6, 4)), (7, 5, [0, 0, 100, 100], [0, 255, 255, 255]));
        // 7 pixels de 3 bytes arredondam para 24 por linha; a primeira linha guardada é a de baixo.
        assert_eq!(c.dib.len(), 40 + 24 * 5); assert_eq!(&c.dib[40..43], [255, 0, 0]); assert_eq!(&c.dib[40 + 24 * 4..40 + 24 * 4 + 3], [155, 155, 255]);
    }
    #[test]
    fn pacote_de_arquivos_volta_igual() {
        let p = pacote(Path::new(r"C:\Á b\ç.jpg"));
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, p.len()).unwrap();
            std::ptr::copy_nonoverlapping(p.as_ptr(), GlobalLock(h) as *mut u8, p.len());
            let _ = GlobalUnlock(h);
            assert_eq!(arquivos(HDROP(h.0)), [PathBuf::from(r"C:\Á b\ç.jpg")]);
            let _ = GlobalFree(Some(h));
        }
    }
    #[test]
    fn bitmap_sem_transparencia_fica_opaco() {
        unsafe {
            let d = [10u8, 20, 30, 0].repeat(4);
            let b = CreateBitmap(2, 2, 1, 32, Some(d.as_ptr() as _));
            let p = de_bitmap(b).unwrap();
            assert_eq!(cor(&p, 1, 1), [10, 20, 30, 255]);
            let _ = DeleteObject(b.into());
        }
    }
    #[test]
    fn soltar_entrega_os_arquivos() { unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let d = Pasta::nova("soltar"); let f = d.0.join("solta.jpg"); std::fs::write(&f, "x").unwrap();
        // O próprio shell monta o pacote, igual ao de um arraste de verdade.
        let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(f.as_path()), None).unwrap();
        let o: IDataObject = i.BindToHandler(None, &BHID_DataObject).unwrap();
        let em = Arc::new(AtomicBool::new(false));
        let veio = Arc::new(Mutex::new(vec![]));
        let v = veio.clone();
        let t = alvo(em.clone(), || {}, move |a| *v.lock().unwrap() = a);
        let mut e = DROPEFFECT_COPY;
        t.DragEnter(&o, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut e).unwrap();
        assert!(em.load(Relaxed) && e == DROPEFFECT_COPY);
        t.Drop(&o, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut e).unwrap(); assert!(!em.load(Relaxed)); // Pelo mesmo arquivo, e não pelo texto: a pasta temporária pode ter nome curto.
        let inteiro = |p: &std::path::Path| p.canonicalize().unwrap();
        assert_eq!(veio.lock().unwrap().iter().map(|p| inteiro(p)).collect::<Vec<_>>(), [inteiro(&f)]);
    } }
}
