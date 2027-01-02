//! O idioma dos textos. No código eles são escritos em inglês; cada outro idioma é um arquivo de `idiomas/`, com o inglês em uma
//! linha e a tradução na seguinte. Sem escolha sua, vale o idioma do Windows; o que faltar em um arquivo aparece em inglês.
//!
//! `unsafe` aqui: duas perguntas ao Windows sobre o idioma, com o espaço da resposta medido.
//!
//! `t!("Open")` traduz; `tf!("{n} of {}", n; total)` traduz e preenche, e a tradução pode mudar a ordem com `{0}`, `{1}`.
//! `marca!("Open")` só marca o texto de uma constante, onde não dá para traduzir: quem mostra passa por `t!`.
//! Um texto que em outro idioma muda conforme o assunto ganha um final que não aparece: `"Blocked|f"`.
use std::{
    collections::HashMap,
    fmt::{Display, Write},
    sync::{
        atomic::{AtomicU8, Ordering},
        LazyLock,
    },
};
use windows::{
    core::w,
    Win32::{Globalization::GetUserDefaultUILanguage, System::Registry::*},
};

use crate::tela::Preferencias;

#[macro_export]
macro_rules! t {
    ($e:expr) => {
        $crate::idioma::traduzir($e)
    };
}
#[macro_export]
macro_rules! tf {
    ($k:literal $(, $n:ident $(= $v:expr)? )* $(; $($p:expr),+)? $(,)?) => {
        $crate::idioma::montar(
            $crate::idioma::traduzir($k),
            &[$((stringify!($n), &$crate::valor!($n $(= $v)?) as &dyn ::std::fmt::Display)),*],
            &[$($(&$p as &dyn ::std::fmt::Display),+)?],
        )
    };
}
#[doc(hidden)]
#[macro_export]
macro_rules! valor {
    ($n:ident) => {
        $n
    };
    ($n:ident = $v:expr) => {
        $v
    };
}
#[macro_export]
macro_rules! marca {
    ($e:literal) => {
        $e
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Idioma {
    Ingles,
    Portugues,
}
impl Idioma {
    pub const TODOS: [Idioma; 2] = [Idioma::Ingles, Idioma::Portugues];
    pub fn sigla(self) -> &'static str {
        match self {
            Idioma::Ingles => "en",
            Idioma::Portugues => "pt-BR",
        }
    }
    /// No próprio idioma: quem procura o seu não sabe ler o dos outros.
    pub fn nome(self) -> &'static str {
        match self {
            Idioma::Ingles => "English",
            Idioma::Portugues => "Português",
        }
    }
    pub fn da_sigla(s: &str) -> Option<Idioma> {
        Idioma::TODOS.into_iter().find(|i| i.sigla().eq_ignore_ascii_case(s))
    }
    /// "pt-PT" e "pt" também servem para português: o país não importa.
    fn da_lista(l: &str) -> Option<Idioma> {
        l.split('\0').find_map(|s| {
            let s = s.split('-').next()?;
            Idioma::TODOS.into_iter().find(|i| i.sigla().split('-').next().is_some_and(|x| x.eq_ignore_ascii_case(s)))
        })
    }
    /// O primeiro que sabemos falar da sua lista em Configurações, Idioma. É o que o Windows entrega aos aplicativos, e vale mesmo
    /// quando as telas do próprio Windows estão em outro. Sem lista, o das telas.
    pub fn do_windows() -> Idioma {
        // Os dez bits de baixo são o idioma, sem o país: 0x16 é português.
        lista_do_windows().and_then(|l| Idioma::da_lista(&l)).unwrap_or_else(|| match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
            0x16 => Idioma::Portugues,
            _ => Idioma::Ingles,
        })
    }
}

/// A sua lista de idiomas no Windows, separada por `\0`, na ordem de preferência.
pub fn lista_do_windows() -> Option<String> {
    let mut b = [0u16; 512];
    let mut n = size_of_val(&b) as u32;
    let lugar = w!(r"Control Panel\International\User Profile");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, lugar, w!("Languages"), RRF_RT_REG_MULTI_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..n as usize / 2]))
}

type Tabela = HashMap<&'static str, &'static str>;
static PORTUGUES: LazyLock<Tabela> = LazyLock::new(|| ler(include_str!("../idiomas/pt-BR.txt")));
/// 0: ainda não olhou. Senão, o lugar em `Idioma::TODOS` mais 1.
static ATUAL: AtomicU8 = AtomicU8::new(0);

fn fixo(t: &str) -> &'static str {
    if !t.contains('\\') {
        return Box::leak(t.to_string().into_boxed_str());
    }
    let (mut r, mut c) = (String::new(), t.chars());
    while let Some(x) = c.next() {
        r.push(match (x == '\\').then(|| c.next()).flatten() {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some(o) => o,
            None => x,
        });
    }
    Box::leak(r.into_boxed_str())
}
fn ler(t: &'static str) -> Tabela {
    let mut m = Tabela::new();
    let mut l = t.trim_start_matches('\u{feff}').lines().filter(|l| !l.is_empty() && !l.starts_with("//"));
    while let (Some(en), Some(la)) = (l.next(), l.next()) {
        m.insert(if en.contains('\\') { fixo(en) } else { en }, if la.contains('\\') { fixo(la) } else { la });
    }
    m
}

/// O que você escolheu. `None`: o do Windows.
pub fn escolhido() -> Option<Idioma> {
    Idioma::da_sigla(&Preferencias::abrir("Idioma")?.texto("Idioma")?)
}
pub fn escolher(i: Option<Idioma>) {
    if let Some(p) = Preferencias::abrir("Idioma") {
        match i {
            Some(i) => p.gravar_texto("Idioma", i.sigla()),
            None => p.apagar("Idioma"),
        }
    }
    reler();
}
/// Outro programa do winshell pode ter trocado.
pub fn reler() {
    // Compilações de teste obedecem a uma variável: os testes conferem textos.
    let teste = if cfg!(debug_assertions) { std::env::var("WINSHELL_LANG").ok().and_then(|s| Idioma::da_sigla(&s)) } else { None };
    por(teste.or_else(escolhido).unwrap_or_else(Idioma::do_windows));
}
/// Só neste processo, sem guardar.
pub fn usar(i: Idioma) {
    por(i);
}
fn por(i: Idioma) {
    ATUAL.store(i as u8 + 1, Ordering::Relaxed);
}
pub fn atual() -> Idioma {
    match ATUAL.load(Ordering::Relaxed) {
        0 => {
            reler();
            atual()
        }
        n => Idioma::TODOS[n as usize - 1],
    }
}

/// Tira o final que só distingue um texto do outro.
fn limpo(k: &'static str) -> &'static str {
    match k.rsplit_once('|') {
        Some((antes, fim)) if !fim.is_empty() && fim.bytes().all(|b| b.is_ascii_lowercase()) => antes,
        _ => k,
    }
}
pub fn traduzir(k: &'static str) -> &'static str {
    match atual() {
        Idioma::Ingles => limpo(k),
        Idioma::Portugues => PORTUGUES.get(k).copied().unwrap_or_else(|| limpo(k)),
    }
}
/// Para os testes de tela: a tradução de um texto que apareceu em inglês com o programa em português. É o que acontece quando alguém
/// mostra o que só foi marcado com `marca!`. Uma palavra que também existe em português ("Total", "Data") não conta.
#[cfg(debug_assertions)]
pub fn sem_traduzir(t: &str) -> Option<&'static str> {
    static CRUS: LazyLock<Tabela> = LazyLock::new(|| {
        let certos: std::collections::HashSet<&str> = PORTUGUES.values().copied().collect();
        PORTUGUES.iter().map(|(k, v)| (limpo(k), *v)).filter(|(k, _)| k.len() > 2 && !certos.contains(k)).collect()
    });
    (atual() == Idioma::Portugues).then(|| CRUS.get(t).copied()).flatten()
}
/// Troca `{nome}`, `{}` e `{0}` pelos valores. Um marcador que não existe fica como está: um erro na tradução não derruba nada.
pub fn montar(modelo: &str, nomes: &[(&str, &dyn Display)], valores: &[&dyn Display]) -> String {
    let mut r = String::with_capacity(modelo.len() + 16);
    let (mut resto, mut n) = (modelo, 0);
    while let Some(i) = resto.find(['{', '}']) {
        r.push_str(&resto[..i]);
        let c = &resto[i..];
        if c.starts_with("{{") || c.starts_with("}}") {
            r.push_str(&c[..1]);
            resto = &c[2..];
            continue;
        }
        let fim = c.find('}').filter(|f| *f > 0);
        let v = fim.and_then(|f| {
            let nome = &c[1..f];
            if nome.is_empty() {
                n += 1;
                return valores.get(n - 1).copied();
            }
            match nome.parse::<usize>() {
                Ok(i) => valores.get(i).copied(),
                Err(_) => nomes.iter().find(|x| x.0 == nome).map(|x| x.1),
            }
        });
        match (v, fim) {
            (Some(v), Some(f)) => {
                let _ = write!(r, "{v}");
                resto = &c[f + 1..];
            }
            _ => {
                r.push_str(&c[..1]);
                resto = &c[1..];
            }
        }
    }
    r.push_str(resto);
    r
}

// Números ---------------------------------------------------------------------------------------------------------------------
/// "1.5" em inglês, "1,5" em português.
pub fn decimal(n: impl Display) -> String {
    match atual() {
        Idioma::Ingles => n.to_string(),
        Idioma::Portugues => n.to_string().replace('.', ","),
    }
}
/// O separador de milhares e o de decimais.
pub fn separadores() -> (char, char) {
    match atual() {
        Idioma::Ingles => (',', '.'),
        Idioma::Portugues => ('.', ','),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::{collections::HashSet, fs, path::Path};

    #[test]
    fn preenche() {
        let (nome, n) = ("foto.png", 3);
        assert_eq!(montar("{n} de {}: {nome}", &[("nome", &nome), ("n", &n)], &[&7]), "3 de 7: foto.png");
        assert_eq!(montar("{1}/{0} {{x}}", &[], &[&1, &2]), "2/1 {x}");
        // Um valor com chaves não é preenchido de novo, e um marcador errado não derruba.
        assert_eq!(montar("{} {} {z} {", &[], &[&"{}"]), "{} {} {z} {");
    }
    #[test]
    fn segue_a_lista_do_windows() {
        let l = |t| Idioma::da_lista(t);
        assert_eq!((l("pt-BR\0en-US\0\0"), l("en-GB\0pt-BR\0"), l("PT-pt\0")), (Some(Idioma::Portugues), Some(Idioma::Ingles), Some(Idioma::Portugues)));
        assert_eq!((l("de-DE\0pt\0"), l("ja\0"), l("")), (Some(Idioma::Portugues), None, None));
    }
    #[test]
    fn finais_somem() {
        assert_eq!((limpo("Blocked|f"), limpo("a | b"), limpo("A|B"), limpo("x|")), ("Blocked", "a | b", "A|B", "x|"));
        assert_eq!(fixo(r"a\tb\\c\n"), "a\tb\\c\n");
    }
    /// Com uma linha a mais ou a menos, daí em diante cada tradução seria o texto seguinte em inglês. E uma chave repetida esconde a outra.
    #[test]
    fn o_arquivo_esta_inteiro() {
        let t = include_str!("../idiomas/pt-BR.txt");
        let l: Vec<&str> = t.lines().filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
        assert_eq!(l.len() % 2, 0);
        let mut vistas = HashSet::new();
        let repetidas: Vec<_> = l.iter().step_by(2).filter(|k| !vistas.insert(**k)).collect();
        assert!(repetidas.is_empty(), "{repetidas:#?}");
        assert_eq!(vistas.len(), PORTUGUES.len());
        // Espaço no começo ou no fim só quando o inglês também tem: " · SSD".
        let pontas = |t: &str| (t.starts_with(' '), t.ends_with(' '));
        let tortas: Vec<_> = PORTUGUES.iter().filter(|(k, v)| v.is_empty() || pontas(k) != pontas(v)).collect();
        assert!(tortas.is_empty(), "{tortas:#?}");
    }
    #[test]
    fn acha_o_que_ficou_em_ingles() {
        usar(Idioma::Portugues);
        assert_eq!(sem_traduzir("Close"), Some("Fechar"));
        assert_eq!((sem_traduzir("Fechar"), sem_traduzir("nada disso"), sem_traduzir("")), (None, None, None));
        // "Blocked|f" na tela é só "Blocked".
        assert!(sem_traduzir("Blocked").is_some());
    }
    fn marcadores(t: &str) -> Vec<&str> {
        let mut v: Vec<&str> = t.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).map(|m| if m.parse::<usize>().is_ok() { "" } else { m }).collect();
        v.sort_unstable();
        v
    }
    fn arquivos(p: &Path, v: &mut Vec<String>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                arquivos(&p, v);
            } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("idioma.rs") {
                v.push(fs::read_to_string(p).unwrap());
            }
        }
    }
    /// Todo texto marcado no código tem tradução, com os mesmos marcadores, e a tabela não guarda o que ninguém usa.
    #[test]
    fn tabela_completa() {
        let mut fontes = vec![];
        arquivos(Path::new("src"), &mut fontes);
        let mut usados: HashSet<&'static str> = HashSet::new();
        for f in &fontes {
            for m in ["t!(", "tf!(", "marca!("] {
                for (i, _) in f.match_indices(m) {
                    if f[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let Some(r) = f[i + m.len()..].trim_start().strip_prefix('"') else { continue };
                    let mut fim = 0;
                    let b = r.as_bytes();
                    while b[fim] != b'"' {
                        fim += if b[fim] == b'\\' { 2 } else { 1 };
                    }
                    usados.insert(fixo(&r[..fim]));
                }
            }
        }
        assert!(usados.len() > 1000, "{}", usados.len());
        let mut faltam: Vec<_> = usados.iter().filter(|k| !PORTUGUES.contains_key(*k)).collect();
        faltam.sort_unstable();
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
        let mut sobram: Vec<_> = PORTUGUES.keys().filter(|k| !usados.contains(*k)).collect();
        sobram.sort_unstable();
        assert!(sobram.is_empty(), "sem uso: {sobram:#?}");
        let tortos: Vec<_> = PORTUGUES.iter().filter(|(k, v)| marcadores(k) != marcadores(v)).collect();
        assert!(tortos.is_empty(), "marcadores diferentes: {tortos:#?}");
    }
}
