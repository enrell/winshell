//! Descobre quais arquivos uma linha de comando usa. Só texto; quem consulta o disco é a função recebida.

/// Programas que executam outro arquivo ou texto. Confiar neles não diz nada sobre o que vão rodar.
const INTERMEDIARIOS: &[&str] = &["powershell", "pwsh", "cmd", "wscript", "cscript", "mshta", "rundll32", "regsvr32", "conhost", "wsl", "bash", "msiexec",
    "forfiles", "pcalua", "installutil", "regasm", "regsvcs", "msbuild", "schtasks", "bitsadmin", "certutil", "explorer", "wmic", "python", "pythonw", "node", "java", "javaw"];
const EXECUTAVEIS: &[&str] = &["exe", "dll", "ps1", "psm1", "bat", "cmd", "vbs", "vbe", "js", "jse", "wsf", "hta", "msi", "scr", "com", "cpl", "ocx", "sys", "py", "pyw", "jar", "lnk"];

pub fn extensao(p: &str) -> String { p.rsplit(['\\', '/']).next().unwrap_or("").rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default() }
pub fn nome_do_arquivo(p: &str) -> &str { p.rsplit(['\\', '/']).next().unwrap_or(p) }
pub fn intermediario(p: &str) -> bool { let n = nome_do_arquivo(p).to_ascii_lowercase(); INTERMEDIARIOS.contains(&n.strip_suffix(".exe").unwrap_or(&n)) }
/// Abrir um caminho de rede pode mandar a sua credencial a outro computador; por isso nunca é aberto.
/// Depois das duas barras, só um disco com letra ou um volume são deste PC com certeza: `\\?\C:\`, `\\.\C:\` e `\\?\Volume{…}`. O resto pode
/// dar a volta até a rede, como `\\.\UNC\` e `\\?\GLOBALROOT\Device\Mup\`, e conta como ela. `\??\` é a mesma porta, escrita do jeito do sistema.
pub fn de_rede(p: &str) -> bool {
    let p = p.replace('/', "\\"); let Some(r) = p.strip_prefix(r"\\").or_else(|| p.strip_prefix(r"\?").filter(|r| r.starts_with(r"?\"))) else { return false };
    let disco = r.strip_prefix(r"?\").or_else(|| r.strip_prefix(r".\")).is_some_and(|d| matches!(d.as_bytes(), [l, b':', b'\\', ..] if l.is_ascii_alphabetic()));
    !disco && !r.get(..9).is_some_and(|v| v.eq_ignore_ascii_case(r"?\Volume{"))
}

/// Separa programa e argumentos como o Windows: aspas mandam; sem elas, tenta cada espaço até achar um arquivo.
pub fn partir(cmd: &str, existe: &dyn Fn(&str) -> bool) -> (String, String) {
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') { let (p, a) = r.split_once('"').unwrap_or((r, "")); return (p.trim().into(), a.trim().into()); }
    let espacos = || c.char_indices().filter(|(_, x)| x.is_whitespace()).take(64).map(|(i, _)| i);
    for i in espacos() {
        let p = &c[..i];
        if existe(p) { return (p.into(), c[i..].trim().into()); }
        let com_exe = format!("{p}.exe"); if extensao(p).is_empty() && existe(&com_exe) { return (com_exe, c[i..].trim().into()); }
    }
    if existe(c) { return (c.into(), String::new()); }
    // Nada existe: o fim mais provável é o primeiro ".exe" (ou parecido) seguido de espaço.
    for i in espacos() { if EXECUTAVEIS.contains(&extensao(&c[..i]).as_str()) { return (c[..i].into(), c[i..].trim().into()); } }
    if EXECUTAVEIS.contains(&extensao(c).as_str()) { return (c.into(), String::new()); }
    let (p, a) = c.split_once(char::is_whitespace).unwrap_or((c, "")); (p.into(), a.trim().into())
}

/// Formas usadas por serviços e pelo início do sistema: `\??\C:\x`, `\SystemRoot\x`, `system32\x`.
pub fn normalizar(p: &str, windows: &str) -> String {
    let p = p.trim().trim_matches('"'); let p = p.strip_prefix(r"\??\").unwrap_or(p); let m = p.to_ascii_lowercase();
    if m.starts_with(r"\systemroot\") { return format!("{windows}{}", &p[r"\systemroot".len()..]); }
    if m.starts_with(r"system32\") || m.starts_with(r"syswow64\") { return format!(r"{windows}\{p}"); }
    p.into()
}

/// Caminhos completos de arquivos executáveis citados nos argumentos, com ou sem aspas.
pub fn arquivos_nos_argumentos(a: &str) -> Vec<String> {
    let c: Vec<char> = a.chars().take(32768).collect(); let (mut v, mut i) = (vec![], 0);
    while i + 2 < c.len() {
        let unidade = c[i].is_ascii_alphabetic() && c[i + 1] == ':' && matches!(c[i + 2], '\\' | '/') && (i == 0 || !c[i - 1].is_ascii_alphanumeric());
        let rede = matches!((c[i], c[i + 1]), ('\\', '\\')) && c[i + 2].is_alphanumeric() && (i == 0 || c[i - 1].is_whitespace() || matches!(c[i - 1], '"' | '\''));
        if !unidade && !rede { i += 1; continue; }
        let aspas = i.checked_sub(1).map(|j| c[j]).filter(|x| matches!(x, '"' | '\''));
        let fim = (i..c.len()).find(|j| match aspas { Some(q) => c[*j] == q, None => c[*j].is_whitespace() || matches!(c[*j], ',' | ';' | '"' | '\'' | '|' | '>' | '&') }).unwrap_or(c.len());
        let t: String = c[i..fim].iter().collect(); let t = t.split(',').next().unwrap_or("").trim_end().to_string();
        if EXECUTAVEIS.contains(&extensao(&t).as_str()) && !v.contains(&t) { v.push(t); }
        i = fim.max(i + 1);
    }
    v
}

/// Quando só o nome aparece, como em `conhost --headless wsl.exe` ou `rundll32 bfe.dll,Entrada`.
pub fn programa_nos_argumentos(a: &str) -> Option<String> {
    a.split_whitespace().take(64).map(|t| t.trim_matches(['"', '\'']).split(',').next().unwrap_or("").to_string()).find(|t| ["exe", "dll", "cpl"].contains(&extensao(t).as_str()))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn so_o_nome() { assert_eq!(programa_nos_argumentos("--headless wsl.exe -d x").as_deref(), Some("wsl.exe")); assert_eq!(programa_nos_argumentos("/d bfe.dll,Entrada").as_deref(), Some("bfe.dll")); assert_eq!(programa_nos_argumentos("/c exit"), None); }
    fn nada(_: &str) -> bool { false }
    #[test] fn aspas() { assert_eq!(partir(r#""C:\Program Files\a b.exe" -x "y""#, &nada), (r"C:\Program Files\a b.exe".into(), r#"-x "y""#.into())); }
    #[test] fn aspas_abertas() { assert_eq!(partir(r#""C:\a.exe -x"#, &nada).0, r"C:\a.exe -x"); }
    #[test] fn espacos_sem_aspas() { assert_eq!(partir(r"C:\Program Files\App\a.exe -x", &|p| p == r"C:\Program Files\App\a.exe"), (r"C:\Program Files\App\a.exe".into(), "-x".into())); }
    /// O Windows roda `C:\Program.exe` se ele existir; o inventário precisa mostrar esse, não o esperado.
    #[test] fn caminho_ambiguo() { assert_eq!(partir(r"C:\Program Files\App\a.exe", &|p| p == r"C:\Program.exe").0, r"C:\Program.exe"); }
    #[test] fn inexistente_com_espacos() { assert_eq!(partir(r"C:\Program Files\App\a.exe -x", &nada), (r"C:\Program Files\App\a.exe".into(), "-x".into())); }
    #[test] fn vazio() { assert_eq!(partir("  ", &nada), (String::new(), String::new())); assert_eq!(partir("\"", &nada).0, ""); }
    #[test] fn enorme_e_estranho() { let s = "á \u{0} \"'".repeat(20000); partir(&s, &nada); arquivos_nos_argumentos(&s); }
    #[test] fn formas_do_sistema() {
        assert_eq!(normalizar(r"\SystemRoot\System32\a.sys", r"C:\W"), r"C:\W\System32\a.sys"); assert_eq!(normalizar(r"system32\a.sys", r"C:\W"), r"C:\W\system32\a.sys");
        assert_eq!(normalizar(r"\??\C:\a.sys", r"C:\W"), r"C:\a.sys"); assert_eq!(normalizar("é", r"C:\W"), "é");
    }
    #[test] fn argumentos() {
        assert_eq!(arquivos_nos_argumentos(r#"-File "C:\Meus scripts\a.ps1" C:\x.txt"#), [r"C:\Meus scripts\a.ps1"]);
        assert_eq!(arquivos_nos_argumentos(r"C:\a\b.dll,Entrada 1"), [r"C:\a\b.dll"]);
        assert_eq!(arquivos_nos_argumentos(r"-Command Start-Process -FilePath 'C:\a b\c.exe' -Args 'C:\d.toml'"), [r"C:\a b\c.exe"]);
        assert_eq!(arquivos_nos_argumentos(r"\\servidor\pasta\a.exe"), [r"\\servidor\pasta\a.exe"]);
        assert!(arquivos_nos_argumentos("https://a.b/c.exe x:").is_empty());
    }
    #[test] fn rede() { assert!(de_rede(r"\\s\p\a.exe") && de_rede("//s/p") && de_rede(r"\\?\UNC\s\p")); assert!(!de_rede(r"C:\a") && !de_rede(r"\\?\C:\a")); }
    /// Cada forma abaixo abre uma pasta de outro computador, ou pode abrir.
    #[test] fn rede_disfarcada() {
        for p in [r"\\.\UNC\s\p\a.exe", "//./UNC/s/p/a.exe", r"\\?\unc\s\p", r"\\?\GLOBALROOT\Device\Mup\s\p\a.exe", r"\\.\GLOBALROOT\Device\Mup\s\p", r"\??\UNC\s\p\a.exe", r"\\?\", r"\\.\", r"\\", r"\\.\pipe\x", r"\\?\C:", r"\\s@SSL\DavWWWRoot\a.exe"] { assert!(de_rede(p), "{p}"); }
        for p in [r"\\.\C:\a.exe", "//?/d:/a.exe", r"\??\C:\a.exe", r"\\?\Volume{0b1c}\a.exe", r"\SystemRoot\a.sys", r"\a\b.exe", r"C:\\a\b.exe", "a.exe", "", "é"] { assert!(!de_rede(p), "{p}"); }
    }
    #[test] fn intermediarios() { assert!(intermediario(r"C:\W\PowerShell.EXE") && intermediario("cmd")); assert!(!intermediario(r"C:\cmd\app.exe")); }
}
