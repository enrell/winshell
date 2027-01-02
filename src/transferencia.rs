//! Põe imagens e arquivos na área de transferência, nos formatos que os outros programas entendem.
//! `unsafe` aqui: memória global do Windows e o codificador de PNG, com tamanhos que nós mesmos calculamos.
use crate::ui::{imagem::wic, Pixels};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Imaging::*,
        System::{Com::*, DataExchange::*, Memory::*, Ole::*},
        UI::Shell::*,
    },
};

/// A área de transferência fica fechada para todo mundo enquanto isto existir.
pub struct Aberta;
impl Aberta {
    pub fn nova(h: HWND) -> Option<Aberta> {
        #[cfg(debug_assertions)] assert!(!ensaio::ligado(), "um teste ia abrir a área de transferência de verdade");
        // Outro programa pode estar usando: tenta por um décimo de segundo.
        for i in 0..5 { if unsafe { OpenClipboard(Some(h)) }.is_ok() { return Some(Aberta); } std::thread::sleep(std::time::Duration::from_millis(10 * i)); }
        None
    }
}
impl Drop for Aberta { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }
pub fn png() -> u32 { unsafe { RegisterClipboardFormatW(w!("PNG")) } }
pub fn por(formato: u32, b: &[u8]) -> Result<()> { unsafe {
    let h = GlobalAlloc(GMEM_MOVEABLE, b.len())?;
    let p = GlobalLock(h) as *mut u8;
    if p.is_null() { let _ = GlobalFree(Some(h)); return Err(E_OUTOFMEMORY.into()); }
    std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
    let _ = GlobalUnlock(h);
    // Se deu certo, a memória passa a ser do Windows; se não, continua nossa.
    SetClipboardData(formato, Some(HANDLE(h.0))).map(drop).inspect_err(|_| { let _ = GlobalFree(Some(h)); })
} }

/// Uma imagem pronta para ser copiada, nos dois formatos que os programas entendem.
pub struct ParaCopiar { pub png: Vec<u8>, pub dib: Vec<u8> }
impl ParaCopiar { pub fn de(p: &Pixels) -> Option<ParaCopiar> { Some(ParaCopiar { png: em_png(p).ok()?, dib: em_dib(p) }) } }

pub fn em_png(p: &Pixels) -> Result<Vec<u8>> { unsafe {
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
pub fn copiar_imagem(h: HWND, c: &ParaCopiar) -> bool {
    #[cfg(debug_assertions)] if let Some(r) = ensaio::copiar(ensaio::Copiado::Imagem) { return r; }
    unsafe {
        let Some(_a) = Aberta::nova(h) else { return false };
        if EmptyClipboard().is_err() { return false; }
        let a = por(png(), &c.png).is_ok();
        por(CF_DIB.0 as u32, &c.dib).is_ok() || a
    }
}

/// Copia um arquivo como o Explorador faz: colar numa conversa manda o arquivo.
pub fn copiar_arquivo(h: HWND, c: &std::path::Path) -> bool {
    #[cfg(debug_assertions)] if let Some(r) = ensaio::copiar(ensaio::Copiado::Arquivo(c.into())) { return r; }
    use std::os::windows::ffi::OsStrExt;
    // O pacote de arquivos do Explorador: um cabeçalho de 20 bytes (onde os nomes começam, em UTF-16) e a lista fechada por dois zeros.
    let mut v = vec![];
    for n in [20u32, 0, 0, 0, 1] { v.extend(n.to_le_bytes()); }
    for c in c.as_os_str().encode_wide().chain([0, 0]) { v.extend(c.to_le_bytes()); }
    unsafe {
        let Some(_a) = Aberta::nova(h) else { return false };
        if EmptyClipboard().is_err() { return false; }
        // 1 é "copiar": colar no Explorador não tira o original do lugar.
        let _ = por(RegisterClipboardFormatW(w!("Preferred DropEffect")), &1u32.to_le_bytes());
        por(CF_HDROP.0 as u32, &v).is_ok()
    }
}

/// Nos testes e nos roteiros a área de transferência é de mentira, uma por linha de execução: a de verdade é de quem usa o PC.
#[cfg(debug_assertions)]
pub mod ensaio {
    use std::cell::RefCell;
    #[derive(Clone, Debug, PartialEq)]
    pub enum Copiado {
        Nada,
        Texto(String),
        Imagem,
        Arquivo(std::path::PathBuf),
    }
    enum Area {
        Solta(Copiado),
        /// Outro programa está com ela e não a solta.
        Presa,
    }
    thread_local!(static AREA: RefCell<Option<Area>> = const { RefCell::new(None) });
    /// Daqui em diante, nesta linha, com este texto copiado.
    pub fn com(t: Option<&str>) {
        AREA.with(|a| *a.borrow_mut() = Some(Area::Solta(t.map_or(Copiado::Nada, |t| Copiado::Texto(t.into())))));
    }
    pub fn presa() {
        AREA.with(|a| *a.borrow_mut() = Some(Area::Presa));
    }
    /// O que foi copiado por último.
    pub fn tem() -> Copiado {
        AREA.with(|a| match a.borrow().as_ref() {
            Some(Area::Solta(c)) => c.clone(),
            _ => Copiado::Nada,
        })
    }
    pub(super) fn ligado() -> bool {
        AREA.with(|a| a.borrow().is_some())
    }
    /// `None`: não é um teste, e vale a de verdade.
    pub(crate) fn copiar(c: Copiado) -> Option<bool> {
        AREA.with(|a| match a.borrow_mut().as_mut()? {
            Area::Solta(x) => {
                *x = c;
                Some(true)
            }
            Area::Presa => Some(false),
        })
    }
    pub(crate) fn texto() -> Option<Option<String>> {
        ligado().then(|| match tem() {
            Copiado::Texto(t) => Some(t),
            _ => None,
        })
    }
}
