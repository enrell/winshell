//! Legendas em texto: .srt, .vtt e .ass, soltas ou de dentro de um .mkv. Só o que se lê; cores e posições ficam de fora. Só contas.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Fala {
    pub de: f64,
    pub ate: f64,
    pub texto: String,
}

/// "01:02:03,450", "02:03.45" ou "3.5", em segundos.
fn hora(t: &str) -> Option<f64> {
    let mut s = 0.0;
    let mut n = 0;
    for p in t.trim().replace(',', ".").split(':') {
        let v: f64 = p.trim().parse().ok()?;
        s = s * 60.0 + v;
        n += 1;
    }
    (n <= 3 && s >= 0.0).then_some(s)
}
/// Tira <i>, <font …> e {\an8}, e troca as entidades mais comuns.
fn limpar(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    let mut resto = t;
    while let Some(i) = resto.find(['<', '{']) {
        let (antes, daqui) = resto.split_at(i);
        v.push_str(antes);
        let marca = daqui.starts_with('{') && daqui[1..].starts_with('\\') || daqui.starts_with('<') && daqui[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
        match daqui.find(if daqui.starts_with('<') { '>' } else { '}' }).filter(|_| marca) {
            Some(f) => resto = &daqui[f + 1..],
            None => {
                v.push_str(&daqui[..1]);
                resto = &daqui[1..];
            }
        }
    }
    v.push_str(resto);
    let v = v.replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&");
    v.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}
/// O texto de uma fala de .ass: quebras próprias e desenhos, que não são texto.
pub fn de_ass(t: &str) -> String {
    // `{\p1}` começa um desenho feito de coordenadas.
    if let Some(i) = t.find("\\p") {
        if t[i + 2..].starts_with(|c: char| ('1'..='9').contains(&c)) {
            return String::new();
        }
    }
    limpar(&t.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " "))
}
fn srt(t: &str) -> Vec<Fala> {
    let mut v = vec![];
    let linhas: Vec<&str> = t.lines().collect();
    let tempo = |l: &str| {
        let (a, b) = l.split_once("-->")?;
        // Depois da hora final o .vtt pode dizer a posição.
        Some((hora(a)?, hora(b.split_whitespace().next()?)?))
    };
    let mut i = 0;
    while i < linhas.len() {
        let Some((de, ate)) = tempo(linhas[i]) else {
            i += 1;
            continue;
        };
        i += 1;
        let ini = i;
        while i < linhas.len() && !linhas[i].trim().is_empty() && tempo(linhas[i]).is_none() {
            i += 1;
        }
        let texto = limpar(&linhas[ini..i].join("\n"));
        if !texto.is_empty() && ate > de {
            v.push(Fala { de, ate, texto });
        }
    }
    v
}
fn ass(t: &str) -> Vec<Fala> {
    let mut campos: Vec<String> = ["layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect", "text"].map(String::from).to_vec();
    let mut eventos = false;
    let mut v = vec![];
    for l in t.lines().map(str::trim) {
        if l.starts_with('[') {
            eventos = l.eq_ignore_ascii_case("[events]");
        } else if let Some(f) = l.strip_prefix("Format:").filter(|_| eventos) {
            campos = f.split(',').map(|c| c.trim().to_lowercase()).collect();
        } else if let Some(d) = l.strip_prefix("Dialogue:").filter(|_| eventos) {
            let p: Vec<&str> = d.splitn(campos.len(), ',').collect();
            let c = |n: &str| campos.iter().position(|x| x == n).and_then(|i| p.get(i)).copied();
            if let (Some(de), Some(ate), Some(t)) = (c("start").and_then(hora), c("end").and_then(hora), c("text")) {
                let texto = de_ass(t);
                if !texto.is_empty() && ate > de {
                    v.push(Fala { de, ate, texto });
                }
            }
        }
    }
    v
}
/// Pela ordem do tempo, sem repetidas: um .ass costuma desenhar a mesma fala duas vezes, uma para a sombra.
pub fn arrumar(v: &mut Vec<Fala>) {
    v.sort_by(|a, b| a.de.total_cmp(&b.de));
    v.dedup();
}
pub fn ler(t: &str) -> Vec<Fala> {
    let mut v = if t.lines().any(|l| l.trim().eq_ignore_ascii_case("[events]")) { ass(t) } else { srt(t) };
    arrumar(&mut v);
    v
}
pub fn abrir(p: &Path) -> Option<Vec<Fala>> {
    // Nenhuma legenda chega perto disso; um arquivo enorme com esse nome é outra coisa.
    if std::fs::metadata(p).ok()?.len() > 16 << 20 {
        return None;
    }
    let l = winshell::texto::decodificar(&std::fs::read(p).ok()?);
    // O leitor de textos guarda as quebras só como CR.
    Some(ler(&String::from_utf16_lossy(&l.texto).replace("\r\n", "\n").replace('\r', "\n"))).filter(|v| !v.is_empty())
}
/// O que está sendo dito agora. Falas ao mesmo tempo aparecem juntas, na ordem em que começaram.
pub fn agora(v: &[Fala], t: f64) -> String {
    let fim = v.partition_point(|f| f.de <= t);
    // Falas longas podem ter começado bem antes, mas não mais que isso.
    let v: Vec<&str> = v[fim.saturating_sub(40)..fim].iter().filter(|f| f.ate > t).map(|f| f.texto.as_str()).collect();
    v[v.len().saturating_sub(3)..].join("\n")
}
/// Quando o texto muda de novo, para acordar só na hora.
#[cfg(test)]
fn proxima(v: &[Fala], t: f64) -> Option<f64> {
    v.iter().flat_map(|f| [f.de, f.ate]).filter(|x| *x > t).min_by(f64::total_cmp)
}

pub const EXTENSOES: [&str; 4] = ["srt", "vtt", "ass", "ssa"];
pub fn e_legenda(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSOES.contains(&e.to_lowercase().as_str()))
}
/// As legendas soltas de um vídeo: mesmo nome, com ou sem a língua no fim, ao lado dele ou em uma pasta de legendas.
pub fn ao_lado(video: &Path) -> Vec<(PathBuf, String)> {
    let (Some(d), Some(nome)) = (video.parent(), video.file_stem().map(|n| n.to_string_lossy().to_lowercase())) else { return vec![] };
    let mut v = vec![];
    for sub in ["", "Subs", "Subtitles", "Legendas"] {
        for e in std::fs::read_dir(d.join(sub)).into_iter().flatten().flatten() {
            let p = e.path();
            let Some(n) = p.file_stem().map(|n| n.to_string_lossy().into_owned()).filter(|_| e_legenda(&p)) else { continue };
            // "Filme 1" não pode levar a legenda de "Filme 10".
            if let Some(r) = n.to_lowercase().strip_prefix(&nome).filter(|r| r.is_empty() || r.starts_with(['.', '_', '-', ' ', '['])) {
                let lingua = n[n.len() - r.len()..].trim_matches(['.', '_', '-', ' ', '[', ']']).to_string();
                v.push((p, lingua));
            }
        }
    }
    v.sort();
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    fn f(de: f64, ate: f64, t: &str) -> Fala {
        Fala { de, ate, texto: t.into() }
    }
    #[test]
    fn le_srt_e_vtt() {
        let t = "1\n00:00:01,000 --> 00:00:03,500\n<i>Olá</i> {\\an8}mundo\n\n2\n00:00:04,000 --> 00:00:05,000\n3 < 4 &amp; 5\nsegunda linha\n\n3\n01:00:00,000 --> 00:00:00,000\nao contrário\n";
        assert_eq!(ler(t), [f(1.0, 3.5, "Olá mundo"), f(4.0, 5.0, "3 < 4 & 5\nsegunda linha")]);
        let v = "WEBVTT\n\nNOTE nada\n\n00:02.000 --> 00:03.000 align:start position:10%\n<c.cor>Oi</c>\n";
        assert_eq!(ler(v), [f(2.0, 3.0, "Oi")]);
        // Sem linha vazia entre as falas.
        assert_eq!(ler("00:01 --> 00:02\na\n00:02 --> 00:03\nb").len(), 2);
        assert!(ler("qualquer coisa").is_empty());
    }
    #[test]
    fn le_ass() {
        let t = "[Script Info]\n[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:01.50,0:00:02.00,Default,{\\b1}Um, dois{\\b0}\\Ntrês\nDialogue: 1,0:00:01.50,0:00:02.00,Default,{\\b1}Um, dois{\\b0}\\Ntrês\nDialogue: 0,0:00:03.00,0:00:04.00,Default,{\\p1}m 0 0 l 1 1{\\p0}\nComment: 0,0:00:03.00,0:00:04.00,Default,nada\n";
        assert_eq!(ler(t), [f(1.5, 2.0, "Um, dois\ntrês")]);
        assert_eq!(de_ass("{\\pos(1,2)}placa"), "placa");
    }
    #[test]
    fn fala_da_vez() {
        let v = [f(1.0, 5.0, "a"), f(2.0, 3.0, "b"), f(6.0, 7.0, "c")];
        assert_eq!((agora(&v, 0.5), agora(&v, 2.5), agora(&v, 3.0), agora(&v, 5.5)), ("".into(), "a\nb".into(), "a".into(), "".into()));
        assert_eq!(proxima(&v, 2.5), Some(3.0));
        assert_eq!(agora(&[], 1.0), "");
    }
    #[test]
    fn acha_as_soltas() {
        let d = std::env::temp_dir().join(format!("winshell-legenda-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Subs")).unwrap();
        for n in ["Filme 1.srt", "Filme 1.pt-BR.srt", "Filme 10.srt", "Filme 1.txt", "Subs/filme 1_eng.ass"] {
            std::fs::write(d.join(n), "00:01 --> 00:02\nação\n").unwrap();
        }
        let mut l: Vec<_> = ao_lado(&d.join("Filme 1.mkv")).into_iter().map(|x| x.1).collect();
        l.sort();
        assert_eq!(l, ["", "eng", "pt-BR"]);
        assert_eq!(abrir(&d.join("Filme 1.srt")).unwrap()[0].texto, "ação");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
