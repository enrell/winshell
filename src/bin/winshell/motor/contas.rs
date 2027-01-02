//! Contas e conversões digitadas na busca: `12*3,5`, `10% de 250`, `raiz(81)`, `10 km em mi`. Só lógica.

use winshell::idioma::separadores;

#[derive(Clone, Debug, PartialEq)]
pub struct Resultado {
    /// Como aparece na tela, com ponto de milhar.
    pub mostra: String,
    /// O que vai para a área de transferência.
    pub copia: String,
    pub descricao: String,
}

/// `None` quando o texto não é uma conta: um número sozinho ou um nome continua sendo busca.
pub fn calcular(t: &str) -> Option<Resultado> {
    let t = t.trim().trim_end_matches('=').trim();
    if t.is_empty() || t.len() > 200 {
        return None;
    }
    if let Some(r) = converter(t) {
        return Some(r);
    }
    let p = pecas(t)?;
    if !p.iter().any(|p| matches!(p, Peca::Op(_) | Peca::Pct | Peca::Raiz | Peca::Pi)) || !p.iter().any(|p| matches!(p, Peca::Num(_) | Peca::Pi)) {
        return None;
    }
    // `-5` é só um número.
    if let [Peca::Op('+' | '-'), Peca::Num(_)] = p[..] {
        return None;
    }
    let mut l = Leitor { p: &p, i: 0, fundo: 0 };
    let v = l.soma()?.puro();
    if l.i != p.len() || !v.is_finite() {
        return None;
    }
    Some(Resultado { mostra: escrever(v, true), copia: escrever(v, false), descricao: t!("Math").into() })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Peca {
    Num(f64),
    Op(char),
    Abre,
    Fecha,
    Pct,
    Raiz,
    Pi,
    De,
}
#[derive(Clone, Copy)]
struct Valor {
    v: f64,
    pct: bool,
}
impl Valor {
    fn puro(self) -> f64 {
        if self.pct {
            self.v / 100.0
        } else {
            self.v
        }
    }
}

/// Em português, vírgula é decimal; ponto é milhar em `1.234` e `1.234,5`, e decimal em `0.5` ou `3.14`. Em inglês, o contrário.
pub fn numero(t: &str) -> Option<f64> {
    numero_com(t, separadores())
}
fn numero_com(t: &str, (mil, dec): (char, char)) -> Option<f64> {
    if t.is_empty() || !t.starts_with(|c: char| c.is_ascii_digit() || c == ',' || c == '.') {
        return None;
    }
    let limpo = if t.contains(dec) {
        if t.matches(dec).count() > 1 || t.rfind(mil) > t.find(dec) {
            return None;
        }
        t.replace(mil, "").replace(dec, ".")
    } else {
        let g: Vec<&str> = t.split(mil).collect();
        let milhar = g.len() > 1 && (1..=3).contains(&g[0].len()) && g[0] != "0" && g[1..].iter().all(|x| x.len() == 3);
        if milhar {
            t.replace(mil, "")
        } else if g.len() > 2 {
            return None;
        } else {
            t.replace(mil, ".")
        }
    };
    limpo.parse().ok()
}
fn pecas(t: &str) -> Option<Vec<Peca>> {
    let c: Vec<char> = t.chars().collect();
    let mut v = vec![];
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            ' ' => i += 1,
            '(' => {
                v.push(Peca::Abre);
                i += 1;
            }
            ')' => {
                v.push(Peca::Fecha);
                i += 1;
            }
            '%' => {
                v.push(Peca::Pct);
                i += 1;
            }
            'π' => {
                v.push(Peca::Pi);
                i += 1;
            }
            '√' => {
                v.push(Peca::Raiz);
                i += 1;
            }
            '+' | '-' | '*' | '/' | '^' => {
                v.push(Peca::Op(c[i]));
                i += 1;
            }
            '×' | '·' => {
                v.push(Peca::Op('*'));
                i += 1;
            }
            '÷' => {
                v.push(Peca::Op('/'));
                i += 1;
            }
            '−' | '–' => {
                v.push(Peca::Op('-'));
                i += 1;
            }
            d if d.is_ascii_digit() || d == ',' || d == '.' => {
                let ini = i;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == ',' || c[i] == '.') {
                    i += 1;
                }
                v.push(Peca::Num(numero(&c[ini..i].iter().collect::<String>())?));
            }
            l if l.is_alphabetic() => {
                let ini = i;
                while i < c.len() && c[i].is_alphabetic() {
                    i += 1;
                }
                v.push(match c[ini..i].iter().collect::<String>().to_lowercase().as_str() {
                    "x" | "vezes" | "times" => Peca::Op('*'),
                    "mais" | "plus" => Peca::Op('+'),
                    "menos" | "minus" => Peca::Op('-'),
                    "de" | "of" => Peca::De,
                    "raiz" | "sqrt" | "root" => Peca::Raiz,
                    "pi" => Peca::Pi,
                    _ => return None,
                });
            }
            _ => return None,
        }
    }
    Some(v)
}
struct Leitor<'a> {
    p: &'a [Peca],
    i: usize,
    fundo: u32,
}
impl Leitor<'_> {
    fn ve(&self) -> Option<Peca> {
        self.p.get(self.i).copied()
    }
    fn soma(&mut self) -> Option<Valor> {
        // Parênteses demais não podem estourar a pilha.
        self.fundo += 1;
        if self.fundo > 40 {
            return None;
        }
        let mut a = self.termo()?;
        while let Some(Peca::Op(o @ ('+' | '-'))) = self.ve() {
            self.i += 1;
            let b = self.termo()?;
            let s = if o == '+' { 1.0 } else { -1.0 };
            a = match (a.pct, b.pct) {
                (true, true) => Valor { v: a.v + s * b.v, pct: true },
                (false, true) => Valor { v: a.v * (1.0 + s * b.v / 100.0), pct: false },
                _ => Valor { v: a.puro() + s * b.puro(), pct: false },
            };
        }
        self.fundo -= 1;
        Some(a)
    }
    fn termo(&mut self) -> Option<Valor> {
        let mut a = self.potencia()?;
        loop {
            let o = match self.ve() {
                Some(Peca::Op(o @ ('*' | '/'))) => o,
                Some(Peca::De) if a.pct => '*',
                _ => break,
            };
            self.i += 1;
            let b = self.potencia()?.puro();
            a = Valor { v: if o == '*' { a.puro() * b } else { a.puro() / b }, pct: false };
        }
        Some(a)
    }
    fn potencia(&mut self) -> Option<Valor> {
        let mut s = 1.0;
        while let Some(Peca::Op(o @ ('+' | '-'))) = self.ve() {
            self.i += 1;
            if o == '-' {
                s = -s;
            }
        }
        let a = self.primario()?;
        if self.ve() == Some(Peca::Op('^')) {
            self.i += 1;
            self.fundo += 1;
            if self.fundo > 40 {
                return None;
            }
            let b = self.potencia()?;
            self.fundo -= 1;
            return Some(Valor { v: s * a.puro().powf(b.puro()), pct: false });
        }
        Some(Valor { v: s * a.v, pct: a.pct })
    }
    fn primario(&mut self) -> Option<Valor> {
        let p = self.ve()?;
        self.i += 1;
        let v = match p {
            Peca::Num(v) => v,
            Peca::Pi => std::f64::consts::PI,
            Peca::Abre => {
                let v = self.soma()?.puro();
                if self.ve() == Some(Peca::Fecha) {
                    self.i += 1;
                } else if self.i < self.p.len() {
                    return None;
                }
                v
            }
            Peca::Raiz => {
                if self.ve() == Some(Peca::De) {
                    self.i += 1;
                }
                self.fundo += 1;
                if self.fundo > 40 {
                    return None;
                }
                let v = self.primario()?.puro();
                self.fundo -= 1;
                v.sqrt()
            }
            _ => return None,
        };
        let pct = self.ve() == Some(Peca::Pct);
        if pct {
            self.i += 1;
        }
        Some(Valor { v, pct })
    }
}

/// Até 10 algarismos significativos, vírgula decimal e, na tela, ponto de milhar.
pub fn escrever(v: f64, milhar: bool) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
    let a = v.abs();
    if a >= 1e15 || (a > 0.0 && a < 1e-9) {
        return winshell::idioma::decimal(format!("{v:.6e}"));
    }
    let (mil, decimal) = separadores();
    // Os zeros entre a vírgula e o primeiro algarismo não contam.
    let casas = (9 - if a == 0.0 { 0 } else { a.log10().floor() as i32 }).max(0) as usize;
    let mut t = format!("{a:.casas$}");
    if t.contains('.') {
        t.truncate(t.trim_end_matches('0').trim_end_matches('.').len());
    }
    let (int, dec) = t.split_once('.').unwrap_or((&t, ""));
    let int = if milhar {
        let n = int.len();
        int.chars().enumerate().flat_map(|(i, c)| [(i > 0 && (n - i) % 3 == 0).then_some(mil), Some(c)]).flatten().collect()
    } else {
        int.to_string()
    };
    format!("{}{int}{}{dec}", if v < 0.0 && t != "0" { "-" } else { "" }, if dec.is_empty() { String::new() } else { decimal.to_string() })
}

/// Nomes aceitos, o nome na resposta, o que mede, quanto vale na unidade básica e o ponto zero (só temperatura).
type Unidade = (&'static [&'static str], &'static str, u8, f64, f64);
const UNIDADES: &[Unidade] = &[
    (&["mm", "milimetro", "milimetros", "millimeter", "millimeters"], "mm", 0, 0.001, 0.0),
    (&["cm", "centimetro", "centimetros", "centimeter", "centimeters"], "cm", 0, 0.01, 0.0),
    (&["m", "metro", "metros", "meter", "meters"], "m", 0, 1.0, 0.0),
    (&["km", "quilometro", "quilometros", "kilometer", "kilometers"], "km", 0, 1000.0, 0.0),
    (&["pol", "polegada", "polegadas", "in", "inch", "inches"], marca!("in"), 0, 0.0254, 0.0),
    (&["pe", "pes", "ft", "foot", "feet"], marca!("feet"), 0, 0.3048, 0.0),
    (&["jarda", "jardas", "yd", "yard", "yards"], marca!("yards"), 0, 0.9144, 0.0),
    (&["mi", "milha", "milhas", "mile", "miles"], marca!("miles"), 0, 1609.344, 0.0),
    (&["mg", "miligrama", "miligramas"], "mg", 1, 0.001, 0.0),
    (&["g", "grama", "gramas", "gram", "grams"], "g", 1, 1.0, 0.0),
    (&["kg", "quilo", "quilos", "kilo", "kilos", "kilogram", "kilograms"], "kg", 1, 1000.0, 0.0),
    (&["t", "tonelada", "toneladas", "ton", "tons", "tonne", "tonnes"], "t", 1, 1e6, 0.0),
    (&["lb", "libra", "libras", "lbs", "pound", "pounds"], "lb", 1, 453.59237, 0.0),
    (&["oz", "onca", "oncas", "ounce", "ounces"], "oz", 1, 28.349523125, 0.0),
    (&["ml", "mililitro", "mililitros", "milliliter", "milliliters"], "ml", 2, 0.001, 0.0),
    (&["l", "litro", "litros", "liter", "liters"], "l", 2, 1.0, 0.0),
    (&["gal", "galao", "galoes", "gallon", "gallons"], marca!("gallons"), 2, 3.785411784, 0.0),
    (&["s", "seg", "segundo", "segundos", "sec", "second", "seconds"], "s", 3, 1.0, 0.0),
    (&["min", "minuto", "minutos", "minute", "minutes"], "min", 3, 60.0, 0.0),
    (&["h", "hora", "horas", "hour", "hours"], "h", 3, 3600.0, 0.0),
    (&["dia", "dias", "day", "days"], marca!("days"), 3, 86400.0, 0.0),
    (&["semana", "semanas", "week", "weeks"], marca!("weeks"), 3, 604800.0, 0.0),
    (&["b", "byte", "bytes"], "bytes", 4, 1.0, 0.0),
    (&["kb"], "KB", 4, 1024.0, 0.0),
    (&["mb"], "MB", 4, 1048576.0, 0.0),
    (&["gb"], "GB", 4, 1073741824.0, 0.0),
    (&["tb"], "TB", 4, 1099511627776.0, 0.0),
    (&["km/h", "kmh"], "km/h", 5, 1.0 / 3.6, 0.0),
    (&["m/s"], "m/s", 5, 1.0, 0.0),
    (&["mph", "mi/h"], "mph", 5, 0.44704, 0.0),
    (&["c", "°c", "celsius"], "°C", 6, 1.0, 0.0),
    (&["f", "°f", "fahrenheit"], "°F", 6, 5.0 / 9.0, 32.0),
    (&["k", "kelvin"], "K", 6, 1.0, 273.15),
];
fn unidade(t: &str) -> Option<&'static Unidade> {
    let t = super::apps::simples(t.trim());
    UNIDADES.iter().find(|u| u.0.contains(&t.as_str()))
}
fn converter(t: &str) -> Option<Resultado> {
    let fim = t.find(|c: char| !(c.is_ascii_digit() || matches!(c, ',' | '.' | '-')))?;
    let (negativo, n) = match t[..fim].strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, &t[..fim]),
    };
    let v = numero(n)?;
    let v = if negativo { -v } else { v };
    let resto = t[fim..].trim();
    let (de, para) = [" em ", " para ", " in ", " to ", "->", "="].iter().find_map(|s| resto.split_once(s))?;
    let (a, b) = (unidade(de)?, unidade(para)?);
    if a.2 != b.2 {
        return None;
    }
    let r = (v - a.4) * a.3 / b.3 + b.4;
    Some(Resultado {
        mostra: format!("{} {}", escrever(r, true), t!(b.1)),
        copia: escrever(r, false),
        descricao: tf!("{} {} in {}"; escrever(v, true), t!(a.1), t!(b.1)),
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    fn c(t: &str) -> String {
        calcular(t).map_or("nada".into(), |r| r.mostra)
    }
    #[test]
    fn contas() {
        for (t, r) in [
            ("12*3,5", "42"),
            ("1+2*3", "7"),
            ("(1+2)*3", "9"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("10/4", "2,5"),
            ("1.234,5 + 1", "1.235,5"),
            ("1.500 x 2", "3.000"),
            ("0.5+0.25", "0,75"),
            ("7 × 6 =", "42"),
            ("0,1+0,2", "0,3"),
            ("raiz(81)+1", "10"),
            ("raiz de 16", "4"),
            ("2*pi", "6,283185307"),
            ("(2+3", "5"),
            ("1000000*3", "3.000.000"),
            ("5 menos 8", "-3"),
        ] {
            assert_eq!(c(t), r, "{t}");
        }
        for (t, r) in [("10% de 250", "25"), ("200+10%", "220"), ("200-10%", "180"), ("15%", "0,15"), ("50*10%", "5"), ("10%+5%", "0,15")] {
            assert_eq!(c(t), r, "{t}");
        }
    }
    /// Dez algarismos em qualquer tamanho: o que se lê de volta é o número, com no máximo meia unidade do décimo.
    #[test]
    fn nenhum_numero_perde_algarismos() {
        for (t, r) in [("1,5/1000000000", "0,0000000015"), ("1/3", "0,3333333333"), ("2/3000", "0,0006666666667"), ("1/1000000000", "0,000000001"), ("1,5/10000000000", "1,500000e-10"), ("0*5", "0")] {
            assert_eq!(c(t), r, "{t}");
        }
        let mut s = 7u32;
        let mut n = |de: f64| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 8) as f64 / (1u32 << 24) as f64 * de
        };
        for _ in 0..3000 {
            let v = (1.0 + n(9.0)) * 10f64.powi(n(23.0) as i32 - 9) * if n(1.0) < 0.5 { -1.0 } else { 1.0 };
            let t = escrever(v, false);
            let lido: f64 = t.replace(',', ".").parse().unwrap();
            assert!((lido - v).abs() <= v.abs() * 5.1e-10, "{v:e}: {t}");
        }
    }
    #[test]
    fn nem_tudo_e_conta() {
        for t in ["", "2026", "-5", "word", "3d", "5/0", "2+", "*3", "1..2+1", "7-zip", "c++", "de", "%", "a+b", "1,2,3+4", "()", "raiz(-1)"] {
            assert_eq!(c(t), "nada", "{t}");
        }
        assert_eq!(c(&"(".repeat(150)), "nada");
        assert_eq!(c(&format!("1{}", "^1".repeat(90))), "nada");
    }
    #[test]
    fn conversoes() {
        for (t, r) in [
            ("10 km em mi", "6,213711922 milhas"),
            ("72 f em c", "22,22222222 °C"),
            ("-40 c em f", "-40 °F"),
            ("0 c em k", "273,15 K"),
            ("2 gb em mb", "2.048 MB"),
            ("90 min em h", "1,5 h"),
            ("3 pol em cm", "7,62 cm"),
            ("5 kg para lb", "11,02311311 lb"),
            ("100 km/h em m/s", "27,77777778 m/s"),
            ("5 kg em km", "nada"),
            ("5 bananas em kg", "nada"),
        ] {
            assert_eq!(c(t), r, "{t}");
        }
    }
    #[test]
    fn numeros_nos_dois_idiomas() {
        for (t, pt, en) in [("1,234", Some(1.234), Some(1234.0)), ("1.234", Some(1234.0), Some(1.234)), ("1.234,5", Some(1234.5), None), ("1,234.5", None, Some(1234.5)), ("0,5", Some(0.5), Some(0.5)), ("3.14", Some(3.14), Some(3.14))] {
            assert_eq!((numero_com(t, ('.', ',')), numero_com(t, (',', '.'))), (pt, en), "{t}");
        }
    }
    #[test]
    fn copia_sem_ponto_de_milhar() {
        let r = calcular("1234*2").unwrap();
        assert_eq!((r.mostra.as_str(), r.copia.as_str()), ("2.468", "2468"));
        assert_eq!(escrever(1e20, true), "1,000000e20");
        assert_eq!(escrever(-0.0, true), "0");
    }
}
