//! As legendas de dentro de um .mkv ou .webm. O tocador do Windows não as entrega, então lemos o arquivo nós mesmos, saltando o som
//! e a imagem. Tudo que vem do arquivo é conferido antes de usar: tamanhos, posições e profundidade. Sem `unsafe`.
use crate::legenda::{self, Fala};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Trilha {
    pub numero: u64,
    pub lingua: String,
    pub nome: String,
    pub padrao: bool,
    /// Só traduz placas e trechos em outra língua.
    pub parcial: bool,
    ass: bool,
    /// Bytes que faltam no começo de cada bloco.
    prefixo: Vec<u8>,
}

struct Leitor<R> {
    f: R,
    tam: u64,
    ini: u64,
    pedaco: Vec<u8>,
}
/// Pequeno de propósito: quase tudo é pulado, só os nomes e tamanhos importam.
const PEDACO: usize = 4 << 10;
/// Nenhuma fala chega perto disso.
const MAIOR: u64 = 1 << 20;
/// O começo igual de todos os blocos tem um ou dois bytes. Ele se repete em cada fala: grande, um arquivo pequeno encheria a memória.
const PREFIXO: u64 = 256;
/// O texto de todas as trilhas somado. Trinta línguas de um filme não chegam a um quinto disso.
const TETO: usize = 16 << 20;
/// Nomes e siglas, em bytes, e trilhas de um arquivo.
const NOME: u64 = 1 << 10;
const TRILHAS: usize = 250;
impl<R: Read + Seek> Leitor<R> {
    fn novo(mut f: R) -> Option<Leitor<R>> {
        let tam = f.seek(SeekFrom::End(0)).ok()?;
        Some(Leitor { f, tam, ini: 0, pedaco: vec![] })
    }
    /// `n` bytes a partir de `pos`. `None` se passam do fim ou são grandes demais.
    fn ler(&mut self, pos: u64, n: u64) -> Option<&[u8]> {
        if n > MAIOR || pos.checked_add(n)? > self.tam {
            return None;
        }
        if pos < self.ini || pos + n > self.ini + self.pedaco.len() as u64 {
            let q = (n as usize).max(PEDACO).min((self.tam - pos) as usize);
            self.pedaco.resize(q, 0);
            // Se falhar no meio, o que sobrou aqui não vale.
            self.ini = u64::MAX;
            self.f.seek(SeekFrom::Start(pos)).ok()?;
            self.f.read_exact(&mut self.pedaco).ok()?;
            self.ini = pos;
        }
        let i = (pos - self.ini) as usize;
        Some(&self.pedaco[i..i + n as usize])
    }
    /// Número de tamanho variável: quantos bytes ocupou e o valor. Com `marca`, o primeiro bit fica, como nos nomes dos elementos.
    fn variavel(&mut self, pos: u64, marca: bool) -> Option<(u64, u64)> {
        let b = self.ler(pos, 1)?[0];
        let n = b.leading_zeros() as u64 + 1;
        if n > 8 {
            return None;
        }
        let v = self.ler(pos, n)?;
        let mut x = if marca { v[0] as u64 } else { v[0] as u64 & (0xFF >> n) };
        for b in &v[1..] {
            x = x << 8 | *b as u64;
        }
        Some((n, x))
    }
    /// O elemento em `pos`: nome, onde começa o conteúdo e onde ele termina. Sem tamanho declarado, vai até `fim`.
    fn elemento(&mut self, pos: u64, fim: u64) -> Option<(u64, u64, u64)> {
        let (a, nome) = self.variavel(pos, true)?;
        let (b, tam) = self.variavel(pos + a, false)?;
        let ini = pos + a + b;
        let sem = tam == (1u64 << (7 * b)) - 1;
        if ini > fim {
            return None;
        }
        Some((nome, ini, if sem { fim } else { ini.checked_add(tam)?.min(fim) }))
    }
    fn numero(&mut self, ini: u64, fim: u64) -> u64 {
        self.ler(ini, (fim - ini).min(8)).map_or(0, |v| v.iter().fold(0, |x, b| x << 8 | *b as u64))
    }
    fn texto(&mut self, ini: u64, fim: u64) -> String {
        self.ler(ini, (fim - ini).min(NOME)).map_or(String::new(), |v| String::from_utf8_lossy(v).trim_end_matches('\0').to_string())
    }
    /// Os filhos diretos de um elemento.
    fn filhos(&mut self, mut pos: u64, fim: u64) -> Vec<(u64, u64, u64)> {
        let mut v = vec![];
        while pos < fim && v.len() < 200_000 {
            let Some(e) = self.elemento(pos, fim) else { break };
            v.push(e);
            pos = e.2;
        }
        v
    }

    fn tem_imagem(&mut self, ini: u64, fim: u64) -> bool {
        self.filhos(ini, fim).iter().any(|e| e.0 == 0x83 && self.numero(e.1, e.2) == 1)
    }
    fn trilha(&mut self, ini: u64, fim: u64) -> Option<Trilha> {
        let mut t = Trilha { numero: 0, lingua: "eng".into(), nome: String::new(), padrao: true, parcial: false, ass: false, prefixo: vec![] };
        let (mut tipo, mut codec) = (0, String::new());
        for (n, a, b) in self.filhos(ini, fim) {
            match n {
                0xD7 => t.numero = self.numero(a, b),
                0x83 => tipo = self.numero(a, b),
                0x86 => codec = self.texto(a, b),
                0x536E => t.nome = self.texto(a, b),
                0x22B59C => t.lingua = self.texto(a, b),
                // A forma nova, "pt-BR", vale mais que a antiga.
                0x22B59D => t.lingua = self.texto(a, b),
                0x88 => t.padrao = self.numero(a, b) != 0,
                0x55AA => t.parcial = self.numero(a, b) != 0,
                0x6D80 => {
                    // Só o jeito que corta um começo sempre igual; o comprimido de verdade fica de fora.
                    for (_, a, b) in self.filhos(a, b) {
                        for (n, a, b) in self.filhos(a, b) {
                            if n == 0x5035 {
                                return None;
                            }
                            if n == 0x5034 {
                                let c = self.filhos(a, b);
                                let jeito = c.iter().find(|c| c.0 == 0x4254).map_or(0, |c| self.numero(c.1, c.2));
                                if jeito != 3 {
                                    return None;
                                }
                                if let Some(c) = c.iter().find(|c| c.0 == 0x4255) {
                                    t.prefixo = self.ler(c.1, Some(c.2 - c.1).filter(|n| *n <= PREFIXO)?)?.to_vec();
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        t.ass = codec.starts_with("S_TEXT/ASS") || codec.starts_with("S_TEXT/SSA") || codec == "S_ASS" || codec == "S_SSA";
        (tipo == 0x11 && (t.ass || codec == "S_TEXT/UTF8" || codec == "S_TEXT/WEBVTT")).then_some(t)
    }
}

impl<R: Read + Seek> Leitor<R> {
    /// Onde começa o grupo que toca em `quando`, pelo índice do arquivo. Sem índice, `None`.
    fn salto(&mut self, ini: u64, fim: u64, quando: u64) -> Option<u64> {
        // O mapa fica logo no começo e diz onde está o índice, que costuma ir no fim.
        let mut indice = None;
        let mut p = ini;
        for _ in 0..8 {
            let (n, a, b) = self.elemento(p, fim)?;
            if n == 0x114D9B74 {
                for (_, a, b) in self.filhos(a, b).into_iter().filter(|e| e.0 == 0x4DBB) {
                    let f = self.filhos(a, b);
                    let de = |n: u64| f.iter().find(|e| e.0 == n).copied();
                    if let (Some(q), Some(o)) = (de(0x53AB), de(0x53AC)) {
                        if self.numero(q.1, q.2) == 0x1C53BB6B {
                            indice = ini.checked_add(self.numero(o.1, o.2));
                        }
                    }
                }
                break;
            }
            p = b;
        }
        let (n, a, b) = self.elemento(indice.filter(|i| *i < fim)?, fim)?;
        if n != 0x1C53BB6B {
            return None;
        }
        let mut achado = None;
        for (_, a, b) in self.filhos(a, b).into_iter().filter(|e| e.0 == 0xBB) {
            let f = self.filhos(a, b);
            let Some(t) = f.iter().find(|e| e.0 == 0xB3).copied() else { continue };
            if self.numero(t.1, t.2) > quando {
                break;
            }
            let Some(o) = f.iter().find(|e| e.0 == 0xB7).copied() else { continue };
            if let Some(o) = self.filhos(o.1, o.2).into_iter().find(|e| e.0 == 0xF1) {
                achado = ini.checked_add(self.numero(o.1, o.2));
            }
        }
        // O índice pode estar errado: só vale se ali houver mesmo um grupo.
        let p = achado.filter(|p| *p < fim)?;
        (self.elemento(p, fim)?.0 == 0x1F43B675).then_some(p)
    }
}

/// Lê o arquivo inteiro uma vez, começando pelo pedaço que toca em `inicio` segundos e depois voltando ao começo. `trilhas` chega logo, com a notícia de haver ou não imagem; `falas` chega aos poucos, conforme anda. Qualquer um dos dois devolve `false` para parar.
fn percorrer<R: Read + Seek>(f: R, inicio: f64, trilhas: &mut dyn FnMut(&[Trilha], bool) -> bool, falas: &mut dyn FnMut(usize, Vec<Fala>) -> bool) -> Option<()> {
    let mut l = Leitor::novo(f)?;
    let tam = l.tam;
    let (nome, _, fim) = l.elemento(0, tam)?;
    if nome != 0x1A45DFA3 {
        return None;
    }
    let (nome, raiz, mut fim) = l.elemento(fim, tam)?;
    let mut pos = raiz;
    // Primeiro grupo do arquivo e onde a leitura começou de verdade, quando não foi por ele.
    let mut saltou: Option<(u64, u64)> = None;
    let mut viu = false;
    if nome != 0x18538067 {
        return None;
    }
    let mut escala = 1_000_000u64;
    let mut t: Vec<Trilha> = vec![];
    let (mut letras, mut quantas) = (0, 0);
    loop {
        if pos >= fim {
            // Chegou ao fim: falta o que ficou para trás no salto.
            let Some((primeiro, ate)) = saltou.take() else { break };
            (pos, fim) = (primeiro, ate);
            continue;
        }
        let (nome, a, mut b) = l.elemento(pos, fim)?;
        match nome {
            0x1549A966 => {
                for (n, a, b) in l.filhos(a, b) {
                    if n == 0x2AD7B1 {
                        escala = l.numero(a, b).max(1);
                    }
                }
            }
            0x1654AE6B => {
                let todas: Vec<_> = l.filhos(a, b).into_iter().filter(|e| e.0 == 0xAE).collect();
                let imagem = todas.iter().any(|e| l.tem_imagem(e.1, e.2));
                t = todas.into_iter().filter_map(|e| l.trilha(e.1, e.2)).take(TRILHAS).collect();
                if !trilhas(&t, imagem) || t.is_empty() {
                    return Some(());
                }
            }
            0x1F43B675 if !t.is_empty() => {
                if !viu {
                    viu = true;
                    let quando = ((inicio - 10.0).max(0.0) * 1e9 / escala as f64) as u64;
                    if let Some(p) = Some(quando).filter(|q| *q > 0).and_then(|q| l.salto(raiz, fim, q)).filter(|p| *p > pos) {
                        saltou = Some((pos, p));
                        pos = p;
                        continue;
                    }
                }
                let mut achadas: Vec<Vec<Fala>> = vec![vec![]; t.len()];
                let (mut p, mut base) = (a, 0u64);
                while p < b && letras < TETO && quantas < legenda::MAXIMO {
                    let Some((n, x, y)) = l.elemento(p, b) else { break };
                    // Um grupo sem tamanho declarado acaba onde começa o próximo.
                    if matches!(n, 0x1F43B675 | 0x1C53BB6B | 0x1254C367 | 0x1043A770) {
                        b = p;
                        break;
                    }
                    match n {
                        0xE7 => base = l.numero(x, y),
                        0xA0 => {
                            // Legendas vêm em grupo, que diz a duração. Os de som e imagem são largos: basta ver o primeiro filho.
                            if y - x <= MAIOR {
                                let filhos = l.filhos(x, y);
                                let dura = filhos.iter().find(|e| e.0 == 0x9B).map(|e| l.numero(e.1, e.2));
                                if let (Some(e), Some(d)) = (filhos.iter().find(|e| e.0 == 0xA1), dura) {
                                    if let Some((i, f)) = bloco(&mut l, &t, e.1, e.2, base, d, escala) {
                                        (letras, quantas) = (letras + f.texto.len(), quantas + 1);
                                        achadas[i].push(f);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    p = y;
                }
                for (i, v) in achadas.into_iter().enumerate().filter(|x| !x.1.is_empty()) {
                    if !falas(i, v) {
                        return Some(());
                    }
                }
                if letras >= TETO || quantas >= legenda::MAXIMO {
                    return Some(());
                }
            }
            _ => {}
        }
        pos = b;
    }
    Some(())
}
fn bloco<R: Read + Seek>(l: &mut Leitor<R>, t: &[Trilha], ini: u64, fim: u64, base: u64, dura: u64, escala: u64) -> Option<(usize, Fala)> {
    let (n, numero) = l.variavel(ini, false)?;
    let i = t.iter().position(|t| t.numero == numero)?;
    let c = l.ler(ini + n, 3)?;
    let desvio = i16::from_be_bytes([c[0], c[1]]) as i64;
    // Vários quadros em um bloco só não acontece com legendas.
    if c[2] & 0x06 != 0 {
        return None;
    }
    let ini = ini + n + 3;
    let bruto = [&t[i].prefixo[..], l.ler(ini, fim.checked_sub(ini)?)?].concat();
    let texto = String::from_utf8_lossy(&bruto);
    // Dentro do .mkv a linha do .ass vem sem as horas: ordem, camada, estilo, nome, três margens, efeito e texto.
    let texto = if t[i].ass { legenda::de_ass(texto.splitn(9, ',').nth(8)?) } else { legenda::limpar(&texto) };
    let s = |v: i64| (v.max(0) as f64) * escala as f64 / 1e9;
    let de = (base as i64).checked_add(desvio)?;
    (!texto.is_empty()).then(|| (i, Fala { de: s(de), ate: s(de.saturating_add(dura.min(i64::MAX as u64 / 2) as i64)), texto }))
}
pub fn ler(p: &Path, inicio: f64, trilhas: &mut dyn FnMut(&[Trilha], bool) -> bool, falas: &mut dyn FnMut(usize, Vec<Fala>) -> bool) -> Option<()> {
    percorrer(File::open(p).ok()?, inicio, trilhas, falas)
}

#[cfg(test)]
pub mod testes {
    use super::*;
    use std::io::Cursor;
    /// Uma trilha só, deste tipo: 1 é imagem e 2 é som. Nenhuma fala.
    pub fn so_com(tipo: u8) -> Vec<u8> {
        [e(0x1A45DFA3, &[]), e(0x18538067, &e(0x1654AE6B, &e(0xAE, &[e(0xD7, &[1]), e(0x83, &[tipo])].concat())))].concat()
    }
    /// Um vídeo com estas legendas: a língua, se o arquivo a sugere, se só traduz placas e a única fala de cada uma, em 1 s.
    pub fn com_legendas(v: &[(&str, bool, bool, &str)]) -> Vec<u8> {
        let imagem = e(0xAE, &[e(0xD7, &[99]), e(0x83, &[1])].concat());
        let t = v.iter().enumerate().map(|(i, x)| trilha(i as u8 + 1, "S_TEXT/UTF8", &[e(0x22B59D, x.0.as_bytes()), e(0x88, &[x.1 as u8]), e(0x55AA, &[x.2 as u8])].concat()));
        let g = v.iter().enumerate().map(|(i, x)| grupo(i as u8 + 1, 0, 200, x.3));
        let info = e(0x1549A966, &e(0x2AD7B1, &10_000_000u32.to_be_bytes()));
        [e(0x1A45DFA3, &[]), e(0x18538067, &[info, e(0x1654AE6B, &[vec![imagem], t.collect()].concat().concat()), e(0x1F43B675, &[vec![e(0xE7, &[100])], g.collect()].concat().concat())].concat())].concat()
    }
    fn e(nome: u32, d: &[u8]) -> Vec<u8> {
        let mut v: Vec<u8> = nome.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
        v.push(0x40 | (d.len() >> 8) as u8);
        v.push(d.len() as u8);
        v.extend(d);
        v
    }
    fn trilha(n: u8, codec: &str, extra: &[u8]) -> Vec<u8> {
        e(0xAE, &[e(0xD7, &[n]), e(0x83, &[0x11]), e(0x86, codec.as_bytes()), e(0x22B59C, b"por"), extra.to_vec()].concat())
    }
    fn grupo(n: u8, desvio: i16, dura: u8, t: &str) -> Vec<u8> {
        let d = desvio.to_be_bytes();
        e(0xA0, &[e(0xA1, &[&[0x80 | n, d[0], d[1], 0][..], t.as_bytes()].concat()), e(0x9B, &[dura])].concat())
    }
    fn arquivo() -> Vec<u8> {
        let corta = e(0x6D80, &e(0x6240, &e(0x5034, &[e(0x4254, &[3]), e(0x4255, b"Oi")].concat())));
        let som = e(0xAE, &[e(0xD7, &[1]), e(0x83, &[2]), e(0x86, b"A_AAC")].concat());
        let trilhas = e(0x1654AE6B, &[som, trilha(2, "S_TEXT/UTF8", &corta), trilha(3, "S_TEXT/ASS", &e(0x88, &[0])), trilha(4, "S_HDMV/PGS", &[])].concat());
        // Relógio de 10 ms.
        let info = e(0x1549A966, &e(0x2AD7B1, &10_000_000u32.to_be_bytes()));
        let um = e(0x1F43B675, &[e(0xE7, &[100]), e(0xA3, &[0x81, 0, 0, 0, 9, 9]), grupo(2, 50, 100, ", você"), grupo(3, -20, 50, "7,0,Default,,0,0,0,,{\\i1}Um, dois\\Ntrês")].concat());
        let dois = e(0x1F43B675, &[e(0xE7, &[1, 0x2C]), grupo(2, 0, 10, "!")].concat());
        [e(0x1A45DFA3, &[]), e(0x18538067, &[info, trilhas, um, dois].concat())].concat()
    }
    type Lido = (Vec<Trilha>, Vec<(usize, Fala)>);
    fn tudo(b: Vec<u8>) -> Lido {
        let (mut t, mut f) = (vec![], vec![]);
        percorrer(Cursor::new(b), 0.0, &mut |x, _| { t = x.to_vec(); true }, &mut |i, v| { f.extend(v.into_iter().map(|x| (i, x))); true });
        (t, f)
    }
    #[test]
    fn le_as_duas_trilhas() {
        let (t, f) = tudo(arquivo());
        assert_eq!(t.iter().map(|t| (t.numero, t.lingua.as_str(), t.padrao, t.ass)).collect::<Vec<_>>(), [(2, "por", true, false), (3, "por", false, true)]);
        assert_eq!(f, [
            (0, Fala { de: 1.5, ate: 2.5, texto: "Oi, você".into() }),
            (1, Fala { de: 0.8, ate: 1.3, texto: "Um, dois\ntrês".into() }),
            (0, Fala { de: 3.0, ate: 3.1, texto: "Oi!".into() }),
        ]);
    }
    #[test]
    fn para_quando_pedem() {
        let mut n = 0;
        percorrer(Cursor::new(arquivo()), 0.0, &mut |_, _| true, &mut |_, _| { n += 1; false });
        assert_eq!(n, 1);
        percorrer(Cursor::new(arquivo()), 0.0, &mut |_, _| false, &mut |_, _| panic!("não era para ler"));
    }
    /// Três grupos, um a cada 30 s, com mapa no começo e índice no fim.
    fn com_indice() -> Vec<u8> {
        let info = e(0x1549A966, &e(0x2AD7B1, &10_000_000u32.to_be_bytes()));
        let trilhas = e(0x1654AE6B, &trilha(2, "S_TEXT/UTF8", &[]));
        let g: Vec<Vec<u8>> = (0..3u16).map(|i| e(0x1F43B675, &[e(0xE7, &(i * 3000).to_be_bytes()), grupo(2, 0, 100, &format!("fala {i}"))].concat())).collect();
        let mapa = |onde: u16| e(0x114D9B74, &e(0x4DBB, &[e(0x53AB, &0x1C53BB6Bu32.to_be_bytes()), e(0x53AC, &onde.to_be_bytes())].concat()));
        let antes = mapa(0).len() + info.len() + trilhas.len();
        let mut onde = antes;
        let mut pontos = vec![];
        for (i, x) in g.iter().enumerate() {
            pontos.extend(e(0xBB, &[e(0xB3, &(i as u16 * 3000).to_be_bytes()), e(0xB7, &[e(0xF7, &[1]), e(0xF1, &(onde as u16).to_be_bytes())].concat())].concat()));
            onde += x.len();
        }
        [e(0x1A45DFA3, &[]), e(0x18538067, &[mapa(onde as u16), info, trilhas, g.concat(), e(0x1C53BB6B, &pontos)].concat())].concat()
    }
    fn ordem(inicio: f64) -> Vec<String> {
        let mut v = vec![];
        percorrer(Cursor::new(com_indice()), inicio, &mut |_, _| true, &mut |_, f| {
            v.extend(f.into_iter().map(|f| f.texto));
            true
        });
        v
    }
    #[test]
    fn comeca_perto_de_onde_esta() {
        assert_eq!(ordem(0.0), ["fala 0", "fala 1", "fala 2"]);
        assert_eq!(ordem(45.0), ["fala 1", "fala 2", "fala 0"]);
        assert_eq!(ordem(9999.0), ["fala 2", "fala 0", "fala 1"]);
    }
    /// Sem tamanho declarado: vai até onde começa o próximo do mesmo nível.
    fn aberto(nome: u32, d: &[u8]) -> Vec<u8> {
        [&nome.to_be_bytes()[..], &[0xFF], d].concat()
    }
    fn so_textos(b: Vec<u8>) -> Vec<String> {
        tudo(b).1.into_iter().map(|f| f.1.texto).collect()
    }
    /// Quem grava a tela ou uma transmissão não sabe o tamanho antes de acabar.
    #[test]
    fn gravacao_sem_tamanhos() {
        let g = |quando: u8, t: &str| aberto(0x1F43B675, &[e(0xE7, &[quando]), e(0xA3, &[0x81, 0, 0, 0, 9]), grupo(2, 0, 9, t)].concat());
        let b = [e(0x1A45DFA3, &[]), aberto(0x18538067, &[e(0x1654AE6B, &trilha(2, "S_TEXT/UTF8", &[])), g(1, "um"), g(2, "dois"), e(0x1C53BB6B, &[]), g(3, "três")].concat())].concat();
        assert_eq!(so_textos(b), ["um", "dois", "três"]);
    }
    #[test]
    fn so_as_que_sabemos_ler() {
        let com = |codec: &str, extra: &[u8], t: &str| so_textos([e(0x1A45DFA3, &[]), e(0x18538067, &[e(0x1654AE6B, &trilha(2, codec, extra)), e(0x1F43B675, &[e(0xE7, &[1]), grupo(2, 0, 9, t)].concat())].concat())].concat());
        assert_eq!(com("S_TEXT/WEBVTT", &[], "<v Ana>Oi<00:00:01.000> você {risos}"), ["Oi você {risos}"]);
        assert_eq!(com("S_TEXT/ASS", &[], "0,0,Default,,0,0,0,,{nota}Oi, você"), ["Oi, você"]);
        // Comprimida de verdade, o que também é o combinado quando o arquivo não diz como, ou trancada com senha.
        let jeito = |d: &[u8]| e(0x6D80, &e(0x6240, d));
        for extra in [jeito(&e(0x5034, &e(0x4254, &[0]))), jeito(&e(0x5034, &[])), jeito(&e(0x5035, &[]))] {
            assert!(com("S_TEXT/UTF8", &extra, "x").is_empty());
        }
        assert!(com("S_VOBSUB", &[], "x").is_empty());
    }
    /// O começo guardado na trilha se repete em cada fala: um arquivo pequeno encheria a memória.
    #[test]
    fn o_texto_tem_teto() {
        let com = |prefixo: usize, falas: usize, t: &str| {
            let corta = e(0x6D80, &e(0x6240, &e(0x5034, &[e(0x4254, &[3]), e(0x4255, &vec![b'a'; prefixo])].concat())));
            let g = aberto(0x1F43B675, &[e(0xE7, &[0]), grupo(2, 0, 9, t).repeat(falas)].concat());
            let v = so_textos([e(0x1A45DFA3, &[]), aberto(0x18538067, &[e(0x1654AE6B, &trilha(2, "S_TEXT/UTF8", &corta)), g].concat())].concat());
            (v.len(), v.iter().map(String::len).sum::<usize>())
        };
        assert_eq!(com(200, 3, "b"), (3, 603));
        assert_eq!(com(10_000, 3000, "b"), (0, 0));
        let (n, letras) = com(250, 100_000, "b");
        assert!(n > 10_000 && letras <= 17 << 20, "{n} falas, {letras} letras");
        assert_eq!(com(0, legenda::MAXIMO + 50_000, "b"), (legenda::MAXIMO, legenda::MAXIMO));
    }
    #[test]
    fn arquivo_estragado_nao_derruba() {
        let c = com_indice();
        for i in 0..c.len() {
            for x in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut c = c.clone();
                c[i] = x;
                percorrer(Cursor::new(c), 45.0, &mut |_, _| true, &mut |_, _| true);
            }
        }
        let b = arquivo();
        // Cortado em qualquer ponto, e com cada byte trocado pelos valores mais perigosos.
        for i in 0..b.len() {
            tudo(b[..i].to_vec());
            for x in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut c = b.clone();
                c[i] = x;
                tudo(c);
            }
        }
        assert_eq!(tudo(b"nada disso".to_vec()).0.len(), 0);
    }
}
