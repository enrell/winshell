//! Texto do bloco de notas: codificação, fim de linha, busca, linha de comando e gravação sem perder dados.
use std::{fs::{File, OpenOptions}, io::{self, Write}, os::windows::ffi::OsStrExt, os::windows::io::AsRawHandle, path::{Path, PathBuf}, time::SystemTime};
use windows::{core::*, Win32::{Foundation::HANDLE, Globalization::*, Storage::FileSystem::*}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codificacao { Utf8, Utf8Bom, Utf16Le, Utf16LeSemBom, Utf16Be, Ansi }
impl Codificacao {
    pub fn rotulo(self) -> &'static str { match self { Self::Utf8 => "UTF-8", Self::Utf8Bom => t!("UTF-8 with BOM"), Self::Utf16Le => "UTF-16 LE", Self::Utf16LeSemBom => t!("UTF-16 LE without BOM"), Self::Utf16Be => "UTF-16 BE", Self::Ansi => "ANSI" } }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fim { CrLf, Lf, Cr }
impl Fim { pub fn rotulo(self) -> &'static str { match self { Self::CrLf => "Windows (CRLF)", Self::Lf => "Unix (LF)", Self::Cr => "Macintosh (CR)" } } }

/// `texto` usa `\r` em todas as linhas, como o controle de edição do Windows.
#[derive(Debug)]
pub struct Lido { pub texto: Vec<u16>, pub cod: Codificacao, pub fim: Fim, pub misto: bool, pub nulos: bool }

fn ansi_para_utf16(b: &[u8]) -> Vec<u16> { unsafe {
    if b.is_empty() { return vec![]; } let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, None); let mut v = vec![0; n.max(0) as usize]; MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut v)); v
} }

pub fn decodificar(b: &[u8]) -> Lido {
    let le = |b: &[u8]| b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>();
    let par = b.len() % 2 == 0;
    // Sem BOM, só conta como UTF-16 se os zeros estiverem quase todos no byte alto.
    let parece_utf16 = || { let n = b.len().min(4096) & !1; let (mut alto, mut baixo) = (0, 0); for c in b[..n].chunks_exact(2) { alto += (c[1] == 0) as usize; baixo += (c[0] == 0) as usize; } n >= 4 && baixo == 0 && alto * 10 >= n / 2 * 7 };
    let (bruto, cod) = if let Some(r) = b.strip_prefix(b"\xEF\xBB\xBF").and_then(|r| std::str::from_utf8(r).ok()) { (r.encode_utf16().collect(), Codificacao::Utf8Bom) }
        else if par && b.starts_with(b"\xFF\xFE") { (le(&b[2..]), Codificacao::Utf16Le) }
        else if par && b.starts_with(b"\xFE\xFF") { (b[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect(), Codificacao::Utf16Be) }
        else if par && parece_utf16() { (le(b), Codificacao::Utf16LeSemBom) }
        else if let Ok(s) = std::str::from_utf8(b) { (s.encode_utf16().collect(), Codificacao::Utf8) }
        else { (ansi_para_utf16(b), Codificacao::Ansi) };
    let bruto: Vec<u16> = bruto; let (mut crlf, mut lf, mut cr, mut nulos) = (0usize, 0usize, 0usize, false); let mut texto = Vec::with_capacity(bruto.len()); let mut i = 0;
    while i < bruto.len() {
        match bruto[i] {
            13 if bruto.get(i + 1) == Some(&10) => { crlf += 1; i += 1; texto.push(13) } 13 => { cr += 1; texto.push(13) } 10 => { lf += 1; texto.push(13) }
            0 => { nulos = true; texto.push(0x2400) } c => texto.push(c),
        }
        i += 1;
    }
    let fim = if crlf >= lf && crlf >= cr { Fim::CrLf } else if lf >= cr { Fim::Lf } else { Fim::Cr };
    Lido { texto, cod, fim, misto: [crlf, lf, cr].iter().filter(|n| **n > 0).count() > 1, nulos }
}

/// `None` quando algum caractere não existe na codificação escolhida: nada é trocado por "?" em silêncio.
pub fn codificar(t: &[u16], cod: Codificacao, fim: Fim) -> Option<Vec<u8>> {
    let mut v: Vec<u16> = Vec::with_capacity(t.len() + t.len() / 16);
    for c in t { if *c == 13 { v.extend_from_slice(match fim { Fim::CrLf => &[13, 10], Fim::Lf => &[10], Fim::Cr => &[13] }); } else { v.push(*c); } }
    let le = |v: &[u16]| v.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>();
    Some(match cod {
        Codificacao::Utf8 => String::from_utf16(&v).ok()?.into_bytes(),
        Codificacao::Utf8Bom => [b"\xEF\xBB\xBF", String::from_utf16(&v).ok()?.as_bytes()].concat(),
        Codificacao::Utf16Le => [b"\xFF\xFE", le(&v).as_slice()].concat(), Codificacao::Utf16LeSemBom => le(&v),
        Codificacao::Utf16Be => [0xFE, 0xFF].into_iter().chain(v.iter().flat_map(|c| c.to_be_bytes())).collect(),
        Codificacao::Ansi => {
            if v.is_empty() { return Some(vec![]); }
            let b = unsafe { let n = WideCharToMultiByte(CP_ACP, 0, &v, None, PCSTR::null(), None); let mut b = vec![0u8; n.max(0) as usize]; WideCharToMultiByte(CP_ACP, 0, &v, Some(&mut b), PCSTR::null(), None); b };
            if ansi_para_utf16(&b) != v { return None; } b
        }
    })
}

/// Os bytes `b`, de onde saiu `l`, voltam iguais ao gravar? Fins de linha misturados não contam: viram um tipo só, e isso é avisado na hora de salvar.
pub fn fiel(b: &[u8], l: &Lido) -> bool {
    if !l.misto { return codificar(&l.texto, l.cod, l.fim).as_deref() == Some(b); }
    codificar(&l.texto, l.cod, Fim::Lf).is_some_and(|v| v == so_lf(b, l.cod))
}
/// O mesmo arquivo com todos os fins de linha em `\n`.
fn so_lf(b: &[u8], cod: Codificacao) -> Vec<u8> {
    fn trocar<T: Copy + PartialEq>(v: impl Iterator<Item = T>, cr: T, lf: T) -> Vec<T> { let mut r = vec![]; let mut antes = false; for c in v { if c == cr { r.push(lf); } else if !(c == lf && antes) { r.push(c); } antes = c == cr; } r }
    match cod {
        Codificacao::Utf16Le | Codificacao::Utf16LeSemBom | Codificacao::Utf16Be => { let (cr, lf) = if cod == Codificacao::Utf16Be { ([0, 13], [0, 10]) } else { ([13, 0], [10, 0]) }; trocar(b.chunks_exact(2).map(|c| [c[0], c[1]]), cr, lf).concat() }
        _ => trocar(b.iter().copied(), 13, 10),
    }
}

fn minuscula(c: u16) -> u16 { if c < 128 { return (c as u8).to_ascii_lowercase() as u16; } char::from_u32(c as u32).and_then(|c| { let mut l = c.to_lowercase(); match (l.next(), l.next()) { (Some(x), None) if (x as u32) < 0x10000 => Some(x as u16), _ => None } }).unwrap_or(c) }
fn letra(c: u16) -> bool { c == b'_' as u16 || (0xD800..0xE000).contains(&c) || char::from_u32(c as u32).is_some_and(char::is_alphanumeric) }

#[derive(Clone, Copy, Default)]
pub struct Opcoes { pub maiusculas: bool, pub palavra: bool }
/// Posições onde `alvo` começa, sem sobreposição.
pub fn achar_todos(t: &[u16], alvo: &[u16], o: Opcoes) -> Vec<usize> {
    let n = alvo.len(); let mut r = vec![]; if n == 0 { return r; }
    let f = |c: u16| if o.maiusculas { c } else { minuscula(c) }; let a: Vec<u16> = alvo.iter().map(|c| f(*c)).collect(); let mut i = 0;
    while i + n <= t.len() {
        if f(t[i]) == a[0] && t[i..i + n].iter().zip(&a).all(|(x, y)| f(*x) == *y) && !(o.palavra && ((i > 0 && letra(t[i - 1])) || t.get(i + n).is_some_and(|c| letra(*c)))) { r.push(i); i += n; } else { i += 1; }
    }
    r
}
/// Próxima ocorrência a partir da seleção; dá a volta no texto, como o Bloco de Notas atual.
pub fn achar(t: &[u16], alvo: &[u16], sel: (usize, usize), abaixo: bool, o: Opcoes) -> Option<usize> {
    let l = achar_todos(t, alvo, o);
    if abaixo { l.iter().find(|p| **p >= sel.1).or(l.first()).copied() } else { l.iter().rev().find(|p| **p + alvo.len() <= sel.0).or(l.last()).copied() }
}
pub fn substituir_todos(t: &[u16], alvo: &[u16], por: &[u16], o: Opcoes) -> (Vec<u16>, usize) {
    let l = achar_todos(t, alvo, o); let mut v = Vec::with_capacity(t.len()); let mut i = 0; for p in &l { v.extend_from_slice(&t[i..*p]); v.extend_from_slice(por); i = p + alvo.len(); } v.extend_from_slice(&t[i..]); (v, l.len())
}

#[derive(Debug, Default, PartialEq)]
pub struct Pedido { pub arquivo: Option<String>, pub imprimir: bool, /// Com `/pt`, como ao soltar um arquivo em cima de uma impressora. `None`: a padrão.
    pub impressora: Option<String> }
/// Separa o primeiro argumento, com ou sem aspas.
fn primeiro(s: &str) -> (&str, &str) { let s = s.trim_start(); if let Some(r) = s.strip_prefix('"') { r.split_once('"').unwrap_or((r, "")) } else { s.split_once([' ', '\t']).unwrap_or((s, "")) } }
/// Aceita `notas C:\com espaço.txt` sem aspas, como o nativo. `--no-lugar-de` vem da troca: o argumento seguinte é o programa original.
pub fn pedido(linha: &str) -> Pedido {
    let mut r = primeiro(linha).1.trim(); let mut p = Pedido::default();
    if let Some(x) = r.strip_prefix("--no-lugar-de") { r = primeiro(x).1.trim(); }
    let mut em = false;
    loop { let (a, resto) = primeiro(r); match a.to_ascii_lowercase().as_str() { "/p" => p.imprimir = true, "/pt" => (p.imprimir, em) = (true, true), "/a" | "/w" => {} _ => break } r = resto.trim(); }
    // `/pt arquivo impressora driver porta`: aqui um espaço fora das aspas separa.
    if em { let texto = |s: &str| (!s.is_empty()).then(|| s.to_string()); let (a, resto) = primeiro(r); p.arquivo = texto(a); p.impressora = texto(primeiro(resto).0); return p; }
    let nome = r.strip_prefix('"').map(|x| x.split('"').next().unwrap_or(x)).unwrap_or(r).trim(); if !nome.is_empty() { p.arquivo = Some(nome.into()); } p
}

/// Serve para notar que outro programa mudou o arquivo desde a leitura.
pub type Marca = Option<(SystemTime, u64)>;
pub fn marca(c: &Path) -> Marca { let m = std::fs::metadata(c).ok()?; Some((m.modified().ok()?, m.len())) }

fn um_nome_so(f: &File) -> bool { let mut i = BY_HANDLE_FILE_INFORMATION::default(); unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i).is_ok() && i.nNumberOfLinks == 1 } }
/// Grava ao lado e troca, mantendo permissões e atributos: uma queda no meio não deixa o arquivo pela metade.
/// Quando a troca não é possível (atalho físico, pasta sem permissão), grava no próprio arquivo.
pub fn gravar(caminho: &Path, dados: &[u8]) -> io::Result<()> {
    if !caminho.exists() { return gravar_novo(caminho, |f| f.write_all(dados)); }
    let (alvo, troca) = alvo_de(caminho, std::fs::canonicalize(caminho));
    let mut f = OpenOptions::new().write(true).open(&alvo)?; // sem permissão de escrita, para aqui
    if troca && um_nome_so(&f) {
        let mut nome = std::ffi::OsString::from("."); nome.push(alvo.file_name().unwrap_or_default()); nome.push(format!(".{}.tmp", std::process::id())); let temp: PathBuf = alvo.with_file_name(nome);
        if let Ok(mut t) = OpenOptions::new().write(true).create_new(true).open(&temp) {
            if t.write_all(dados).and_then(|_| t.sync_all()).is_ok() {
                drop(t); drop(f); let w = |p: &Path| HSTRING::from_wide(&p.as_os_str().encode_wide().collect::<Vec<_>>());
                if unsafe { ReplaceFileW(&w(&alvo), &w(&temp), PCWSTR::null(), REPLACE_FILE_FLAGS(0), None, None) }.is_ok() { return Ok(()); }
                if !alvo.exists() { return std::fs::rename(&temp, &alvo); }
                f = OpenOptions::new().write(true).open(&alvo)?;
            }
            let _ = std::fs::remove_file(&temp);
        }
    }
    // Daqui em diante é por cima do que existe: o lugar é reservado antes, para um disco cheio falhar sem estragar nada.
    let cabe = f.metadata()?.len().max(dados.len() as u64); f.set_len(cabe)?;
    f.write_all(dados)?; f.set_len(dados.len() as u64)?; f.sync_all()
}
/// Um arquivo que nasce aqui e não chega ao fim, como em um disco cheio, não fica para trás pela metade.
fn gravar_novo(caminho: &Path, escrever: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(caminho)?; let r = escrever(&mut f).and_then(|_| f.sync_all());
    drop(f); if r.is_err() { let _ = std::fs::remove_file(caminho); } r
}
/// O arquivo de verdade por trás de `caminho`, e se dá para trocar um pelo outro. Discos virtuais, como os de memória, não sabem dizer o nome
/// final: vale o pedido. Só um atalho simbólico, que a troca substituiria por um arquivo comum, é gravado por dentro.
fn alvo_de(caminho: &Path, certo: io::Result<PathBuf>) -> (PathBuf, bool) {
    match certo { Ok(p) => (p, true), Err(_) => (caminho.into(), !std::fs::symlink_metadata(caminho).is_ok_and(|m| m.is_symlink())) }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn u(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
    fn pasta(n: &str) -> PathBuf { let p = std::env::temp_dir().join(format!("winshell-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); p }

    #[test] fn ida_e_volta_nao_muda_um_byte() {
        let casos: [(&[u8], Codificacao, Fim); 9] = [(b"", Codificacao::Utf8, Fim::CrLf), ("ação 😀\r\nb\r\n".as_bytes(), Codificacao::Utf8, Fim::CrLf), (b"a\nb\n\nc", Codificacao::Utf8, Fim::Lf), (b"a\rb", Codificacao::Utf8, Fim::Cr),
            (b"\xEF\xBB\xBFol\xC3\xA1", Codificacao::Utf8Bom, Fim::CrLf), (b"\xFF\xFEa\0\r\0\n\0", Codificacao::Utf16Le, Fim::CrLf), (b"\xFE\xFF\0a\0\n", Codificacao::Utf16Be, Fim::Lf), (b"a\0b\0c\0", Codificacao::Utf16LeSemBom, Fim::CrLf), (b"\xFF\xFE\x00\xD8a\0", Codificacao::Utf16Le, Fim::CrLf)];
        for (b, c, f) in casos { let l = decodificar(b); assert_eq!((l.cod, l.fim, l.misto, l.nulos), (c, f, false, false), "{b:?}"); assert_eq!(codificar(&l.texto, l.cod, l.fim).unwrap(), b); }
        let l = decodificar(b"a\xE7\xE3o"); assert_eq!(l.cod, Codificacao::Ansi); assert_eq!(codificar(&l.texto, l.cod, l.fim).unwrap(), b"a\xE7\xE3o");
    }
    #[test] fn avisa_o_que_se_perderia() {
        assert!(codificar(&u("日本"), Codificacao::Ansi, Fim::CrLf).is_none()); assert!(codificar(&[0xD800], Codificacao::Utf8, Fim::CrLf).is_none());
        assert!(decodificar(b"a\r\nb\nc").misto); assert!(decodificar(b"MZ\0\0\x01\0abc").nulos);
    }
    /// Fins de linha misturados não podem esconder um byte que se perderia.
    #[test] fn fiel_mesmo_com_fins_misturados() {
        let u16s = |s: &str, f: fn(u16) -> [u8; 2]| s.encode_utf16().flat_map(f).collect::<Vec<u8>>();
        for b in [&b"a\r\nb\nc\rd\r\r\n"[..], b"\n\r\n\r", b"\xEF\xBB\xBFa\nb\r\n", b"a\xE7\r\nb\n", b"a\r\nb", b""] { let l = decodificar(b); assert!(fiel(b, &l), "{b:?}"); }
        for b in [u16s("\u{FEFF}a\r\nb\nc", u16::to_le_bytes), u16s("\u{FEFF}ação\r\nb\nc\r", u16::to_be_bytes), u16s("abcd\r\nef\ngh", u16::to_le_bytes)] { let l = decodificar(&b); assert!(l.misto && fiel(&b, &l), "{b:?}"); }
        // Um conteúdo que não é o que está no arquivo, com e sem mistura.
        for b in [&b"a\r\nb\nc"[..], b"a\nb\nc"] { let mut l = decodificar(b); l.texto[0] = b'x' as u16; assert!(!fiel(b, &l)); let mut l = decodificar(b); l.texto.pop(); assert!(!fiel(b, &l)); }
        assert_eq!(so_lf(b"\r\n\r\r\n\n", Codificacao::Utf8), b"\n\n\n\n");
    }
    /// Metades soltas de um caractere e comprimentos ímpares: nada some em silêncio.
    #[test] fn utf16_impar_ou_quebrado() {
        for b in [&b"\xFF\xFEa\0b"[..], b"\xFF\xFE", b"\xFE\xFF\0", b"\xFF", b"a\0b\0c"] { let l = decodificar(b); assert!(fiel(b, &l) || l.nulos, "{b:?}: {l:?}"); }
        let l = decodificar(b"\xFF\xFE\x3D\xD8a\0"); assert_eq!(l.texto, [0xD83D, b'a' as u16]); assert!(codificar(&l.texto, Codificacao::Utf8, l.fim).is_none());
    }
    #[test] fn busca() {
        let t = u("Ação ação reação"); let o = Opcoes::default(); assert_eq!(achar_todos(&t, &u("AÇÃO"), o), [0, 5, 12]);
        assert_eq!(achar_todos(&t, &u("ação"), Opcoes { palavra: true, ..o }), [0, 5]); assert_eq!(achar_todos(&t, &u("ação"), Opcoes { maiusculas: true, ..o }), [5, 12]);
        assert_eq!(achar(&t, &u("ação"), (0, 4), true, o), Some(5)); assert_eq!(achar(&t, &u("ação"), (12, 16), true, o), Some(0)); assert_eq!(achar(&t, &u("ação"), (5, 9), false, o), Some(0)); assert_eq!(achar(&t, &u("x"), (0, 0), true, o), None);
        assert_eq!(achar_todos(&u("aaa"), &u("aa"), o), [0]); assert!(achar_todos(&t, &[], o).is_empty()); assert_eq!(substituir_todos(&u("a-a"), &u("a"), &u("aa"), o), (u("aa-aa"), 2));
    }
    #[test] fn linha_de_comando() {
        let a = |s: &str| pedido(s).arquivo; assert_eq!(a(r#""C:\x\notas.exe""#), None); assert_eq!(a(r#""C:\x\notas.exe" C:\meus textos\a.txt"#).unwrap(), r"C:\meus textos\a.txt"); assert_eq!(a(r#"notas "C:\a b.txt""#).unwrap(), r"C:\a b.txt");
        assert_eq!(a(r#""C:\n.exe" --no-lugar-de "C:\Windows\system32\notepad.exe" C:\a.txt"#).unwrap(), r"C:\a.txt"); assert_eq!(a(r#""C:\n.exe" --no-lugar-de notepad"#), None);
        assert_eq!(pedido(r"notas /p C:\a.txt"), Pedido { arquivo: Some(r"C:\a.txt".into()), imprimir: true, impressora: None });
    }
    /// O que o Windows manda ao soltar um arquivo em cima de uma impressora.
    #[test] fn impressora_escolhida() {
        let p = |a: &str, i: Option<&str>| Pedido { arquivo: Some(a.into()), imprimir: true, impressora: i.map(Into::into) };
        assert_eq!(pedido(r#""C:\n.exe" /pt "C:\a b.txt" "HP da sala" "winspool" "USB001""#), p(r"C:\a b.txt", Some("HP da sala")));
        assert_eq!(pedido(r#"notas /PT C:\a.txt HP"#), p(r"C:\a.txt", Some("HP"))); assert_eq!(pedido(r#"notas /pt "C:\a.txt""#), p(r"C:\a.txt", None));
        assert_eq!(pedido(r#""C:\n.exe" --no-lugar-de "C:\W\notepad.exe" /pt "C:\a.txt" "\\pc\HP""#), p(r"C:\a.txt", Some(r"\\pc\HP")));
        assert_eq!(pedido("notas /pt"), Pedido { arquivo: None, imprimir: true, impressora: None });
        assert_eq!(pedido(r"notas C:\/pt.txt").arquivo.as_deref(), Some(r"C:\/pt.txt"));
    }
    #[test] fn grava_e_preserva() {
        let p = pasta("gravar"); let a = p.join("a.txt"); gravar(&a, b"um").unwrap(); std::fs::write(format!("{}:marca", a.display()), "x").unwrap(); gravar(&a, b"dois maior").unwrap(); gravar(&a, b"3").unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"3"); assert_eq!(std::fs::read(format!("{}:marca", a.display())).unwrap(), b"x"); assert_eq!(std::fs::read_dir(&p).unwrap().count(), 1);
        let b = p.join("b.txt"); std::fs::hard_link(&a, &b).unwrap(); gravar(&a, b"junto").unwrap(); assert_eq!(std::fs::read(&b).unwrap(), b"junto");
        let _ = std::fs::remove_dir_all(p);
    }
    /// Disco cheio no meio de um arquivo novo: sem sobras de 0 byte com o nome que a pessoa escolheu.
    #[test] fn novo_pela_metade_nao_fica() {
        let p = pasta("novo"); let a = p.join("a.txt"); let cheio = |f: &mut File| { f.write_all(b"met")?; Err(io::Error::from(io::ErrorKind::StorageFull)) };
        assert_eq!(gravar_novo(&a, cheio).unwrap_err().kind(), io::ErrorKind::StorageFull); assert_eq!(std::fs::read_dir(&p).unwrap().count(), 0);
        // Um arquivo que apareceu nesse meio-tempo não é nosso para apagar.
        std::fs::write(&a, "de outro").unwrap(); assert!(gravar_novo(&a, |f| f.write_all(b"x")).is_err()); assert_eq!(std::fs::read(&a).unwrap(), b"de outro");
        assert!(gravar(&p.join("sem pasta").join("a.txt"), b"x").is_err()); let _ = std::fs::remove_dir_all(p);
    }
    /// Um disco de memória não responde ao nome final do arquivo, e mesmo assim o Notas tem de salvar nele de novo.
    #[test] fn sem_o_nome_final_vale_o_pedido() {
        let p = pasta("virtual"); let a = p.join("a.txt"); std::fs::write(&a, "x").unwrap(); let erro = || Err(io::Error::from_raw_os_error(1));
        assert_eq!(alvo_de(&a, erro()), (a.clone(), true)); assert_eq!(alvo_de(&a, Ok(p.clone())), (p.clone(), true));
        if std::os::windows::fs::symlink_file(&a, p.join("atalho.txt")).is_ok() {
            let l = p.join("atalho.txt"); assert_eq!(alvo_de(&l, erro()), (l.clone(), false));
            gravar(&l, b"pelo atalho").unwrap(); assert!(std::fs::symlink_metadata(&l).unwrap().is_symlink()); assert_eq!(std::fs::read(&a).unwrap(), b"pelo atalho");
        }
        let _ = std::fs::remove_dir_all(p);
    }
    #[test] fn falha_ao_gravar_mantem_o_arquivo() {
        let p = pasta("falha"); let a = p.join("a.txt"); std::fs::write(&a, "original").unwrap(); let mut m = std::fs::metadata(&a).unwrap().permissions(); m.set_readonly(true); std::fs::set_permissions(&a, m.clone()).unwrap();
        assert!(gravar(&a, b"novo").is_err()); assert_eq!(std::fs::read(&a).unwrap(), b"original"); assert_eq!(std::fs::read_dir(&p).unwrap().count(), 1);
        #[allow(clippy::permissions_set_readonly_false)] m.set_readonly(false); std::fs::set_permissions(&a, m).unwrap(); let _ = std::fs::remove_dir_all(p);
    }
}
