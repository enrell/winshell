//! O que toca depois: os outros vídeos, ou as outras músicas, da mesma pasta, na ordem do explorador. Sem `unsafe`.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use winshell::nomes::chave_natural;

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
/// O Windows não diferencia maiúsculas em caminhos.
pub fn mesmo(a: &Path, b: &Path) -> bool {
    a == b || chave(a) == chave(b)
}
fn chave(p: &Path) -> String {
    p.to_string_lossy().to_lowercase().replace('/', "\\")
}
fn sem_repetir(v: &mut Vec<PathBuf>) {
    let mut vistos = HashSet::new();
    v.retain(|p| vistos.insert(chave(p)));
}
/// Vários arquivos escolhidos no Explorador chegam um por um, em qualquer ordem. Ficam todos, na ordem dos nomes.
pub fn juntar(antes: Vec<PathBuf>, v: Vec<PathBuf>) -> Vec<PathBuf> {
    if antes.is_empty() {
        return v;
    }
    let mut t = [antes, v].concat();
    sem_repetir(&mut t);
    ordenar(&mut t);
    t
}
fn ordenar(v: &mut [PathBuf]) {
    v.sort_by_cached_key(|p| (chave_natural(&p.file_name().unwrap_or_default().to_string_lossy()), p.clone()));
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fila {
    pub itens: Vec<PathBuf>,
    pub atual: usize,
}
impl Fila {
    /// Um arquivo traz os vizinhos do mesmo tipo; uma pasta, tudo o que toca dentro dela; vários, só eles e o que houver nas pastas.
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
                match itens.iter().position(|x| mesmo(x, p)) {
                    Some(atual) => Fila { itens, atual },
                    // Extensão que não conhecemos: tenta tocar assim mesmo.
                    None => Fila { itens: vec![p.clone()], atual: 0 },
                }
            }
            v => {
                let mut itens: Vec<PathBuf> = v.iter().flat_map(|p| if p.is_dir() { da_pasta(p, None) } else { vec![p.clone()] }).filter(|p| p.is_file()).collect();
                sem_repetir(&mut itens);
                // Com algo que sabemos tocar, o resto, como a foto da capa, fica de fora.
                if itens.iter().any(|p| tipo(p).is_some()) {
                    itens.retain(|p| tipo(p).is_some());
                }
                Fila { itens, atual: 0 }
            }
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
        // Pela linha de comando o nome pode vir com outras maiúsculas.
        let f = Fila::de(&[d.join("EP 2.MP4")]);
        assert_eq!((f.itens.len(), f.atual), (3, 1));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn varios_e_pastas() {
        let d = std::env::temp_dir().join(format!("winshell-fila-pastas-{}", std::process::id()));
        for n in ["um/b 10.mp3", "um/b 9.mp3", "um/capa.jpg", "dois/a.mp4", "nada/x.txt", "solto.mkv", "sem extensao", "leia.txt"] {
            std::fs::create_dir_all(d.join(n).parent().unwrap()).unwrap();
            std::fs::write(d.join(n), "").unwrap();
        }
        let de = |v: &[&str]| Fila::de(&v.iter().map(|n| d.join(n)).collect::<Vec<_>>()).itens.iter().map(|p| nome(p)).collect::<Vec<_>>();
        assert_eq!(de(&["um", "dois"]), ["b 9", "b 10", "a"]);
        // Na ordem em que vieram, sem repetir o que já está na pasta.
        assert_eq!(de(&["solto.mkv", "leia.txt", "um", "UM/B 9.mp3", "nada"]), ["solto", "b 9", "b 10"]);
        assert!(de(&["nada"]).is_empty() && de(&["nada", "nao ha.mp3"]).is_empty() && de(&[]).is_empty());
        // Nada conhecido: tenta todos.
        assert_eq!(de(&["sem extensao", "leia.txt"]), ["sem extensao", "leia"]);
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn junta_sem_perder_nem_repetir() {
        let v = |n: &[&str]| n.iter().map(|n| PathBuf::from(format!(r"C:\v\{n}.mkv"))).collect::<Vec<_>>();
        assert_eq!(juntar(v(&["Ep 10"]), v(&["Ep 2"])), v(&["Ep 2", "Ep 10"]));
        assert_eq!(juntar(juntar(v(&["Ep 3"]), v(&["Ep 1"])), v(&["ep 3", "Ep 2"])), v(&["Ep 1", "Ep 2", "Ep 3"]));
        // De uma vez só, fica a ordem de quem pediu.
        assert_eq!(juntar(vec![], v(&["b", "a"])), v(&["b", "a"]));
        assert!(mesmo(Path::new(r"C:\V\AÇÃO.mkv"), Path::new(r"c:\v\ação.MKV")) && !mesmo(Path::new(r"C:\a"), Path::new(r"C:\b")));
    }
    #[test]
    fn embaralhar_guarda_tudo_e_a_fila_vazia_nao_tem_vizinhos() {
        let itens: Vec<PathBuf> = (0..50).map(|i| PathBuf::from(format!("{i}.mp3"))).collect();
        let mut f = Fila { itens: itens.clone(), atual: 9 };
        f.embaralhar();
        assert_eq!((&f.itens[..10], f.atual), (&itens[..10], 9));
        let mut depois = f.itens.clone();
        assert_ne!(depois, itens);
        depois.sort_by_key(|p| itens.iter().position(|x| x == p));
        assert_eq!(depois, itens);
        for mut f in [Fila::default(), Fila { itens: itens[..1].to_vec(), atual: 0 }] {
            let antes = f.clone();
            f.embaralhar();
            assert_eq!((&f, f.vizinho(1), f.vizinho(-1)), (&antes, None, None));
        }
        assert_eq!((Fila::default().vizinho(0), Fila::default().qual()), (None, None));
    }
    /// A comparação pronta do Windows se contradiz com nomes assim, e uma ordenação que se contradiz derruba o programa.
    #[test]
    fn nomes_estranhos_tem_uma_ordem_so() {
        const P: [&str; 12] = ["1", "2", "10", "²", "½", "³", "º", "a", "B", "á", " ", "-"];
        let mut v: Vec<PathBuf> = (0..P.len().pow(3)).map(|i| format!("{}{}{}", P[i % 12], P[i / 12 % 12], P[i / 144]).into()).collect();
        ordenar(&mut v);
        let certa = v.clone();
        v.reverse();
        v.swap(3, 700);
        ordenar(&mut v);
        assert_eq!(v, certa);
    }
}
