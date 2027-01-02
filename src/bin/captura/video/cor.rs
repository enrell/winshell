//! Da foto da tela (BGRA) para o que o codificador quer (NV12: um byte de luz por pixel e, embaixo, a cor de cada bloco de dois por dois),
//! encolhendo no caminho quando preciso. Cores BT.709 em faixa de vídeo, as que os tocadores esperam. Só contas.
use super::medidas::Medidas;
use winshell::ui::Pixels;

/// De onde vem cada ponto do destino: o primeiro da origem e quanto de cada um, somando 256.
struct Pesos {
    de: usize,
    v: Vec<u16>,
}
/// Média da área coberta: ao encolher, letras continuam legíveis, o que não acontece pulando pixels.
fn pesos(origem: usize, destino: usize) -> Vec<Pesos> {
    let passo = origem as f64 / destino as f64;
    (0..destino)
        .map(|i| {
            let (a, b) = (i as f64 * passo, ((i + 1) as f64 * passo).min(origem as f64));
            let de = (a.floor() as usize).min(origem - 1);
            let ate = (b.ceil() as usize).clamp(de + 1, origem);
            let mut v: Vec<u16> = (de..ate).map(|j| (((b.min(j as f64 + 1.0) - a.max(j as f64)).max(0.0) / (b - a)) * 256.0).round() as u16).collect();
            // O que sobrou ou faltou do arredondamento vai para o maior, para o branco continuar branco.
            let soma: u16 = v.iter().sum();
            if let Some(m) = v.iter_mut().max() {
                *m = (*m + 256).saturating_sub(soma);
            }
            Pesos { de, v }
        })
        .collect()
}

/// Os pesos das colunas com o mesmo número de pontos para todas (completando com zeros): o compilador faz várias contas de uma vez.
struct Colunas {
    n: usize,
    de: Vec<usize>,
    v: Vec<u16>,
}
fn colunas(origem: usize, destino: usize) -> Colunas {
    let p = pesos(origem, destino);
    let n = p.iter().map(|p| p.v.len()).max().unwrap_or(1);
    let mut c = Colunas { n, de: Vec::with_capacity(destino), v: vec![0; destino * n] };
    for (i, p) in p.iter().enumerate() {
        // Perto do fim, o começo recua para os zeros não saírem da linha.
        let de = p.de.min(origem.saturating_sub(n));
        c.de.push(de);
        c.v[i * n + (p.de - de)..][..p.v.len()].copy_from_slice(&p.v);
    }
    c
}

/// Encolhe uma linha na largura: azul, verde e vermelho de cada ponto, ainda multiplicados por 256.
fn encolher_linha<const N: usize>(linha: &[u8], c: &Colunas, destino: &mut [u16]) {
    for ((d, &de), w) in destino.chunks_exact_mut(3).zip(&c.de).zip(c.v.chunks_exact(N)) {
        let o = &linha[de * 4..(de + N) * 4];
        for (k, d) in d.iter_mut().enumerate() {
            let mut s = 0u32;
            for j in 0..N {
                s += o[j * 4 + k] as u32 * w[j] as u32;
            }
            *d = s as u16;
        }
    }
}
/// O mesmo para quem encolhe mais de três vezes, com o número de pontos só conhecido agora.
fn encolher_linha_longa(linha: &[u8], c: &Colunas, destino: &mut [u16]) {
    for ((d, &de), w) in destino.chunks_exact_mut(3).zip(&c.de).zip(c.v.chunks_exact(c.n)) {
        let mut s = [0u32; 3];
        for (o, w) in linha[de * 4..(de + c.n) * 4].chunks_exact(4).zip(w) {
            for (s, o) in s.iter_mut().zip(o) {
                *s += *o as u32 * *w as u32;
            }
        }
        for (d, s) in d.iter_mut().zip(s) {
            *d = s as u16;
        }
    }
}

/// Um conversor para um tamanho de área: guarda as contas e o quadro, para não pedir memória a cada quadro.
pub struct Conversor {
    m: Medidas,
    colunas: Option<Colunas>,
    linhas: Vec<Pesos>,
    /// A área encolhida, em BGRA. Vazia quando o tamanho não muda.
    encolhida: Vec<u8>,
    meio: Vec<u16>,
    /// O quadro pronto, em NV12.
    pub quadro: Vec<u8>,
}

impl Conversor {
    pub fn novo(m: Medidas) -> Conversor {
        let (l, a) = (m.l as usize, m.a as usize);
        let muda = (m.ol, m.oa) != (m.dl, m.da);
        // Exatamente a metade (4K para 1080p) tem um caminho próprio, sem pesos.
        let geral = muda && (m.ol, m.oa) != (m.dl * 2, m.da * 2);
        let mut quadro = vec![16; l * a];
        quadro.resize(l * a * 3 / 2, 128);
        Conversor {
            m,
            colunas: geral.then(|| colunas(m.ol as usize, m.dl as usize)),
            linhas: if geral { pesos(m.oa as usize, m.da as usize) } else { vec![] },
            encolhida: if muda { vec![0; m.dl as usize * m.da as usize * 4] } else { vec![] },
            meio: if geral { vec![0; m.dl as usize * m.oa as usize * 3] } else { vec![] },
            quadro,
        }
    }
    /// `bgra` começa no canto da área escolhida; `passo` é o tamanho de uma linha dele, em bytes. Área menor que o esperado fica preta no resto.
    pub fn converter(&mut self, bgra: &[u8], passo: usize) {
        let (l, a) = (self.m.dl as usize, self.m.da as usize);
        if self.encolhida.is_empty() {
            return pintar(&mut self.quadro, self.m, bgra, passo, l, a);
        }
        if self.colunas.is_none() {
            metade(bgra, passo, l, &mut self.encolhida);
        } else {
            self.encolher(bgra, passo);
        }
        pintar(&mut self.quadro, self.m, &self.encolhida, l * 4, l, a);
    }
    fn encolher(&mut self, bgra: &[u8], passo: usize) {
        let (ol, dl) = (self.m.ol as usize, self.m.dl as usize);
        let Some(c) = &self.colunas else { return };
        // Um monitor de 1440p encolhido para 1080p custa mais da metade do tempo de um quadro em um núcleo só: divide em até quatro.
        let partes = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
        // Primeiro cada linha da origem encolhe na largura...
        em_faixas(&mut self.meio, dl * 3, partes, |y0, faixa| {
            for (i, destino) in faixa.chunks_exact_mut(dl * 3).enumerate() {
                let inicio = (y0 + i) * passo;
                let Some(linha) = bgra.get(inicio..inicio + ol * 4) else { break };
                match c.n {
                    1 => encolher_linha::<1>(linha, c, destino),
                    2 => encolher_linha::<2>(linha, c, destino),
                    3 => encolher_linha::<3>(linha, c, destino),
                    _ => encolher_linha_longa(linha, c, destino),
                }
            }
        });
        // ...e depois as linhas se juntam na altura, uma linha inteira por vez.
        let (meio, linhas) = (&self.meio, &self.linhas);
        em_faixas(&mut self.encolhida, dl * 4, partes, |y0, faixa| {
            let mut soma = vec![0u32; dl * 3];
            for (p, destino) in linhas[y0..].iter().zip(faixa.chunks_exact_mut(dl * 4)) {
                soma.fill(32_768);
                for (j, w) in p.v.iter().enumerate() {
                    let linha = &meio[(p.de + j) * dl * 3..(p.de + j + 1) * dl * 3];
                    for (s, c) in soma.iter_mut().zip(linha) {
                        *s += *c as u32 * *w as u32;
                    }
                }
                for (d, s) in destino.chunks_exact_mut(4).zip(soma.chunks_exact(3)) {
                    for k in 0..3 {
                        d[k] = (s[k] >> 16).min(255) as u8;
                    }
                    d[3] = 255;
                }
            }
        });
    }
}

/// Divide as linhas de `v` (de `largura` itens cada) em até `partes` faixas e trabalha nelas ao mesmo tempo, uma na própria linha de execução.
/// `f` recebe o número da primeira linha da faixa.
fn em_faixas<T: Send>(v: &mut [T], largura: usize, partes: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let cada = (v.len() / largura.max(1)).div_ceil(partes.max(1)).max(1);
    std::thread::scope(|s| {
        let mut faixas = v.chunks_mut(cada * largura.max(1)).enumerate();
        let primeira = faixas.next();
        for (i, faixa) in faixas {
            let f = &f;
            s.spawn(move || f(i * cada, faixa));
        }
        if let Some((_, faixa)) = primeira {
            f(0, faixa);
        }
    });
}

/// Encolhe pela metade: cada pixel é a média de um bloco de dois por dois.
fn metade(bgra: &[u8], passo: usize, l: usize, destino: &mut [u8]) {
    for (y, linha) in destino.chunks_exact_mut(l * 4).enumerate() {
        let de = |i: usize| bgra.get(i * passo..i * passo + l * 8);
        let (Some(cima), Some(baixo)) = (de(2 * y), de(2 * y + 1)) else { break };
        for ((d, c), b) in linha.chunks_exact_mut(4).zip(cima.chunks_exact(8)).zip(baixo.chunks_exact(8)) {
            for k in 0..3 {
                d[k] = ((c[k] as u16 + c[k + 4] as u16 + b[k] as u16 + b[k + 4] as u16 + 2) / 4) as u8;
            }
            d[3] = 255;
        }
    }
}

/// Luz de um pixel.
fn luz(b: i32, g: i32, r: i32) -> u8 {
    (16 + ((47 * r + 157 * g + 16 * b + 128) >> 8)) as u8
}
/// Cor (azul e vermelho em relação à luz) de um bloco.
fn croma(b: i32, g: i32, r: i32) -> (u8, u8) {
    ((128 + ((-26 * r - 86 * g + 112 * b + 128) >> 8)) as u8, (128 + ((112 * r - 102 * g - 10 * b + 128) >> 8)) as u8)
}

/// Escreve `l` por `a` pixels de `bgra` no lugar deles dentro do quadro NV12.
fn pintar(quadro: &mut [u8], m: Medidas, bgra: &[u8], passo: usize, l: usize, a: usize) {
    let (ql, qa, x0, y0) = (m.l as usize, m.a as usize, m.x as usize, m.y as usize);
    let (ys, cores) = quadro.split_at_mut(ql * qa);
    for y in (0..a).step_by(2) {
        let linha = |i: usize| bgra.get(i * passo..i * passo + l * 4);
        let (Some(cima), Some(baixo)) = (linha(y), linha(y + 1)) else { break };
        let base = (y0 + y) * ql + x0;
        for (d, o) in [(base, cima), (base + ql, baixo)] {
            for (destino, c) in ys[d..d + l].iter_mut().zip(o.chunks_exact(4)) {
                *destino = luz(c[0] as i32, c[1] as i32, c[2] as i32);
            }
        }
        let base = ((y0 + y) / 2) * ql + x0;
        for (i, destino) in cores[base..base + l].chunks_exact_mut(2).enumerate() {
            let j = i * 8;
            let soma = |k: usize| (cima[j + k] as i32 + cima[j + 4 + k] as i32 + baixo[j + k] as i32 + baixo[j + 4 + k] as i32 + 2) / 4;
            (destino[0], destino[1]) = croma(soma(0), soma(1), soma(2));
        }
    }
}

/// Uma cópia pequena do quadro, para o cartão: média de blocos inteiros de pixels, com a largura e a altura dentro do máximo.
pub fn miniatura(bgra: &[u8], passo: usize, l: usize, a: usize, lmax: usize, amax: usize) -> Pixels {
    let k = l.div_ceil(lmax).max(a.div_ceil(amax)).max(1);
    let (ml, ma) = ((l / k).max(1), (a / k).max(1));
    let mut dados = vec![0; ml * ma * 4];
    for (i, d) in dados.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % ml * k, i / ml * k);
        let (mut s, mut n) = ([0u32; 3], 0);
        for j in y..(y + k).min(a) {
            for i in x..(x + k).min(l) {
                let Some(c) = bgra.get(j * passo + i * 4..j * passo + i * 4 + 3) else { continue };
                for (s, c) in s.iter_mut().zip(c) {
                    *s += *c as u32;
                }
                n += 1;
            }
        }
        for (d, s) in d.iter_mut().zip(s) {
            *d = (s / n.max(1)) as u8;
        }
        d[3] = 255;
    }
    Pixels { l: ml as u32, a: ma as u32, dados }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::video::medidas::medidas;

    fn lisa(l: u32, a: u32, b: u8, g: u8, r: u8) -> Vec<u8> {
        [b, g, r, 255].repeat((l * a) as usize)
    }
    /// Luz e cor no ponto (x, y) do quadro.
    fn em(c: &Conversor, x: u32, y: u32) -> (u8, u8, u8) {
        let (l, a) = (c.m.l as usize, c.m.a as usize);
        let i = l * a + (y as usize / 2) * l + (x as usize / 2) * 2;
        (c.quadro[y as usize * l + x as usize], c.quadro[i], c.quadro[i + 1])
    }

    #[test]
    fn cores_conhecidas_em_bt709() {
        // Valores de referência da norma, em faixa de vídeo: (azul, verde, vermelho) → (luz, cor azul, cor vermelha).
        for (bgr, quer) in [
            ((255, 255, 255), (235, 128, 128)),
            ((0, 0, 0), (16, 128, 128)),
            ((0, 0, 255), (63, 102, 240)),
            ((0, 255, 0), (173, 42, 26)),
            ((255, 0, 0), (32, 240, 118)),
        ] {
            let mut c = Conversor::novo(medidas(128, 128));
            c.converter(&lisa(128, 128, bgr.0, bgr.1, bgr.2), 128 * 4);
            let v = em(&c, 60, 60);
            for (tem, quer) in [(v.0, quer.0), (v.1, quer.1), (v.2, quer.2)] {
                assert!(tem.abs_diff(quer) <= 1, "{bgr:?}: {v:?} em vez de {quer:?}");
            }
        }
    }
    #[test]
    fn a_area_pequena_fica_no_meio_com_o_resto_preto() {
        let m = medidas(200, 40);
        let mut c = Conversor::novo(m);
        // Uma linha com folga no fim, como a placa de vídeo entrega.
        let passo = 200 * 4 + 64;
        let mut px = vec![0u8; passo * 40];
        for y in 0..40 {
            px[y * passo..y * passo + 800].copy_from_slice(&lisa(200, 1, 255, 255, 255));
        }
        c.converter(&px, passo);
        assert_eq!((m.l, m.a, m.y), (200, 128, 44));
        assert_eq!((em(&c, 100, 10).0, em(&c, 100, 44).0, em(&c, 100, 83).0, em(&c, 100, 84).0), (16, 235, 235, 16));
        assert_eq!(c.quadro.len(), 200 * 128 * 3 / 2);
    }
    #[test]
    fn encolhe_pela_media_da_area() {
        // Listras de um pixel, branca e preta: encolhidas, viram cinza, e não uma das duas.
        let (l, a) = (3840u32, 2160u32);
        let px: Vec<u8> = (0..a).flat_map(|_| (0..l).flat_map(|x| if x % 2 == 0 { [255u8, 255, 255, 255] } else { [0, 0, 0, 255] })).collect();
        let m = medidas(l, a);
        let mut c = Conversor::novo(m);
        c.converter(&px, l as usize * 4);
        let v = em(&c, 500, 500);
        assert!(v.0.abs_diff(126) <= 1 && v.1.abs_diff(128) <= 1 && v.2.abs_diff(128) <= 1, "{v:?}");
        // Branco continua branco quando o fator não é inteiro.
        let mut c = Conversor::novo(medidas(2560, 1440));
        c.converter(&lisa(2560, 1440, 255, 255, 255), 2560 * 4);
        assert!((0..1920).step_by(97).all(|x| em(&c, x, 541).0 == 235));
    }
    #[test]
    fn a_metade_exata_e_a_media_de_quatro() {
        // Um bloco de dois por dois com quatro tons em cada canal, repetido.
        let (l, a) = (2560u32, 1440u32);
        let tom = |x: u32, y: u32| [10u8, 20, 30, 40][(x % 2 + 2 * (y % 2)) as usize];
        let px: Vec<u8> = (0..a).flat_map(|y| (0..l).flat_map(move |x| [tom(x, y), tom(x, y), tom(x, y), 255])).collect();
        let m = Medidas { l: 1280, a: 720, ol: l, oa: a, x: 0, y: 0, dl: 1280, da: 720 };
        let mut c = Conversor::novo(m);
        c.converter(&px, l as usize * 4);
        assert!(c.colunas.is_none());
        assert_eq!(em(&c, 640, 360), (luz(25, 25, 25), 128, 128));
        // Uma foto que acaba antes não derruba.
        c.converter(&px[..4000], l as usize * 4);
    }
    #[test]
    fn os_pesos_cobrem_tudo_sem_sobrar() {
        for (o, d) in [(2560, 1920), (3840, 1920), (1201, 1200), (7, 3), (5, 5), (4096, 1)] {
            let p = pesos(o, d);
            assert_eq!(p.len(), d);
            assert!(p.iter().all(|p| p.v.iter().sum::<u16>() == 256 && p.de + p.v.len() <= o), "{o}→{d}");
        }
    }
    /// A versão com o número fixo de pontos dá os mesmos pixels que a conta direta pelos pesos, em qualquer redução.
    #[test]
    fn encolher_com_pontos_fixos_nao_muda_um_byte() {
        for (o, d) in [(2560, 1920), (3440, 1920), (2880, 1920), (1366, 1280), (5120, 1920), (7680, 1920), (1201, 1200), (9, 2)] {
            let linha: Vec<u8> = (0..o * 4).map(|i| (i * 37 % 256) as u8).collect();
            let c = colunas(o, d);
            let mut rapida = vec![0; d * 3];
            match c.n {
                1 => encolher_linha::<1>(&linha, &c, &mut rapida),
                2 => encolher_linha::<2>(&linha, &c, &mut rapida),
                3 => encolher_linha::<3>(&linha, &c, &mut rapida),
                _ => encolher_linha_longa(&linha, &c, &mut rapida),
            }
            let direta: Vec<u16> = pesos(o, d).iter().flat_map(|p| (0..3).map(|k| p.v.iter().enumerate().map(|(j, w)| linha[(p.de + j) * 4 + k] as u32 * *w as u32).sum::<u32>() as u16).collect::<Vec<_>>()).collect();
            assert_eq!(rapida, direta, "{o}→{d} com {} pontos", c.n);
        }
    }
    #[test]
    fn as_faixas_cobrem_cada_linha_uma_vez() {
        for (linhas, partes) in [(1080, 4), (7, 4), (1, 4), (0, 4), (5, 1), (9, 0)] {
            let mut v = vec![0u32; linhas * 3];
            em_faixas(&mut v, 3, partes, |y0, faixa| {
                for (i, l) in faixa.chunks_exact_mut(3).enumerate() {
                    l.iter_mut().for_each(|x| *x += (y0 + i) as u32 + 1);
                }
            });
            assert!(v.chunks_exact(3).enumerate().all(|(y, l)| l == [y as u32 + 1; 3]), "{linhas} em {partes}: {v:?}");
        }
    }
    #[test]
    fn a_miniatura_cabe_e_guarda_as_cores() {
        let m = miniatura(&lisa(1920, 1080, 10, 20, 30), 1920 * 4, 1920, 1080, 320, 180);
        assert_eq!((m.l, m.a, &m.dados[..4]), (320, 180, &[10u8, 20, 30, 255][..]));
        let m = miniatura(&lisa(3, 900, 1, 2, 3), 12, 3, 900, 320, 180);
        assert!(m.a <= 180 && m.l == 1);
        assert_eq!(miniatura(&[], 4, 1, 1, 320, 180).dados, [0, 0, 0, 255]);
    }
    #[test]
    fn foto_menor_que_o_esperado_nao_derruba() {
        let mut c = Conversor::novo(medidas(640, 480));
        c.converter(&lisa(640, 10, 9, 9, 9), 640 * 4);
        c.converter(&[], 640 * 4);
        let mut c = Conversor::novo(medidas(3840, 2160));
        c.converter(&lisa(3840, 3, 9, 9, 9), 3840 * 4);
    }
}
