//! O instalador é um executável só: os programas vão comprimidos no fim dele. Formato: o executável, os arquivos, uma lista de
//! texto (nome, tamanho comprimido, SHA-256), o tamanho da lista e uma marca. Nada é gravado antes de tudo ser conferido.
use crate::copias::cripto::{comprimir, descomprimir, sha256};

const MARCA: &[u8; 8] = b"WINSHPK1";

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub nome: String,
    pub dados: Vec<u8>,
}

fn hexa(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
/// O executável sozinho seguido do pacote. `None` se o Windows não conseguir comprimir.
pub fn juntar(exe: &[u8], itens: &[Item]) -> Option<Vec<u8>> {
    let mut v = exe.to_vec();
    let mut lista = String::new();
    for i in itens {
        let c = comprimir(&i.dados)?;
        lista += &format!("{}\t{}\t{}\n", i.nome, c.len(), hexa(&sha256(&i.dados)));
        v.extend(c);
    }
    v.extend(lista.as_bytes());
    v.extend((lista.len() as u32).to_le_bytes());
    v.extend(MARCA);
    Some(v)
}
/// Onde a lista começa e o que diz: nome, tamanho comprimido e SHA-256.
fn lista(tudo: &[u8]) -> Option<(usize, Vec<(&str, usize, &str)>)> {
    let sem = tudo.strip_suffix(MARCA)?;
    let (resto, n) = sem.split_last_chunk::<4>()?;
    let inicio = resto.len().checked_sub(u32::from_le_bytes(*n) as usize)?;
    let mut l = vec![];
    for x in std::str::from_utf8(&resto[inicio..]).ok()?.lines() {
        let mut c = x.split('\t');
        let (nome, n, soma) = (c.next()?, c.next()?.parse().ok()?, c.next()?);
        // Só nomes simples: um pacote estragado não escolhe a pasta.
        if nome.is_empty() || nome.starts_with('.') || !nome.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_')) {
            return None;
        }
        l.push((nome, n, soma));
    }
    Some((inicio, l))
}
/// Tem um pacote no fim? Não confere o conteúdo.
pub fn tem(tudo: &[u8]) -> bool {
    lista(tudo).is_some()
}
/// O executável sem o pacote e os arquivos já conferidos. `None`: sem pacote, ou com algum byte diferente.
pub fn separar(tudo: &[u8]) -> Option<(&[u8], Vec<Item>)> {
    let (fim, l) = lista(tudo)?;
    let mut onde = l.iter().try_fold(fim, |f, (_, n, _)| f.checked_sub(*n))?;
    let exe = &tudo[..onde];
    let mut itens = vec![];
    for (nome, n, soma) in l {
        let dados = descomprimir(&tudo[onde..onde + n])?;
        if hexa(&sha256(&dados)) != soma {
            return None;
        }
        itens.push(Item { nome: nome.into(), dados });
        onde += n;
    }
    Some((exe, itens))
}

#[cfg(test)]
mod testes {
    use super::*;
    fn amostra() -> (Vec<u8>, Vec<Item>) {
        let i = |n: &str, d: Vec<u8>| Item { nome: n.into(), dados: d };
        (b"MZ executavel".to_vec(), vec![i("a.exe", (0..90_000u32).map(|x| (x / 7) as u8).collect()), i("b-c.bin", vec![1, 2, 3])])
    }
    #[test]
    fn vai_e_volta() {
        let (exe, itens) = amostra();
        let v = juntar(&exe, &itens).unwrap();
        assert!(tem(&v) && v.len() < 60_000);
        assert_eq!(separar(&v), Some((&exe[..], itens)));
        assert!(!tem(&exe) && separar(&exe).is_none() && separar(b"").is_none() && separar(MARCA).is_none());
    }
    #[test]
    fn nada_diferente_passa() {
        let (exe, itens) = amostra();
        let v = juntar(&exe, &itens).unwrap();
        for i in (exe.len()..v.len()).step_by((v.len() - exe.len()) / 40) {
            let mut e = v.clone();
            e[i] ^= 0x55;
            // Há bits de sobra na compressão: mudar um deles pode não mudar nada. O que não pode é sair outro conteúdo.
            assert!(separar(&e).is_none_or(|(x, y)| x == exe && y == itens), "byte {i}");
        }
        // Cortado no meio, como um download que caiu.
        assert!(separar(&v[..v.len() / 2]).is_none());
    }
    #[test]
    fn nome_nao_escolhe_a_pasta() {
        for n in [r"..\x.exe", "a/b.exe", "c:x", "..", ""] {
            let v = juntar(b"MZ", &[Item { nome: n.into(), dados: vec![1; 9] }]).unwrap();
            assert!(separar(&v).is_none(), "{n}");
        }
    }
}
