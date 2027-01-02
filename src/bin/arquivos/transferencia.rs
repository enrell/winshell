//! Copiar e colar arquivos no mesmo formato do Explorer: o que você copia aqui cola lá, e o contrário também.
//! `unsafe` aqui: memória global da área de transferência. Depois de entregue, ela pertence ao Windows; a que não
//! foi aceita é liberada aqui.
use super::{
    enderecos::*,
    operacoes::{anotacao, Alvo},
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, DataExchange::*, Memory::*, Ole::*},
        UI::Shell::{Common::ITEMIDLIST, *},
    },
};

/// Nos testes a área de transferência é de mentira: a de verdade é de quem está usando o PC.
pub fn em_teste() -> bool {
    static T: OnceLock<bool> = OnceLock::new();
    *T.get_or_init(|| cfg!(test) || (cfg!(debug_assertions) && std::env::args().any(|a| a == "--roteiro")))
}
thread_local! {
    static FALSA: RefCell<(u32, Vec<PathBuf>, bool)> = const { RefCell::new((1, vec![], false)) };
}
#[cfg(test)]
thread_local! {
    /// O teste quer que a próxima cópia falhe, como quando outro programa segura a área de transferência.
    pub static RECUSA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn efeito_preferido() -> u32 {
    unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) }
}
/// Muda toda vez que alguém copia algo.
pub fn numero() -> u32 {
    if em_teste() {
        FALSA.with(|f| f.borrow().0)
    } else {
        unsafe { GetClipboardSequenceNumber() }
    }
}
pub fn tem_arquivos() -> bool {
    if em_teste() {
        FALSA.with(|f| !f.borrow().1.is_empty())
    } else {
        unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() }
    }
}

/// A lista de caminhos como o Windows a guarda: um cabeçalho e os nomes, cada um com um zero no fim.
pub fn lista_de_soltar(v: &[PathBuf]) -> Vec<u8> {
    let cab = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    // SAFETY: DROPFILES é um cabeçalho simples, sem ponteiros.
    let mut b = unsafe { std::slice::from_raw_parts(&cab as *const _ as *const u8, size_of::<DROPFILES>()) }.to_vec();
    for p in v {
        b.extend(p.to_string_lossy().encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()));
    }
    b.extend([0, 0]);
    b
}
/// Uma cópia na memória que os programas dividem. Quem recebe libera.
pub fn na_memoria(b: &[u8]) -> Result<HGLOBAL> {
    // SAFETY: escreve só no que acabou de reservar, do tamanho certo.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, b.len())?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(h));
            return Err(Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
        let _ = GlobalUnlock(h);
        Ok(h)
    }
}
unsafe fn por(formato: u32, b: &[u8]) -> Result<()> {
    let h = na_memoria(b)?;
    SetClipboardData(formato, Some(HANDLE(h.0))).map(|_| ()).inspect_err(|_| {
        let _ = GlobalFree(Some(h));
    })
}
/// Na Lixeira os arquivos têm outro nome: assim quem cola em outro programa recebe o de antes.
fn novos_nomes(itens: &[Alvo]) -> Option<Vec<u8>> {
    let la = itens.iter().any(|i| anotacao(&i.caminho).is_some());
    la.then(|| itens.iter().flat_map(|i| i.nome.encode_utf16().chain([0])).chain([0]).flat_map(u16::to_le_bytes).collect())
}
/// Copia ou recorta. Itens que só o shell conhece, como fotos de um celular, vão como objeto do próprio Windows.
pub fn copiar(itens: &[Alvo], recortar: bool) -> Result<()> {
    #[cfg(test)]
    if RECUSA.get() {
        return Err(E_ACCESSDENIED.into());
    }
    let v: Vec<PathBuf> = itens.iter().map(|i| i.caminho.clone()).collect();
    if em_teste() {
        FALSA.with(|f| {
            let n = f.borrow().0 + 1;
            *f.borrow_mut() = (n, v, recortar);
        });
        return Ok(());
    }
    unsafe {
        if v.iter().any(|p| !p.is_absolute()) {
            return OleSetClipboard(&dados(itens)?);
        }
        abrir()?;
        let r = (|| {
            EmptyClipboard()?;
            por(CF_HDROP.0 as u32, &lista_de_soltar(&v))?;
            if let Some(n) = novos_nomes(itens) {
                por(RegisterClipboardFormatW(CFSTR_FILENAMEMAPW), &n)?;
            }
            let e = if recortar { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };
            por(efeito_preferido(), &e.0.to_le_bytes())
        })();
        let _ = CloseClipboard();
        r
    }
}
/// Outro programa pode estar com ela aberta por um instante.
unsafe fn abrir() -> Result<()> {
    for _ in 0..8 {
        if OpenClipboard(None).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    OpenClipboard(None)
}
/// O que foi copiado, e se foi recortado.
pub fn ler() -> Option<(Vec<PathBuf>, bool)> {
    if em_teste() {
        return FALSA.with(|f| Some((f.borrow().1.clone(), f.borrow().2)).filter(|x| !x.0.is_empty()));
    }
    unsafe {
        abrir().ok()?;
        let r = (|| {
            let v = caminhos(HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0));
            let mut mover = false;
            if let Ok(h) = GetClipboardData(efeito_preferido()) {
                let h = HGLOBAL(h.0);
                let p = GlobalLock(h) as *const u32;
                if !p.is_null() && GlobalSize(h) >= 4 {
                    mover = *p & DROPEFFECT_MOVE.0 != 0 && *p & DROPEFFECT_COPY.0 == 0;
                }
                let _ = GlobalUnlock(h);
            }
            Some((v, mover)).filter(|x| !x.0.is_empty())
        })();
        let _ = CloseClipboard();
        r
    }
}
/// Depois de colar o que foi recortado, não há o que colar de novo.
pub fn esvaziar() {
    if em_teste() {
        FALSA.with(|f| {
            let n = f.borrow().0 + 1;
            *f.borrow_mut() = (n, vec![], false);
        });
        return;
    }
    unsafe {
        if abrir().is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}
unsafe fn caminhos(h: HDROP) -> Vec<PathBuf> {
    let n = DragQueryFileW(h, u32::MAX, None);
    (0..n)
        .filter_map(|i| {
            let t = DragQueryFileW(h, i, None) as usize;
            let mut b = vec![0u16; t + 1];
            let t = DragQueryFileW(h, i, Some(&mut b)) as usize;
            (t > 0).then(|| PathBuf::from(String::from_utf16_lossy(&b[..t])))
        })
        .collect()
}

/// Objeto de dados do Windows com estes itens: serve para arrastar para fora, compartilhar e abrir com outro programa.
pub fn dados(itens: &[Alvo]) -> Result<IDataObject> {
    let p: Vec<Pidl> = itens.iter().filter_map(|i| super::operacoes::objeto(&i.caminho, i.pidl.as_deref()).and_then(|o| Pidl::de_item(&o)).ok()).collect();
    if p.is_empty() {
        return Err(ERROR_FILE_NOT_FOUND.to_hresult().into());
    }
    let v: Vec<*const ITEMIDLIST> = p.iter().map(|p| p.0 as *const _).collect();
    unsafe { SHCreateShellItemArrayFromIDLists(&v)?.BindToHandler(None, &BHID_DataObject) }
}
/// Os caminhos dentro de algo que está sendo arrastado.
pub fn de_dados(d: &IDataObject) -> Vec<PathBuf> {
    let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let v = caminhos(HDROP(m.u.hGlobal.0));
        ReleaseStgMedium(&mut m);
        v
    }
}
/// Entrega algo que não é um arquivo comum (anexo de e-mail, foto de celular) à pasta, do jeito do Windows. Só volta com tudo no lugar.
pub fn soltar_na_pasta(d: &IDataObject, pasta: &Path, mover: bool) -> Result<()> {
    use windows::Win32::System::SystemServices::MK_LBUTTON;
    unsafe {
        let t: IDropTarget = super::operacoes::objeto(pasta, None)?.BindToHandler(None, &BHID_SFViewObject)?;
        let (ponto, quero) = (POINTL::default(), if mover { DROPEFFECT_MOVE } else { DROPEFFECT_COPY });
        let mut e = quero;
        t.DragEnter(d, MK_LBUTTON, ponto, &mut e)?;
        let mut e = quero;
        t.Drop(d, MK_LBUTTON, ponto, &mut e)
    }
}
/// O que há para colar que não são caminhos comuns.
pub fn objeto_copiado() -> Option<IDataObject> {
    if em_teste() {
        None
    } else {
        unsafe { OleGetClipboard().ok() }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn formato_do_windows() {
        let v = [PathBuf::from(r"C:\ação\a.txt"), PathBuf::from(r"D:\b")];
        let b = lista_de_soltar(&v);
        let h = na_memoria(&b).unwrap();
        // SAFETY: a memória é lida e liberada aqui.
        unsafe {
            assert_eq!(caminhos(HDROP(h.0)), v);
            let _ = GlobalFree(Some(h));
        }
    }
    /// Na Lixeira o arquivo tem outro nome. Quem cola em outro programa também precisa do nome de antes.
    #[test]
    fn o_nome_de_antes_vai_junto() {
        let a = |caminho: &str, nome: &str| Alvo { nome: nome.into(), ..Alvo::so(Path::new(caminho)) };
        let (fora, la) = (a(r"C:\a.txt", "a.txt"), a(r"C:\$Recycle.Bin\S-1\$RX1.txt", "ação.txt"));
        assert_eq!(novos_nomes(&[fora.clone()]), None);
        let letras = |b: Vec<u8>| String::from_utf16(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).unwrap();
        assert_eq!(novos_nomes(&[fora, la]).map(letras).as_deref(), Some("a.txt\0ação.txt\0\0"));
    }
    #[test]
    fn copia_de_mentira_nos_testes() {
        assert!(em_teste());
        let n = numero();
        copiar(&[Alvo::de(Path::new(r"C:\Windows"))], true).unwrap();
        assert!(numero() != n && tem_arquivos());
        assert_eq!(ler(), Some((vec![r"C:\Windows".into()], true)));
        esvaziar();
        assert!(!tem_arquivos() && ler().is_none());
    }
    #[test]
    fn objeto_de_dados_tem_os_caminhos() {
        let _ = unsafe { OleInitialize(None) };
        let d = dados(&[Alvo::de(Path::new(r"C:\Windows\win.ini"))]).unwrap();
        assert_eq!(de_dados(&d)[0].to_string_lossy().to_lowercase(), r"c:\windows\win.ini");
    }
}
