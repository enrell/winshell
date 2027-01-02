//! O que abre cada tipo comum. Só leitura: trocar por código é bloqueado de propósito pelo Windows.
//! `unsafe` aqui: `AssocQueryStringW` escreve em um espaço cujo tamanho é informado.
use crate::nucleo::{servir, Acao, Canal, Novidade, Servico};
use std::sync::mpsc::Receiver;
use windows::{core::*, Win32::UI::Shell::*};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tipo {
    pub chave: &'static str,
    pub nome: &'static str,
    pub abre: &'static str,
    /// Quem abre; vazio se ninguém foi escolhido.
    pub app: String,
    /// O que o Windows usa para achar o ícone: o programa ou o aplicativo da Loja.
    pub figura: String,
    /// Quem abre dentro do winshell. `None`: este tipo é sempre do Windows.
    pub aqui: Option<winshell::padroes::Escolha>,
    /// O caminho do programa do winshell que abre este tipo; vazio se não há ou não está instalado.
    pub nosso: String,
    pub programas: Vec<winshell::padroes::Programa>,
    /// Extensões do mesmo tipo que abrem em outro programa.
    pub outros: Vec<(String, String)>,
}
/// chave, nome, o que abre, extensões ou protocolos: o primeiro representa o tipo.
const TIPOS: [(&str, &str, &str, &[&str]); 11] = [
    ("site", marca!("Websites"), marca!("Internet links and pages"), &["http", "https", ".html"]),
    ("email", marca!("Email"), marca!("Email links"), &["mailto"]),
    ("foto", marca!("Photos"), marca!("JPG, PNG, WebP and GIF"), &[".jpg", ".png", ".webp", ".gif"]),
    ("video", marca!("Videos"), marca!("MP4, MKV and MOV"), &[".mp4", ".mkv", ".mov"]),
    ("musica", marca!("Music"), marca!("MP3, FLAC and M4A"), &[".mp3", ".flac", ".m4a"]),
    ("pdf", "PDF", marca!("PDF documents"), &[".pdf"]),
    ("texto", marca!("Text"), marca!("TXT, MD, JSON and LOG"), &[".txt", ".md", ".json", ".log"]),
    ("codigo", marca!("Code"), marca!("RS, PY, TS, C and others"), &[".rs", ".py", ".ts", ".c"]),
    ("documento", marca!("Documents"), "DOCX", &[".docx"]),
    ("planilha", marca!("Spreadsheets"), marca!("XLSX and CSV"), &[".xlsx", ".csv"]),
    ("pacote", marca!("Archives"), marca!("ZIP, 7Z and RAR"), &[".zip", ".7z", ".rar"]),
];
fn perguntar(tipo: &str, o_que: ASSOCSTR) -> String {
    unsafe {
        let f = if tipo.starts_with('.') { ASSOCF_NONE } else { ASSOCF_IS_PROTOCOL };
        let mut b = vec![0u16; 1024];
        let mut n = b.len() as u32;
        let r = AssocQueryStringW(f | ASSOCF_NOTRUNCATE | ASSOCF_REMAPRUNDLL, o_que, &HSTRING::from(tipo), None, Some(PWSTR(b.as_mut_ptr())), &mut n);
        if r.is_err() {
            String::new()
        } else {
            String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[]))
        }
    }
}
/// Sem escolha feita, o Windows responde com a janelinha "Escolher um aplicativo".
fn escolhido(tipo: &str) -> Option<(String, String)> {
    let exe = perguntar(tipo, ASSOCSTR_EXECUTABLE);
    let n = perguntar(tipo, ASSOCSTR_FRIENDLYAPPNAME);
    if n.is_empty() || exe.to_lowercase().ends_with("openwith.exe") {
        return None;
    }
    let id = perguntar(tipo, ASSOCSTR_APPID);
    Some((
        n,
        if exe.is_empty() || id.contains('!') {
            if id.is_empty() {
                String::new()
            } else {
                format!(r"shell:AppsFolder\{id}")
            }
        } else {
            exe
        },
    ))
}
fn montar(p: &mut dyn FnMut(&str) -> Option<(String, String)>) -> Vec<Tipo> {
    TIPOS
        .iter()
        .map(|(chave, nome, abre, l)| {
            let r: Vec<_> = l.iter().map(|t| p(t)).collect();
            let (app, figura) = r[0].clone().unwrap_or_default();
            let outros = l
                .iter()
                .zip(&r)
                .skip(1)
                .filter_map(|(t, r)| {
                    let n = r.as_ref()?.0.clone();
                    (n != app).then(|| (t.trim_start_matches('.').to_uppercase(), n))
                })
                .collect();
            Tipo { chave, nome: t!(*nome), abre: t!(*abre), app, figura, outros, ..Default::default() }
        })
        .collect()
}
/// Procura no disco: por isso vem pronto para a tela, e não a cada quadro.
pub fn nosso(chave: &str) -> String {
    winshell::padroes::grupo(chave).and_then(winshell::padroes::nosso).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
}
pub struct Real;
impl Servico for Real {
    type Pedido = Pedido;
    fn atender(&mut self, _: Pedido) -> std::result::Result<Option<(String, Option<Acao>)>, String> {
        Ok(None)
    }
    fn estado(&mut self) -> Option<Novidade> {
        let mut v = montar(&mut escolhido);
        for t in &mut v {
            if let Some(g) = winshell::padroes::grupo(t.chave) {
                (t.aqui, t.programas) = (Some(winshell::padroes::escolha(g)), winshell::padroes::programas(g));
                t.nosso = nosso(t.chave);
            }
        }
        Some(Novidade::Padroes(v))
    }
}
pub fn iniciar(canal: &Canal, rx: Receiver<Pedido>) {
    canal.rodar(move |c| servir(&mut Real, &rx, c));
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn quem_abre_o_que() {
        let v = montar(&mut |t| match t {
            ".jpg" | ".webp" => Some(("Fotos".into(), "f".into())),
            ".png" => Some(("Paint".into(), "p".into())),
            "http" | "https" | ".html" => Some(("Firefox".into(), "x".into())),
            _ => None,
        });
        let f = v.iter().find(|t| t.chave == "foto").unwrap();
        assert_eq!(f.app, "Fotos");
        assert_eq!(f.outros, [("PNG".to_string(), "Paint".to_string())]);
        assert!(v.iter().find(|t| t.chave == "site").unwrap().outros.is_empty());
        assert_eq!(v.iter().find(|t| t.chave == "pdf").unwrap().app, "");
    }
}
