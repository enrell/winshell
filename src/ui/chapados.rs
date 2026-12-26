//! Ícones chapados do winshell: um fundo de cor com um desenho cheio, de 24 × 24. Os outros programas usam o ícone que o Windows dá.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chapado {
    pub fundo: Cor,
    pub tinta: Cor,
    pub forma: &'static str,
}
const ESCURO: Cor = Cor::hex(0x33333e);
const fn c(fundo: Cor, tinta: Cor, forma: &'static str) -> Chapado {
    Chapado { fundo, tinta, forma }
}
pub const ARQUIVOS: Chapado = c(AMARELO, TINTA, "M4 7h6l2 2h8v9H4z");
#[cfg(debug_assertions)]
pub const NAVEGADOR: Chapado = c(LARANJA, BRANCO, "M12 4a8 8 0 1 1 0 16 8 8 0 0 1 0-16zM12 8a4 4 0 1 0 0 8z");
#[cfg(debug_assertions)]
pub const TERMINAL: Chapado = c(ESCURO, VERDE, "M5 7l5 5-5 5v-3l2-2-2-2zM12 15h7v2h-7z");
pub const NOTAS: Chapado = c(BRANCO, AZUL, "M6 6h12v2H6zM6 11h12v2H6zM6 16h7v2H6z");
pub const MUSICA: Chapado = c(CORAL, BRANCO, "M9 7l8-2v9h-3v-5l-3 1v7H8v-3h1z");
pub const IMAGENS: Chapado = c(VIOLETA, BRANCO, "M4 18l6-8 4 5 2-2 4 5zM17 5a2 2 0 1 1 0 4 2 2 0 0 1 0-4z");
pub const AJUSTES: Chapado = c(AZUL, BRANCO, "M5 7h8v2H5zM15 5h3v6h-3zM11 15h8v2h-8zM6 13h3v6H6z");
pub const TAREFAS: Chapado = c(VERDE, TINTA, "M5 13h3v6H5zM10 8h3v11h-3zM15 11h3v8h-3z");
#[cfg(debug_assertions)]
pub const JOGOS: Chapado = c(VIOLETA, TINTA, "M10 6h4v4h4v4h-4v4h-4v-4H6v-4h4z");
#[cfg(debug_assertions)]
pub const CHAT: Chapado = c(AZUL, BRANCO, "M5 6h14v9h-7l-4 4v-4H5z");
pub const CODIGO: Chapado = c(ESCURO, AZUL, "M9 7l2 1-3 4 3 4-2 1-4-5zM15 7l4 5-4 5-2-1 3-4-3-4z");
pub const CONTA: Chapado = c(LARANJA, TINTA, "M6 6h12v4H6zM6 12h3v3H6zM11 12h3v3h-3zM16 12h2v6h-2zM6 16h8v2H6z");
pub const VIDEO: Chapado = c(LARANJA, TINTA, "M5 6h14v12H5zM10 9v6l5-3z");
pub const CAPTURA: Chapado = c(BRANCO, CORAL, "M4 4h6v3H7v3H4zM14 4h6v6h-3V7h-3zM4 14h3v3h3v3H4zM17 14h3v6h-6v-3h3zM10 10h4v4h-4z");
pub const PLAYER: Chapado = c(MARINHO, AMARELO, "M8 5l11 7-11 7z");
pub const INICIO: Chapado = c(CORAL, TINTA, "M12 4l7 8h-4v7H9v-7H5z");
pub const AJUSTE: Chapado = c(VIOLETA, BRANCO, "M12 5a7 7 0 0 1 0 14zM5 11h5v2H5z");
pub const PLANILHA: Chapado = c(VERDE, TINTA, "M5 6h14v3H5zM5 11h6v3H5zM13 11h6v3h-6zM5 16h6v3H5zM13 16h6v3h-6z");
pub const LIVRO: Chapado = c(CORAL, BRANCO, "M7 5h10v14l-5-4-5 4z");

/// Programas do winshell e os da amostra dos testes.
pub fn do_programa(chave: &str) -> Option<Chapado> {
    let n = chave.rsplit(['\\', ':']).next().unwrap_or(chave);
    Some(match n.strip_suffix(".exe").unwrap_or(n) {
        "winshell-arquivos" => ARQUIVOS,
        "winshell-ajustes" => AJUSTES,
        "winshell-imagens" => IMAGENS,
        "winshell-notas" => NOTAS,
        "winshell-tarefas" => TAREFAS,
        "winshell-inicio" => INICIO,
        "winshell-captura" => CAPTURA,
        "winshell-player" => PLAYER,
        #[cfg(debug_assertions)]
        "nav" => NAVEGADOR,
        #[cfg(debug_assertions)]
        "ter" => TERMINAL,
        #[cfg(debug_assertions)]
        "mus" => MUSICA,
        #[cfg(debug_assertions)]
        "jog" => JOGOS,
        #[cfg(debug_assertions)]
        "cha" => CHAT,
        #[cfg(debug_assertions)]
        "cod" => CODIGO,
        #[cfg(debug_assertions)]
        "cal" => CONTA,
        _ => return None,
    })
}
/// Pelo tipo do arquivo.
pub fn do_arquivo(caminho: &str, pasta: bool) -> Chapado {
    if pasta {
        return ARQUIVOS;
    }
    let e = caminho.rsplit(['.', '\\']).next().unwrap_or("").to_lowercase();
    match e.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "tif" | "tiff" | "svg" | "psd" | "raw" | "cr2" | "nef" | "ico" => IMAGENS,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" => VIDEO,
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "opus" | "wma" | "mid" => MUSICA,
        "xlsx" | "xls" | "xlsm" | "csv" | "ods" => PLANILHA,
        "pdf" | "epub" | "mobi" => LIVRO,
        "rs" | "js" | "ts" | "py" | "c" | "cpp" | "h" | "cs" | "java" | "html" | "css" | "json" | "toml" | "yaml" | "yml" | "xml" | "sh" | "ps1"
        | "bat" | "sql" | "go" | "lua" => CODIGO,
        "zip" | "7z" | "rar" | "gz" | "tar" | "iso" => Chapado { fundo: AMARELO, ..PLANILHA },
        _ => NOTAS,
    }
}
/// A cor que conta o tipo do arquivo nas listas.
pub fn cor_do_arquivo(caminho: &str) -> Cor {
    let c = do_arquivo(caminho, false);
    if c.fundo == BRANCO || c.fundo == ESCURO {
        c.tinta
    } else {
        c.fundo
    }
}
pub fn desenhar(d: &Desenho, t: &Tema, c: &Chapado, r: Ret) {
    d.caixa(r, r.l * 0.25 * (t.ap.cantos / 12.0).min(1.6), c.fundo);
    d.forma(c.forma, (24.0, 24.0), r, c.tinta.sobre(c.fundo));
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn tipos() {
        assert_eq!(do_arquivo(r"C:\a\B.JPG", false), IMAGENS);
        assert_eq!(do_arquivo(r"C:\a.b\sem", false), NOTAS);
        assert_eq!(do_arquivo("x", true), ARQUIVOS);
        assert_eq!(cor_do_arquivo("a.md"), AZUL);
        assert_eq!(cor_do_arquivo("a.rs"), AZUL);
        assert_eq!(cor_do_arquivo("a.pdf"), CORAL);
    }
    #[test]
    fn programas() {
        assert_eq!(do_programa(r"c:\program files\winshell\winshell-arquivos.exe"), Some(ARQUIVOS));
        assert_eq!(do_programa(r"c:\windows\notepad.exe"), None);
    }
}
