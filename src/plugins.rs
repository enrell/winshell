//! Plugins da barra: um arquivo `.ini` por plugin em `~\.config\winshell\plugins`, com o comando que escreve o texto. A resposta
//! é uma linha de texto ou o mesmo JSON da waybar (`text`, `tooltip`, `class`), então muitos scripts dela servem aqui.
//! Um arquivo novo na pasta não roda sozinho: só depois que você o põe na barra.
use std::path::{Path, PathBuf};

pub const EXEMPLO: &str = marca!("# Sample winshell plugin. Copy this file to make your own.\r\n# The command writes one line: the text shown on the bar.\r\n# Waybar JSON works too: {\"text\": \"...\", \"tooltip\": \"...\", \"class\": \"good|warning|critical\"}\r\nname = Free space on C\r\ncommand = powershell -NoProfile -Command \"'{0:0} GB free' -f ((Get-PSDrive C).Free / 1GB)\"\r\n# How many seconds between runs. \"always\" keeps the command open and shows every line it writes.\r\ninterval = 300\r\n# What each click does (optional): click, right_click, middle_click, scroll_up, scroll_down\r\nclick = explorer C:\\\r\n");

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plugin {
    /// O nome do arquivo, sem `.ini`.
    pub chave: String,
    pub nome: String,
    pub comando: String,
    /// `None`: fica aberto e cada linha é uma resposta.
    pub intervalo: Option<u32>,
    pub clique: String,
    pub direito: String,
    pub meio: String,
    pub sobe: String,
    pub desce: String,
}
/// O que um plugin mostra agora.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saida {
    pub texto: String,
    pub dica: String,
    pub classe: Classe,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Classe {
    #[default]
    Comum,
    Bom,
    Aviso,
    Ruim,
}

pub fn pasta() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".config\winshell\plugins"))
}
pub fn de_texto(t: &str, chave: &str) -> Option<Plugin> {
    let mut p = Plugin { chave: chave.into(), nome: chave.into(), intervalo: Some(60), ..Default::default() };
    for l in t.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.starts_with(['#', ';', '['])) {
        let Some((k, v)) = l.split_once('=') else { continue };
        let v = v.trim();
        match k.trim().to_lowercase().as_str() {
            "name" | "nome" if !v.is_empty() => p.nome = v.chars().take(60).collect(),
            "command" | "comando" => p.comando = v.into(),
            "interval" | "intervalo" => p.intervalo = if v.eq_ignore_ascii_case("always") || v.eq_ignore_ascii_case("sempre") { None } else { Some(v.parse().unwrap_or(60).clamp(1, 86_400)) },
            "click" | "clique" => p.clique = v.into(),
            "right_click" | "clique_direito" => p.direito = v.into(),
            "middle_click" | "clique_meio" => p.meio = v.into(),
            "scroll_up" | "roda_cima" => p.sobe = v.into(),
            "scroll_down" | "roda_baixo" => p.desce = v.into(),
            _ => {}
        }
    }
    (!p.comando.is_empty()).then_some(p)
}
fn chave_boa(c: &str) -> bool {
    !c.is_empty() && c.len() < 80 && !c.contains(['\\', '/', ':', '\n', '|'])
}
pub fn ler(chave: &str) -> Option<Plugin> {
    let f = pasta()?.join(format!("{chave}.ini"));
    if !chave_boa(chave) || std::fs::metadata(&f).ok()?.len() > 64 * 1024 {
        return None;
    }
    de_texto(&String::from_utf8_lossy(&std::fs::read(f).ok()?), chave)
}
pub fn todos() -> Vec<Plugin> {
    let Some(d) = pasta().and_then(|p| std::fs::read_dir(p).ok()) else { return vec![] };
    let mut v: Vec<_> = d
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ini")))
        .filter_map(|p| ler(p.file_stem()?.to_str()?))
        .take(100)
        .collect();
    v.sort_by_key(|p| p.nome.to_lowercase());
    v
}
/// Cria a pasta e, se ela estiver vazia, o exemplo. Devolve a pasta.
pub fn preparar() -> std::io::Result<PathBuf> {
    let p = pasta().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(&p)?;
    if std::fs::read_dir(&p)?.next().is_none() {
        std::fs::write(p.join(t!("free-space.ini")), t!(EXEMPLO))?;
    }
    Ok(p)
}
/// O programa e o resto da linha. Um arquivo da pasta do plugin vale pelo nome; `.ps1` roda no PowerShell.
pub fn separar(linha: &str, pasta: &Path) -> (String, String) {
    let l = linha.trim();
    let (exe, resto) = match l.strip_prefix('"').and_then(|r| r.split_once('"')) {
        Some((e, r)) => (e, r.trim()),
        None => l.split_once(char::is_whitespace).map_or((l, ""), |(e, r)| (e, r.trim())),
    };
    let local = pasta.join(exe);
    let exe = if local.is_file() { local.to_string_lossy().into_owned() } else { exe.to_string() };
    if exe.to_lowercase().ends_with(".ps1") {
        return ("powershell.exe".into(), format!("-NoProfile -ExecutionPolicy Bypass -File \"{exe}\" {resto}").trim_end().into());
    }
    (exe, resto.into())
}

fn limpo(t: &str, n: usize, linhas: bool) -> String {
    t.chars().filter(|c| !c.is_control() || linhas && *c == '\n').collect::<String>().trim().chars().take(n).collect()
}
/// Uma linha escrita pelo plugin.
pub fn entender(linha: &str) -> Saida {
    let t = linha.trim();
    if t.starts_with('{') {
        if let Some(c) = json(t) {
            let v = |n: &str| c.iter().find(|x| x.0 == n).map_or("", |x| x.1.as_str());
            let classe = match v("class").to_lowercase().as_str() {
                "good" | "bom" => Classe::Bom,
                "warning" | "aviso" => Classe::Aviso,
                "critical" | "error" | "erro" | "ruim" => Classe::Ruim,
                _ => Classe::Comum,
            };
            return Saida { texto: limpo(v("text"), 80, false), dica: limpo(v("tooltip"), 600, true), classe };
        }
    }
    Saida { texto: limpo(t, 80, false), ..Default::default() }
}
/// Só o que se usa aqui: um objeto, os textos e números dele. De uma lista vale o primeiro texto; objetos de dentro são pulados.
fn json(t: &str) -> Option<Vec<(String, String)>> {
    struct L<'a>(std::iter::Peekable<std::str::Chars<'a>>);
    impl L<'_> {
        fn vao(&mut self) {
            while self.0.next_if(|c| c.is_whitespace()).is_some() {}
        }
        fn quer(&mut self, c: char) -> Option<()> {
            self.vao();
            self.0.next_if_eq(&c).map(|_| ())
        }
        fn texto(&mut self) -> Option<String> {
            self.quer('"')?;
            let mut s = String::new();
            loop {
                match self.0.next()? {
                    '"' => return Some(s),
                    '\\' => match self.0.next()? {
                        'n' => s.push('\n'),
                        't' => s.push(' '),
                        'r' | 'b' | 'f' => {}
                        'u' => {
                            let mut u = vec![self.quatro()?];
                            if (0xD800..0xDC00).contains(&u[0]) && self.0.next_if_eq(&'\\').is_some() {
                                self.0.next_if_eq(&'u')?;
                                u.push(self.quatro()?);
                            }
                            s += &String::from_utf16_lossy(&u);
                        }
                        c => s.push(c),
                    },
                    c => s.push(c),
                }
            }
        }
        fn quatro(&mut self) -> Option<u16> {
            let h: String = (0..4).map_while(|_| self.0.next()).collect();
            u16::from_str_radix(&h, 16).ok().filter(|_| h.len() == 4)
        }
        fn valor(&mut self, fundo: u8) -> Option<String> {
            self.vao();
            if fundo > 8 {
                return None;
            }
            match *self.0.peek()? {
                '"' => self.texto(),
                '[' => {
                    self.0.next();
                    let mut primeiro = String::new();
                    while self.quer(']').is_none() {
                        let v = self.valor(fundo + 1)?;
                        if primeiro.is_empty() {
                            primeiro = v;
                        }
                        if self.quer(',').is_none() {
                            self.quer(']')?;
                            break;
                        }
                    }
                    Some(primeiro)
                }
                '{' => self.objeto(fundo + 1).map(|_| String::new()),
                _ => {
                    let mut s = String::new();
                    while let Some(c) = self.0.next_if(|c| c.is_alphanumeric() || "+-.".contains(*c)) {
                        s.push(c);
                    }
                    (!s.is_empty()).then(|| if s == "null" { String::new() } else { s })
                }
            }
        }
        fn objeto(&mut self, fundo: u8) -> Option<Vec<(String, String)>> {
            self.quer('{')?;
            let mut v = vec![];
            while self.quer('}').is_none() {
                self.vao();
                let k = self.texto()?;
                self.quer(':')?;
                v.push((k, self.valor(fundo)?));
                if self.quer(',').is_none() {
                    self.quer('}')?;
                    break;
                }
            }
            Some(v)
        }
    }
    L(t.chars().peekable()).objeto(0)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn arquivo() {
        let p = de_texto("# oi\nNome = Clima\ncomando = clima.ps1 -c \"a = b\"\nintervalo = sempre\nclique=notepad\n", "c").unwrap();
        assert_eq!((p.nome.as_str(), p.comando.as_str(), p.intervalo, p.clique.as_str()), ("Clima", "clima.ps1 -c \"a = b\"", None, "notepad"));
        assert_eq!(de_texto("comando=x\nintervalo=0", "c").unwrap().intervalo, Some(1));
        assert_eq!(de_texto("nome=x", "c"), None);
        assert!(de_texto(EXEMPLO, "e").is_some());
        assert!(!chave_boa(r"..\x") && !chave_boa("") && chave_boa("meu clima"));
    }
    #[test]
    fn comando() {
        let d = Path::new(r"C:\nao-existe");
        assert_eq!(separar("  cmd /c echo oi ", d), ("cmd".into(), "/c echo oi".into()));
        assert_eq!(separar(r#""C:\a b\x.exe" -1 "z z""#, d), (r"C:\a b\x.exe".into(), r#"-1 "z z""#.into()));
        assert_eq!(separar("a.ps1", d).0, "powershell.exe");
    }
    #[test]
    fn respostas() {
        assert_eq!(entender("  21 °C \u{7}").texto, "21 °C");
        let s = entender(r#"{"text":"\u00e9 \ud83d\ude00","tooltip":"a\nb","class":["critical","x"],"percentage":12,"mais":{"a":[1,{"b":null}]}}"#);
        assert_eq!((s.texto.as_str(), s.dica.as_str(), s.classe), ("é 😀", "a\nb", Classe::Ruim));
        // Quebrado: aparece como veio, para dar para ver o erro.
        for t in ["{", "{\"text\":", "{\"text\":\"a\"", "{]", "{\"a\":\"\\u12\"}"] {
            assert_eq!(entender(t).texto, t.trim());
        }
        assert_eq!(entender(&"x".repeat(500)).texto.len(), 80);
        assert!(json(&("{\"a\":".to_string() + &"[".repeat(50_000))).is_none());
    }
    /// Com qualquer nome que passe, o arquivo está na pasta dos plugins, e não em outro lugar.
    #[test]
    fn a_chave_nunca_sai_da_pasta() {
        let mut s = 99u32;
        let mut acaso = |n: usize| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 16) as usize % n
        };
        let letras = ['a', 'é', '.', ' ', '\\', '/', ':', '|', '\n', '"', 'C', '~'];
        let pasta = Path::new(r"C:\p");
        let mut boas = 0;
        for _ in 0..20_000 {
            let c: String = (0..acaso(6)).map(|_| letras[acaso(letras.len())]).collect();
            if chave_boa(&c) {
                boas += 1;
                let f = pasta.join(format!("{c}.ini"));
                assert_eq!((f.parent(), f.file_stem().and_then(|n| n.to_str())), (Some(pasta), Some(c.as_str())));
            }
        }
        assert!(boas > 1000);
        assert!(chave_boa(&"x".repeat(79)) && !chave_boa(&"x".repeat(80)));
    }
    /// O programa da pasta do plugin vale pelo nome, com espaços e tudo; uma linha torta nunca derruba a barra.
    #[test]
    fn o_programa_da_pasta() {
        let d = std::env::temp_dir().join(format!("winshell-plugins-{}", std::process::id()));
        std::fs::create_dir_all(d.join("cmd")).unwrap();
        for f in ["meu clima.ps1", "hora.exe"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let na = |f: &str| d.join(f).to_string_lossy().into_owned();
        assert_eq!(separar("hora.exe  -1 ", &d), (na("hora.exe"), "-1".into()));
        assert_eq!(separar(r#""meu clima.ps1" -c "a b""#, &d), ("powershell.exe".into(), format!(r#"-NoProfile -ExecutionPolicy Bypass -File "{}" -c "a b""#, na("meu clima.ps1"))));
        // Uma pasta com o nome do programa não é o programa.
        assert_eq!(separar("cmd /c dir", &d), ("cmd".into(), "/c dir".into()));
        for (torta, exe) in [("", ""), ("   ", ""), ("\"", "\""), ("\"\"", ""), ("\"a b", "\"a"), ("\u{e9}", "\u{e9}"), ("x\ty", "x")] {
            assert_eq!(separar(torta, &d).0, exe, "{torta:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
