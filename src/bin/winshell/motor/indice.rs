//! Arquivos pelo índice do Windows, o mesmo da busca do Explorer: resposta em milissegundos e nenhuma varredura de disco.
//! `unsafe` aqui: OLE DB, a única porta pública do índice. Os objetos nascem e morrem dentro de `buscar`; o Windows escreve em `Fila`, cujo formato é o descrito em `ligacao`.
use super::{
    apps::simples,
    tempo::{self, Momento},
};
use std::mem::offset_of;
use windows::{
    core::*,
    Win32::System::{Com::*, Search::*},
};
use winshell::procura::comeca;

#[derive(Clone, Debug, PartialEq)]
pub struct Achado {
    pub nome: String,
    pub caminho: String,
    pub pasta: bool,
    pub mudou: Option<Momento>,
    pub tamanho: u64,
}

const LETRAS: usize = 1024;
const LOTE: usize = 32;
const TENTA: usize = 80;
#[repr(C)]
struct Fila {
    mudou: u64,
    estado_mudou: u32,
    estado_caminho: u32,
    caminho: [u16; LETRAS],
}
fn ligacao(coluna: usize, valor: usize, estado: usize, tipo: u16, bytes: usize) -> DBBINDING {
    DBBINDING {
        iOrdinal: coluna,
        obValue: valor,
        obStatus: estado,
        dwPart: (DBPART_VALUE.0 | DBPART_STATUS.0) as u32,
        cbMaxLen: bytes,
        wType: tipo,
        ..Default::default()
    }
}

/// Cada palavra precisa começar uma palavra do nome. Aspas e apóstrofos nunca chegam ao comando.
fn comando(q: &str) -> Option<String> {
    let p: Vec<String> = q.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).take(8).map(|p| format!("\"{p}*\"")).collect();
    if p.is_empty() {
        return None;
    }
    Some(format!("SELECT TOP {TENTA} System.ItemPathDisplay, System.DateModified FROM SystemIndex WHERE CONTAINS(System.FileName, '{}') ORDER BY System.DateModified DESC", p.join(" AND ")))
}
/// O índice também guarda mensagens e páginas, que não têm caminho no disco nem na rede.
fn arquivo(c: &str) -> bool {
    c.as_bytes().get(1..3) == Some(b":\\") || c.starts_with(r"\\")
}
/// Atalhos do menu e arquivos internos de programas só atrapalham: os aplicativos já aparecem por conta própria.
fn interessa(c: &str) -> bool {
    let c = c.to_lowercase();
    arquivo(&c) && !c.ends_with(".lnk") && ["\\appdata\\", "\\programdata\\", "\\$recycle.bin\\", "\\node_modules\\", "\\.git\\"].iter().all(|x| !c.contains(x))
}

/// Precisa de COM iniciado. Se o índice estiver desligado, a lista vem vazia.
pub fn buscar(q: &str, max: usize) -> Vec<Achado> {
    let Some(sql) = comando(q) else { return vec![] };
    let q = simples(q.trim());
    let mut l = perguntar(&sql).unwrap_or_default();
    // Pedir só arquivos dobra o tempo da resposta: só vale a pena quando as mensagens tomaram o lugar deles.
    if l.len() >= TENTA && l.iter().filter(|c| arquivo(&c.0)).count() < TENTA / 2 {
        l = perguntar(&sql.replace("WHERE ", "WHERE SCOPE='file:' AND ")).unwrap_or_default();
    }
    l.retain(|c| interessa(&c.0));
    // Primeiro os que começam como o que foi digitado; dentro de cada grupo, os mexidos há menos tempo.
    l.sort_by_key(|(c, m)| (!comeca(c.rsplit('\\').next().unwrap_or(c), &q), std::cmp::Reverse(*m)));
    l.into_iter()
        .filter_map(|(c, m)| {
            let d = std::fs::metadata(&c).ok()?;
            Some(Achado {
                nome: c.rsplit('\\').next().filter(|n| !n.is_empty())?.to_string(),
                pasta: d.is_dir(),
                tamanho: d.len(),
                mudou: tempo::de_filetime(m),
                caminho: c,
            })
        })
        .take(max)
        .collect()
}
fn perguntar(sql: &str) -> Result<Vec<(String, u64)>> {
    unsafe {
        const TEXTO: GUID = GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);
        let base: IDBInitialize = CoCreateInstance(&CLSIDFromProgID(w!("Search.CollatorDSO"))?, None, CLSCTX_INPROC_SERVER)?;
        base.Initialize()?;
        let r = (|| {
            let s: IDBCreateCommand = base.cast::<IDBCreateSession>()?.CreateSession(None, &IDBCreateCommand::IID)?.cast()?;
            let c: ICommandText = s.CreateCommand(None, &ICommandText::IID)?.cast()?;
            c.SetCommandText(&TEXTO, &HSTRING::from(sql))?;
            let mut linhas = None;
            c.Execute(None, &IRowset::IID, None, None, Some(&mut linhas))?;
            let linhas: IRowset = linhas.ok_or(Error::empty())?.cast()?;
            let acesso: IAccessor = linhas.cast()?;
            let b = [
                ligacao(1, offset_of!(Fila, caminho), offset_of!(Fila, estado_caminho), DBTYPE_WSTR.0 as u16, LETRAS * 2),
                ligacao(2, offset_of!(Fila, mudou), offset_of!(Fila, estado_mudou), DBTYPE_FILETIME.0 as u16, 8),
            ];
            let mut a = HACCESSOR::default();
            acesso.CreateAccessor(DBACCESSOR_ROWDATA.0 as u32, b.len(), b.as_ptr(), size_of::<Fila>(), &mut a, None)?;
            let mut v = vec![];
            let mut f = Box::new(Fila { mudou: 0, estado_mudou: 0, estado_caminho: 0, caminho: [0; LETRAS] });
            loop {
                // O Windows recebe a nossa lista de punhos e a preenche: só `p[0]` é lido, e aponta para `punhos` durante a chamada. O tamanho de `p` diz quantos cabem.
                let mut punhos = [0usize; LOTE];
                let mut n = 0;
                let mut p = [std::ptr::null_mut(); LOTE];
                p[0] = punhos.as_mut_ptr();
                let fim = linhas.GetNextRows(0, 0, &mut n, &mut p).is_err();
                for h in &punhos[..n.min(LOTE)] {
                    if linhas.GetData(*h, a, &mut *f as *mut Fila as _).is_ok() && f.estado_caminho == DBSTATUS_S_OK.0 as u32 {
                        let t = f.caminho.iter().position(|c| *c == 0).unwrap_or(LETRAS);
                        v.push((String::from_utf16_lossy(&f.caminho[..t]), if f.estado_mudou == DBSTATUS_S_OK.0 as u32 { f.mudou } else { 0 }));
                    }
                }
                if n > 0 {
                    let _ = linhas.ReleaseRows(n, punhos.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut());
                }
                if fim || n < LOTE || v.len() >= TENTA {
                    break;
                }
            }
            let _ = acesso.ReleaseAccessor(a, None);
            Ok(v)
        })();
        let _ = base.Uninitialize();
        r
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn comando_sem_brechas() {
        let c = comando("relat' OR 1=1 --\"x").unwrap();
        assert!(c.contains(r#"'"relat*" AND "OR*" AND "1*" AND "1*" AND "x*"'"#), "{c}");
        assert!(comando("  '\" -- ").is_none());
    }
    #[test]
    fn filtra_o_que_atrapalha() {
        assert!(interessa(r"C:\Users\x\Documents\nota.txt"));
        for c in [r"C:\Users\x\AppData\Local\a.txt", r"C:\ProgramData\a.txt", r"D:\x\Word.lnk", "/pessoa/Inbox/oi", "https://exemplo.com"] {
            assert!(!interessa(c));
        }
    }
    #[test]
    fn pergunta_sem_quebrar() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let t = std::time::Instant::now();
        let l = buscar("a", 5);
        assert!(l.len() <= 5);
        eprintln!("indice: {} em {:?}", l.len(), t.elapsed());
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_indice() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        winshell::ui::medidas::cronometrar("Launcher: ask the Windows index for files", || buscar("re", 8).len());
    }
}
