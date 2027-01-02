//! O que ocupa um disco, medido só quando a pessoa pede. Só soma tamanhos: nenhum arquivo é aberto nem apagado.
//! `unsafe` aqui: a lista de uma pasta com o número de cada arquivo no disco, que a biblioteca padrão não dá.
use crate::nucleo::{Canal, Novidade};
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        Arc,
    },
    time::Instant,
};
use windows::{
    core::GUID,
    Win32::{
        Foundation::{ERROR_NO_MORE_FILES, HANDLE},
        Storage::FileSystem::*,
        UI::Shell::*,
    },
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Parte {
    pub nome: String,
    pub caminho: String,
    pub bytes: u64,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub letra: String,
    pub partes: Vec<Parte>,
    pub lendo: bool,
    /// Pastas que a conta não pode ver.
    pub fechadas: usize,
}
/// Cada medição nova cancela a anterior.
pub type Vez = Arc<AtomicU32>;

const NA_NUVEM: u32 = 0x400000 | 0x1000; // arquivos que só existem na nuvem não ocupam o disco
/// Um nome em uma pasta.
struct Entrada<'a> {
    nome: &'a OsStr,
    atributos: u32,
    /// Atalho para outro lugar: o que há lá é contado lá.
    desvio: bool,
    bytes: u64,
    /// O mesmo arquivo pode ter vários nomes, como quase todos os do Windows em `WinSxS`. 0: o disco não diz qual é.
    numero: u64,
}
/// Com falhas ou comprimido, o arquivo ocupa menos do que mede.
fn ocupa(atributos: u32, mede: i64, no_disco: i64) -> u64 {
    let menor = atributos & (FILE_ATTRIBUTE_SPARSE_FILE.0 | FILE_ATTRIBUTE_COMPRESSED.0) != 0;
    (if menor { no_disco.min(mede) } else { mede }).max(0) as u64
}
/// Lê a pasta inteira, sem abrir nenhum arquivo dela.
fn listar(p: &Path, f: &mut dyn FnMut(Entrada)) -> std::io::Result<()> {
    let pasta = std::fs::OpenOptions::new().access_mode(FILE_LIST_DIRECTORY.0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(p)?;
    let mut b = vec![0u64; 8192];
    let tam = size_of_val(&b[..]);
    for vez in 0.. {
        // SAFETY: `b` tem o tamanho dito e fica no lugar durante a chamada.
        if let Err(e) = unsafe { GetFileInformationByHandleEx(HANDLE(pasta.as_raw_handle()), FileIdBothDirectoryInfo, b.as_mut_ptr() as _, tam as u32) } {
            if e.code() == ERROR_NO_MORE_FILES.to_hresult() {
                return Ok(());
            }
            // Um sistema de arquivos sem esses números ainda sabe listar do jeito comum.
            return if vez == 0 { listar_simples(p, f) } else { Err(e.into()) };
        }
        let mut i = 0;
        loop {
            // SAFETY: o Windows escreve as entradas alinhadas em 8 e inteiras dentro de `b`, cada uma com a distância até a seguinte.
            let (e, nome) = unsafe {
                let e = &*(b.as_ptr().byte_add(i) as *const FILE_ID_BOTH_DIR_INFO);
                (e, std::slice::from_raw_parts(&raw const e.FileName as *const u16, e.FileNameLength as usize / 2))
            };
            let nome = OsString::from_wide(nome);
            if nome != "." && nome != ".." {
                let a = e.FileAttributes;
                f(Entrada {
                    nome: &nome,
                    atributos: a,
                    // Em um desvio, este campo diz de que tipo ele é; o bit marca os que levam a outro nome.
                    desvio: a & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && e.EaSize & 0x2000_0000 != 0,
                    bytes: ocupa(a, e.EndOfFile, e.AllocationSize),
                    numero: if e.FileId == -1 { 0 } else { e.FileId as u64 },
                });
            }
            if e.NextEntryOffset == 0 {
                break;
            }
            i += e.NextEntryOffset as usize;
        }
    }
    Ok(())
}
fn listar_simples(p: &Path, f: &mut dyn FnMut(Entrada)) -> std::io::Result<()> {
    for e in std::fs::read_dir(p)?.flatten() {
        let Ok(m) = e.metadata() else { continue };
        f(Entrada { nome: &e.file_name(), atributos: m.file_attributes(), desvio: m.file_type().is_symlink(), bytes: m.len(), numero: 0 });
    }
    Ok(())
}
/// Soma uma árvore. `pular` são pastas contadas em outra parte, e `vistos` os arquivos já contados por outro nome, aqui ou em outra parte.
fn somar(raiz: &Path, pular: &[PathBuf], vistos: &mut HashSet<u64>, fechadas: &mut usize, passo: &mut dyn FnMut(u64) -> bool) -> Option<u64> {
    let mut total = 0;
    let mut fila = vec![raiz.to_path_buf()];
    let mut n = 0u32;
    while let Some(p) = fila.pop() {
        let lida = listar(&p, &mut |e| {
            if e.desvio {
            } else if e.atributos & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                let c = p.join(e.nome);
                if !pular.iter().any(|x| x.as_os_str().eq_ignore_ascii_case(c.as_os_str())) {
                    fila.push(c);
                }
            } else if e.atributos & NA_NUVEM == 0 && (e.numero == 0 || vistos.insert(e.numero)) {
                total += e.bytes;
            }
        });
        if lida.is_err() {
            *fechadas += 1;
            continue;
        }
        n += 1;
        if n % 64 == 0 && !passo(total) {
            return None;
        }
    }
    Some(total)
}
fn pasta(id: &GUID) -> Option<PathBuf> {
    winshell::sistema::pasta(id).map(PathBuf::from)
}
/// As partes de um disco: no do Windows, as pastas que todo mundo conhece; nos outros, as pastas da raiz.
fn partes(letra: &str, sistema: bool) -> Vec<(String, PathBuf, Vec<PathBuf>)> {
    let raiz = PathBuf::from(format!("{letra}\\"));
    let mut v: Vec<(String, PathBuf, Vec<PathBuf>)> = vec![];
    if sistema {
        let mut por = |n: &str, p: Option<PathBuf>, pular: Vec<PathBuf>| {
            if let Some(p) = p.filter(|p| p.is_dir() && p.starts_with(&raiz)) {
                if !v.iter().any(|x| x.1 == p) {
                    v.push((n.into(), p, pular));
                }
            }
        };
        por("Windows", pasta(&FOLDERID_Windows), vec![]);
        por(t!("Programs"), pasta(&FOLDERID_ProgramFiles), vec![]);
        por(t!("Programs (x86)"), pasta(&FOLDERID_ProgramFilesX86), vec![]);
        por(t!("Program data"), pasta(&FOLDERID_ProgramData), vec![]);
        por("Downloads", pasta(&FOLDERID_Downloads), vec![]);
        por(t!("Documents"), pasta(&FOLDERID_Documents), vec![]);
        por(t!("Pictures"), pasta(&FOLDERID_Pictures), vec![]);
        por(t!("Videos"), pasta(&FOLDERID_Videos), vec![]);
        por(t!("Music"), pasta(&FOLDERID_Music), vec![]);
        por(t!("Desktop"), pasta(&FOLDERID_Desktop), vec![]);
        por(t!("Apps in your account"), pasta(&FOLDERID_LocalAppData).and_then(|p| p.parent().map(Path::to_path_buf)), vec![]);
        let ja: Vec<PathBuf> = v.iter().map(|x| x.1.clone()).collect();
        if let Some(p) = pasta(&FOLDERID_Profile).filter(|p| p.starts_with(&raiz)) {
            v.push((t!("Your other folders").into(), p, ja));
        }
    } else {
        for e in std::fs::read_dir(&raiz).into_iter().flatten().flatten() {
            if e.metadata().is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
                v.push((e.file_name().to_string_lossy().into_owned(), e.path(), vec![]));
            }
        }
    }
    v
}
pub fn medir(canal: &Canal, vez: &Vez, letra: String, sistema: bool) {
    let eu = vez.fetch_add(1, Relaxed) + 1;
    let vez = vez.clone();
    canal.rodar(move |c| {
        unsafe {
            let _ = windows::Win32::System::Threading::SetThreadPriority(
                windows::Win32::System::Threading::GetCurrentThread(),
                windows::Win32::System::Threading::THREAD_PRIORITY_LOWEST,
            );
        }
        let mut e = Estado { letra: letra.clone(), lendo: true, ..Default::default() };
        let mut ultimo = Instant::now();
        let mut vistos = HashSet::new();
        if !c.mandar(Novidade::Uso(e.clone())) {
            return;
        }
        for (nome, p, pular) in partes(&letra, sistema) {
            let mut f = 0;
            let mut antes = e.partes.clone();
            antes.push(Parte { nome: nome.clone(), caminho: p.to_string_lossy().into(), bytes: 0 });
            let r = somar(&p, &pular, &mut vistos, &mut f, &mut |b| {
                if vez.load(Relaxed) != eu {
                    return false;
                }
                if ultimo.elapsed().as_millis() > 150 {
                    ultimo = Instant::now();
                    if let Some(x) = antes.last_mut() {
                        x.bytes = b;
                    }
                    return c.mandar(Novidade::Uso(Estado { partes: antes.clone(), ..e.clone() }));
                }
                true
            });
            e.fechadas += f;
            match r {
                Some(bytes) => {
                    if bytes > 0 {
                        e.partes.push(Parte { nome, caminho: p.to_string_lossy().into(), bytes });
                    }
                }
                None => return,
            }
        }
        e.partes.sort_by_key(|p| std::cmp::Reverse(p.bytes));
        e.lendo = false;
        if vez.load(Relaxed) == eu {
            c.mandar(Novidade::Uso(e));
        }
    });
}
pub fn parar(vez: &Vez) {
    vez.fetch_add(1, Relaxed);
}

#[cfg(test)]
mod testes {
    use super::*;
    fn pasta_de_teste(n: &str) -> PathBuf {
        let r = std::env::temp_dir().join(format!("winshell-ajustes-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(&r).unwrap();
        r
    }
    #[test]
    fn soma_e_pula() {
        let r = pasta_de_teste("soma");
        std::fs::create_dir_all(r.join("a/b")).unwrap();
        std::fs::create_dir_all(r.join("fora")).unwrap();
        std::fs::write(r.join("a/1"), [0; 100]).unwrap();
        std::fs::write(r.join("a/b/2"), [0; 50]).unwrap();
        std::fs::write(r.join("fora/3"), [0; 999]).unwrap();
        let mut f = 0;
        let mut soma = |p: &Path, pular: &[PathBuf]| somar(p, pular, &mut HashSet::new(), &mut f, &mut |_| true);
        assert_eq!(soma(&r, &[r.join("FORA")]), Some(150));
        assert_eq!(soma(&r, &[]), Some(1149));
        assert_eq!(soma(&r.join("nada"), &[]), Some(0));
        assert_eq!(f, 1, "só a que não existe");
        std::fs::remove_dir_all(&r).unwrap();
    }
    /// Os arquivos do Windows têm dois nomes, um em System32 e outro em WinSxS: contar os dois dava gigabytes que não existem.
    #[test]
    fn um_arquivo_com_dois_nomes_conta_uma_vez() {
        let r = pasta_de_teste("nomes");
        for p in ["um", "dois"] {
            std::fs::create_dir_all(r.join(p)).unwrap();
        }
        std::fs::write(r.join("um/a"), [0; 1000]).unwrap();
        std::fs::hard_link(r.join("um/a"), r.join("um/b")).unwrap();
        std::fs::hard_link(r.join("um/a"), r.join("dois/c")).unwrap();
        std::fs::write(r.join("dois/d"), [0; 7]).unwrap();
        let (mut f, mut vistos) = (0, HashSet::new());
        assert_eq!(somar(&r.join("um"), &[], &mut vistos, &mut f, &mut |_| true), Some(1000));
        assert_eq!(somar(&r.join("dois"), &[], &mut vistos, &mut f, &mut |_| true), Some(7), "o de dois nomes já foi contado na primeira parte");
        std::fs::remove_dir_all(&r).unwrap();
    }
    /// A lista com números diz o mesmo que a da biblioteca padrão, em uma pasta que não cabe de uma vez na memória da chamada.
    #[test]
    fn lista_igual_a_comum() {
        let r = pasta_de_teste("lista");
        for i in 0..900 {
            std::fs::write(r.join(format!("arquivo com um nome comprido, é ção 日本 {i:04}.txt")), vec![b'x'; i % 50]).unwrap();
        }
        std::fs::create_dir(r.join("uma pasta")).unwrap();
        let ler = |f: fn(&Path, &mut dyn FnMut(Entrada)) -> std::io::Result<()>| {
            let mut v = vec![];
            f(&r, &mut |e| v.push((e.nome.to_os_string(), e.atributos, e.desvio, if e.atributos & FILE_ATTRIBUTE_DIRECTORY.0 != 0 { 0 } else { e.bytes }))).unwrap();
            v.sort();
            v
        };
        let v = ler(listar);
        assert_eq!(v.len(), 901);
        assert!(v == ler(listar_simples));
        std::fs::remove_dir_all(&r).unwrap();
    }
    /// Um desvio leva a outra pasta: seguir por ele contaria duas vezes, ou para sempre.
    #[test]
    fn nao_segue_desvios() {
        let r = pasta_de_teste("desvio");
        std::fs::create_dir(r.join("a")).unwrap();
        std::fs::write(r.join("a/1"), [0; 30]).unwrap();
        // Com "/" no caminho, o mklink leria "/volta" como uma opção.
        let volta = r.join("a").join("volta");
        let feito = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&volta).arg(&r).output().unwrap();
        assert!(feito.status.success(), "o teste precisa de um desvio: {}", String::from_utf8_lossy(&feito.stderr));
        let mut f = 0;
        assert_eq!(somar(&r, &[], &mut HashSet::new(), &mut f, &mut |_| true), Some(30));
        assert_eq!(f, 0);
        std::fs::remove_dir(volta).unwrap();
        std::fs::remove_dir_all(&r).unwrap();
    }
    #[test]
    fn com_falhas_conta_o_que_ocupa() {
        let (comum, falhas, comprimido) = (FILE_ATTRIBUTE_ARCHIVE.0, FILE_ATTRIBUTE_SPARSE_FILE.0, FILE_ATTRIBUTE_COMPRESSED.0);
        for (a, mede, no_disco, quer) in [(comum, 100, 4096, 100), (comum, 100, 0, 100), (falhas, 1 << 40, 65536, 65536), (comprimido | comum, 9000, 4096, 9000.min(4096)), (falhas, 10, 4096, 10), (comum, -1, 0, 0)] {
            assert_eq!(ocupa(a, mede, no_disco), quer);
        }
    }
}
