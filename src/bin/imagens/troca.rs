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
use winshell::{transferencia::{png, por, Aberta}, ui::{imagem::{wic, LADO_MAXIMO}, Pixels}};
pub use winshell::transferencia::{copiar_imagem, ParaCopiar};

use crate::{cores::{self, Cores}, gravar::redimensionar, ler::{abrir_memoria, nunca, reduzida, transparente}, miolo};

/// O que estava na área de transferência, ainda como veio: decodificar fica para depois de soltá-la.
pub enum Cru { Arquivos(Vec<PathBuf>), Png(Vec<u8>), Imagem(Pixels), Nada }
pub enum Colado { Arquivos(Vec<PathBuf>), Imagem(Box<Nova>), Nada }
/// Uma imagem que veio de outro programa, com tudo o que a janela precisa dela já calculado.
pub struct Nova { pub cheia: Arc<Pixels>, /// A mesma, ou uma redução quando um lado passa do que a placa de vídeo aceita.
    pub tela: Arc<Pixels>, pub alfa: bool, pub cores: Cores, /// Onde guardar uma cópia, se a pessoa não escolher outro lugar.
    pub pasta: Option<PathBuf> }
impl Nova {
    fn de(px: Pixels, pasta: Option<PathBuf>) -> Option<Nova> {
        let (m, cheia) = ((px.l, px.a), Arc::new(px));
        let tela = if m.0.max(m.1) <= LADO_MAXIMO { cheia.clone() } else { Arc::new(redimensionar((*cheia).clone(), reduzida(m, LADO_MAXIMO), true).ok()?) };
        Some(Nova { alfa: transparente(&tela), cores: cores::tirar(&tela), cheia, tela, pasta })
    }
}
impl Cru {
    /// Pode demorar com uma imagem grande: chame fora da linha da janela. `pasta` é onde uma cópia dela seria guardada.
    pub fn abrir(self, pasta: Option<PathBuf>) -> Colado {
        let px = match self { Cru::Arquivos(v) => return Colado::Arquivos(v), Cru::Png(b) => de_png(&b), Cru::Imagem(p) => Some(p), Cru::Nada => None };
        px.and_then(|p| Nova::de(p, pasta)).map_or(Colado::Nada, |n| Colado::Imagem(Box::new(n)))
    }
}
/// A pasta Imagens da pessoa, onde quer que o OneDrive ou ela a tenham posto.
pub fn pasta_de_imagens() -> Option<PathBuf> { winshell::sistema::pasta(&FOLDERID_Pictures).map(PathBuf::from) }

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

pub fn colar(h: HWND) -> Cru { unsafe {
    let Some(_a) = Aberta::nova(h) else { return Cru::Nada };
    if let Ok(d) = GetClipboardData(CF_HDROP.0 as u32) { let v = arquivos(HDROP(d.0)); if !v.is_empty() { return Cru::Arquivos(v); } }
    // Um PNG pela metade não serve: o bitmap que costuma vir junto, sim.
    let inteiro = |b: &Vec<u8>| b.starts_with(b"\x89PNG") && miolo::inteiro(b);
    if let Some(b) = GetClipboardData(png()).ok().and_then(|d| bloco(HGLOBAL(d.0))).filter(inteiro) { return Cru::Png(b); }
    if let Ok(d) = GetClipboardData(CF_BITMAP.0 as u32) { if let Some(p) = de_bitmap(HBITMAP(d.0)) { return Cru::Imagem(p); } }
    Cru::Nada
} }
fn de_png(b: &[u8]) -> Option<Pixels> { abrir_memoria(b, None).ok()?.para_tela(None, &nunca).ok().map(|r| r.px) }
/// Muitos programas deixam a transparência zerada sem querer: aqui ela é ignorada.
fn de_bitmap(b: HBITMAP) -> Option<Pixels> {
    unsafe {
        let f: IWICBitmapSource = wic().ok()?.CreateBitmapFromHBITMAP(b, HPALETTE::default(), WICBitmapIgnoreAlpha).ok()?.cast().ok()?;
        winshell::ui::imagem::ler_fonte(&f, None).ok()
    }
}

/// O pacote de arquivos que o Explorador entende.
fn pacote(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let mut v = vec![];
    for n in [20u32, 0, 0, 0, 1] { v.extend(n.to_le_bytes()); }
    for c in p.as_os_str().encode_wide().chain([0, 0]) { v.extend(c.to_le_bytes()); }
    v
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
