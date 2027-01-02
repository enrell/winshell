//! Edições de uma foto: giro, espelho, nível, corte, cor e tamanho. Guarda só os números; os pixels são refeitos a
//! partir do original, na resolução da tela para a prévia e na cheia ao salvar. Só contas, sem `unsafe`.
use winshell::ui::Pixels;

/// Uma das oito posições possíveis sem perder pixel: primeiro espelha (se for o caso), depois gira em sentido horário.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Giro { pub quartos: u8, pub espelho: bool }

impl Giro {
    /// A partir da marca que a câmera grava na foto (1 a 8).
    pub fn de_exif(v: u16) -> Giro {
        let (quartos, espelho) = match v {
            2 => (0, true),
            3 => (2, false),
            4 => (2, true),
            5 => (3, true),
            6 => (1, false),
            7 => (1, true),
            8 => (3, false),
            _ => (0, false)
        };
        Giro { quartos, espelho }
    }
    pub fn para_exif(self) -> u16 {
        match (self.quartos % 4, self.espelho) {
            (0, false) => 1,
            (0, true) => 2,
            (2, false) => 3,
            (2, true) => 4,
            (3, true) => 5,
            (1, false) => 6,
            (1, true) => 7,
            _ => 8
        }
    }
    pub fn nenhum(self) -> bool { self == Giro::default() }
    pub fn deitado(self) -> bool { self.quartos % 2 == 1 }
    /// `outro` aplicado depois deste.
    pub fn depois(self, outro: Giro) -> Giro {
        // Espelhar inverte o sentido dos giros já feitos.
        let q = if outro.espelho { (4 - self.quartos) % 4 } else { self.quartos };
        Giro { quartos: (q + outro.quartos) % 4, espelho: self.espelho != outro.espelho }
    }
    pub fn medida(self, (l, a): (u32, u32)) -> (u32, u32) { if self.deitado() { (a, l) } else { (l, a) } }
    /// De onde vem o pixel (x, y) do resultado, em uma imagem original de `l` por `a`.
    fn origem(self, x: usize, y: usize, l: usize, a: usize) -> (usize, usize) {
        let (sx, sy) = match self.quartos % 4 { 0 => (x, y), 1 => (y, a - 1 - x), 2 => (l - 1 - x, a - 1 - y), _ => (l - 1 - y, x) };
        (if self.espelho { l - 1 - sx } else { sx }, sy)
    }
    pub fn aplicar(self, p: &Pixels) -> Pixels {
        let (l, a) = self.medida((p.l, p.a));
        let (ol, oa) = (p.l as usize, p.a as usize);
        let mut dados = vec![0u8; p.dados.len()];
        por_faixas(&mut dados, l as usize * 4, |y0, faixa| {
            for (dy, linha) in faixa.chunks_exact_mut(l as usize * 4).enumerate() {
                for (x, d) in linha.chunks_exact_mut(4).enumerate() {
                    let (sx, sy) = self.origem(x, y0 + dy, ol, oa);
                    let i = (sy * ol + sx) * 4;
                    d.copy_from_slice(&p.dados[i..i + 4]);
                }
            }
        });
        Pixels { l, a, dados }
    }
}

/// Área do corte em pixels da imagem já girada, medida a partir do meio dela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corte { pub cx: f64, pub cy: f64, pub l: f64, pub a: f64 }

/// Menor lado que um corte pode ter.
pub const CORTE_MINIMO: f64 = 8.0;

impl Corte {
    pub fn inteiro((l, a): (u32, u32)) -> Corte { Corte { cx: 0.0, cy: 0.0, l: l as f64, a: a as f64 } }
    pub fn lados(&self) -> (f64, f64, f64, f64) { (self.cx - self.l / 2.0, self.cy - self.a / 2.0, self.cx + self.l / 2.0, self.cy + self.a / 2.0) }
    pub fn de_lados(x0: f64, y0: f64, x1: f64, y1: f64) -> Corte { Corte { cx: (x0 + x1) / 2.0, cy: (y0 + y1) / 2.0, l: x1 - x0, a: y1 - y0 } }
    /// Os cantos caem dentro da imagem inclinada em `graus`.
    pub fn cabe(&self, graus: f64, (l, a): (u32, u32)) -> bool {
        let (hl, ha) = (l as f64 / 2.0 + 1e-6, a as f64 / 2.0 + 1e-6);
        let (x0, y0, x1, y1) = self.lados();
        [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].iter().all(|c| { let (x, y) = girar(*c, -graus); x.abs() <= hl && y.abs() <= ha })
    }
    /// O maior corte com o mesmo meio e a mesma proporção que não mostra vazio nos cantos.
    pub fn encaixar(&self, graus: f64, (l, a): (u32, u32)) -> Corte {
        let (hl, ha) = (l as f64 / 2.0, a as f64 / 2.0);
        let c = girar((self.cx, self.cy), -graus);
        let c = (c.0.clamp(-hl * 0.98, hl * 0.98), c.1.clamp(-ha * 0.98, ha * 0.98));
        let mut t = 1.0f64;
        for (dx, dy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            let d = girar((dx * self.l / 2.0, dy * self.a / 2.0), -graus);
            for (c, d, h) in [(c.0, d.0, hl), (c.1, d.1, ha)] {
                if d > 1e-9 { t = t.min((h - c) / d); } else if d < -1e-9 { t = t.min((h + c) / -d); }
            }
        }
        let (cx, cy) = girar(c, graus);
        Corte { cx, cy, l: self.l * t, a: self.a * t }
    }
    /// O maior corte desta proporção (largura / altura), no meio da imagem.
    pub fn maior(razao: f64, graus: f64, m: (u32, u32)) -> Corte {
        let l = (m.0 as f64).max(m.1 as f64 * razao) * 2.0;
        Corte { cx: 0.0, cy: 0.0, l, a: l / razao }.encaixar(graus, m)
    }
    /// Vai de `self` até `novo` o quanto der sem sair da imagem.
    fn ate(&self, novo: Corte, graus: f64, m: (u32, u32)) -> Corte {
        if novo.cabe(graus, m) { return novo; }
        let meio = |t: f64| Corte {
            cx: self.cx + (novo.cx - self.cx) * t, cy: self.cy + (novo.cy - self.cy) * t, l: self.l + (novo.l - self.l) * t,
            a: self.a + (novo.a - self.a) * t
        };
        let (mut de, mut ate) = (0.0, 1.0);
        for _ in 0..24 { let t = (de + ate) / 2.0; if meio(t).cabe(graus, m) { de = t; } else { ate = t; } }
        meio(de)
    }
    /// Arrasta o corte inteiro; cada eixo desliza sozinho quando o outro encosta na borda.
    pub fn mover(&self, dx: f64, dy: f64, graus: f64, m: (u32, u32)) -> Corte {
        let a = self.ate(Corte { cx: self.cx + dx, ..*self }, graus, m);
        a.ate(Corte { cy: a.cy + dy, ..a }, graus, m)
    }
    /// Puxa uma alça. `ax` e `ay` dizem o lado: -1 esquerda ou topo, 1 direita ou base, 0 nenhum.
    pub fn puxar(&self, ax: i8, ay: i8, dx: f64, dy: f64, razao: Option<f64>, graus: f64, m: (u32, u32)) -> Corte {
        let (mut x0, mut y0, mut x1, mut y1) = self.lados();
        let min = CORTE_MINIMO;
        if ax < 0 { x0 = (x0 + dx).min(x1 - min); } else if ax > 0 { x1 = (x1 + dx).max(x0 + min); }
        if ay < 0 { y0 = (y0 + dy).min(y1 - min); } else if ay > 0 { y1 = (y1 + dy).max(y0 + min); }
        if let Some(k) = razao {
            let (mut l, mut a) = (x1 - x0, y1 - y0);
            // Nas alças de canto vale a maior das duas medidas; nas de lado, só a que foi puxada.
            if ax == 0 || (ay != 0 && a * k > l) { l = a * k; } else { a = l / k; }
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            (x0, x1) = match ax { -1 => (x1 - l, x1), 1 => (x0, x0 + l), _ => (cx - l / 2.0, cx + l / 2.0) };
            (y0, y1) = match ay { -1 => (y1 - a, y1), 1 => (y0, y0 + a), _ => (cy - a / 2.0, cy + a / 2.0) };
        }
        self.ate(Corte::de_lados(x0, y0, x1, y1), graus, m)
    }
}

/// Gira um ponto em sentido horário (o eixo y desce).
fn girar((x, y): (f64, f64), graus: f64) -> (f64, f64) { let (s, c) = graus.to_radians().sin_cos(); (x * c - y * s, x * s + y * c) }

/// O maior lado que uma foto pode ganhar.
pub const LADO_MAXIMO: u32 = 30_000;

/// Um tamanho pedido: a medida que a foto tinha nessa hora e a que a pessoa quis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tamanho { pub de: (u32, u32), pub para: (u32, u32) }

impl Tamanho {
    /// A medida final de uma foto que agora tem `m`. O que foi cortado depois do pedido fica na mesma escala, sem deformar.
    fn sobre(&self, m: (u32, u32)) -> (u32, u32) {
        if m == self.de { return self.para; }
        let (l, a) = (m.0 as f64 * self.para.0 as f64 / self.de.0.max(1) as f64, m.1 as f64 * self.para.1 as f64 / self.de.1.max(1) as f64);
        let k = (LADO_MAXIMO as f64 / l.max(a)).min(1.0);
        (((l * k).round() as u32).max(1), ((a * k).round() as u32).max(1))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edicao {
    pub giro: Giro,
    /// Inclinação em graus, para nivelar o horizonte.
    pub nivel: f32,
    /// Como a pessoa o deixou. O nível pode pedir um menor: o que vale é `corte_real`.
    pub corte: Option<Corte>,
    /// De -1 a 1.
    pub luz: f32,
    pub contraste: f32,
    pub saturacao: f32,
    pub calor: f32,
    pub tamanho: Option<Tamanho>,
}

impl Edicao {
    pub fn nenhuma(&self) -> bool { *self == Edicao::default() }
    pub fn so_giro(&self) -> bool { Edicao { giro: Giro::default(), ..*self }.nenhuma() }
    pub fn tem_cor(&self) -> bool { self.luz != 0.0 || self.contraste != 0.0 || self.saturacao != 0.0 || self.calor != 0.0 }
    /// Medida da imagem girada, antes do corte.
    pub fn girada(&self, orig: (u32, u32)) -> (u32, u32) { self.giro.medida(orig) }
    pub fn corte_real(&self, orig: (u32, u32)) -> Corte {
        let m = self.girada(orig);
        self.corte.unwrap_or(Corte::inteiro(m)).encaixar(self.nivel as f64, m)
    }
    /// Medida final, como ficará no arquivo.
    pub fn medida(&self, orig: (u32, u32)) -> (u32, u32) { let m = self.sem_tamanho(orig); self.tamanho.map_or(m, |t| t.sobre(m)) }
    pub fn sem_tamanho(&self, orig: (u32, u32)) -> (u32, u32) {
        if self.corte.is_none() && self.nivel == 0.0 { return self.girada(orig); }
        let c = self.corte_real(orig);
        ((c.l.round() as u32).max(1), (c.a.round() as u32).max(1))
    }
    /// Inclina a foto. O corte fica guardado como a pessoa o fez, e por isso voltar a zero o devolve inteiro. Sem nenhum, começa pelo maior da
    /// proporção escolhida.
    pub fn nivelar(&mut self, graus: f32, razao: Option<f64>, orig: (u32, u32)) {
        self.nivel = graus;
        if let (None, Some(r)) = (self.corte, razao) { self.corte = Some(Corte::maior(r, 0.0, self.girada(orig))); }
    }
    /// Pede um tamanho. O que a foto já tem não é pedido nenhum.
    pub fn por_tamanho(&mut self, para: (u32, u32), orig: (u32, u32)) {
        let de = self.sem_tamanho(orig);
        self.tamanho = (para != de).then_some(Tamanho { de, para });
    }
    /// Gira ou espelha o que se vê, levando o corte e o nível junto.
    pub fn girar(&mut self, g: Giro) {
        self.giro = self.giro.depois(g);
        if let Some(c) = &mut self.corte {
            if g.espelho { c.cx = -c.cx; }
            for _ in 0..g.quartos % 4 { *c = Corte { cx: -c.cy, cy: c.cx, l: c.a, a: c.l }; }
        }
        if g.espelho { self.nivel = -self.nivel; }
        if g.deitado() { self.tamanho = self.tamanho.map(|t| Tamanho { de: (t.de.1, t.de.0), para: (t.para.1, t.para.0) }); }
    }
}

/// O mesmo que `aplicar`, sem copiar quando não há nada a mudar de lugar: uma imagem gigante não ocupa o dobro.
pub fn aplicar_dono(mut px: Pixels, e: &Edicao, orig: (u32, u32), aplicada: bool) -> Pixels {
    if !e.giro.nenhum() || e.corte.is_some() || e.nivel != 0.0 { return aplicar(&px, e, orig, aplicada); }
    if e.tem_cor() { colorir(&mut px, e, aplicada); }
    px
}

/// Refaz os pixels com a edição. `px` pode ser uma versão reduzida de `orig`; o resultado sai na mesma redução.
/// `aplicada` diz se a transparência já está multiplicada nas cores. O tamanho final fica por conta de quem grava.
pub fn aplicar(px: &Pixels, e: &Edicao, orig: (u32, u32), aplicada: bool) -> Pixels {
    let mut p = if e.giro.nenhum() { None } else { Some(e.giro.aplicar(px)) };
    if e.corte.is_some() || e.nivel != 0.0 {
        let fonte = p.as_ref().unwrap_or(px);
        let k = fonte.l as f64 / e.girada(orig).0 as f64;
        p = Some(cortar(fonte, &e.corte_real(orig), e.nivel as f64, k, aplicada));
    }
    let mut p = p.unwrap_or_else(|| px.clone());
    if e.tem_cor() { colorir(&mut p, e, aplicada); }
    p
}

fn cortar(p: &Pixels, c: &Corte, graus: f64, k: f64, aplicada: bool) -> Pixels {
    let (pl, pa) = (p.l as usize, p.a as usize);
    let l = ((c.l * k).round() as usize).clamp(1, pl.max(pa) * 2);
    let a = ((c.a * k).round() as usize).clamp(1, pl.max(pa) * 2);
    let mut dados = vec![0u8; l * a * 4];
    if graus == 0.0 {
        // Corte reto: cópia exata, pixel por pixel.
        let x0 = (((c.cx - c.l / 2.0) * k + pl as f64 / 2.0).round().max(0.0) as usize).min(pl.saturating_sub(l));
        let y0 = (((c.cy - c.a / 2.0) * k + pa as f64 / 2.0).round().max(0.0) as usize).min(pa.saturating_sub(a));
        let (cl, ca) = (l.min(pl), a.min(pa));
        for y in 0..ca {
            let de = ((y0 + y) * pl + x0) * 4;
            dados[y * l * 4..(y * l + cl) * 4].copy_from_slice(&p.dados[de..de + cl * 4]);
        }
    } else {
        let (s, co) = (-graus).to_radians().sin_cos();
        let (mx, my) = (c.cx * k, c.cy * k);
        por_faixas(&mut dados, l * 4, |y0, faixa| {
            for (dy, linha) in faixa.chunks_exact_mut(l * 4).enumerate() {
                let y = my + (y0 + dy) as f64 + 0.5 - a as f64 / 2.0;
                for (x, d) in linha.chunks_exact_mut(4).enumerate() {
                    let x = mx + x as f64 + 0.5 - l as f64 / 2.0;
                    let (sx, sy) = (x * co - y * s + pl as f64 / 2.0 - 0.5, x * s + y * co + pa as f64 / 2.0 - 0.5);
                    d.copy_from_slice(&amostra(p, sx, sy, aplicada));
                }
            }
        });
    }
    Pixels { l: l as u32, a: a as u32, dados }
}

/// Mistura os quatro pixels vizinhos de um ponto.
fn amostra(p: &Pixels, x: f64, y: f64, aplicada: bool) -> [u8; 4] {
    let (ml, ma) = (p.l as i64 - 1, p.a as i64 - 1);
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty) = ((x - fx) as f32, (y - fy) as f32);
    let (x0, y0) = (fx as i64, fy as i64);
    let mut s = [0f32; 4];
    for (dx, dy, peso) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
        let i = ((y0 + dy).clamp(0, ma) * (ml + 1) + (x0 + dx).clamp(0, ml)) as usize * 4;
        let v = &p.dados[i..i + 4];
        // Sem a transparência aplicada, uma cor invisível não pode manchar a vizinha.
        let q = if aplicada { peso } else { peso * v[3] as f32 / 255.0 };
        for c in 0..3 { s[c] += v[c] as f32 * q; }
        s[3] += v[3] as f32 * peso;
    }
    let k = if aplicada || s[3] <= 0.0 { 1.0 } else { 255.0 / s[3] };
    [(s[0] * k + 0.5) as u8, (s[1] * k + 0.5) as u8, (s[2] * k + 0.5) as u8, (s[3] + 0.5) as u8]
}

/// Tabela de um canal: calor, luz e contraste, nesta ordem.
fn curva(ganho: f32, luz: f32, contraste: f32) -> [u8; 256] {
    let expoente = 2f32.powf(-luz);
    let mut t = [0u8; 256];
    for (i, v) in t.iter_mut().enumerate() {
        let mut x = (i as f32 / 255.0 * ganho).min(1.0);
        if luz != 0.0 { x = x.powf(expoente); }
        // Uma curva em S aumenta o contraste sem estourar o branco nem fechar o preto.
        if contraste > 0.0 { let k = 4.0 * contraste; x = 0.5 + ((x - 0.5) * k).tanh() / (2.0 * (k / 2.0).tanh()); }
        if contraste < 0.0 { x = 0.5 + (x - 0.5) * (1.0 + 0.7 * contraste); }
        *v = (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    t
}

pub fn colorir(p: &mut Pixels, e: &Edicao, aplicada: bool) {
    let c = e.calor;
    let tabela = [curva(1.0 - 0.22 * c, e.luz, e.contraste), curva(1.0 + 0.02 * c, e.luz, e.contraste), curva(1.0 + 0.18 * c, e.luz, e.contraste)];
    let sat = ((1.0 + e.saturacao) * 256.0).round() as i32;
    let mexe = e.saturacao != 0.0;
    let largura = p.l as usize * 4;
    por_faixas(&mut p.dados, largura, |_, faixa| for d in faixa.chunks_exact_mut(4) {
        let t = d[3] as u32;
        if t == 0 { continue; }
        let meio = aplicada && t < 255;
        if meio { for v in &mut d[..3] { *v = (*v as u32 * 255 / t).min(255) as u8; } }
        for (v, t) in d.iter_mut().zip(&tabela) { *v = t[*v as usize]; }
        if mexe {
            let cinza = (d[0] as i32 * 18 + d[1] as i32 * 183 + d[2] as i32 * 55) >> 8;
            for v in &mut d[..3] { *v = (cinza + (((*v as i32 - cinza) * sat) >> 8)).clamp(0, 255) as u8; }
        }
        if meio { for v in &mut d[..3] { *v = (*v as u32 * t / 255) as u8; } }
    });
}

/// Divide as linhas entre os núcleos do processador. `f` recebe a primeira linha da faixa e a faixa.
pub fn por_faixas(dados: &mut [u8], linha: usize, f: impl Fn(usize, &mut [u8]) + Sync) {
    if linha == 0 || dados.is_empty() { return; }
    let linhas = dados.len() / linha;
    let n = if dados.len() < 1 << 20 { 1 } else { std::thread::available_parallelism().map_or(2, |n| n.get()).min(8) };
    let cada = linhas.div_ceil(n).max(1);
    if n == 1 { return f(0, dados); }
    std::thread::scope(|s| for (i, faixa) in dados.chunks_mut(cada * linha).enumerate() { let f = &f; s.spawn(move || f(i * cada, faixa)); });
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Imagem em que cada pixel guarda a própria posição.
    fn marcada(l: u32, a: u32) -> Pixels { Pixels { l, a, dados: (0..a).flat_map(|y| (0..l).flat_map(move |x| [x as u8, y as u8, 7, 255])).collect() } }
    fn em(p: &Pixels, x: u32, y: u32) -> [u8; 2] { let i = ((y * p.l + x) * 4) as usize; [p.dados[i], p.dados[i + 1]] }

    #[test]
    fn giros() {
        let p = marcada(3, 2);
        let d = Giro { quartos: 1, espelho: false }.aplicar(&p);
        assert_eq!((d.l, d.a), (2, 3));
        // Girar à direita leva o canto de cima à esquerda para cima à direita.
        assert_eq!(em(&d, 1, 0), [0, 0]);
        assert_eq!(em(&d, 0, 0), [0, 1]);
        assert_eq!(em(&d, 1, 2), [2, 0]);
        let e = Giro { quartos: 0, espelho: true }.aplicar(&p);
        assert_eq!(em(&e, 0, 0), [2, 0]);
        assert_eq!(em(&e, 2, 1), [0, 1]);
    }
    #[test]
    fn compor_giros_da_o_mesmo_que_aplicar_em_seguida() {
        let p = marcada(5, 3);
        let todos: Vec<Giro> = (0..8).map(|i| Giro { quartos: i % 4, espelho: i > 3 }).collect();
        for a in &todos {
            for b in &todos { assert_eq!(b.aplicar(&a.aplicar(&p)), a.depois(*b).aplicar(&p), "{a:?} {b:?}"); }
            assert_eq!(Giro::de_exif(a.para_exif()), *a);
        }
    }
    #[test]
    fn orientacao_da_camera() {
        // O que a norma EXIF diz de cada valor: onde está, no arquivo, o canto de cima à esquerda do que se vê.
        let p = marcada(4, 3);
        for (v, canto) in [(1, [0, 0]), (2, [3, 0]), (3, [3, 2]), (4, [0, 2]), (5, [0, 0]), (6, [0, 2]), (7, [3, 2]), (8, [3, 0])] {
            let d = Giro::de_exif(v).aplicar(&p);
            assert_eq!(em(&d, 0, 0), canto, "{v}");
            assert_eq!((d.l, d.a), if v > 4 { (3, 4) } else { (4, 3) });
        }
    }
    #[test]
    fn corte_reto_copia_exato() {
        let p = marcada(10, 8);
        let e = Edicao { corte: Some(Corte::de_lados(-3.0, -2.0, 2.0, 1.0)), ..Default::default() };
        let r = aplicar(&p, &e, (10, 8), true);
        assert_eq!((r.l, r.a), (5, 3));
        assert_eq!(em(&r, 0, 0), [2, 2]);
        assert_eq!(em(&r, 4, 2), [6, 4]);
        assert_eq!(e.medida((10, 8)), (5, 3));
        // Na versão reduzida pela metade, o mesmo pedaço.
        let m = aplicar(&marcada(5, 4), &Edicao { corte: Some(Corte::de_lados(-2.0, -2.0, 2.0, 2.0)), ..Default::default() }, (10, 8), true);
        assert_eq!((m.l, m.a), (2, 2));
        assert_eq!(em(&m, 0, 0), [2, 1]);
    }
    #[test]
    fn corte_depois_do_tamanho_nao_deforma() {
        let m = (6000, 4000);
        let mut e = Edicao::default();
        e.por_tamanho((1500, 1000), m);
        assert_eq!(e.medida(m), (1500, 1000));
        // Um quadrado de 2000 continua quadrado, na escala que a pessoa pediu.
        e.corte = Some(Corte::de_lados(-1000.0, -1000.0, 1000.0, 1000.0));
        assert_eq!(e.medida(m), (500, 500));
        e.corte = Some(Corte::de_lados(-1000.0, -500.0, 1000.0, 1500.0 / 2.0));
        assert_eq!(e.medida(m), (500, 313));
        e.girar(Giro { quartos: 1, espelho: false });
        assert_eq!(e.medida(m), (313, 500));
        // Pedido de novo, vale o número exato; sem o corte, a mesma escala.
        e.por_tamanho((626, 1000), m);
        assert_eq!(e.medida(m), (626, 1000));
        e.corte = None;
        assert_eq!(e.medida(m), (2003, 3000));
        // Ampliar um pedacinho e depois tirar o corte não pede uma imagem que não cabe na memória.
        let mut e = Edicao { corte: Some(Corte::de_lados(-5.0, -5.0, 5.0, 5.0)), ..Default::default() };
        e.por_tamanho((20_000, 20_000), m);
        e.corte = None;
        assert_eq!(e.medida(m), (LADO_MAXIMO, LADO_MAXIMO * 2 / 3));
        // O que a foto já tem não é mudança.
        let mut e = Edicao::default();
        e.por_tamanho(m, m);
        assert!(e.nenhuma());
    }
    /// Edições ao acaso, em qualquer ordem: a escala dos dois lados é sempre a do último pedido, e nada some.
    #[test]
    fn tamanho_e_corte_em_qualquer_ordem() {
        let mut s = 5u32; let mut sorte = |n: u32| { s ^= s << 13; s ^= s >> 17; s ^= s << 5; (s >> 3) % n };
        for _ in 0..400 {
            let m = (200 + sorte(6000), 200 + sorte(6000));
            let (mut e, mut escala) = (Edicao::default(), 1.0);
            for _ in 0..8 {
                match sorte(5) {
                    0 => { let (l, a) = (100.0 + sorte(m.0) as f64, 100.0 + sorte(m.1) as f64); e.corte = Some(Corte { cx: sorte(90) as f64, cy: -(sorte(90) as f64), l, a }); }
                    1 => e.nivelar(sorte(300) as f32 / 10.0 - 15.0, None, m),
                    2 => e.girar(Giro { quartos: sorte(4) as u8, espelho: sorte(2) == 1 }),
                    3 => e.corte = None,
                    _ => { escala = [0.25, 0.5, 1.0, 2.0][sorte(4) as usize]; let c = e.sem_tamanho(m); e.por_tamanho(((c.0 as f64 * escala).round() as u32, (c.1 as f64 * escala).round() as u32), m); }
                }
                let (c, f) = (e.sem_tamanho(m), e.medida(m));
                for (c, f) in [(c.0, f.0), (c.1, f.1)] { assert!((f as f64 - c as f64 * escala).abs() <= 1.0 + c as f64 * 0.01, "{e:?} de {m:?}: {c} virou {f}, e a escala é {escala}"); }
            }
        }
    }
    #[test]
    fn voltar_o_nivel_devolve_o_corte() {
        let m = (1000, 800);
        for (corte, razao) in [(Corte::inteiro(m), None), (Corte::de_lados(-450.0, -380.0, 300.0, 390.0), None), (Corte::de_lados(50.0, -300.0, 450.0, 0.0), Some(4.0 / 3.0))] {
            let mut e = Edicao { corte: Some(corte), ..Default::default() };
            let antes = e.medida(m);
            e.nivelar(10.0, razao, m);
            assert!(e.corte_real(m).cabe(10.0, m));
            e.nivelar(0.0, razao, m);
            assert_eq!((e.corte_real(m), e.medida(m)), (corte, antes));
        }
        // Sem corte nenhum, zero é como estava; com uma proporção, o maior dela, sem canto vazio.
        let mut e = Edicao::default();
        e.nivelar(7.0, None, m);
        assert!(e.medida(m).0 < 1000);
        e.nivelar(0.0, None, m);
        assert!(e.nenhuma());
        e.nivelar(7.0, Some(1.0), m);
        assert_eq!(e.corte_real(m), Corte::maior(1.0, 0.0, m).encaixar(7.0, m));
        assert!((e.corte_real(m).l - Corte::maior(1.0, 7.0, m).l).abs() < 1e-6);
    }
    #[test]
    fn corte_acompanha_o_giro() {
        let p = marcada(10, 8);
        let mut e = Edicao { corte: Some(Corte::de_lados(-5.0, -4.0, -1.0, -1.0)), ..Default::default() };
        let antes = aplicar(&p, &e, (10, 8), true);
        for g in [Giro { quartos: 1, espelho: false }, Giro { quartos: 0, espelho: true }, Giro { quartos: 3, espelho: true }] {
            let esperado = g.aplicar(&aplicar(&p, &e, (10, 8), true));
            e.girar(g);
            assert_eq!(aplicar(&p, &e, (10, 8), true), esperado, "{g:?}");
        }
        assert_eq!((antes.l, antes.a), (4, 3));
    }
    #[test]
    fn corte_girado_nunca_mostra_vazio() {
        let m = (6000, 4000);
        for graus in [-45.0, -15.0, -3.2, 0.0, 0.5, 7.0, 15.0, 30.0] {
            let c = Corte::inteiro(m).encaixar(graus, m);
            assert!(c.cabe(graus, m), "{graus}");
            assert!((c.l / c.a - 1.5).abs() < 1e-9);
            if graus == 0.0 { assert_eq!(c, Corte::inteiro(m)); } else { assert!(!Corte { l: c.l * 1.01, a: c.a * 1.01, ..c }.cabe(graus, m)); }
            for k in [1.0, 16.0 / 9.0, 9.0 / 16.0] {
                let c = Corte::maior(k, graus, m);
                assert!(c.cabe(graus, m) && (c.l / c.a - k).abs() < 1e-9 && c.a > 1500.0);
            }
        }
        // Um corte fora do meio volta para dentro.
        let c = Corte { cx: 5000.0, cy: 0.0, l: 1000.0, a: 1000.0 }.encaixar(10.0, m);
        assert!(c.cabe(10.0, m) && c.l > 0.0);
    }
    #[test]
    fn alcas_e_proporcao() {
        let m = (1000, 800);
        let c = Corte::de_lados(-200.0, -200.0, 200.0, 200.0);
        let d = c.puxar(1, 1, 100.0, 50.0, None, 0.0, m);
        assert_eq!(d.lados(), (-200.0, -200.0, 300.0, 250.0));
        let d = c.puxar(1, 1, 100.0, 50.0, Some(1.0), 0.0, m);
        assert_eq!(d.lados(), (-200.0, -200.0, 300.0, 300.0));
        // Além da borda, para nela sem perder a proporção.
        let d = c.puxar(1, 1, 5000.0, 5000.0, Some(1.0), 0.0, m);
        assert!(d.cabe(0.0, m) && (d.l - d.a).abs() < 1e-6 && (d.lados().3 - 400.0).abs() < 0.01);
        // Não vira do avesso.
        let d = c.puxar(-1, 0, 9999.0, 0.0, None, 0.0, m);
        assert_eq!(d.l, CORTE_MINIMO);
        let d = c.puxar(0, -1, 0.0, -100.0, Some(2.0), 0.0, m);
        assert!((d.l - 2.0 * d.a).abs() < 1e-9 && d.cx == 0.0);
        // Deslizar junto da borda.
        let d = c.mover(9999.0, 50.0, 0.0, m);
        assert!((d.lados().2 - 500.0).abs() < 0.01 && d.cy == 50.0);
    }
    #[test]
    fn nivelar_gira_no_sentido_certo() {
        // Uma linha horizontal clara; com 10 graus ela desce à direita.
        let mut p = Pixels { l: 101, a: 101, dados: [0, 0, 0, 255].repeat(101 * 101) };
        for x in 0..101 { p.dados[(50 * 101 + x) * 4] = 255; }
        let e = Edicao { nivel: 10.0, ..Default::default() };
        let r = aplicar(&p, &e, (101, 101), true);
        let linha = |x: u32| (0..r.a).max_by_key(|y| em(&r, x, *y)[0]).unwrap() as i32;
        assert!(linha(r.l - 3) - linha(2) > 8, "{} {}", linha(2), linha(r.l - 3));
        assert!(r.dados.chunks_exact(4).all(|p| p[3] == 255));
    }
    #[test]
    fn cor() {
        let p = Pixels { l: 2, a: 1, dados: vec![200, 100, 50, 255, 40, 20, 10, 51] };
        assert_eq!(aplicar(&p, &Edicao::default(), (2, 1), true), p);
        let cinza = aplicar(&p, &Edicao { saturacao: -1.0, ..Default::default() }, (2, 1), true);
        assert!(cinza.dados[0] == cinza.dados[1] && cinza.dados[1] == cinza.dados[2]);
        assert_eq!(cinza.dados[7], 51);
        let clara = aplicar(&p, &Edicao { luz: 0.5, ..Default::default() }, (2, 1), true);
        assert!(clara.dados[0] > 200 && clara.dados[2] > 50 && clara.dados[3] == 255);
        // A cor multiplicada nunca passa da transparência.
        assert!(clara.dados[4..7].iter().all(|v| *v <= 51));
        let quente = aplicar(&p, &Edicao { calor: 1.0, ..Default::default() }, (2, 1), true);
        assert!(quente.dados[0] < 200 && quente.dados[2] > 50);
        for c in [-1.0, -0.3, 0.4, 1.0] { let t = curva(1.0, 0.0, c); assert!(t.windows(2).all(|w| w[0] <= w[1])); assert!((t[127] as i32 - 127).abs() < 3); }
        assert_eq!((curva(1.0, 0.0, 1.0)[0], curva(1.0, 1.0, 1.0)[255]), (0, 255));
    }
}
