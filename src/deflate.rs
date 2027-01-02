//! Compressão e descompressão "deflate" (RFC 1951), a que todo .zip usa. Código próprio e sem `unsafe`: dados
//! estragados viram erro, nunca leitura fora do lugar.
use std::io::{self, Read, Write};

const BASE_TAM: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const EXTRA_TAM: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const BASE_DIST: [u16; 30] =
    [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const EXTRA_DIST: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const ORDEM: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn fixos() -> (Vec<u8>, Vec<u8>) {
    let l = (0..288)
        .map(|i| match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        })
        .collect();
    (l, vec![5; 30])
}
fn virar(c: u32, n: u8) -> u32 {
    if n == 0 {
        0
    } else {
        c.reverse_bits() >> (32 - n as u32)
    }
}
/// O código de cada símbolo a partir do comprimento, já com os bits na ordem do arquivo.
fn codigos(tam: &[u8]) -> Vec<u32> {
    let mut n = [0u32; 16];
    for t in tam {
        n[*t as usize] += 1;
    }
    n[0] = 0;
    let mut prox = [0u32; 17];
    for i in 1..16 {
        prox[i + 1] = (prox[i] + n[i]) << 1;
    }
    tam.iter()
        .map(|t| {
            let c = &mut prox[*t as usize];
            let v = *c;
            if *t > 0 {
                *c += 1;
            }
            virar(v, *t)
        })
        .collect()
}

// Descompactar -------------------------------------------------------------------------------------------------------
struct Tabela {
    bits: u32,
    v: Vec<u16>,
}
impl Tabela {
    /// Cada posição guarda símbolo e comprimento; basta olhar os próximos bits.
    fn nova(tam: &[u8]) -> io::Result<Tabela> {
        let bits = tam.iter().copied().max().unwrap_or(0).max(1) as u32;
        let soma: u32 = tam.iter().filter(|t| **t > 0).map(|t| 1u32 << (15 - *t as u32)).sum();
        if soma > 1 << 15 {
            return Err(ruim());
        }
        let mut v = vec![0u16; 1 << bits];
        for (s, (c, t)) in codigos(tam).into_iter().zip(tam).enumerate().filter(|x| *x.1 .1 > 0) {
            let mut i = c as usize;
            while i < v.len() {
                v[i] = (s as u16) << 4 | *t as u16;
                i += 1 << t;
            }
        }
        Ok(Tabela { bits, v })
    }
}
fn ruim() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, t!("the file is damaged"))
}

struct Bits<R> {
    r: R,
    b: Vec<u8>,
    i: usize,
    n: usize,
    v: u64,
    tem: u32,
    fim: u32,
}
impl<R: Read> Bits<R> {
    fn encher(&mut self) -> io::Result<()> {
        while self.tem <= 56 {
            if self.i == self.n {
                self.n = self.r.read(&mut self.b)?;
                self.i = 0;
                if self.n == 0 {
                    // Alguns zeros além do fim são normais ao olhar adiante; muitos são arquivo cortado.
                    self.fim += 1;
                    if self.fim > 8 {
                        return Err(ruim());
                    }
                    self.tem += 8;
                    continue;
                }
            }
            self.v |= (self.b[self.i] as u64) << self.tem;
            self.i += 1;
            self.tem += 8;
        }
        Ok(())
    }
    fn pegar(&mut self, n: u32) -> io::Result<u32> {
        if self.tem < n {
            self.encher()?;
        }
        let r = (self.v & ((1u64 << n) - 1)) as u32;
        self.v >>= n;
        self.tem -= n;
        Ok(r)
    }
    fn simbolo(&mut self, t: &Tabela) -> io::Result<usize> {
        if self.tem < 15 {
            self.encher()?;
        }
        let x = t.v[(self.v & ((1u64 << t.bits) - 1)) as usize];
        let n = (x & 15) as u32;
        if n == 0 {
            return Err(ruim());
        }
        self.v >>= n;
        self.tem -= n;
        Ok((x >> 4) as usize)
    }
}
/// Descompacta tudo de `r` para `w`, em pedaços.
pub fn inflar(r: impl Read, w: &mut impl Write) -> io::Result<()> {
    let mut b = Bits { r, b: vec![0; 64 * 1024], i: 0, n: 0, v: 0, tem: 0, fim: 0 };
    let mut s: Vec<u8> = Vec::with_capacity(256 * 1024);
    let despejar = |s: &mut Vec<u8>, w: &mut dyn Write, tudo: bool| -> io::Result<()> {
        // Os últimos 32 KB ficam: o que vem depois pode repetir pedaços deles.
        let n = if tudo { s.len() } else { s.len() - 32 * 1024 };
        w.write_all(&s[..n])?;
        s.drain(..n);
        Ok(())
    };
    loop {
        let ultimo = b.pegar(1)? == 1;
        match b.pegar(2)? {
            0 => {
                b.pegar(b.tem % 8)?;
                let n = b.pegar(16)?;
                if b.pegar(16)? != !n & 0xffff {
                    return Err(ruim());
                }
                for _ in 0..n {
                    s.push(b.pegar(8)? as u8);
                }
                if b.fim > 0 && b.tem < b.fim * 8 {
                    return Err(ruim());
                }
            }
            t @ (1 | 2) => {
                let (l, d) = if t == 1 { fixos() } else { dinamicos(&mut b)? };
                let (l, d) = (Tabela::nova(&l)?, Tabela::nova(&d)?);
                loop {
                    let x = b.simbolo(&l)?;
                    if x < 256 {
                        s.push(x as u8);
                    } else if x == 256 {
                        break;
                    } else {
                        let i = x - 257;
                        let n = *BASE_TAM.get(i).ok_or_else(ruim)? as usize + b.pegar(EXTRA_TAM[i] as u32)? as usize;
                        let j = b.simbolo(&d)?;
                        let dist = *BASE_DIST.get(j).ok_or_else(ruim)? as usize + b.pegar(EXTRA_DIST[j] as u32)? as usize;
                        let de = s.len().checked_sub(dist).ok_or_else(ruim)?;
                        if dist >= n {
                            s.extend_from_within(de..de + n);
                        } else {
                            for k in 0..n {
                                s.push(s[de + k]);
                            }
                        }
                    }
                    if s.len() > 224 * 1024 {
                        despejar(&mut s, w, false)?;
                    }
                }
            }
            _ => return Err(ruim()),
        }
        if s.len() > 96 * 1024 {
            despejar(&mut s, w, false)?;
        }
        if ultimo {
            break;
        }
    }
    despejar(&mut s, w, true)
}
fn dinamicos<R: Read>(b: &mut Bits<R>) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let (nl, nd, nc) = (b.pegar(5)? as usize + 257, b.pegar(5)? as usize + 1, b.pegar(4)? as usize + 4);
    let mut c = [0u8; 19];
    for i in ORDEM.iter().take(nc) {
        c[*i] = b.pegar(3)? as u8;
    }
    let t = Tabela::nova(&c)?;
    let mut v: Vec<u8> = Vec::with_capacity(nl + nd);
    while v.len() < nl + nd {
        match b.simbolo(&t)? {
            x @ 0..=15 => v.push(x as u8),
            16 => {
                let u = *v.last().ok_or_else(ruim)?;
                for _ in 0..b.pegar(2)? + 3 {
                    v.push(u);
                }
            }
            17 => v.resize(v.len() + b.pegar(3)? as usize + 3, 0),
            _ => v.resize(v.len() + b.pegar(7)? as usize + 11, 0),
        }
    }
    if v.len() != nl + nd || v[256] == 0 {
        return Err(ruim());
    }
    let d = v.split_off(nl);
    Ok((v, d))
}

// Compactar ----------------------------------------------------------------------------------------------------------
const JANELA: usize = 32 * 1024;
const BLOCO: usize = 64 * 1024;
struct Saida<'a, W: Write> {
    w: &'a mut W,
    b: Vec<u8>,
    v: u64,
    tem: u32,
}
impl<W: Write> Saida<'_, W> {
    fn por(&mut self, v: u32, n: u32) {
        self.v |= (v as u64) << self.tem;
        self.tem += n;
        while self.tem >= 8 {
            self.b.push(self.v as u8);
            self.v >>= 8;
            self.tem -= 8;
        }
    }
    fn alinhar(&mut self) {
        if self.tem > 0 {
            self.por(0, 8 - self.tem);
        }
    }
    fn despejar(&mut self) -> io::Result<()> {
        self.w.write_all(&self.b)?;
        self.b.clear();
        Ok(())
    }
}
/// Comprime `r` inteiro em `w`. `passo` recebe quantos bytes já foram lidos e devolve `false` para parar.
pub fn desinflar(mut r: impl Read, w: &mut impl Write, passo: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    let mut o = Saida { w, b: Vec::with_capacity(BLOCO), v: 0, tem: 0 };
    let mut b = vec![0u8; JANELA + BLOCO];
    let (mut inicio, mut lidos) = (0usize, 0u64);
    let mut cabeca = vec![-1i32; 1 << 15];
    let mut antes = vec![-1i32; JANELA + BLOCO];
    let mut proximo = [0u8; 1];
    let mut sobra = false;
    loop {
        let mut n = 0;
        if sobra {
            b[inicio] = proximo[0];
            n = 1;
        }
        while n < BLOCO {
            match r.read(&mut b[inicio + n..inicio + BLOCO])? {
                0 => break,
                k => n += k,
            }
        }
        // Um byte a mais diz se este é o último bloco.
        sobra = n == BLOCO && r.read(&mut proximo)? == 1;
        lidos += n as u64;
        bloco(&b, inicio, inicio + n, !sobra, &mut cabeca, &mut antes, &mut o);
        o.despejar()?;
        if !passo(lidos) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        if !sobra {
            break;
        }
        let fim = inicio + n;
        let tira = fim - JANELA;
        b.copy_within(tira..fim, 0);
        antes.copy_within(tira..fim, 0);
        for x in cabeca.iter_mut().chain(antes[..JANELA].iter_mut()) {
            *x = (*x - tira as i32).max(-1);
        }
        inicio = JANELA;
    }
    o.alinhar();
    o.despejar()
}
fn chave(b: &[u8], i: usize) -> usize {
    ((b[i] as usize) << 10 ^ (b[i + 1] as usize) << 5 ^ b[i + 2] as usize) & 0x7fff
}
fn faixa_tam(n: usize) -> usize {
    BASE_TAM.partition_point(|b| *b as usize <= n) - 1
}
fn faixa_dist(n: usize) -> usize {
    BASE_DIST.partition_point(|b| *b as usize <= n) - 1
}
fn bloco<W: Write>(b: &[u8], de: usize, ate: usize, ultimo: bool, cabeca: &mut [i32], antes: &mut [i32], o: &mut Saida<W>) {
    // Símbolos: (letra, 0) ou (comprimento, distância).
    let mut v: Vec<(u16, u16)> = Vec::with_capacity((ate - de) / 2 + 1);
    let guardar = |i: usize, cabeca: &mut [i32], antes: &mut [i32]| {
        if i + 2 < ate {
            let h = chave(b, i);
            antes[i] = cabeca[h];
            cabeca[h] = i as i32;
        }
    };
    let achar = |i: usize, cabeca: &[i32], antes: &[i32], minimo: usize| {
        let (mut melhor, mut onde) = (minimo, 0);
        if i + 2 >= ate {
            return (0, 0);
        }
        let max = (ate - i).min(258);
        let mut c = cabeca[chave(b, i)];
        for _ in 0..48 {
            if c < 0 || i - c as usize > JANELA || melhor >= max {
                break;
            }
            let k = c as usize;
            if b[k + melhor] == b[i + melhor] {
                let n = b[k..k + max].iter().zip(&b[i..i + max]).take_while(|(x, y)| x == y).count();
                if n > melhor {
                    melhor = n;
                    onde = i - k;
                }
            }
            c = antes[k];
        }
        // Três letras iguais muito longe gastam mais que escrevê-las.
        if onde == 0 || (melhor == 3 && onde > 4096) {
            (0, 0)
        } else {
            (melhor, onde)
        }
    };
    let mut i = de;
    while i < ate {
        let (n, d) = achar(i, cabeca, antes, 2);
        guardar(i, cabeca, antes);
        // Vale esperar uma letra se a repetição seguinte for maior.
        if n == 0 || (n < 32 && i + 1 < ate && achar(i + 1, cabeca, antes, n).0 > n) {
            v.push((b[i] as u16, 0));
            i += 1;
        } else {
            v.push((n as u16, d as u16));
            for k in i + 1..i + n {
                guardar(k, cabeca, antes);
            }
            i += n;
        }
    }
    let (mut fl, mut fd) = (vec![0u32; 286], vec![0u32; 30]);
    fl[256] = 1;
    for (n, d) in &v {
        if *d == 0 {
            fl[*n as usize] += 1;
        } else {
            fl[257 + faixa_tam(*n as usize)] += 1;
            fd[faixa_dist(*d as usize)] += 1;
        }
    }
    let (tl, mut td) = (comprimentos(&fl, 15), comprimentos(&fd, 15));
    if td.iter().all(|t| *t == 0) {
        td[0] = 1;
    }
    let custo = |tl: &[u8], td: &[u8]| -> usize {
        fl.iter().zip(tl).enumerate().map(|(i, (f, t))| *f as usize * (*t as usize + if i > 256 { EXTRA_TAM[i - 257] as usize } else { 0 })).sum::<usize>()
            + fd.iter().zip(td).enumerate().map(|(i, (f, t))| *f as usize * (*t as usize + EXTRA_DIST[i] as usize)).sum::<usize>()
    };
    let nl = tl.iter().rposition(|t| *t > 0).map_or(257, |p| p + 1).max(257);
    let nd = td.iter().rposition(|t| *t > 0).map_or(1, |p| p + 1);
    // Os comprimentos também são comprimidos, com repetições contadas.
    let todos: Vec<u8> = tl[..nl].iter().chain(&td[..nd]).copied().collect();
    let mut rep: Vec<(u8, u8, u8)> = vec![];
    let mut k = 0;
    while k < todos.len() {
        let t = todos[k];
        let n = todos[k..].iter().take_while(|x| **x == t).count();
        if t == 0 && n >= 3 {
            let n = n.min(138);
            rep.push(if n <= 10 { (17, n as u8 - 3, 3) } else { (18, n as u8 - 11, 7) });
            k += n;
        } else {
            rep.push((t, 0, 0));
            k += 1;
            let mut r = n - 1;
            while t > 0 && r >= 3 {
                let m = r.min(6);
                rep.push((16, m as u8 - 3, 2));
                k += m;
                r -= m;
            }
        }
    }
    let mut fc = vec![0u32; 19];
    for r in &rep {
        fc[r.0 as usize] += 1;
    }
    let tc = comprimentos(&fc, 7);
    let nc = ORDEM.iter().rposition(|i| tc[*i] > 0).map_or(4, |p| p + 1).max(4);
    let dinamico = 14 + nc * 3 + rep.iter().map(|r| tc[r.0 as usize] as usize + r.2 as usize).sum::<usize>() + custo(&tl, &td);
    let (xl, xd) = fixos();
    let fixo = custo(&xl, &xd);
    let puro = (ate - de) * 8 + 32 * (1 + (ate - de) / 65535) + 8;
    if puro <= dinamico.min(fixo) {
        let mut p = b[de..ate].chunks(65535).peekable();
        if ate == de {
            o.por(ultimo as u32, 3);
            o.alinhar();
            o.por(0xffff_0000, 32);
        }
        while let Some(c) = p.next() {
            o.por((ultimo && p.peek().is_none()) as u32, 3);
            o.alinhar();
            o.por(c.len() as u32, 16);
            o.por(!(c.len() as u32) & 0xffff, 16);
            o.b.extend_from_slice(c);
        }
        return;
    }
    let (tl, td) = if fixo <= dinamico {
        o.por(ultimo as u32 | 1 << 1, 3);
        (xl, xd)
    } else {
        o.por(ultimo as u32 | 2 << 1, 3);
        o.por(nl as u32 - 257, 5);
        o.por(nd as u32 - 1, 5);
        o.por(nc as u32 - 4, 4);
        for i in ORDEM.iter().take(nc) {
            o.por(tc[*i] as u32, 3);
        }
        let cc = codigos(&tc);
        for (s, e, n) in rep {
            o.por(cc[s as usize], tc[s as usize] as u32);
            o.por(e as u32, n as u32);
        }
        (tl, td)
    };
    let (cl, cd) = (codigos(&tl), codigos(&td));
    for (n, d) in v {
        if d == 0 {
            o.por(cl[n as usize], tl[n as usize] as u32);
        } else {
            let i = faixa_tam(n as usize);
            o.por(cl[257 + i], tl[257 + i] as u32);
            o.por((n - BASE_TAM[i]) as u32, EXTRA_TAM[i] as u32);
            let j = faixa_dist(d as usize);
            o.por(cd[j], td[j] as u32);
            o.por((d - BASE_DIST[j]) as u32, EXTRA_DIST[j] as u32);
        }
    }
    o.por(cl[256], tl[256] as u32);
}
/// Quantos bits cada símbolo ganha, com no máximo `max`.
fn comprimentos(freq: &[u32], max: usize) -> Vec<u8> {
    let mut s: Vec<(u32, usize)> = freq.iter().enumerate().filter(|x| *x.1 > 0).map(|(i, f)| (*f, i)).collect();
    let mut t = vec![0u8; freq.len()];
    if s.len() < 2 {
        if let Some(x) = s.first() {
            t[x.1] = 1;
        }
        return t;
    }
    s.sort_unstable();
    // Junta sempre os dois menores: folhas em ordem e nós novos também em ordem dispensam um monte.
    let n = s.len();
    let mut peso: Vec<u64> = s.iter().map(|x| x.0 as u64).collect();
    let mut pai = vec![0usize; 2 * n - 1];
    let (mut f, mut g) = (0, n);
    for novo in n..2 * n - 1 {
        let mut menor = || {
            if f < n && (g >= novo || peso[f] <= peso[g]) {
                f += 1;
                f - 1
            } else {
                g += 1;
                g - 1
            }
        };
        let (a, b) = (menor(), menor());
        pai[a] = novo;
        pai[b] = novo;
        peso.push(peso[a] + peso[b]);
    }
    let mut fundo = vec![0usize; 2 * n - 1];
    for i in (0..2 * n - 2).rev() {
        fundo[i] = fundo[pai[i]] + 1;
    }
    let mut conta = vec![0u32; max + 1];
    for p in &fundo[..n] {
        conta[(*p).min(max)] += 1;
    }
    // Se algum passou do limite, empresta espaço dos códigos mais curtos até a conta fechar.
    let mut total: u32 = conta.iter().enumerate().skip(1).map(|(i, c)| c << (max - i)).sum();
    while total > 1 << max {
        conta[max] -= 1;
        if let Some(i) = (1..max).rev().find(|i| conta[*i] > 0) {
            conta[i] -= 1;
            conta[i + 1] += 2;
        }
        total -= 1;
    }
    let mut k = n;
    for (i, c) in conta.iter().enumerate().skip(1) {
        for _ in 0..*c {
            k -= 1;
            t[s[k].1] = i as u8;
        }
    }
    t
}
pub struct Crc(u32);
impl Crc {
    pub fn novo() -> Crc {
        Crc(!0)
    }
    pub fn somar(&mut self, b: &[u8]) {
        static T: [u32; 256] = {
            let mut t = [0u32; 256];
            let mut i = 0;
            while i < 256 {
                let (mut c, mut k) = (i as u32, 0);
                while k < 8 {
                    c = if c & 1 == 1 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 };
                    k += 1;
                }
                t[i] = c;
                i += 1;
            }
            t
        };
        for x in b {
            self.0 = T[(self.0 as u8 ^ x) as usize] ^ self.0 >> 8;
        }
    }
    pub fn valor(&self) -> u32 {
        !self.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn ida_e_volta(d: &[u8]) -> usize {
        let mut z = vec![];
        desinflar(d, &mut z, &mut |_| true).unwrap();
        let mut v = vec![];
        inflar(&z[..], &mut v).unwrap();
        assert!(v == d, "{} bytes voltaram diferentes", d.len());
        z.len()
    }
    fn sorteio(n: usize, m: u32) -> Vec<u8> {
        let mut s = 0x1234_5678u32;
        (0..n)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((s >> 20) % m) as u8
            })
            .collect()
    }
    #[test]
    fn volta_igual() {
        for n in [0, 1, 2, 3, 257, 258, 259, 65_535, 65_536, 65_537, 200_000] {
            ida_e_volta(&vec![7u8; n]);
            ida_e_volta(&sorteio(n, 256));
            ida_e_volta(&sorteio(n, 5));
        }
        let t = "O rato roeu a roupa do rei de Roma; ação e coração. ".repeat(9000);
        assert!(ida_e_volta(t.as_bytes()) < t.len() / 50);
        assert!(ida_e_volta(&sorteio(300_000, 256)) < 300_000 + 100);
        // Frequências muito desiguais pedem códigos maiores que o limite.
        let mut d = vec![];
        for i in 0..24u32 {
            d.extend(vec![i as u8; 1 << (i / 2 + (i > 12) as u32 * 2)]);
        }
        let mut k = 1;
        for i in 0..d.len() {
            k = (k * 48_271 + 11) % d.len();
            d.swap(i, k);
        }
        ida_e_volta(&d);
    }
    #[test]
    fn conhece_a_forma_oficial() {
        // "olá" comprimido por outro programa, em bloco fixo e em bloco puro.
        let mut v = vec![];
        inflar(&[0x4b, 0x04, 0x00][..], &mut v).unwrap();
        assert_eq!(v, b"a");
        v.clear();
        inflar(&[1, 3, 0, 0xfc, 0xff, b'a', b'b', b'c'][..], &mut v).unwrap();
        assert_eq!(v, b"abc");
        let mut c = Crc::novo();
        c.somar(b"123456789");
        assert_eq!(c.valor(), 0xcbf4_3926);
    }
    /// O começo da "Canção do exílio", comprimido pelo zlib em um bloco com códigos próprios.
    #[test]
    fn bloco_dinamico_de_outro_programa() {
        let z = "95903d6ec3300c85779de21d40f0053275e8e874e80918854d5458624c4a1e7c9a1a9d9a6be8628552a3e8da85e0cfc7f7088e315f0985557b4cb8d194382a9977\
                 2ff9cc08940b41f04aa7d8b6837b32d0c2e6315706cd35e222face919277c7f629bf258224c1d4b6c1b9a3980942fbaa0f8f44d1c05694a7eed3a76458daa62b93\
                 a1b4fbcebc4da2bc13623889cd95ff024b3cd32ef0c87fba94fadae0dc73428896483d4cd698afe2d13e902516f66eecec4d696505e720b9a8806bbff9e0c67ffd\
                 6570df";
        let z: Vec<u8> = (0..z.len() / 2).map(|i| u8::from_str_radix(&z[2 * i..2 * i + 2], 16).unwrap()).collect();
        let t = "Minha terra tem palmeiras,\nOnde canta o Sabiá;\nAs aves, que aqui gorjeiam,\nNão gorjeiam como lá.\n\n\
                 Nosso céu tem mais estrelas,\nNossas várzeas têm mais flores,\nNossos bosques têm mais vida,\nNossa vida mais amores.\n\n\
                 Em cismar, sozinho, à noite,\nMais prazer encontro eu lá;\nMinha terra tem palmeiras,\nOnde canta o Sabiá.\n";
        let mut v = vec![];
        inflar(&z[..], &mut v).unwrap();
        assert_eq!(String::from_utf8(v).unwrap(), t);
    }
    /// Escreve um bloco fixo bit a bit, como a RFC 1951 manda, sem usar nada do compressor daqui.
    #[derive(Default)]
    struct Mao {
        z: Vec<u8>,
        bits: u32,
    }
    impl Mao {
        fn por(&mut self, v: u32, n: u32) {
            for i in 0..n {
                if self.bits % 8 == 0 {
                    self.z.push(0);
                }
                *self.z.last_mut().unwrap() |= ((v >> i & 1) as u8) << (self.bits % 8);
                self.bits += 1;
            }
        }
        /// Os códigos vão do bit mais alto para o mais baixo.
        fn codigo(&mut self, v: u32, n: u32) {
            (0..n).rev().for_each(|i| self.por(v >> i & 1, 1));
        }
        fn simbolo(&mut self, s: u32) {
            match s {
                0..=143 => self.codigo(0x30 + s, 8),
                144..=255 => self.codigo(0x190 + s - 144, 9),
                256..=279 => self.codigo(s - 256, 7),
                _ => self.codigo(0xc0 + s - 280, 8),
            }
        }
        fn repetir(&mut self, tam: usize, dist: usize) {
            let faixa = |base: &[u16], v: usize| base.iter().rposition(|b| *b as usize <= v).unwrap();
            let i = faixa(&BASE_TAM, tam);
            self.simbolo(257 + i as u32);
            self.por(tam as u32 - BASE_TAM[i] as u32, EXTRA_TAM[i] as u32);
            let i = faixa(&BASE_DIST, dist);
            self.codigo(i as u32, 5);
            self.por((dist - BASE_DIST[i] as usize) as u32, EXTRA_DIST[i] as u32);
        }
    }
    /// Um pedaço pode repetir o que passou há até 32 KB, e o que já foi escrito no disco não pode fazer falta.
    #[test]
    fn repete_de_ate_32_kb_atras() {
        let (mut m, mut certo, mut s) = (Mao::default(), vec![], 7u32);
        let mut dado = |n: usize| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) as usize % n
        };
        m.por(0b011, 3);
        while certo.len() < 1 << 20 {
            for _ in 0..dado(40) + 1 {
                let b = dado(256) as u8;
                m.simbolo(b as u32);
                certo.push(b);
            }
            let (longe, tam) = (certo.len().min(32 * 1024), dado(256) + 3);
            let dist = match dado(4) {
                0 => longe,
                1 => longe - dado(longe.min(300)),
                2 => dado(longe.min(8)) + 1,
                _ => dado(longe) + 1,
            };
            m.repetir(tam, dist);
            for _ in 0..tam {
                certo.push(certo[certo.len() - dist]);
            }
        }
        m.simbolo(256);
        let mut v = vec![];
        inflar(&m.z[..], &mut v).unwrap();
        assert!(v == certo);
        // Antes do começo não há nada para repetir.
        for dist in [2, 4, 32 * 1024] {
            let mut m = Mao::default();
            m.por(0b011, 3);
            m.simbolo(b'a' as u32);
            m.repetir(3, dist);
            m.simbolo(256);
            assert!(inflar(&m.z[..], &mut vec![]).is_err(), "{dist}");
        }
    }
    #[test]
    fn estragado_da_erro() {
        let mut z = vec![];
        desinflar(&sorteio(20_000, 9)[..], &mut z, &mut |_| true).unwrap();
        for i in (0..z.len()).step_by(37) {
            let mut c = z.clone();
            c[i] ^= 0x5a;
            let _ = inflar(&c[..], &mut vec![]);
            assert!(inflar(&z[..i], &mut vec![]).is_err());
        }
        assert_eq!(comprimentos(&[0, 3, 0], 15), [0, 1, 0]);
    }
}
