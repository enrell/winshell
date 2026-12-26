//! Comparar textos como se digita: sem acento e sem maiúsculas. É o miolo de todas as buscas, então não cria cópia nenhuma no
//! caminho comum: 100 mil nomes são comparados em poucos milésimos de segundo.

/// A letra em minúscula e sem acento.
#[inline]
pub fn sem_acento(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}
/// Um acento solto, escrito depois da letra.
fn solto(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}
/// O texto sem acento e sem maiúsculas.
pub fn simples(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let mut o = String::with_capacity(s.len());
    o.extend(s.chars().filter(|c| !solto(*c)).map(sem_acento));
    o
}
/// O texto começa com `alvo`? Aqui e abaixo, `alvo` já vem de `simples`.
pub fn comeca(texto: &str, alvo: &str) -> bool {
    let mut t = texto.chars().filter(|c| !solto(*c));
    alvo.chars().all(|a| t.next().is_some_and(|c| sem_acento(c) == a))
}
pub fn igual(texto: &str, alvo: &str) -> bool {
    let mut t = texto.chars().filter(|c| !solto(*c));
    alvo.chars().all(|a| t.next().is_some_and(|c| sem_acento(c) == a)) && t.next().is_none()
}
pub fn termina(texto: &str, alvo: &str) -> bool {
    let mut t = texto.chars().rev().filter(|c| !solto(*c));
    alvo.chars().rev().all(|a| t.next().is_some_and(|c| sem_acento(c) == a))
}
pub fn contem(texto: &str, alvo: &str) -> bool {
    let Some(p) = alvo.chars().next() else { return true };
    if texto.is_ascii() {
        return em_ascii(texto.as_bytes(), alvo.as_bytes());
    }
    let b = texto.as_bytes();
    let mut i = 0;
    while let Some(x) = b.get(i) {
        if x.is_ascii() {
            if x.to_ascii_lowercase() as char == p && comeca(&texto[i..], alvo) {
                return true;
            }
            i += 1;
        } else {
            let Some(c) = texto[i..].chars().next() else { return false };
            if sem_acento(c) == p && comeca(&texto[i..], alvo) {
                return true;
            }
            i += c.len_utf8();
        }
    }
    false
}
/// Olha 32 lugares de cada vez, e só para onde a primeira e a última letra batem. O laço de dentro não tem desvio: o compilador o
/// transforma em instruções que comparam vários bytes juntos.
fn em_ascii(b: &[u8], a: &[u8]) -> bool {
    let Some(ultimo) = b.len().checked_sub(a.len()) else { return false };
    let (p, u) = (a[0], a[a.len() - 1]);
    let (mp, mu) = (p.to_ascii_uppercase(), u.to_ascii_uppercase());
    let casa = |i: usize| b[i..i + a.len()].iter().zip(a).all(|(x, y)| x.to_ascii_lowercase() == *y);
    let (ini, fim) = (&b[..=ultimo], &b[a.len() - 1..]);
    for (k, (i, f)) in ini.chunks(32).zip(fim.chunks(32)).enumerate() {
        let mut ha = false;
        for (x, y) in i.iter().zip(f) {
            ha |= ((*x == p) | (*x == mp)) & ((*y == u) | (*y == mu));
        }
        if ha && (0..i.len()).any(|j| (i[j] == p || i[j] == mp) && casa(k * 32 + j)) {
            return true;
        }
    }
    false
}

/// Quanto um nome combina com o que foi digitado, já simplificado: igual, começo do nome, começo de uma palavra, iniciais, meio,
/// ou as palavras soltas em qualquer ordem. Zero: não combina.
pub fn pontos(nome: &str, q: &str) -> u32 {
    if comeca(nome, q) {
        return if igual(nome, q) { 100 } else { 80 };
    }
    let (mut dentro, mut iniciais) = (false, Some(q.chars()));
    for (i, c) in nome.char_indices() {
        let letra = c.is_alphanumeric();
        if letra && !dentro {
            if comeca(&nome[i..], q) {
                return 60;
            }
            if let Some(r) = &mut iniciais {
                match r.next() {
                    Some(x) if x == sem_acento(c) => {}
                    // Acabaram as letras digitadas: as iniciais já bateram.
                    None => iniciais = Some("".chars()),
                    _ => iniciais = None,
                }
            }
        }
        dentro = letra || (dentro && solto(c));
    }
    if q.len() > 1 && iniciais.is_some_and(|mut r| r.next().is_none()) {
        return 50;
    }
    if contem(nome, q) {
        return 40;
    }
    if q.contains(' ') && q.split_whitespace().all(|t| contem(nome, t)) {
        20
    } else {
        0
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn igual_a_criar_a_copia() {
        let textos = ["", "a", "Relatório Final 2026.pdf", "ORÇAMENTO", "maca\u{303} verde", "x".repeat(31).as_str(), "x".repeat(33).as_str(), "日本語 ção", "um texto comprido em ASCII puro, com mais de sessenta e quatro letras, e o FIM"]
            .map(String::from);
        let alvos = ["a", "final", "orca", "maca v", "x", "xx", "2026.pdf", "日本", "cao", "fim", "o fim", "texto comprido em ascii puro, com mais de", "nada disso", "z", "relatorio final 2026.pdf"];
        for t in &textos {
            let s = simples(t);
            for a in alvos {
                assert_eq!(contem(t, a), s.contains(a), "{t} contém {a}");
                assert_eq!(comeca(t, a), s.starts_with(a), "{t} começa {a}");
                assert_eq!(termina(t, a), s.ends_with(a), "{t} termina {a}");
                assert_eq!(igual(t, a), s == a, "{t} igual {a}");
            }
            assert!(contem(t, "") && comeca(t, "") && termina(t, ""));
        }
        // O alvo em cada lugar possível, nas beiradas dos blocos.
        for n in 0..100 {
            let t = format!("{}Alvo{}", "a".repeat(n), "o".repeat(100 - n));
            assert!(contem(&t, "alvo") && !contem(&t, "alvoa"));
        }
    }
    #[test]
    fn ordem_dos_pontos() {
        for (n, q, p) in [
            ("Notas", "notas", 100),
            ("Bloco de Notas", "bloco", 80),
            ("Bloco de Notas", "notas", 60),
            ("Bloco de Notas", "de notas", 60),
            ("Visual Studio Code", "vsc", 50),
            ("Visual Studio Code", "vs", 50),
            ("Visual Studio Code", "vscx", 0),
            ("Calculadora", "lado", 40),
            ("Visual Studio Code", "code visual", 20),
            ("Configurações", "configuracoes", 100),
            ("Ação", "x", 0),
            ("v", "vs", 0),
        ] {
            assert_eq!(pontos(n, q), p, "{n} / {q}");
        }
    }
}
