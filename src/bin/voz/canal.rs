//! A conversa entre o programa de voz e o motor, que é ele mesmo aberto com `--motor`: quadros de um tipo, um tamanho e os dados, pela
//! entrada e pela saída padrão. Só quem abriu o motor tem as duas pontas. Sem `unsafe`.
use std::io::{self, Read, Write};

/// Nenhum quadro de verdade chega perto disto: áudio vai em pedaços de 10 ms, e o texto é curto.
const MAXIMO: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Comecar,
    /// Áudio de 16 kHz, um canal.
    Audio(Vec<f32>),
    Terminar,
    Desistir,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Resposta {
    /// O modelo está na memória.
    Pronto,
    /// O que ouviu até agora, e em que língua.
    Previa(String, String),
    /// O texto final do ditado mais antigo ainda sem resposta. Vazio: não ouviu fala.
    Texto(String, String),
    Falhou(String),
    /// Ficou parado tempo demais e vai embora: o que chegou depois disso ele não leu.
    Saindo,
}

fn escrever(w: &mut impl Write, tipo: u8, dados: &[u8]) -> io::Result<()> {
    w.write_all(&[tipo])?;
    w.write_all(&(dados.len() as u32).to_le_bytes())?;
    w.write_all(dados)?;
    w.flush()
}
/// `None`: o outro lado fechou.
fn ler(r: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut c = [0u8; 5];
    match r.read(&mut c[..1])? {
        0 => return Ok(None),
        _ => r.read_exact(&mut c[1..])?,
    }
    let n = u32::from_le_bytes([c[1], c[2], c[3], c[4]]) as usize;
    if n > MAXIMO {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut d = vec![0; n];
    r.read_exact(&mut d)?;
    Ok(Some((c[0], d)))
}
fn ruim() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
/// A língua vai na frente do texto, separada por um zero.
fn com_lingua(l: &str, t: &str) -> Vec<u8> {
    [l.as_bytes(), &[0], t.as_bytes()].concat()
}
fn sem_lingua(d: Vec<u8>) -> io::Result<(String, String)> {
    let t = String::from_utf8(d).map_err(|_| ruim())?;
    t.split_once('\0').map(|(l, t)| (l.into(), t.into())).ok_or_else(ruim)
}
impl Pedido {
    pub fn escrever(&self, w: &mut impl Write) -> io::Result<()> {
        match self {
            Pedido::Comecar => escrever(w, 1, &[]),
            Pedido::Audio(a) => a.chunks(MAXIMO / 4).try_for_each(|a| escrever(w, 2, &a.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>())),
            Pedido::Terminar => escrever(w, 3, &[]),
            Pedido::Desistir => escrever(w, 4, &[]),
        }
    }
    pub fn ler(r: &mut impl Read) -> io::Result<Option<Pedido>> {
        Ok(match ler(r)? {
            None => None,
            Some((1, _)) => Some(Pedido::Comecar),
            // Um valor que não é número estragaria as contas daí em diante.
            Some((2, d)) => Some(Pedido::Audio(d.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }).collect())),
            Some((3, _)) => Some(Pedido::Terminar),
            Some((4, _)) => Some(Pedido::Desistir),
            Some(_) => return Err(ruim()),
        })
    }
}
impl Resposta {
    pub fn escrever(&self, w: &mut impl Write) -> io::Result<()> {
        match self {
            Resposta::Pronto => escrever(w, 1, &[]),
            Resposta::Previa(l, t) => escrever(w, 2, &com_lingua(l, t)),
            Resposta::Texto(l, t) => escrever(w, 3, &com_lingua(l, t)),
            Resposta::Falhou(t) => escrever(w, 4, t.as_bytes()),
            Resposta::Saindo => escrever(w, 5, &[]),
        }
    }
    pub fn ler(r: &mut impl Read) -> io::Result<Option<Resposta>> {
        Ok(match ler(r)? {
            None => None,
            Some((1, _)) => Some(Resposta::Pronto),
            Some((2, d)) => Some(sem_lingua(d).map(|(l, t)| Resposta::Previa(l, t))?),
            Some((3, d)) => Some(sem_lingua(d).map(|(l, t)| Resposta::Texto(l, t))?),
            Some((4, d)) => Some(Resposta::Falhou(String::from_utf8(d).map_err(|_| ruim())?)),
            Some((5, _)) => Some(Resposta::Saindo),
            Some(_) => return Err(ruim()),
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn vai_e_volta() {
        let mut b = vec![];
        let pedidos = [Pedido::Comecar, Pedido::Audio(vec![0.0, 0.5, -1.0]), Pedido::Terminar, Pedido::Desistir];
        pedidos.iter().for_each(|p| p.escrever(&mut b).unwrap());
        let mut r = &b[..];
        for p in &pedidos {
            assert_eq!(Pedido::ler(&mut r).unwrap().as_ref(), Some(p));
        }
        assert_eq!(Pedido::ler(&mut r).unwrap(), None);
        let mut b = vec![];
        let respostas =
            [Resposta::Pronto, Resposta::Previa("pt".into(), "Olá".into()), Resposta::Texto("pt".into(), String::new()), Resposta::Falhou("x".into()), Resposta::Saindo];
        respostas.iter().for_each(|p| p.escrever(&mut b).unwrap());
        let mut r = &b[..];
        for p in &respostas {
            assert_eq!(Resposta::ler(&mut r).unwrap().as_ref(), Some(p));
        }
    }
    #[test]
    fn recusa_o_que_nao_conhece() {
        assert!(Pedido::ler(&mut &[9u8, 0, 0, 0, 0][..]).is_err());
        assert!(Pedido::ler(&mut &[2u8, 255, 255, 255, 255][..]).is_err());
        // Cortado no meio.
        assert!(Pedido::ler(&mut &[2u8, 4, 0, 0, 0, 1][..]).is_err());
        assert!(Resposta::ler(&mut &[3u8, 2, 0, 0, 0, b'o', b'i'][..]).is_err());
        let mut b = vec![];
        Pedido::Audio(vec![f32::NAN, f32::INFINITY, 7.0]).escrever(&mut b).unwrap();
        assert_eq!(Pedido::ler(&mut &b[..]).unwrap(), Some(Pedido::Audio(vec![0.0, 0.0, 1.0])));
    }
}
