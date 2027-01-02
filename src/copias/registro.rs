//! Formato dos arquivos: registros independentes, só acrescentados.
//!
//! marca(8) versão(1) tipo(1) reserva(2) id(8) tamanho(4) nonce(12) soma-do-cabeçalho(4) | cifrado | soma(4)
//!
//! A leitura não confia em nada: se um registro não confere, procura a próxima marca byte a byte. Assim um trecho estragado ou uma
//! gravação interrompida só custa os registros atingidos.
use super::cripto::{crc32, Chave, NONCE, TAG};

pub const MARCA: [u8; 8] = [0x89, b'G', b'C', b'L', b'P', 0xF1, 0x0D, 0x0A];
const CABECALHO: usize = 40;
/// A parte do cabeçalho que a cifra também protege: tudo antes do nonce.
const AAD: usize = 24;

pub struct Registro {
    pub tipo: u8,
    pub id: u64,
    pub ini: usize,
    pub fim: usize,
    pub claro: Vec<u8>,
}

pub fn montar(k: &Chave, tipo: u8, id: u64, claro: &[u8]) -> std::io::Result<Vec<u8>> {
    let n = u32::try_from(claro.len() + TAG).map_err(|_| std::io::Error::other(t!("too big to store")))?;
    let mut o = Vec::with_capacity(CABECALHO + claro.len() + TAG + 4);
    o.extend_from_slice(&MARCA);
    o.extend_from_slice(&[1, tipo, 0, 0]);
    o.extend_from_slice(&id.to_le_bytes());
    o.extend_from_slice(&n.to_le_bytes());
    let (nonce, c) = k.cifrar(claro, &o);
    o.extend_from_slice(&nonce);
    let soma = crc32(&o);
    o.extend_from_slice(&soma.to_le_bytes());
    let soma = crc32(&c);
    o.extend_from_slice(&c);
    o.extend_from_slice(&soma.to_le_bytes());
    Ok(o)
}
fn u32le(b: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(b.try_into().ok()?))
}
/// O cabeçalho e a parte cifrada do registro que começa exatamente em `ini`, se as somas conferem. Para isso a chave não faz falta.
fn inteiro(b: &[u8], ini: usize) -> Option<(&[u8], &[u8])> {
    let meio = ini.checked_add(CABECALHO)?;
    let c = b.get(ini..meio)?;
    if c[..8] != MARCA || c[8] != 1 || crc32(&c[..36]) != u32le(&c[36..40])? {
        return None;
    }
    let fim = meio.checked_add(u32le(&c[20..24])? as usize)?;
    let cifrado = b.get(meio..fim)?;
    (crc32(cifrado) == u32le(b.get(fim..fim.checked_add(4)?)?)?).then_some((c, cifrado))
}
/// Há algum registro sem estrago? Se há, e a chave não abre nenhum, a chave é de outro histórico.
pub fn tem_inteiro(b: &[u8]) -> bool {
    b.windows(8).enumerate().any(|(p, j)| j == MARCA && inteiro(b, p).is_some())
}
/// Lê um registro que começa exatamente em `ini`.
pub fn ler_em(k: &Chave, b: &[u8], ini: usize) -> Option<Registro> {
    let (c, cifrado) = inteiro(b, ini)?;
    let nonce: [u8; NONCE] = c[24..36].try_into().ok()?;
    let claro = k.decifrar(&nonce, cifrado, &c[..AAD])?;
    Some(Registro { tipo: c[9], id: u64::from_le_bytes(c[12..20].try_into().ok()?), ini, fim: ini + CABECALHO + cifrado.len() + 4, claro })
}
/// Onde cada registro começa, só pelos cabeçalhos. `None` se algum não confere: aí a leitura cuidadosa decide o que se salva.
fn inicios(b: &[u8]) -> Option<Vec<usize>> {
    let (mut p, mut v) = (0, vec![]);
    while p < b.len() {
        let c = b.get(p..p.checked_add(CABECALHO)?)?;
        if c[..8] != MARCA || crc32(&c[..36]) != u32le(&c[36..40])? {
            return None;
        }
        v.push(p);
        p = p.checked_add(CABECALHO + 4)?.checked_add(u32le(&c[20..24])? as usize)?;
    }
    (p == b.len()).then_some(v)
}
/// O mesmo que `varrer`, com a decifração dividida entre os núcleos quando há muito o que ler. `f` recebe os registros fora de ordem,
/// mas a lista volta na ordem do arquivo.
pub fn varrer_todos<T: Send>(k: &Chave, b: &[u8], f: impl Fn(Registro) -> Option<T> + Sync) -> (Vec<T>, usize) {
    let maos = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 8);
    if let Some(l) = inicios(b).filter(|l| maos > 1 && l.len() >= 400) {
        let partes: Vec<Option<Vec<T>>> = std::thread::scope(|s| {
            let v: Vec<_> = l
                .chunks(l.len().div_ceil(maos))
                .map(|l| {
                    let (k, f) = (k.gemea(), &f);
                    s.spawn(move || {
                        let mut v = Vec::with_capacity(l.len());
                        for p in l {
                            v.extend(f(ler_em(&k, b, *p)?));
                        }
                        Some(v)
                    })
                })
                .collect();
            v.into_iter().map(|h| h.join().ok().flatten()).collect()
        });
        if let Some(v) = partes.into_iter().collect::<Option<Vec<_>>>() {
            return (v.into_iter().flatten().collect(), 0);
        }
    }
    let mut v = vec![];
    let perdidos = varrer(k, b, |r| v.extend(f(r)));
    (v, perdidos)
}
/// Entrega cada registro íntegro e devolve quantos bytes não puderam ser aproveitados.
pub fn varrer(k: &Chave, b: &[u8], mut f: impl FnMut(Registro)) -> usize {
    let (mut p, mut perdidos) = (0, 0);
    while p < b.len() {
        if let Some(r) = ler_em(k, b, p) {
            p = r.fim;
            f(r);
            continue;
        }
        let proxima = b[p + 1..].windows(8).position(|j| j == MARCA).map_or(b.len(), |d| p + 1 + d);
        perdidos += proxima - p;
        p = proxima;
    }
    perdidos
}

#[cfg(test)]
mod testes {
    use super::*;
    /// O histórico é lido por vários núcleos quando há muito o que ler. O que sai tem de ser o mesmo da leitura cuidadosa, na mesma ordem.
    #[test]
    fn dividida_ou_nao_a_leitura_e_a_mesma() {
        let k = Chave::nova();
        let mut b = vec![];
        for i in 0..500u64 {
            b.extend(montar(&k, 1 + (i % 2) as u8, i, "ç".repeat(i as usize % 40).as_bytes()).unwrap());
        }
        // `f` também pode recusar um registro: ele não conta como perdido.
        let f = |r: Registro| (r.id % 7 != 0).then(|| (r.id, r.tipo, r.ini, r.fim, r.claro));
        let conferir = |b: &[u8]| {
            let mut v = vec![];
            let perdidos = varrer(&k, b, |r| v.extend(f(r)));
            assert!(varrer_todos(&k, b, f) == (v.clone(), perdidos));
            (v.len(), perdidos)
        };
        let todos = (0..500).filter(|i| i % 7 != 0).count();
        assert_eq!(conferir(&b), (todos, 0));
        // Um bit trocado em qualquer lugar custa, no máximo, um registro.
        let mut x = 12345u64;
        for _ in 0..25 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let p = x as usize % b.len();
            b[p] ^= 1 << (x >> 40 & 7);
            let (n, perdidos) = conferir(&b);
            assert!(n >= todos - 1 && perdidos > 0, "{p}");
            b[p] ^= 1 << (x >> 40 & 7);
        }
        for corte in [1, 39, 40, 41, b.len() / 2, b.len() - 1] {
            conferir(&b[..corte]);
        }
        // Com a chave de outro histórico, nada abre, mas dá para ver que há registros inteiros.
        let outra = Chave::nova();
        assert_eq!(varrer_todos(&outra, &b, |r| Some(r.id)), (vec![], b.len()));
        assert!(tem_inteiro(&b) && tem_inteiro(&b[1..]));
        assert!(!tem_inteiro(&[]) && !tem_inteiro(&MARCA) && !tem_inteiro(&b[..50]) && !tem_inteiro(&vec![0; 5000]));
    }
}
