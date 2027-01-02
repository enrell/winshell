//! O arquivo MP4 por dentro. O Windows grava o índice (`moov`) no fim; quem toca enquanto baixa, como o WhatsApp e o Instagram, quer
//! ele no começo. Aqui ele muda de lugar, com os endereços que apontam para o vídeo acertados. Também dá para ler o que foi gravado.
use std::{
    fs::File,
    io::{Read, Result, Seek, SeekFrom, Write},
    path::Path,
};

/// Uma caixa do primeiro nível: o nome, onde começa e o tamanho inteiro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa {
    pub nome: [u8; 4],
    pub de: u64,
    pub tamanho: u64,
}

fn caixas_do_arquivo(f: &mut (impl Read + Seek)) -> Result<Vec<Caixa>> {
    let fim = f.seek(SeekFrom::End(0))?;
    let (mut v, mut p) = (vec![], 0u64);
    while p + 8 <= fim {
        f.seek(SeekFrom::Start(p))?;
        let mut c = [0u8; 16];
        f.read_exact(&mut c[..8])?;
        let mut n = u32::from_be_bytes([c[0], c[1], c[2], c[3]]) as u64;
        let mut cabeca = 8;
        if n == 1 {
            f.read_exact(&mut c[8..16])?;
            n = u64::from_be_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
            cabeca = 16;
        } else if n == 0 {
            n = fim - p;
        }
        if n < cabeca || p.checked_add(n).is_none_or(|x| x > fim) {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        v.push(Caixa { nome: [c[4], c[5], c[6], c[7]], de: p, tamanho: n });
        p += n;
    }
    Ok(v)
}

/// As caixas dentro de um pedaço: (nome, conteúdo sem o cabeçalho).
fn dentro(d: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let (mut v, mut p) = (vec![], 0);
    while p + 8 <= d.len() {
        let n = u32::from_be_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) as usize;
        let n = if n == 0 { d.len() - p } else { n };
        if n < 8 || p + n > d.len() {
            break;
        }
        v.push(([d[p + 4], d[p + 5], d[p + 6], d[p + 7]], &d[p + 8..p + n]));
        p += n;
    }
    v
}
fn filha<'a>(d: &'a [u8], nome: &[u8; 4]) -> Option<&'a [u8]> {
    dentro(d).into_iter().find(|c| &c.0 == nome).map(|c| c.1)
}
fn be32(d: &[u8], p: usize) -> u32 {
    d.get(p..p + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Acerta os endereços de `stco` e `co64` em tudo o que está dentro de `d`: o que apontava para `[de, ate)` anda `passo`.
/// `false` se um endereço não couber mais em 32 bits.
fn acertar(d: &mut [u8], de: u64, ate: u64, passo: u64) -> bool {
    let mut p = 0;
    while p + 8 <= d.len() {
        let n = be32(d, p) as usize;
        let n = if n == 0 { d.len() - p } else { n };
        if n < 8 || p + n > d.len() {
            break;
        }
        let nome: [u8; 4] = [d[p + 4], d[p + 5], d[p + 6], d[p + 7]];
        let corpo = &mut d[p + 8..p + n];
        match &nome {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" => {
                if !acertar(corpo, de, ate, passo) {
                    return false;
                }
            }
            b"stco" | b"co64" => {
                let largo = &nome == b"co64";
                let tam = if largo { 8 } else { 4 };
                let quantos = be32(corpo, 4) as usize;
                for i in 0..quantos {
                    let Some(e) = corpo.get_mut(8 + i * tam..8 + (i + 1) * tam) else { break };
                    let v = e.iter().fold(0u64, |v, b| v << 8 | *b as u64);
                    if v >= de && v < ate {
                        let novo = v + passo;
                        if !largo && novo > u32::MAX as u64 {
                            return false;
                        }
                        e.copy_from_slice(&novo.to_be_bytes()[8 - tam..]);
                    }
                }
            }
            _ => {}
        }
        p += n;
    }
    true
}

fn copiar(de: &mut (impl Read + Seek), para: &mut impl Write, desde: u64, quanto: u64) -> Result<()> {
    de.seek(SeekFrom::Start(desde))?;
    let mut resto = quanto;
    let mut b = vec![0u8; 1 << 20];
    while resto > 0 {
        let n = resto.min(b.len() as u64) as usize;
        de.read_exact(&mut b[..n])?;
        para.write_all(&b[..n])?;
        resto -= n as u64;
    }
    Ok(())
}

/// Grava em `destino` o mesmo vídeo de `origem` com o índice na frente. `false`, sem criar nada, se ele já está na frente ou se não há
/// como mexer: aí o arquivo de origem serve como está.
pub fn indice_na_frente(origem: &Path, destino: &Path) -> Result<bool> {
    let mut f = File::open(origem)?;
    let c = caixas_do_arquivo(&mut f)?;
    let (Some(moov), Some(mdat)) = (c.iter().find(|c| &c.nome == b"moov"), c.iter().find(|c| &c.nome == b"mdat")) else { return Ok(false) };
    // Um índice maior que isto não é de uma gravação de tela.
    if moov.de < mdat.de || moov.tamanho > 256 << 20 {
        return Ok(false);
    }
    let mut indice = vec![0u8; moov.tamanho as usize];
    f.seek(SeekFrom::Start(moov.de))?;
    f.read_exact(&mut indice)?;
    // Tudo entre o lugar novo do índice e o lugar antigo anda o tamanho dele.
    if !acertar(&mut indice, mdat.de, moov.de, moov.tamanho) {
        return Ok(false);
    }
    let fim = f.seek(SeekFrom::End(0))?;
    let mut s = std::io::BufWriter::with_capacity(1 << 20, File::create(destino)?);
    let r = (|| {
        copiar(&mut f, &mut s, 0, mdat.de)?;
        s.write_all(&indice)?;
        copiar(&mut f, &mut s, mdat.de, moov.de - mdat.de)?;
        copiar(&mut f, &mut s, moov.de + moov.tamanho, fim - moov.de - moov.tamanho)?;
        s.into_inner().map_err(|e| e.into_error())?.sync_all()
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(destino);
    }
    r.map(|_| true)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faixa {
    /// "avc1", "mp4a"...
    pub formato: String,
    pub segundos: f64,
    pub amostras: u32,
    /// Quadros dos quais dá para começar a tocar. Zero quando todos são.
    pub chaves: u32,
    pub l: u16,
    pub a: u16,
    /// Perfil H.264: 66 é o básico, 77 o principal, 100 o alto.
    pub perfil: u8,
    /// Quadros fora de ordem (quadros B).
    pub fora_de_ordem: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resumo {
    pub indice_na_frente: bool,
    /// Listas de edição, que o Instagram recusa.
    pub edicoes: bool,
    pub video: Option<Faixa>,
    pub som: Option<Faixa>,
}

fn faixa(trak: &[u8]) -> Option<(bool, Faixa)> {
    let mdia = filha(trak, b"mdia")?;
    let video = &filha(mdia, b"hdlr")?.get(8..12)? == b"vide";
    let mdhd = filha(mdia, b"mdhd")?;
    let (escala, dura) = if mdhd.first() == Some(&1) {
        (be32(mdhd, 20), (be32(mdhd, 24) as u64) << 32 | be32(mdhd, 28) as u64)
    } else {
        (be32(mdhd, 12), be32(mdhd, 16) as u64)
    };
    let stbl = filha(filha(mdia, b"minf")?, b"stbl")?;
    let mut f = Faixa { segundos: dura as f64 / escala.max(1) as f64, ..Default::default() };
    let (formato, entrada) = dentro(filha(stbl, b"stsd")?.get(8..)?).into_iter().next()?;
    f.formato = String::from_utf8_lossy(&formato).into_owned();
    if video {
        f.l = (be32(entrada, 24) >> 16) as u16;
        f.a = be32(entrada, 24) as u16;
        f.perfil = filha(entrada.get(78..).unwrap_or(&[]), b"avcC").and_then(|c| c.get(1).copied()).unwrap_or(0);
    }
    f.amostras = filha(stbl, b"stsz").map_or(0, |s| be32(s, 8));
    f.chaves = filha(stbl, b"stss").map_or(0, |s| be32(s, 4));
    if let Some(c) = filha(stbl, b"ctts") {
        let quantos = be32(c, 4) as usize;
        let atraso = |i: usize| be32(c, 12 + i * 8);
        f.fora_de_ordem = (1..quantos).any(|i| atraso(i) != atraso(0));
    }
    Some((video, f))
}

pub fn resumo(arquivo: &Path) -> Result<Resumo> {
    let mut f = File::open(arquivo)?;
    let c = caixas_do_arquivo(&mut f)?;
    let onde = |n: &[u8; 4]| c.iter().find(|c| &c.nome == n);
    let (Some(moov), Some(mdat)) = (onde(b"moov"), onde(b"mdat")) else { return Err(std::io::ErrorKind::InvalidData.into()) };
    let mut d = vec![0u8; moov.tamanho as usize];
    f.seek(SeekFrom::Start(moov.de))?;
    f.read_exact(&mut d)?;
    let mut r = Resumo { indice_na_frente: moov.de < mdat.de, ..Default::default() };
    for (nome, corpo) in dentro(d.get(8..).unwrap_or(&[])) {
        if &nome != b"trak" {
            continue;
        }
        r.edicoes |= filha(corpo, b"edts").is_some();
        match faixa(corpo) {
            Some((true, v)) => r.video = Some(v),
            Some((false, s)) => r.som = Some(s),
            None => {}
        }
    }
    Ok(r)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn caixa(nome: &str, corpo: &[u8]) -> Vec<u8> {
        let mut v = ((corpo.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend(nome.as_bytes());
        v.extend(corpo);
        v
    }
    fn nums(v: &[u32]) -> Vec<u8> {
        v.iter().flat_map(|n| n.to_be_bytes()).collect()
    }
    /// Um MP4 de mentira com o índice no fim, como o Windows grava: `ftyp`, `mdat` com dois pedaços e `moov` apontando para eles.
    fn de_mentira(largo: bool) -> Vec<u8> {
        let ftyp = caixa("ftyp", b"mp42\0\0\0\0isom");
        let mdat = caixa("mdat", b"AAAABBBB");
        let a = (ftyp.len() + 8) as u32;
        let enderecos = if largo { caixa("co64", &nums(&[0, 2, 0, a, 0, a + 4])) } else { caixa("stco", &nums(&[0, 2, a, a + 4])) };
        let stbl = caixa("stbl", &enderecos);
        let moov = caixa("moov", &caixa("trak", &caixa("mdia", &caixa("minf", &stbl))));
        [ftyp, mdat, moov].concat()
    }
    /// Os pedaços para onde o índice aponta.
    fn apontados(d: &[u8]) -> Vec<Vec<u8>> {
        let p = |n: &[u8]| d.windows(4).position(|w| w == n);
        let (i, tam) = p(b"stco").map(|i| (i, 4)).unwrap_or_else(|| (p(b"co64").unwrap(), 8));
        (0..2)
            .map(|k| {
                let o = i + 4 + 8 + k * tam;
                let v = d[o..o + tam].iter().fold(0usize, |v, b| v << 8 | *b as usize);
                d[v..v + 4].to_vec()
            })
            .collect()
    }
    fn pasta(nome: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("winshell-mp4-{}-{nome}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn o_indice_vai_para_a_frente_e_continua_apontando_certo() {
        let d = pasta("frente");
        for largo in [false, true] {
            let original = de_mentira(largo);
            assert_eq!(apontados(&original), [b"AAAA".to_vec(), b"BBBB".to_vec()]);
            let (de, para) = (d.join("a.mp4"), d.join("b.mp4"));
            std::fs::write(&de, &original).unwrap();
            assert!(indice_na_frente(&de, &para).unwrap());
            let novo = std::fs::read(&para).unwrap();
            assert_eq!(novo.len(), original.len());
            let c = caixas_do_arquivo(&mut std::io::Cursor::new(&novo)).unwrap();
            assert_eq!(c.iter().map(|c| c.nome).collect::<Vec<_>>(), [*b"ftyp", *b"moov", *b"mdat"]);
            assert_eq!(apontados(&novo), [b"AAAA".to_vec(), b"BBBB".to_vec()]);
            // Já na frente: nada a fazer, e nada é criado.
            let outro = d.join("c.mp4");
            assert!(!indice_na_frente(&para, &outro).unwrap());
            assert!(!outro.exists());
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn arquivo_estragado_nao_derruba() {
        let d = pasta("estragado");
        let de = d.join("a.mp4");
        for dados in [&b""[..], b"curto", b"\0\0\0\x07ftyp", b"\xff\xff\xff\xffmoov", &de_mentira(false)[..30]] {
            std::fs::write(&de, dados).unwrap();
            assert!(!indice_na_frente(&de, &d.join("b.mp4")).unwrap_or(false));
            assert!(resumo(&de).is_err());
        }
        assert!(indice_na_frente(&d.join("nao_ha.mp4"), &d.join("b.mp4")).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn endereco_que_nao_cabe_mais_deixa_o_arquivo_como_estava() {
        let mut moov = caixa("moov", &caixa("stbl", &caixa("stco", &nums(&[0, 1, u32::MAX - 2]))));
        assert!(!acertar(&mut moov, 0, u64::MAX, 100));
        // Fora do pedaço que anda, o endereço fica.
        let antes = moov.clone();
        assert!(acertar(&mut moov, 0, 50, 100));
        assert_eq!(moov, antes);
    }
}
