//! Legendas em texto: .srt, .vtt e .ass, soltas ou de dentro de um .mkv. Só o que se lê; cores e posições ficam de fora. Só contas.
use crate::fila::{self, Tipo};
use std::path::{Path, PathBuf};
use winshell::texto::{decodificar, Codificacao};

/// Nenhum filme chega perto disso: o resto de um arquivo feito para encher a memória fica de fora.
pub const MAXIMO: usize = 200_000;
/// Letras de uma fala. Mais do que isso não cabe na tela, e medir milhões delas a travaria.
const FALA: usize = 2000;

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
    (n <= 3 && s >= 0.0 && s.is_finite()).then_some(s)
}
/// A hora de cada palavra, nas legendas automáticas: "00:00:02.560>…".
fn hora_de_palavra(t: &str) -> bool {
    let depois = t.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':' || c == '.');
    depois.starts_with('>') && t[..t.len() - depois.len()].contains(':')
}
/// Tira <i>, <font …>, <00:00:02.560> e {\an8}, e troca as entidades mais comuns e o que sobra de quem converteu de .ass.
pub fn limpar(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    let mut resto = t;
    // Onde já não há fechamento não se procura de novo: um arquivo só de marcas abertas levaria minutos.
    let mut sem = [false; 2];
    while let Some(i) = resto.find(['<', '{']) {
        let (antes, daqui) = resto.split_at(i);
        v.push_str(antes);
        let (chave, dentro) = (daqui.starts_with('{'), &daqui[1..]);
        let marca = if chave { dentro.starts_with('\\') } else { dentro.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') || hora_de_palavra(dentro) };
        let fim = if marca && !sem[chave as usize] { dentro.find(if chave { '}' } else { '>' }) } else { None };
        sem[chave as usize] |= marca && fim.is_none();
        if let Some(f) = fim {
            resto = &dentro[f + 1..];
        } else {
            v.push_str(&daqui[..1]);
            resto = dentro;
        }
    }
    v.push_str(resto);
    let v = v.replace("\\N", "\n").replace("\\h", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&");
    let mut v = v.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    if let Some((i, _)) = v.char_indices().nth(FALA) {
        v.truncate(i);
    }
    v
}
/// O texto de uma fala de .ass. Entre chaves só há comandos e notas de quem traduziu, e um desenho é feito de coordenadas, que não são texto.
pub fn de_ass(t: &str) -> String {
    let (mut v, mut resto, mut desenho) = (String::with_capacity(t.len()), t, false);
    while let Some((antes, daqui)) = resto.split_once('{') {
        let Some((dentro, depois)) = daqui.split_once('}') else { break };
        if !desenho {
            v.push_str(antes);
        }
        // `\p1` começa um desenho e `\p0` o termina; `\pos` e `\pbo` são outra coisa.
        for c in dentro.split('\\').skip(1).filter_map(|c| c.strip_prefix('p')) {
            match c.trim_start().bytes().next() {
                Some(b'0') => desenho = false,
                Some(b'1'..=b'9') => desenho = true,
                _ => {}
            }
        }
        resto = depois;
    }
    if !desenho {
        v.push_str(resto);
    }
    limpar(&v.replace("\\n", "\n"))
}
fn srt(t: &str) -> Vec<Fala> {
    let tempo = |l: &str| {
        let (a, b) = l.split_once("-->")?;
        // Depois da hora final o .vtt pode dizer a posição.
        Some((hora(a)?, hora(b.split_whitespace().next()?)?))
    };
    let numero = |l: &str| !l.trim().is_empty() && l.trim().bytes().all(|b| b.is_ascii_digit());
    let mut v = vec![];
    let mut linhas = t.lines().peekable();
    let mut antes = "";
    while let Some(l) = linhas.next().filter(|_| v.len() < MAXIMO) {
        let Some((de, ate)) = tempo(l) else {
            antes = l;
            continue;
        };
        let numerada = numero(std::mem::take(&mut antes));
        let mut fala = vec![];
        // Uma linha com um espaço ainda é da fala: a primeira das automáticas do YouTube começa assim.
        while let Some(l) = linhas.next_if(|l| !l.is_empty() && tempo(l).is_none()) {
            fala.push(l);
        }
        // Sem a linha vazia entre as duas, o número da próxima veio junto.
        if numerada && linhas.peek().is_some_and(|l| !l.is_empty()) && fala.last().is_some_and(|l| numero(l)) {
            antes = fala.pop().unwrap_or_default();
        }
        let texto = limpar(&fala.join("\n"));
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
            // São dez. Cada fala procura os seus nesta lista.
            campos = f.split(',').take(30).map(|c| c.trim().to_lowercase()).collect();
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
        if v.len() == MAXIMO {
            break;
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
/// Quase todos os acentos estão em UTF-8: o que não está é estrago, e não outra codificação.
fn quase_utf8(b: &[u8]) -> bool {
    let (mut certos, mut estragos) = (0, 0);
    for p in b.utf8_chunks() {
        certos += p.valid().chars().filter(|c| !c.is_ascii()).count();
        estragos += !p.invalid().is_empty() as usize;
    }
    certos > estragos * 4
}
/// O texto de um arquivo. Um byte estragado custa só a letra dele, e não os acentos da legenda inteira.
fn decifrar(mut b: &[u8]) -> String {
    // Cortado no meio de uma letra de dois bytes.
    if b.len() % 2 == 1 && (b.starts_with(b"\xFF\xFE") || b.starts_with(b"\xFE\xFF")) {
        b = &b[..b.len() - 1];
    }
    let l = decodificar(b);
    let marcado = b.strip_prefix(b"\xEF\xBB\xBF");
    let t = if l.cod == Codificacao::Ansi && (marcado.is_some() || quase_utf8(b)) { String::from_utf8_lossy(marcado.unwrap_or(b)).into_owned() } else { String::from_utf16_lossy(&l.texto) };
    // O leitor de textos guarda as quebras só como CR.
    t.replace("\r\n", "\n").replace('\r', "\n")
}
pub fn abrir(p: &Path) -> Option<Vec<Fala>> {
    // Nenhuma legenda chega perto disso; um arquivo enorme com esse nome é outra coisa.
    if std::fs::metadata(p).ok()?.len() > 16 << 20 {
        return None;
    }
    Some(ler(&decifrar(&std::fs::read(p).ok()?))).filter(|v| !v.is_empty())
}
/// O que está sendo dito agora. Falas ao mesmo tempo aparecem juntas, na ordem em que começaram.
pub fn agora(v: &[Fala], t: f64) -> String {
    let fim = v.partition_point(|f| f.de <= t);
    let mut s: Vec<&str> = vec![];
    // Todas as anteriores: em um anime, dezenas de placas podem começar depois de uma fala que ainda não acabou.
    for f in v[..fim].iter().rev().filter(|f| f.ate > t) {
        // A mesma placa vem em várias camadas.
        if !s.contains(&f.texto.as_str()) {
            s.push(&f.texto);
        }
        if s.len() == 3 {
            break;
        }
    }
    s.reverse();
    s.join("\n")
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
/// O que sobra do nome `n` depois do nome do vídeo, sem olhar maiúsculas. "Filme 1" não pode levar a legenda de "Filme 10".
fn resto<'a>(n: &'a str, video: &str) -> Option<&'a str> {
    let mut n = n.chars();
    // Letra a letra: algumas mudam de tamanho ao virar minúsculas, e cortar pela conta errada cairia no meio de outra.
    for v in video.chars() {
        n.next().filter(|c| *c == v || c.to_lowercase().eq(v.to_lowercase()))?;
    }
    Some(n.as_str()).filter(|r| r.is_empty() || r.starts_with(['.', '_', '-', ' ', '[']))
}
/// As legendas soltas de um vídeo: mesmo nome, com ou sem a língua no fim, ao lado dele ou em uma pasta de legendas.
pub fn ao_lado(video: &Path) -> Vec<(PathBuf, String)> {
    let Some(d) = video.parent() else { return vec![] };
    let nome = fila::nome(video);
    let ver = |sub: &str| std::fs::read_dir(d.join(sub)).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let perto = ver("");
    // "Shrek 2.srt" também começa com "Shrek", mas é do outro filme.
    let outros: Vec<_> = perto.iter().filter(|p| fila::tipo(p) == Some(Tipo::Video)).map(|p| fila::nome(p)).filter(|n| resto(n, &nome).is_some_and(|r| !r.is_empty())).collect();
    let mut v = vec![];
    for p in perto.into_iter().chain(["Subs", "Subtitles", "Legendas"].into_iter().flat_map(ver)).filter(|p| e_legenda(p)) {
        let n = fila::nome(&p);
        if let Some(r) = resto(&n, &nome).filter(|_| !outros.iter().any(|o| resto(&n, o).is_some())) {
            v.push((p, r.trim_matches(['.', '_', '-', ' ', '[', ']']).to_string()));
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
    fn desenhos_e_notas_do_ass_nao_aparecem() {
        for (t, quer) in [
            (r"{\pos(0,0)\p1}m 0 0 l 10 10", ""),
            (r"antes {\p2\c&H00&}m 1 1 l 2 2{\p0}depois", "antes depois"),
            (r"{\p1}m 0 0{\c&HFF&} l 5 5{\p0}", ""),
            // `\pos` e `\pbo` não são `\p`.
            (r"{\pbo5\pos(1,2)}placa", "placa"),
            ("Oi{nota de quem traduziu}, você", "Oi, você"),
            (r"{\an8}a{\i1}b{\i0}", "ab"),
            (r"um\Ndois\htrês", "um\ndois três"),
            // Uma chave que não se fecha é texto.
            ("chave { solta", "chave { solta"),
        ] {
            assert_eq!(de_ass(t), quer, "{t}");
        }
        // Em .srt, chaves sem comando são texto, e sobra algo de quem converteu de .ass.
        assert_eq!(ler("00:01 --> 00:02\n{risos}\\hah{\\an8}\\Nah\n")[0].texto, "{risos} ah\nah");
    }
    /// A legenda automática marca a hora de cada palavra, e a primeira linha da primeira fala é só um espaço.
    #[test]
    fn vtt_do_youtube() {
        let t = "WEBVTT\nKind: captions\nLanguage: en\n\n00:00:00.160 --> 00:00:02.550 align:start position:0%\n \nwe<00:00:00.320><c> are</c><00:00:00.480><c> going</c>\n\n00:00:02.550 --> 00:00:02.560 align:start position:0%\nwe are going\n \n\n00:00:02.560 --> 00:00:04.309 align:start position:0%\nwe are going\nto<00:00:02.720><c> do</c>\n";
        assert_eq!(ler(t), [f(0.16, 2.55, "we are going"), f(2.55, 2.56, "we are going"), f(2.56, 4.309, "we are going\nto do")]);
        assert_eq!(ler("00:01 --> 00:02\n<3 às <10:30 de <2>\n")[0].texto, "<3 às <10:30 de <2>");
    }
    /// Sem a linha vazia, ou com um espaço nela, o número da próxima fala vinha junto.
    #[test]
    fn srt_sem_linha_vazia() {
        let quer = [f(1.0, 2.0, "a"), f(2.0, 3.0, "b\n42"), f(3.0, 4.0, "c")];
        assert_eq!(ler("1\n00:01 --> 00:02\na\n2\n00:02 --> 00:03\nb\n42\n3\n00:03 --> 00:04\nc"), quer);
        assert_eq!(ler("1\n00:01 --> 00:02\na\n \n2\n00:02 --> 00:03\nb\n42\n\t\n3\n00:03 --> 00:04\nc"), quer);
        // Com a linha vazia, ou em um arquivo sem números, o que vem antes da hora é fala.
        assert_eq!(ler("1\n00:01 --> 00:02\n42\n\n2\n00:02 --> 00:03\nb"), [f(1.0, 2.0, "42"), f(2.0, 3.0, "b")]);
        assert_eq!(ler("00:01 --> 00:02\n10\n00:02 --> 00:03\n9"), [f(1.0, 2.0, "10"), f(2.0, 3.0, "9")]);
    }
    #[test]
    fn horas_sem_sentido_ficam_de_fora() {
        for h in ["nan", "inf", "-1", "1:2:3:4", "1e999", "", "a:b", "00:00:0x"] {
            assert!(ler(&format!("00:01 --> {h}\na\n")).is_empty() && ler(&format!("{h} --> 99:00:00\na\n")).is_empty(), "{h}");
        }
        // Fora de ordem no arquivo, em ordem na tela.
        let v = ler("00:05 --> 00:06\nb\n\n00:01 --> 00:02\na\n\n00:05 --> 00:06\nb\n");
        assert_eq!(v, [f(1.0, 2.0, "a"), f(5.0, 6.0, "b")]);
    }
    /// Um anime troca dezenas de placas enquanto alguém fala.
    #[test]
    fn fala_longa_embaixo_de_muitas_placas() {
        let mut v = vec![f(10.0, 20.0, "fala")];
        v.extend((0..60).map(|i| f(10.0 + i as f64 * 0.1, 10.05 + i as f64 * 0.1, "placa")));
        arrumar(&mut v);
        assert_eq!((agora(&v, 18.0), agora(&v, 10.01), agora(&v, 20.0)), ("fala".into(), "fala\nplaca".into(), "".into()));
        // A mesma placa desenhada em camadas não toma o lugar da fala.
        let mut v = vec![f(1.0, 5.0, "fala")];
        v.extend(["Padaria", "Aberto"].repeat(5).into_iter().map(|t| f(2.0, 4.0, t)));
        arrumar(&mut v);
        assert_eq!((agora(&v, 3.0), agora(&v, 4.5)), ("fala\nPadaria\nAberto".into(), "fala".into()));
    }
    /// Um arquivo feito para travar: milhões de marcas que nunca se fecham.
    #[test]
    fn marcas_sem_fim_nao_travam() {
        let t = std::time::Instant::now();
        for m in ["<", "<a", "{\\", "<a{\\", "<0:"] {
            let x = m.repeat(300_000);
            assert!(ler(&format!("00:01 --> 00:02\n{x}\n")).len() == 1 && !de_ass(&x).is_empty(), "{m}");
        }
        let campos = format!("[Events]\nFormat: Start, End, Text{}\n{}", ",a".repeat(300_000), "Dialogue: 0:01,0:02,a\n".repeat(300_000));
        assert_eq!(ler(&campos).len(), 1);
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    }
    /// Cortado em cada ponto, e com cada byte trocado pelos que mais atrapalham: nunca derruba, e nunca sai muito mais do que entrou.
    #[test]
    fn arquivo_estragado_nao_derruba() {
        let t = std::time::Instant::now();
        for a in [
            "1\n00:00:01,000 --> 00:00:02,500\n<i>Oi</i> {\\an8}você &amp; eu\n2\n00:02 --> 00:03\nção\n\n",
            "WEBVTT\n\n00:01.000 --> 00:02.000 line:0\n \n<v Ana>um<00:00:01.500> dois\n\n",
            "[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:01.00,0:00:02.00,{\\p1}m 0 0{\\p0}Oi\\N{nota}você, não\n",
        ] {
            let a = a.as_bytes();
            assert!(!ler(&decifrar(a)).is_empty());
            for i in 0..a.len() {
                let trocas = b"\0\n\r <>{}\\:,-9\x80\xC3\xFF".iter().map(|x| [&a[..i], &[*x], &a[i + 1..]].concat());
                for b in trocas.chain([a[..i].to_vec()]) {
                    let v = ler(&decifrar(&b));
                    assert!(v.iter().all(|f| f.ate > f.de && !f.texto.is_empty()) && v.iter().map(|f| f.texto.len()).sum::<usize>() <= b.len() * 3, "{i}: {v:?}");
                }
            }
        }
        // Uma fala do tamanho do arquivo não chega inteira à tela.
        assert_eq!(ler(&format!("00:01 --> 00:02\n{}\n", "é".repeat(100_000)))[0].texto.chars().count(), FALA);
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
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
    fn soltas(pasta: &str, arquivos: &[&str], video: &str) -> Vec<String> {
        let d = std::env::temp_dir().join(format!("winshell-legenda-{pasta}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in arquivos {
            std::fs::write(d.join(n), "00:01 --> 00:02\nação\n").unwrap();
        }
        let v = ao_lado(&d.join(video)).into_iter().map(|x| x.1).collect();
        std::fs::remove_dir_all(&d).unwrap();
        v
    }
    /// "Shrek 2.srt" começa com "Shrek", mas é do outro filme.
    #[test]
    fn a_legenda_e_do_video_de_nome_mais_parecido() {
        let a = ["Shrek.mkv", "Shrek 2.mkv", "Shrek 2.pt-BR.srt", "Shrek 2.srt", "Shrek.en.srt", "Shrek.srt"];
        assert_eq!(soltas("shrek", &a, "Shrek.mkv"), ["en", ""]);
        assert_eq!(soltas("shrek2", &a, "Shrek 2.mkv"), ["pt-BR", ""]);
        // Sem o outro filme ali, ela ainda serve.
        assert_eq!(soltas("shrek3", &["Shrek.mkv", "Shrek 2.srt"], "Shrek.mkv"), ["2"]);
    }
    /// Há letras que mudam de tamanho ao virar minúsculas, e o corte caía no meio de outra.
    #[test]
    fn nomes_com_letras_que_crescem() {
        assert_eq!(soltas("turco", &["Kara Türkü.İngilizce.srt", "KARA TÜRKÜ.ẞİĞ.ass"], "Kara Türkü.mkv"), ["ẞİĞ", "İngilizce"]);
    }
    #[test]
    fn um_byte_estragado_nao_custa_os_acentos() {
        let fala = "00:01 --> 00:02\nação, coração e pão\n";
        let d = std::env::temp_dir().join(format!("winshell-legenda-bytes-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ler = |b: &[u8]| {
            std::fs::write(d.join("a.srt"), b).unwrap();
            abrir(&d.join("a.srt")).map(|v| v[0].texto.clone()).unwrap_or_default()
        };
        let mut b = fala.as_bytes().to_vec();
        b.extend(b"fim\xFF\n");
        assert_eq!(ler(&b), "ação, coração e pão\nfim\u{FFFD}");
        // Com a marca no começo é UTF-8, por pior que esteja.
        assert_eq!(ler(b"\xEF\xBB\xBF00:01 --> 00:02\n\xE7\xE3o\n"), "\u{FFFD}\u{FFFD}o");
        // O que é mesmo de outra codificação continua sendo lido como antes, e um UTF-16 cortado no meio de uma letra também.
        let utf16 = |t: &str| [&[0xFF, 0xFE][..], &t.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()].concat();
        assert_eq!(ler(&utf16(fala)), "ação, coração e pão");
        assert_eq!(ler(&utf16(&format!("{fala}x"))[..fala.encode_utf16().count() * 2 + 3]), "ação, coração e pão");
        if unsafe { windows::Win32::Globalization::GetACP() } == 1252 {
            assert_eq!(ler(b"00:01 --> 00:02\na\xE7\xE3o, cora\xE7\xE3o e p\xE3o\n"), "ação, coração e pão");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
