//! Lê o desenho de um ícone escrito como caminho SVG (`M4 6h16…`). Só a lógica; quem desenha é `desenho`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd { Mover(f32, f32), Linha(f32, f32), Cubica([f32; 6]), Quadrada([f32; 4]), Arco { rx: f32, ry: f32, giro: f32, grande: bool, horario: bool, x: f32, y: f32 }, Fechar }

struct Leitor<'a> { b: &'a [u8], i: usize }
impl Leitor<'_> {
    fn pular(&mut self) { while self.i < self.b.len() && (self.b[self.i].is_ascii_whitespace() || self.b[self.i] == b',') { self.i += 1; } }
    fn tem_numero(&mut self) -> bool { self.pular(); self.b.get(self.i).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.')) }
    fn numero(&mut self) -> Option<f32> {
        self.pular(); let ini = self.i; let mut ponto = false;
        if matches!(self.b.get(self.i), Some(b'-' | b'+')) { self.i += 1; }
        while let Some(c) = self.b.get(self.i) { if c.is_ascii_digit() { self.i += 1; } else if *c == b'.' && !ponto { ponto = true; self.i += 1; } else { break; } }
        std::str::from_utf8(&self.b[ini..self.i]).ok()?.parse().ok()
    }
    /// As marcas do arco podem vir grudadas: `a4 4 0 012 3`.
    fn marca(&mut self) -> Option<bool> { self.pular(); let c = *self.b.get(self.i)?; self.i += 1; match c { b'0' => Some(false), b'1' => Some(true), _ => None } }
}

/// `None` se o texto não for um caminho válido.
pub fn ler(s: &str) -> Option<Vec<Cmd>> {
    let mut l = Leitor { b: s.as_bytes(), i: 0 }; let mut v = vec![];
    let (mut x, mut y, mut ix, mut iy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32); let mut anterior: Option<(f32, f32)> = None; let mut op = 0u8;
    loop {
        l.pular(); let Some(&c) = l.b.get(l.i) else { break };
        if c.is_ascii_alphabetic() { op = c; l.i += 1; } else if op == 0 || !l.tem_numero() { return None; }
        let rel = op.is_ascii_lowercase(); let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) }; let mut controle = None;
        match op.to_ascii_uppercase() {
            b'M' => { x = ox + l.numero()?; y = oy + l.numero()?; ix = x; iy = y; v.push(Cmd::Mover(x, y)); op = if rel { b'l' } else { b'L' }; }
            b'L' => { x = ox + l.numero()?; y = oy + l.numero()?; v.push(Cmd::Linha(x, y)); }
            b'H' => { x = ox + l.numero()?; v.push(Cmd::Linha(x, y)); }
            b'V' => { y = oy + l.numero()?; v.push(Cmd::Linha(x, y)); }
            b'C' => { let mut p = [0.0; 6]; for (i, n) in p.iter_mut().enumerate() { *n = l.numero()? + if i % 2 == 0 { ox } else { oy }; } controle = Some((p[2], p[3])); (x, y) = (p[4], p[5]); v.push(Cmd::Cubica(p)); }
            b'S' => { let (a, b) = anterior.map_or((x, y), |(a, b)| (2.0 * x - a, 2.0 * y - b)); let mut p = [a, b, 0.0, 0.0, 0.0, 0.0]; for (i, n) in p.iter_mut().enumerate().skip(2) { *n = l.numero()? + if i % 2 == 0 { ox } else { oy }; } controle = Some((p[2], p[3])); (x, y) = (p[4], p[5]); v.push(Cmd::Cubica(p)); }
            b'Q' => { let mut p = [0.0; 4]; for (i, n) in p.iter_mut().enumerate() { *n = l.numero()? + if i % 2 == 0 { ox } else { oy }; } controle = Some((p[0], p[1])); (x, y) = (p[2], p[3]); v.push(Cmd::Quadrada(p)); }
            b'T' => { let (a, b) = anterior.map_or((x, y), |(a, b)| (2.0 * x - a, 2.0 * y - b)); x = ox + l.numero()?; y = oy + l.numero()?; controle = Some((a, b)); v.push(Cmd::Quadrada([a, b, x, y])); }
            b'A' => { let (rx, ry, giro) = (l.numero()?, l.numero()?, l.numero()?); let (grande, horario) = (l.marca()?, l.marca()?); x = ox + l.numero()?; y = oy + l.numero()?; v.push(Cmd::Arco { rx, ry, giro, grande, horario, x, y }); }
            b'Z' => { (x, y) = (ix, iy); v.push(Cmd::Fechar); op = 0; }
            _ => return None,
        }
        anterior = controle;
    }
    matches!(v.first(), Some(Cmd::Mover(..))).then_some(v)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn caminhos() {
        assert_eq!(ler("M4 6h16v-2.5.5z").unwrap(), [Cmd::Mover(4.0, 6.0), Cmd::Linha(20.0, 6.0), Cmd::Linha(20.0, 3.5), Cmd::Linha(20.0, 4.0), Cmd::Fechar]);
        assert_eq!(ler("m1,1 2-1").unwrap(), [Cmd::Mover(1.0, 1.0), Cmd::Linha(3.0, 0.0)]);
        assert_eq!(ler("M0 0a4 4 0 012 3").unwrap()[1], Cmd::Arco { rx: 4.0, ry: 4.0, giro: 0.0, grande: false, horario: true, x: 2.0, y: 3.0 });
        assert_eq!(ler("M0 0q1 1 2 0t2 0").unwrap()[2], Cmd::Quadrada([3.0, -1.0, 4.0, 0.0]));
        for ruim in ["", "4 4", "h4", "M4", "M4 4x2", "M0 0a4 4 0 9 1 2 3"] { assert_eq!(ler(ruim), None, "{ruim}"); }
    }
    #[test] fn todos_os_icones_sao_validos() { for (n, d) in crate::ui::icones::TODOS { assert!(ler(d).is_some(), "{n}"); } }
}
