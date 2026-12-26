//! Arquivos abertos há pouco: os da conta, para o menu, e os de cada programa, para o menu dele. Precisa de COM na linha que chama.
use std::path::Path;
use windows::{
    core::*,
    Win32::{
        System::Com::*,
        UI::Shell::{Common::IObjectArray, *},
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Recente {
    pub nome: String,
    pub caminho: String,
    /// Quando foi aberto, como os arquivos guardam. 0 se não se sabe.
    pub quando: u64,
}

/// Um caminho de rede fora do ar deixaria o menu esperando: só conta o que está neste PC.
fn e_local(c: &str) -> bool {
    let b = c.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}
fn novo(caminho: String, quando: u64) -> Option<Recente> {
    let p = Path::new(&caminho);
    if !e_local(&caminho) || !p.is_file() {
        return None;
    }
    Some(Recente { nome: p.file_name()?.to_string_lossy().into_owned(), quando, caminho })
}
/// O que o programa informou ao Windows como aberto há pouco. `id` é o do aplicativo, o mesmo da pasta de aplicativos.
pub fn do_programa(id: &str, max: usize) -> Vec<Recente> {
    unsafe {
        let Ok(l) = CoCreateInstance::<_, IApplicationDocumentLists>(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER) else { return vec![] };
        if l.SetAppID(&HSTRING::from(id)).is_err() {
            return vec![];
        }
        let Ok(a) = l.GetList::<IObjectArray>(ADLT_RECENT, max as u32 * 2) else { return vec![] };
        (0..a.GetCount().unwrap_or(0))
            .filter_map(|i| {
                let x: IUnknown = a.GetAt(i).ok()?;
                let c = if let Ok(s) = x.cast::<IShellItem>() {
                    let p = s.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                    let t = p.to_string().ok();
                    CoTaskMemFree(Some(p.0 as _));
                    t?
                } else {
                    let s: IShellLinkW = x.cast().ok()?;
                    let mut b = [0u16; 1024];
                    s.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
                    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?])
                };
                novo(c, 0)
            })
            .take(max)
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn so_o_que_esta_neste_pc() {
        assert!(e_local(r"C:\a.txt"));
        for c in [r"\\servidor\a.txt", "C:", "", "http://x", r"::{20D0}"] {
            assert!(!e_local(c), "{c}");
        }
        assert!(novo(r"C:\Windows".into(), 0).is_none());
        assert_eq!(novo(r"C:\Windows\explorer.exe".into(), 7).unwrap().nome, "explorer.exe");
    }
}
