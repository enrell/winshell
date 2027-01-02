//! GIF animado: monta cada quadro sobre o anterior, com o descarte e o tempo gravados no arquivo.
//! Um trabalhador por animação faz a conta fora da janela e guarda só o que cabe no limite de memória.
//! `unsafe` aqui: leitura de metadados do WIC.
use std::{collections::HashMap, path::Path, sync::{mpsc::{channel, Receiver, Sender}, Arc}};
use windows::{core::*, Win32::{Graphics::Imaging::*, System::Com::StructuredStorage::PROPVARIANT}};
use winshell::ui::{imagem::ler_fonte, Pixels};

use crate::ler::{abrir_memoria, Aberta, Falha};

/// Memória para quadros já montados de uma animação.
const LIMITE: usize = 64 << 20;
/// Maior quadro que vale montar, em bytes: uns 6400 × 6400. Um arquivo de 66 bytes pode dizer que mede 65535 × 65535.
const MAIOR: usize = 160 << 20;

type Res<T> = std::result::Result<T, Falha>;
fn bytes(l: u32, a: u32) -> Res<usize> { let n = (l as usize * a as usize).saturating_mul(4); if n > MAIOR { Err(Falha::Grande) } else { Ok(n) } }
/// Uma cópia que avisa quando falta memória, em vez de derrubar o programa.
fn copia(v: &[u8]) -> Res<Vec<u8>> { let mut c = vec![]; c.try_reserve_exact(v.len()).map_err(|_| Falha::Memoria)?; c.extend_from_slice(v); Ok(c) }

/// Um pedaço do GIF, como está no arquivo.
#[derive(Clone, Debug)]
pub struct Pedaco { pub x: u32, pub y: u32, pub px: Pixels, pub atraso: u32, pub descarte: u8 }

/// O que fica na tela depois de um quadro, conforme o descarte.
pub struct Montagem { l: u32, a: u32, tela: Vec<u8>, guardada: Option<Vec<u8>>, ultimo: Option<(u32, u32, u32, u32, u8)> }

impl Montagem {
    pub fn nova(l: u32, a: u32) -> Res<Montagem> {
        let (n, mut tela) = (bytes(l, a)?, vec![]);
        tela.try_reserve_exact(n).map_err(|_| Falha::Memoria)?;
        tela.resize(n, 0);
        Ok(Montagem { l, a, tela, guardada: None, ultimo: None })
    }
    /// Vazia de novo, como antes do primeiro quadro.
    fn recomecar(&mut self) { self.tela.fill(0); (self.guardada, self.ultimo) = (None, None); }
    fn linhas(&self, x: u32, y: u32, l: u32, a: u32) -> impl Iterator<Item = (usize, std::ops::Range<usize>)> {
        let (tl, ta) = (self.l as usize, self.a as usize);
        let (x, y) = ((x as usize).min(tl), (y as usize).min(ta));
        let l = (l as usize).min(tl - x);
        (0..(a as usize).min(ta - y)).map(move |i| { let de = ((y + i) * tl + x) * 4; (i, de..de + l * 4) })
    }
    /// Põe o próximo quadro e devolve como a tela ficou.
    pub fn por(&mut self, p: &Pedaco) -> Res<Pixels> {
        // O descarte vale para o quadro anterior, no momento em que o próximo chega.
        if let Some((x, y, l, a, d)) = self.ultimo.take() {
            match d {
                2 => for (_, r) in self.linhas(x, y, l, a).collect::<Vec<_>>() { self.tela[r].fill(0); },
                3 => if let Some(g) = self.guardada.take() { self.tela = g; },
                _ => {}
            }
        }
        if p.descarte == 3 { self.guardada = Some(copia(&self.tela)?); }
        for (i, r) in self.linhas(p.x, p.y, p.px.l, p.px.a).collect::<Vec<_>>() {
            let de = i * p.px.l as usize * 4;
            let n = r.len();
            for (d, o) in self.tela[r].chunks_exact_mut(4).zip(p.px.dados[de..de + n].chunks_exact(4)) {
                // No GIF um pixel é opaco ou invisível: não há mistura.
                if o[3] > 0 { d.copy_from_slice(o); }
            }
        }
        self.ultimo = Some((p.x, p.y, p.px.l, p.px.a, p.descarte));
        Ok(Pixels { l: self.l, a: self.a, dados: copia(&self.tela)? })
    }
}

/// Tempo de um quadro em milissegundos. Navegadores tratam 0 e 1 centésimo como 100 ms, e os GIFs contam com isso.
pub fn tempo(centesimos: u32) -> u32 { if centesimos <= 1 { 100 } else { centesimos * 10 } }

fn numero(m: &IWICMetadataQueryReader, n: PCWSTR) -> Option<u32> {
    let mut v = PROPVARIANT::default();
    unsafe { m.GetMetadataByName(n, &mut v) }.ok()?;
    u16::try_from(&v).ok().map(u32::from)
}

/// Uma animação aberta, com o arquivo inteiro na memória para não prender o arquivo no disco.
/// `aberta` vem antes de `_bytes`: é solta primeiro, porque lê dessa memória.
struct Filme { aberta: Aberta, _bytes: Box<[u8]>, n: u32, tam: (u32, u32), /// Vezes que toca; 0 é sem fim.
    vezes: u32 }
impl Filme {
    fn abrir(p: &Path) -> std::result::Result<Filme, Falha> {
        let bytes = std::fs::read(p).map_err(|e| Falha::de_io(&e))?.into_boxed_slice();
        let f = abrir_memoria(&bytes, Some(0))?;
        if f.formato != GUID_ContainerFormatGif || f.quadros < 2 { return Err(Falha::NaoEImagem); }
        let m = unsafe { f.dec.GetMetadataQueryReader() }.ok();
        let lado = |n| m.as_ref().and_then(|m| numero(m, n)).filter(|v| *v > 0);
        let tam = (lado(w!("/logscrdesc/Width")).unwrap_or(f.crua.0), lado(w!("/logscrdesc/Height")).unwrap_or(f.crua.1));
        Ok(Filme { n: f.quadros, tam, vezes: vezes(&bytes), aberta: f, _bytes: bytes })
    }
    fn pedaco(&self, i: u32) -> std::result::Result<Pedaco, Falha> {
        let f = self.aberta.outra(i)?;
        bytes(f.crua.0, f.crua.1)?;
        let px = f.quadro.cast().and_then(|q| ler_fonte(&q, None)).map_err(|_| Falha::Corrompido)?;
        let m = unsafe { f.quadro.GetMetadataQueryReader() }.ok();
        let v = |n| m.as_ref().and_then(|m| numero(m, n)).unwrap_or(0);
        Ok(Pedaco {
            x: v(w!("/imgdesc/Left")), y: v(w!("/imgdesc/Top")), px, atraso: tempo(v(w!("/grctlext/Delay"))),
            descarte: v(w!("/grctlext/Disposal")) as u8
        })
    }
}
/// Quantas vezes a animação toca, pelo bloco NETSCAPE do arquivo. Sem ele, uma só.
fn vezes(b: &[u8]) -> u32 {
    let marca = b"\x21\xFF\x0BNETSCAPE2.0\x03\x01";
    // O bloco fica no começo; procurar no arquivo todo seria caro à toa.
    b[..b.len().min(1 << 16)].windows(marca.len()).position(|j| j == marca).and_then(|i| b.get(i + marca.len()..i + marca.len() + 2)).map_or(1, |v| {
        let n = u16::from_le_bytes([v[0], v[1]]) as u32;
        if n == 0 { 0 } else { n + 1 }
    })
}

#[derive(Debug)]
pub enum Aviso { Comeca { quadros: u32, vezes: u32 }, Quadro { n: u32, px: Arc<Pixels>, atraso: u32 }, Falhou(Falha) }

/// Pede quadros montados a um trabalhador. Ao ser solto, o trabalhador termina.
pub struct Animador { pede: Sender<u32> }
impl Animador {
    pub fn novo(p: &Path, chave: u64, sai: Sender<(u64, Aviso)>, avisa: impl Fn() + Send + 'static) -> Animador {
        let (pede, recebe) = channel();
        let p = p.to_path_buf();
        std::thread::spawn(move || trabalhar(&p, chave, recebe, sai, avisa));
        Animador { pede }
    }
    pub fn pedir(&self, n: u32) { let _ = self.pede.send(n); }
}
fn trabalhar(p: &Path, chave: u64, recebe: Receiver<u32>, sai: Sender<(u64, Aviso)>, avisa: impl Fn()) {
    let diz = |a| { let _ = sai.send((chave, a)); avisa(); };
    let (f, mut m) = match Filme::abrir(p).and_then(|f| { let m = Montagem::nova(f.tam.0, f.tam.1)?; Ok((f, m)) }) { Ok(v) => v, Err(e) => return diz(Aviso::Falhou(e)) };
    diz(Aviso::Comeca { quadros: f.n, vezes: f.vezes });
    let mut prontos: HashMap<u32, (Arc<Pixels>, u32)> = HashMap::new();
    let bytes = m.tela.len();
    // Próximo quadro que a montagem espera.
    let mut em = 0;
    while let Ok(n) = recebe.recv() {
        let n = n.min(f.n - 1);
        if let Some((px, atraso)) = prontos.get(&n) { diz(Aviso::Quadro { n, px: px.clone(), atraso: *atraso }); continue; }
        // Cada quadro depende dos anteriores: voltar é recomeçar do primeiro.
        if n < em { m.recomecar(); em = 0; }
        while em <= n {
            let (q, px) = match f.pedaco(em).and_then(|q| { let px = m.por(&q)?; Ok((q, Arc::new(px))) }) { Ok(v) => v, Err(e) => return diz(Aviso::Falhou(e)) };
            if (prontos.len() + 1) * bytes > LIMITE { if let Some(k) = longe(&prontos, em, f.n) { prontos.remove(&k); } }
            if (prontos.len() + 1) * bytes <= LIMITE { prontos.insert(em, (px.clone(), q.atraso)); }
            if em == n { diz(Aviso::Quadro { n, px, atraso: q.atraso }); }
            em += 1;
        }
    }
}
/// O quadro guardado que mais vai demorar para tocar de novo.
fn longe(p: &HashMap<u32, (Arc<Pixels>, u32)>, em: u32, n: u32) -> Option<u32> { p.keys().copied().max_by_key(|k| (*k + n - em) % n) }

#[cfg(test)]
pub mod testes {
    use super::*;
    use crate::ler::testes::Pasta;
    fn chapado(x: u32, y: u32, l: u32, a: u32, c: [u8; 4], descarte: u8) -> Pedaco {
        Pedaco { x, y, px: Pixels { l, a, dados: c.repeat((l * a) as usize) }, atraso: 100, descarte }
    }
    const R: [u8; 4] = [0, 0, 255, 255]; const G: [u8; 4] = [0, 255, 0, 255]; const B: [u8; 4] = [255, 0, 0, 255]; const N: [u8; 4] = [0; 4];
    fn tela(p: &Pixels) -> Vec<[u8; 4]> { p.dados.chunks_exact(4).map(|c| c.try_into().unwrap()).collect() }

    #[test]
    fn descartes() {
        // Tela de 3 × 1: fundo vermelho, depois um pixel em cada posição.
        let mut m = Montagem::nova(3, 1).unwrap();
        assert_eq!(tela(&m.por(&chapado(0, 0, 3, 1, R, 1)).unwrap()), [R, R, R]);
        assert_eq!(tela(&m.por(&chapado(0, 0, 1, 1, G, 3)).unwrap()), [G, R, R]);
        // O verde tinha descarte 3: volta o que havia antes dele.
        assert_eq!(tela(&m.por(&chapado(1, 0, 1, 1, B, 2)).unwrap()), [R, B, R]);
        // O azul tinha descarte 2: o lugar dele fica vazio.
        assert_eq!(tela(&m.por(&chapado(2, 0, 1, 1, G, 0)).unwrap()), [R, N, G]);
        // Descarte 0: fica. Pixel invisível não apaga o que está embaixo.
        assert_eq!(tela(&m.por(&chapado(0, 0, 3, 1, N, 0)).unwrap()), [R, N, G]);
    }
    #[test]
    fn pedaco_fora_da_tela_nao_quebra() {
        let mut m = Montagem::nova(2, 2).unwrap();
        assert_eq!(tela(&m.por(&chapado(1, 1, 5, 5, R, 2)).unwrap()), [N, N, N, R]);
        assert_eq!(tela(&m.por(&chapado(9, 9, 1, 1, G, 3)).unwrap()), [N; 4]);
    }
    #[test]
    fn tempos() { assert_eq!((tempo(0), tempo(1), tempo(2), tempo(10)), (100, 100, 20, 100)); }

    /// Um GIF escrito byte a byte: 4 × 1, três cores e uma transparente.
    pub fn escrever(quadros: &[(u16, u16, u8, u8, u16)], vezes: Option<u16>) -> Vec<u8> {
        // Cada quadro: (x, largura, índice da cor, descarte, atraso).
        let mut v = b"GIF89a".to_vec(); v.extend([4, 0, 1, 0, 0x91, 0, 0]); v.extend([255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]);
        if let Some(n) = vezes { v.extend(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01"); v.extend(n.to_le_bytes()); v.push(0); }
        for (x, l, c, d, t) in quadros {
            v.extend([0x21, 0xF9, 4, d << 2 | 1]);
            v.extend(t.to_le_bytes());
            v.extend([3, 0]);
            v.push(0x2C);
            v.extend(x.to_le_bytes());
            v.extend([0, 0]);
            v.extend(l.to_le_bytes());
            v.extend([1, 0, 0]);
            // LZW sem repetição: limpar, um código por pixel (com um "limpar" entre eles para o tamanho não crescer), fim.
            let mut bits: Vec<u8> = vec![];
            let mut cod = |c: u16| (0..3).for_each(|i| bits.push((c >> i & 1) as u8));
            for _ in 0..*l { cod(4); cod(*c as u16); }
            cod(5);
            let dados: Vec<u8> = bits.chunks(8).map(|b| b.iter().enumerate().map(|(i, b)| b << i).sum()).collect();
            v.push(2);
            v.push(dados.len() as u8);
            v.extend(dados);
            v.push(0);
        }
        v.push(0x3B); v
    }
    #[test]
    fn arquivo_de_verdade_pelo_trabalhador() {
        let d = Pasta::nova("gif");
        let p = d.0.join("a.gif");
        std::fs::write(&p, escrever(&[(0, 4, 0, 1, 5), (1, 2, 1, 3, 0), (3, 1, 2, 2, 20)], Some(0))).unwrap();
        let (tx, rx) = channel(); let a = Animador::novo(&p, 7, tx, || {});
        assert!(matches!(rx.recv().unwrap(), (7, Aviso::Comeca { quadros: 3, vezes: 0 })));
        // Fora de ordem: o trabalhador refaz o caminho.
        for (n, esperado, t) in [(2u32, [R, R, R, B], 200u32), (0, [R; 4], 50), (1, [R, G, G, R], 100), (2, [R, R, R, B], 200)] {
            a.pedir(n); let Aviso::Quadro { n: veio, px, atraso } = rx.recv().unwrap().1 else { panic!() };
            assert_eq!((veio, atraso), (n, t)); assert_eq!(tela(&px), esperado, "{n}");
        }
        drop(a); assert!(rx.recv().is_err());
    }
    /// Poucos bytes que dizem medir 65535 × 65535 pediam 16 GB.
    #[test]
    fn medida_absurda_nao_pede_memoria() {
        let d = Pasta::nova("gif2");
        let p = d.0.join("a.gif");
        let mut b = escrever(&[(0, 4, 0, 1, 5), (1, 2, 1, 3, 0)], Some(0));
        b[6..10].fill(0xFF);
        std::fs::write(&p, b).unwrap();
        let (tx, rx) = channel();
        let a = Animador::novo(&p, 1, tx, || {});
        a.pedir(0);
        assert!(matches!(rx.recv().unwrap(), (1, Aviso::Falhou(Falha::Grande))));
        assert!(bytes(u32::MAX, u32::MAX).is_err() && bytes(1920, 1080).is_ok());
    }
    #[test]
    fn repeticoes() { assert_eq!((vezes(&escrever(&[], None)), vezes(&escrever(&[], Some(0))), vezes(&escrever(&[], Some(3)))), (1, 0, 4)); }
    #[test]
    fn guarda_os_proximos() {
        let p = Arc::new(Pixels { l: 1, a: 1, dados: vec![0; 4] });
        let m: HashMap<_, _> = [1u32, 4, 9].map(|k| (k, (p.clone(), 1))).into();
        assert_eq!(longe(&m, 5, 10), Some(4));
    }
}
