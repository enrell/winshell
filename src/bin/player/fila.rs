//! O que toca depois: os outros vídeos, ou as outras músicas, da mesma pasta, na ordem do explorador.
//! `unsafe` aqui: só a comparação de nomes do shell.
use std::path::{Path, PathBuf};
use windows::{core::HSTRING, Win32::UI::Shell::StrCmpLogicalW};

pub const VIDEOS: [&str; 17] = ["mp4", "mkv", "webm", "mov", "avi", "m4v", "wmv", "mpg", "mpeg", "ts", "m2ts", "mts", "3gp", "3g2", "asf", "flv", "ogv"];
pub const SONS: [&str; 12] = ["mp3", "flac", "m4a", "wav", "ogg", "opus", "aac", "wma", "mka", "aiff", "aif", "ac3"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Video,
    Som,
}
pub fn tipo(p: &Path) -> Option<Tipo> {
    let e = p.extension()?.to_str()?.to_lowercase();
    if VIDEOS.contains(&e.as_str()) {
        Some(Tipo::Video)
    } else {
        SONS.contains(&e.as_str()).then_some(Tipo::Som)
    }
}
pub fn nome(p: &Path) -> String {
    p.file_stem().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}
fn ordenar(v: &mut [PathBuf]) {
    // SAFETY: os dois textos vivem durante a comparação.
    v.sort_by_cached_key(|p| Nome(HSTRING::from(p.file_name().unwrap_or_default())));
}
#[derive(PartialEq, Eq)]
struct Nome(HSTRING);
impl PartialOrd for Nome {
    fn partial_cmp(&self, o: &Nome) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Nome {
    fn cmp(&self, o: &Nome) -> std::cmp::Ordering {
        // SAFETY: os dois textos vivem durante a comparação.
        unsafe { StrCmpLogicalW(&self.0, &o.0) }.cmp(&0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fila {
    pub itens: Vec<PathBuf>,
    pub atual: usize,
}
impl Fila {
    /// Um arquivo traz os vizinhos do mesmo tipo; uma pasta, tudo o que toca dentro dela; vários, só eles.
    pub fn de(pedidos: &[PathBuf]) -> Fila {
        let da_pasta = |d: &Path, t: Option<Tipo>| {
            let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| tipo(p).is_some_and(|x| t.is_none_or(|t| t == x)) && p.is_file()).collect();
            ordenar(&mut v);
            v
        };
        match pedidos {
            [p] if p.is_dir() => Fila { itens: da_pasta(p, None), atual: 0 },
            [p] => {
                let itens = p.parent().map(|d| da_pasta(d, Some(tipo(p).unwrap_or(Tipo::Video)))).unwrap_or_default();
                match itens.iter().position(|x| x == p) {
                    Some(atual) => Fila { itens, atual },
                    // Extensão que não conhecemos: tenta tocar assim mesmo.
                    None => Fila { itens: vec![p.clone()], atual: 0 },
                }
            }
            v => Fila { itens: v.iter().filter(|p| p.is_file()).cloned().collect(), atual: 0 },
        }
    }
    pub fn qual(&self) -> Option<&PathBuf> {
        self.itens.get(self.atual)
    }
    pub fn vizinho(&self, passo: isize) -> Option<usize> {
        self.atual.checked_add_signed(passo).filter(|i| *i < self.itens.len())
    }
    /// Mistura o que falta tocar. O que já tocou, e o atual, ficam onde estão.
    pub fn embaralhar(&mut self) {
        use std::hash::{BuildHasher, RandomState};
        let s = RandomState::new();
        let ini = (self.atual + 1).min(self.itens.len());
        self.itens[ini..].sort_by_cached_key(|p| s.hash_one(p));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn vizinhos_do_mesmo_tipo() {
        let d = std::env::temp_dir().join(format!("winshell-fila-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["Ep 10.mkv", "Ep 2.mp4", "a.mp3", "Ep 1.MKV", "x.txt"] {
            std::fs::write(d.join(n), "").unwrap();
        }
        let f = Fila::de(&[d.join("Ep 2.mp4")]);
        assert_eq!(f.itens.iter().map(|p| nome(p)).collect::<Vec<_>>(), ["Ep 1", "Ep 2", "Ep 10"]);
        assert_eq!((f.atual, f.vizinho(1), f.vizinho(-1), f.vizinho(2)), (1, Some(2), Some(0), None));
        assert_eq!(Fila::de(&[d.join("a.mp3")]).itens.len(), 1);
        assert_eq!(Fila::de(&[d.clone()]).itens.len(), 4);
        assert_eq!(Fila::de(&[d.join("x.txt")]).itens, [d.join("x.txt")]);
        assert_eq!(Fila::de(&[d.join("a.mp3"), d.join("Ep 2.mp4"), d.join("nao ha.mp4")]).itens.len(), 2);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
