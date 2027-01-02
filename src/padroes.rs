//! Quem abre cada tipo de arquivo dentro do winshell. O Windows só deixa trocar o programa padrão do PC inteiro na tela dele;
//! no que sai do explorador, da barra e do menu Iniciar, a escolha é nossa. Fica em `HKCU\Software\winshell\Padroes`.
//! `unsafe` aqui: a lista de programas do shell e a entrega do arquivo a um deles. Todo texto recebido é copiado e devolvido.
use crate::tela::Preferencias;
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Win32::{System::Com::*, UI::Shell::*, UI::WindowsAndMessaging::SW_SHOWNORMAL},
};

/// Tipos que se escolhem juntos. A primeira extensão representa as outras.
pub struct Grupo {
    pub chave: &'static str,
    pub extensoes: &'static [&'static str],
    /// O nosso programa que abre isso.
    pub nosso: Option<(&'static str, &'static str)>,
    /// Já começa com o nosso.
    pub de_fabrica: bool,
}
const IMAGENS: Option<(&str, &str)> = Some(("winshell-imagens.exe", marca!("Images")));
const PLAYER: Option<(&str, &str)> = Some(("winshell-player.exe", marca!("Player")));
const NOTAS: Option<(&str, &str)> = Some(("winshell-notas.exe", marca!("Notes")));
pub const GRUPOS: [Grupo; 9] = [
    Grupo {
        chave: "foto",
        extensoes: &["jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "ico", "heic", "avif"],
        nosso: IMAGENS,
        de_fabrica: true,
    },
    Grupo { chave: "video", extensoes: &["mp4", "mkv", "mov", "avi", "webm", "m4v", "wmv", "mpg", "mpeg", "3gp"], nosso: PLAYER, de_fabrica: true },
    Grupo { chave: "musica", extensoes: &["mp3", "flac", "m4a", "wav", "ogg", "opus", "aac", "wma"], nosso: PLAYER, de_fabrica: true },
    Grupo { chave: "pdf", extensoes: &["pdf"], nosso: None, de_fabrica: false },
    Grupo { chave: "texto", extensoes: &["txt", "log", "ini", "cfg", "md", "json", "yml", "yaml", "toml"], nosso: NOTAS, de_fabrica: true },
    Grupo {
        chave: "codigo",
        extensoes: &["rs", "py", "ts", "tsx", "jsx", "c", "h", "cpp", "hpp", "cs", "java", "go", "lua", "css", "xml", "sql", "sh"],
        nosso: NOTAS,
        de_fabrica: false,
    },
    Grupo { chave: "documento", extensoes: &["docx", "doc", "odt", "rtf"], nosso: None, de_fabrica: false },
    Grupo { chave: "planilha", extensoes: &["xlsx", "xls", "csv", "ods"], nosso: None, de_fabrica: false },
    Grupo { chave: "pacote", extensoes: &["zip", "7z", "rar", "tar", "gz"], nosso: None, de_fabrica: false },
];
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Escolha {
    /// O que o Windows decidir.
    Windows,
    Nosso,
    Outro(Programa),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programa {
    pub nome: String,
    /// O caminho do programa ou o nome do aplicativo da Loja.
    pub chave: String,
}

pub fn grupo(chave: &str) -> Option<&'static Grupo> {
    GRUPOS.iter().find(|g| g.chave == chave)
}
fn grupo_de(p: &Path) -> Option<&'static Grupo> {
    let e = p.extension()?.to_str()?.to_lowercase();
    GRUPOS.iter().find(|g| g.extensoes.contains(&e.as_str()))
}
fn de_texto(g: &Grupo, t: Option<&str>, antigo_desligado: bool) -> Escolha {
    match t {
        Some("nosso") if g.nosso.is_some() => Escolha::Nosso,
        Some(t) => match t.strip_prefix("app|").and_then(|t| t.split_once('|')) {
            Some((n, c)) if !c.is_empty() => Escolha::Outro(Programa { nome: n.into(), chave: c.into() }),
            _ => Escolha::Windows,
        },
        None if g.de_fabrica && !antigo_desligado => Escolha::Nosso,
        None => Escolha::Windows,
    }
}
pub fn escolha(g: &Grupo) -> Escolha {
    let p = Preferencias::abrir("Padroes");
    let t = p.as_ref().and_then(|p| p.texto(g.chave));
    // A chave única de antes, "fotos e textos no winshell", continua valendo para quem a desligou.
    de_texto(g, t.as_deref(), p.and_then(|p| p.numero("NossosApps")) == Some(0))
}
/// `false`: não ficou gravado.
pub fn escolher(g: &Grupo, e: &Escolha) -> bool {
    let Some(p) = Preferencias::abrir("Padroes") else { return false };
    let t = match e {
        Escolha::Windows => "windows".into(),
        Escolha::Nosso => "nosso".into(),
        Escolha::Outro(a) => format!("app|{}|{}", a.nome.replace(['|', '\n'], " "), a.chave),
    };
    p.gravar_texto(g.chave, &t);
    p.texto(g.chave).as_deref() == Some(&t)
}
/// O caminho do nosso programa, se ele estiver instalado ao lado de quem pergunta.
pub fn nosso(g: &Grupo) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(g.nosso?.0)).filter(|e| e.is_file())
}

fn copiar(p: PWSTR) -> String {
    // SAFETY: texto terminado em zero criado pelo shell, devolvido uma vez.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
fn percorrer<T>(ext: &str, mut f: impl FnMut(&IAssocHandler, Programa) -> Option<T>) -> Option<T> {
    unsafe {
        let l = SHAssocEnumHandlers(&HSTRING::from(format!(".{ext}")), ASSOC_FILTER_RECOMMENDED).ok()?;
        for _ in 0..200 {
            let mut h = [None];
            let mut n = 0;
            if l.Next(&mut h, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let h = h[0].take()?;
            let p = Programa { nome: h.GetUIName().map(copiar).unwrap_or_default(), chave: h.GetName().map(copiar).unwrap_or_default() };
            if p.nome.is_empty() || p.chave.is_empty() {
                continue;
            }
            if let Some(r) = f(&h, p) {
                return Some(r);
            }
        }
        None
    }
}
/// Os programas deste PC que dizem saber abrir o tipo. Precisa de COM.
pub fn programas(g: &Grupo) -> Vec<Programa> {
    let mut v: Vec<Programa> = vec![];
    percorrer(g.extensoes[0], |_, p| {
        if v.len() < 14 && !g.nosso.is_some_and(|n| p.chave.to_lowercase().ends_with(n.0)) && !v.iter().any(|x| x.nome == p.nome) {
            v.push(p);
        }
        None::<()>
    });
    v
}
fn entregar(p: &Path, a: &Programa) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let feito = percorrer(&ext, |h, x| {
        x.chave.eq_ignore_ascii_case(&a.chave).then(|| unsafe {
            SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None)
                .and_then(|i| i.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
                .and_then(|d| h.Invoke(&d))
                .is_ok()
        })
    });
    // Escolhido à mão, ou que não se apresenta para esta extensão: recebe o caminho, como em "Abrir com".
    let exe = Path::new(&a.chave);
    feito == Some(true) || exe.is_absolute() && exe.is_file() && std::process::Command::new(exe).arg(p).spawn().is_ok()
}
/// Abre no programa que você escolheu. `false`: é com o Windows.
pub fn abrir(p: &Path) -> bool {
    let Some(g) = grupo_de(p) else { return false };
    if !p.is_absolute() || !p.is_file() {
        return false;
    }
    match escolha(g) {
        Escolha::Windows => false,
        Escolha::Nosso => nosso(g).is_some_and(|e| std::process::Command::new(e).arg(p).spawn().is_ok()),
        Escolha::Outro(a) => {
            let p = p.to_path_buf();
            // Alguns programas demoram a responder: quem pediu não espera.
            std::thread::spawn(move || unsafe {
                let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                if !entregar(&p, &a) {
                    ShellExecuteW(None, PCWSTR::null(), &HSTRING::from(p.as_path()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                }
                if com {
                    CoUninitialize();
                }
            });
            true
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn cada_tipo_no_seu_grupo() {
        let q = |s: &str| grupo_de(Path::new(s)).map(|g| g.chave);
        assert_eq!(q(r"C:\a\Foto.JPG"), Some("foto"));
        assert_eq!(q(r"C:\a\notas.txt"), Some("texto"));
        assert_eq!(q(r"C:\a\main.rs"), Some("codigo"));
        // O que executa nunca entra: abrir continua sendo com o Windows, com os avisos dele.
        for s in ["x.exe", "x.ps1", "x.bat", "x.cmd", "x.js", "x.vbs", "x.reg", "x.lnk", "jpg", "x.jpg.exe"] {
            assert_eq!(q(&format!(r"C:\a\{s}")), None, "{s}");
        }
        assert!(!abrir(Path::new(r"C:\nao existe 123\x.txt")));
        let mut todas: Vec<_> = GRUPOS.iter().flat_map(|g| g.extensoes).collect();
        let n = todas.len();
        todas.sort();
        todas.dedup();
        assert_eq!(todas.len(), n);
    }
    #[test]
    fn escolhas() {
        let (foto, pdf) = (grupo("foto").unwrap(), grupo("pdf").unwrap());
        assert_eq!(de_texto(foto, None, false), Escolha::Nosso);
        assert_eq!(de_texto(foto, None, true), Escolha::Windows);
        assert_eq!(de_texto(foto, Some("nosso"), true), Escolha::Nosso);
        assert_eq!(de_texto(pdf, Some("nosso"), false), Escolha::Windows);
        assert_eq!(de_texto(pdf, None, false), Escolha::Windows);
        let a = Programa { nome: "Leitor".into(), chave: r"C:\x\l.exe".into() };
        assert_eq!(de_texto(pdf, Some(r"app|Leitor|C:\x\l.exe"), false), Escolha::Outro(a));
        assert_eq!(de_texto(pdf, Some("app|x"), false), Escolha::Windows);
    }
}
