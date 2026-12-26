//! Onde você parou em cada arquivo. Um texto em `%LOCALAPPDATA%\winshell`, só neste PC; dá para limpar pelo próprio player.
use std::path::{Path, PathBuf};

const MAXIMO: usize = 60;
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub caminho: PathBuf,
    pub pos: f64,
    pub dura: f64,
}
/// Do mais novo para o mais antigo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lembranca(pub Vec<Item>);

fn arquivo() -> Option<PathBuf> {
    let n = if cfg!(debug_assertions) { "player-teste.txt" } else { "player.txt" };
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("winshell").join(n))
}
impl Lembranca {
    pub fn ler() -> Lembranca {
        arquivo().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Lembranca::de_texto(&t)).unwrap_or_default()
    }
    fn de_texto(t: &str) -> Lembranca {
        let item = |l: &str| {
            let mut c = l.splitn(3, '\t');
            let mut n = || c.next()?.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
            let (pos, dura) = (n()?, n()?);
            let caminho = PathBuf::from(c.next()?);
            caminho.is_absolute().then_some(Item { caminho, pos, dura })
        };
        Lembranca(t.lines().filter_map(item).take(MAXIMO).collect())
    }
    fn para_texto(&self) -> String {
        self.0.iter().map(|i| format!("{:.1}\t{:.1}\t{}\n", i.pos, i.dura, i.caminho.display())).collect()
    }
    pub fn gravar(&self) {
        let Some(p) = arquivo() else { return };
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = winshell::texto::gravar(&p, self.para_texto().as_bytes());
    }
    /// Anota onde parou. Perto do começo ou do fim, da próxima vez começa de novo; músicas curtas também.
    pub fn anotar(&mut self, c: &Path, pos: f64, dura: f64) {
        self.0.retain(|i| i.caminho != c);
        let meio = dura >= 300.0 && pos > 15.0 && pos < dura - (dura * 0.05).min(120.0);
        self.0.insert(0, Item { caminho: c.into(), pos: if meio { pos } else { 0.0 }, dura });
        self.0.truncate(MAXIMO);
    }
    pub fn onde(&self, c: &Path) -> Option<f64> {
        self.0.iter().find(|i| i.caminho == c).map(|i| i.pos).filter(|p| *p > 0.0)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn lembra_so_do_meio() {
        let mut l = Lembranca::default();
        let p = |n: &str| PathBuf::from(format!(r"C:\v\{n}.mkv"));
        l.anotar(&p("a"), 700.0, 1400.0);
        l.anotar(&p("b"), 1390.0, 1400.0);
        l.anotar(&p("c"), 5.0, 1400.0);
        l.anotar(&p("d"), 100.0, 200.0);
        assert_eq!((l.onde(&p("a")), l.onde(&p("b")), l.onde(&p("c")), l.onde(&p("d"))), (Some(700.0), None, None, None));
        assert_eq!(l.0[0].caminho, p("d"));
        assert_eq!(Lembranca::de_texto(&l.para_texto()), l);
        l.anotar(&p("a"), 800.0, 1400.0);
        assert_eq!((l.0.len(), l.onde(&p("a"))), (4, Some(800.0)));
        for i in 0..100 {
            l.anotar(&p(&i.to_string()), 0.0, 1.0);
        }
        assert_eq!(l.0.len(), MAXIMO);
        assert!(Lembranca::de_texto("x\ty\tC:\\a\n1\t2\trelativo\n-1\t2\tC:\\a\nNaN\t1\tC:\\a").0.is_empty());
    }
}
