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
/// Lê um registro que começa exatamente em `ini`.
pub fn ler_em(k: &Chave, b: &[u8], ini: usize) -> Option<Registro> {
    let meio = ini.checked_add(CABECALHO)?;
    let c = b.get(ini..meio)?;
    if c[..8] != MARCA || c[8] != 1 || crc32(&c[..36]) != u32le(&c[36..40])? {
        return None;
    }
    let fim = meio.checked_add(u32le(&c[20..24])? as usize)?;
    let cifrado = b.get(meio..fim)?;
    if crc32(cifrado) != u32le(b.get(fim..fim.checked_add(4)?)?)? {
        return None;
    }
    let nonce: [u8; NONCE] = c[24..36].try_into().ok()?;
    let claro = k.decifrar(&nonce, cifrado, &c[..AAD])?;
    Some(Registro { tipo: c[9], id: u64::from_le_bytes(c[12..20].try_into().ok()?), ini, fim: fim + 4, claro })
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
