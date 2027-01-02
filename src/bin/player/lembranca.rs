//! Onde você parou em cada arquivo. Um texto em `%LOCALAPPDATA%\winshell`, só neste PC; dá para limpar pelo próprio player.
use crate::fila::mesmo;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

const MAXIMO: usize = 60;
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub caminho: PathBuf,
    pub pos: f64,
    pub dura: f64,
}
/// Do mais novo para o mais antigo. O número cresce a cada mudança.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lembranca(pub Vec<Item>, u64);

fn arquivo() -> Option<PathBuf> {
    // Os testes não leem nem gravam nada na pasta da pessoa.
    if cfg!(test) {
        return None;
    }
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
        Lembranca(t.lines().filter_map(item).take(MAXIMO).collect(), 0)
    }
    fn para_texto(&self) -> String {
        self.0.iter().map(|i| format!("{:.1}\t{:.1}\t{}\n", i.pos, i.dura, i.caminho.display())).collect()
    }
    pub fn gravar(&self) {
        static ULTIMA: Mutex<u64> = Mutex::new(0);
        if let Some(p) = arquivo() {
            self.gravar_em(&p, &ULTIMA);
        }
    }
    /// Gravações de linhas diferentes se cruzam, como ao pausar e logo fechar: a mais velha que se atrasa não passa por cima da mais nova.
    fn gravar_em(&self, p: &Path, ultima: &Mutex<u64>) {
        let mut ultima = ultima.lock().unwrap_or_else(|e| e.into_inner());
        if self.1 <= *ultima {
            return;
        }
        *ultima = self.1;
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = winshell::texto::gravar(p, self.para_texto().as_bytes());
    }
    pub fn esquecer(&mut self) {
        self.0.clear();
        self.1 += 1;
    }
    /// Anota onde parou. Perto do começo ou do fim, da próxima vez começa de novo; músicas curtas também.
    pub fn anotar(&mut self, c: &Path, pos: f64, dura: f64) {
        let meio = dura >= 300.0 && pos > 15.0 && pos < dura - (dura * 0.05).min(120.0);
        let item = Item { caminho: c.into(), pos: if meio { pos } else { 0.0 }, dura };
        if self.0.first() == Some(&item) {
            return;
        }
        self.0.retain(|i| !mesmo(&i.caminho, c));
        self.0.insert(0, item);
        self.0.truncate(MAXIMO);
        self.1 += 1;
    }
    /// Onde parou, e quanto o arquivo durava.
    pub fn onde(&self, c: &Path) -> Option<(f64, f64)> {
        self.0.iter().find(|i| mesmo(&i.caminho, c)).map(|i| (i.pos, i.dura)).filter(|p| p.0 > 0.0)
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
        assert_eq!((l.onde(&p("a")), l.onde(&p("b")), l.onde(&p("c")), l.onde(&p("d"))), (Some((700.0, 1400.0)), None, None, None));
        assert_eq!(l.0[0].caminho, p("d"));
        assert_eq!(Lembranca::de_texto(&l.para_texto()).0, l.0);
        // O mesmo arquivo, escrito com outras maiúsculas.
        l.anotar(&p("A"), 800.0, 1400.0);
        assert_eq!((l.0.len(), l.onde(&p("a"))), (4, Some((800.0, 1400.0))));
        for i in 0..100 {
            l.anotar(&p(&i.to_string()), 0.0, 1.0);
        }
        assert_eq!(l.0.len(), MAXIMO);
        assert!(Lembranca::de_texto("x\ty\tC:\\a\n1\t2\trelativo\n-1\t2\tC:\\a\nNaN\t1\tC:\\a").0.is_empty());
    }
    #[test]
    fn limites_do_meio() {
        let p = PathBuf::from(r"C:\v\a.mkv");
        let fica = |pos: f64, dura: f64| {
            let mut l = Lembranca::default();
            l.anotar(&p, pos, dura);
            l.onde(&p).is_some()
        };
        // Cinco minutos já é um vídeo; quinze segundos ainda é o começo.
        assert!(!fica(100.0, 299.9) && fica(100.0, 300.0) && !fica(15.0, 300.0) && fica(15.1, 300.0));
        // O fim são os últimos 5%, até dois minutos.
        assert!(fica(949.0, 1000.0) && !fica(950.0, 1000.0) && fica(9879.0, 10000.0) && !fica(9880.0, 10000.0));
        // Sem saber a duração, não há o que dizer.
        assert!(!fica(100.0, 0.0) && !fica(0.0, 0.0));
    }
    #[test]
    fn a_gravacao_mais_nova_vence() {
        let f = std::env::temp_dir().join(format!("winshell-lembranca-{}", std::process::id())).join("player.txt");
        let (vez, c) = (Mutex::new(0), PathBuf::from(r"C:\v\a.mkv"));
        let no_disco = || Lembranca::de_texto(&std::fs::read_to_string(&f).unwrap()).onde(&c);
        let mut l = Lembranca::default();
        l.anotar(&c, 700.0, 1400.0);
        let ao_pausar = l.clone();
        l.anotar(&c, 800.0, 1400.0);
        l.gravar_em(&f, &vez);
        // A de quando pausou só conseguiu chegar ao disco agora.
        ao_pausar.gravar_em(&f, &vez);
        assert_eq!(no_disco(), Some((800.0, 1400.0)));
        // A lista limpa também é uma mudança.
        let antes = l.clone();
        l.esquecer();
        l.gravar_em(&f, &vez);
        antes.gravar_em(&f, &vez);
        assert_eq!(no_disco(), None);
        // Nada mudou, nada a gravar: uma música curta tocando a tarde inteira não gasta o disco.
        l.anotar(&c, 20.0, 200.0);
        l.gravar_em(&f, &vez);
        std::fs::remove_file(&f).unwrap();
        l.anotar(&c, 40.0, 200.0);
        l.gravar_em(&f, &vez);
        assert!(!f.exists());
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
    }
}
