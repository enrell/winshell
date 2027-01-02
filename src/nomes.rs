//! Nomes e caminhos de arquivos do jeito que o Windows os entende.
//! `unsafe` aqui: a conta da ordem dos nomes, com os tamanhos conferidos.
use std::path::{Path, PathBuf};
use windows::{core::*, Win32::{Foundation::LPARAM, Globalization::*}};

/// Bytes que, comparados um a um, dão a ordem do Explorador: "2" vem antes de "10", sem ligar para maiúsculas e acentos.
/// A comparação pronta do Windows (`StrCmpLogicalW`) se contradiz com nomes como "5²", e uma ordenação que se contradiz derruba o programa.
pub fn chave_natural(n: &str) -> Vec<u8> {
    let u: Vec<u16> = n.encode_utf16().collect();
    let m = LCMAP_SORTKEY | SORT_DIGITSASNUMBERS.0 | LINGUISTIC_IGNORECASE.0;
    // Com LCMAP_SORTKEY o Windows conta o destino em bytes, sempre menos que o espaço reservado.
    let mut b = vec![0u16; u.len() * 6 + 32];
    // SAFETY: os dois tamanhos informados são os reais.
    let k = if u.is_empty() { 0 } else { unsafe { LCMapStringEx(PCWSTR::null(), m, &u, Some(&mut b), None, None, LPARAM(0)) } };
    // Um texto que o Windows não aceita entra pela letra minúscula, que também é uma ordem só.
    if k <= 0 { return n.to_lowercase().into_bytes(); }
    b.iter().flat_map(|v| v.to_le_bytes()).take(k as usize).collect()
}

/// O caminho como o Windows aceita quando passa de 260 letras.
pub fn longo(p: &Path) -> PathBuf {
    let s = p.as_os_str().to_string_lossy();
    if s.len() < 240 || s.starts_with(r"\\?\") || s.starts_with(r"\\.\") { return p.into(); }
    let s = s.replace('/', r"\");
    if let Some(r) = s.strip_prefix(r"\\") { return format!(r"\\?\UNC\{r}").into(); }
    if s.as_bytes().get(1) == Some(&b':') { return format!(r"\\?\{s}").into(); }
    p.into()
}
/// O mesmo, pronto para as funções do Windows.
pub fn largo(p: &Path) -> HSTRING { HSTRING::from(longo(p).as_path()) }

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn ordem_natural() {
        let mut v = vec!["foto 10", "Foto 2", "ábaco", "zebra", "foto 1", "Abacate", "arquivo_9", "arquivo_10", ""]; v.sort_by_key(|n| chave_natural(n));
        assert_eq!(v, ["", "Abacate", "ábaco", "arquivo_9", "arquivo_10", "foto 1", "Foto 2", "foto 10", "zebra"]);
    }
    #[test] fn caminhos_longos() {
        let c = format!(r"C:\{}", "a".repeat(300)); assert_eq!(longo(Path::new(&c)).to_string_lossy(), format!(r"\\?\{c}"));
        assert_eq!(longo(Path::new(&c.replace('\\', "/"))).to_string_lossy(), format!(r"\\?\{c}"));
        let r = format!(r"\\casa\{}", "b".repeat(300)); assert_eq!(longo(Path::new(&r)).to_string_lossy(), format!(r"\\?\UNC\casa\{}", "b".repeat(300)));
        // O que já está pronto, o que é curto e o que é relativo ficam como estão.
        let pronto = format!(r"\\?\{c}"); let solto = "a".repeat(300); for p in [pronto.as_str(), r"C:\x", solto.as_str()] { assert_eq!(longo(Path::new(p)), Path::new(p)); }
    }
}
