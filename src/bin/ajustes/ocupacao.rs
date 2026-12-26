//! O que ocupa um disco, medido só quando a pessoa pede. Só soma tamanhos: nenhum arquivo é aberto nem apagado.
use crate::nucleo::{Canal, Novidade};
use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        Arc,
    },
    time::Instant,
};
use windows::{core::GUID, Win32::UI::Shell::*};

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
/// Soma uma árvore. `pular` são pastas contadas em outra parte.
fn somar(raiz: &Path, pular: &[PathBuf], fechadas: &mut usize, passo: &mut dyn FnMut(u64) -> bool) -> Option<u64> {
    let mut total = 0;
    let mut fila = vec![raiz.to_path_buf()];
    let mut n = 0u32;
    while let Some(p) = fila.pop() {
        let Ok(l) = std::fs::read_dir(&p) else {
            *fechadas += 1;
            continue;
        };
        for e in l.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.file_type().is_symlink() {
                continue;
            }
            let a = m.file_attributes();
            if m.is_dir() {
                let c = e.path();
                if !pular.iter().any(|x| x.as_os_str().eq_ignore_ascii_case(c.as_os_str())) {
                    fila.push(c);
                }
            } else if a & NA_NUVEM == 0 {
                total += m.len();
            }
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
        if !c.mandar(Novidade::Uso(e.clone())) {
            return;
        }
        for (nome, p, pular) in partes(&letra, sistema) {
            let mut f = 0;
            let mut antes = e.partes.clone();
            antes.push(Parte { nome: nome.clone(), caminho: p.to_string_lossy().into(), bytes: 0 });
            let r = somar(&p, &pular, &mut f, &mut |b| {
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
    #[test]
    fn soma_e_pula() {
        let r = std::env::temp_dir().join(format!("winshell-ajustes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("a/b")).unwrap();
        std::fs::create_dir_all(r.join("fora")).unwrap();
        std::fs::write(r.join("a/1"), [0; 100]).unwrap();
        std::fs::write(r.join("a/b/2"), [0; 50]).unwrap();
        std::fs::write(r.join("fora/3"), [0; 999]).unwrap();
        let mut f = 0;
        assert_eq!(somar(&r, &[r.join("FORA")], &mut f, &mut |_| true), Some(150));
        assert_eq!(somar(&r, &[], &mut f, &mut |_| true), Some(1149));
        assert_eq!(f, 0);
        assert_eq!(somar(&r.join("nada"), &[], &mut f, &mut |_| true), Some(0));
        assert_eq!(f, 1);
        std::fs::remove_dir_all(&r).unwrap();
    }
}
