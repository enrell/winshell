//! Busca na pasta e em tudo dentro dela, sem travar: os resultados chegam aos poucos e param quando você muda o texto.
//! Primeiro os nomes; depois, se o Windows tiver a pasta no índice, também o que está escrito dentro dos arquivos.
use super::{enderecos::*, fundo::*, itens::*, lista::simples, listar};
use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Storage::FileSystem::*,
        System::{Com::*, Search::*},
        UI::Shell::*,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quando {
    #[default]
    Sempre,
    Hoje,
    Semana,
    Mes,
    Ano,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tamanhos {
    #[default]
    Todos,
    Pequenos,
    Medios,
    Grandes,
}
/// Os filtros da busca. Cada tipo do menu junta mais de um tipo de arquivo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tipos {
    #[default]
    Todos,
    Pastas,
    Documentos,
    Imagens,
    Musicas,
    Videos,
    Compactados,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filtros {
    pub tipo: Tipos,
    pub quando: Quando,
    pub tamanho: Tamanhos,
}
impl Filtros {
    pub fn nenhum(&self) -> bool {
        *self == Filtros::default()
    }
    pub fn aceita(&self, i: &Item, r: &Relogio) -> bool {
        let tipo = match self.tipo {
            Tipos::Todos => true,
            Tipos::Pastas => i.pasta,
            Tipos::Documentos => matches!(i.tipo, Tipo::Documento | Tipo::Pdf | Tipo::Planilha | Tipo::Apresentacao),
            Tipos::Imagens => i.tipo == Tipo::Imagem,
            Tipos::Musicas => i.tipo == Tipo::Musica,
            Tipos::Videos => i.tipo == Tipo::Video,
            Tipos::Compactados => matches!(i.tipo, Tipo::Compactado | Tipo::ImagemDisco),
        };
        let desde = match self.quando {
            Quando::Sempre => 0,
            Quando::Hoje => r.hoje,
            Quando::Semana => r.agora - 7 * DIA,
            Quando::Mes => r.agora - 31 * DIA,
            Quando::Ano => r.agora - 366 * DIA,
        };
        let tam = match self.tamanho {
            Tamanhos::Todos => true,
            Tamanhos::Pequenos => !i.pasta && i.tam < 1 << 20,
            Tamanhos::Medios => !i.pasta && (1 << 20..100 << 20).contains(&i.tam),
            Tamanhos::Grandes => !i.pasta && i.tam >= 100 << 20,
        };
        tipo && tam && i.modif >= desde
    }
}
/// Todas as palavras precisam aparecer no nome, em qualquer ordem. `*.pdf` procura pela terminação.
pub struct Procura {
    palavras: Vec<String>,
    fim: Option<String>,
}
impl Procura {
    pub fn nova(t: &str) -> Procura {
        let mut p = Procura { palavras: vec![], fim: None };
        for x in simples(t).split_whitespace() {
            if let Some(e) = x.strip_prefix("*.") {
                p.fim = Some(format!(".{e}"));
            } else {
                p.palavras.push(x.replace('*', ""));
            }
        }
        p
    }
    pub fn acha(&self, nome: &str) -> bool {
        let n = simples(nome);
        self.fim.as_ref().is_none_or(|f| n.ends_with(f.as_str())) && self.palavras.iter().all(|p| n.contains(p.as_str()))
    }
}
/// No máximo tantos resultados: mais que isso pede uma busca melhor, não uma lista maior.
pub const TETO: usize = 5000;

pub fn buscar(texto: String, raizes: Vec<PathBuf>, filtros: Filtros, ocultos: bool, carga: u32, canal: Canal, parar: Parar) {
    trabalhar("busca", move || {
        // Espera você terminar de digitar.
        std::thread::sleep(Duration::from_millis(140));
        if parar.parou() {
            return;
        }
        let r = Relogio::novo();
        let mut b = Busca {
            p: Procura::nova(&texto),
            f: filtros,
            r,
            ocultos,
            carga,
            canal: &canal,
            parar: &parar,
            lote: vec![],
            desde: Instant::now(),
            total: 0,
            vistos: HashSet::new(),
        };
        for d in &raizes {
            b.andar(d);
        }
        b.mandar();
        if texto.trim().chars().count() >= 3 {
            for d in &raizes {
                b.conteudo(d, &texto);
            }
        }
        b.mandar();
        if !parar.parou() {
            canal.mandar(Novidade::Fim(carga, None));
        }
    });
}
struct Busca<'a> {
    p: Procura,
    f: Filtros,
    r: Relogio,
    ocultos: bool,
    carga: u32,
    canal: &'a Canal,
    parar: &'a Parar,
    lote: Vec<Item>,
    desde: Instant,
    total: usize,
    vistos: HashSet<String>,
}
impl Busca<'_> {
    fn mandar(&mut self) {
        self.desde = Instant::now();
        if !self.lote.is_empty() && !self.parar.parou() {
            self.canal.mandar(Novidade::Itens(self.carga, std::mem::take(&mut self.lote)));
        }
    }
    fn achou(&mut self, mut i: Item, pasta: &Path) {
        let c = pasta.join(&i.nome).to_string_lossy().into_owned();
        if !self.vistos.insert(c.to_lowercase()) {
            return;
        }
        i.caminho = Some(c.into());
        i.extra = Some(Box::new(Extra { de: pasta.to_string_lossy().into_owned(), conteudo: i.ex().conteudo, ..Default::default() }));
        self.total += 1;
        self.lote.push(i);
    }
    /// Por camadas: o que está perto aparece primeiro.
    fn andar(&mut self, raiz: &Path) {
        let mut fila = VecDeque::from([raiz.to_path_buf()]);
        while let Some(d) = fila.pop_front() {
            if self.parar.parou() || self.total >= TETO {
                return;
            }
            let mut achados = vec![];
            let _ = listar::pasta(&d, self.parar, &mut |i| {
                if !self.ocultos && i.oculto() {
                    return true;
                }
                // Pontes para outras pastas dariam voltas sem fim.
                if i.pasta && i.atrib & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                    fila.push_back(d.join(&i.nome));
                }
                if self.p.acha(&i.nome) && self.f.aceita(&i, &self.r) {
                    achados.push(i);
                }
                true
            });
            for i in achados {
                self.achou(i, &d);
            }
            if self.desde.elapsed() > Duration::from_millis(120) {
                self.mandar();
            }
        }
    }
    fn conteudo(&mut self, raiz: &Path, texto: &str) {
        let Some(v) = no_indice(raiz, texto, self.parar) else { return };
        for p in v {
            if self.parar.parou() || self.total >= TETO {
                return;
            }
            let (Some(pasta), Some(mut i)) = (p.parent().map(Path::to_path_buf), listar::um(&p)) else { continue };
            if i.pasta || (!self.ocultos && i.oculto()) || !self.f.aceita(&i, &self.r) {
                continue;
            }
            i.extra = Some(Box::new(Extra { conteudo: true, ..Default::default() }));
            self.achou(i, &pasta);
        }
    }
}
/// Pergunta ao índice do Windows. `None` se a pasta não está nele: ler todos os arquivos na hora seria lento demais.
fn no_indice(raiz: &Path, texto: &str, parar: &Parar) -> Option<Vec<PathBuf>> {
    if amostra().is_some() {
        return None;
    }
    unsafe {
        let m: ISearchManager = CoCreateInstance(&CSearchManager, None, CLSCTX_LOCAL_SERVER).ok()?;
        let url = format!("file:///{}\\", raiz.to_string_lossy().trim_end_matches('\\'));
        let dentro = m.GetCatalog(w!("SystemIndex")).and_then(|c| c.GetCrawlScopeManager()).and_then(|s| s.IncludedInCrawlScope(&HSTRING::from(url))).ok()?;
        if !dentro.as_bool() {
            return None;
        }
        let q = format!(
            "search-ms:query=content:{}&crumb=location:{}",
            codificar(&format!("\"{}\"", texto.trim().replace('"', " "))),
            codificar(&raiz.to_string_lossy())
        );
        let i = item_shell(&q, None).ok()?;
        let e: IEnumShellItems = i.BindToHandler(None, &BHID_EnumItems).ok()?;
        let mut v = vec![];
        while v.len() < 300 && !parar.parou() {
            let mut i = [None];
            let mut n = 0;
            if e.Next(&mut i, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            if let Some(p) = i[0].take().and_then(|i| nome_shell(&i, SIGDN_FILESYSPATH)) {
                v.push(PathBuf::from(p));
            }
        }
        Some(v)
    }
}
fn codificar(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc::channel;
    #[test]
    fn palavras_e_terminacao() {
        let a = |t: &str, n: &str| Procura::nova(t).acha(n);
        assert!(a("relatorio 2026", "Relatório final 2026.pdf"));
        assert!(!a("relatorio 2025", "Relatório final 2026.pdf"));
        assert!(a("*.PDF", "a.pdf") && !a("*.pdf", "pdf.txt") && a("final *.pdf", "Final.pdf"));
        assert_eq!(codificar(r#"C:\ação "x""#), "C%3A%5Ca%C3%A7%C3%A3o%20%22x%22");
    }
    #[test]
    fn filtros() {
        let r = Relogio::novo();
        let i = Item::novo("a.mp4".into(), false, 200 << 20, r.agora - 40 * DIA, 0, 0);
        let f = |tipo, quando, tamanho| Filtros { tipo, quando, tamanho }.aceita(&i, &r);
        assert!(f(Tipos::Videos, Quando::Ano, Tamanhos::Grandes));
        assert!(
            !f(Tipos::Videos, Quando::Mes, Tamanhos::Grandes)
                && !f(Tipos::Imagens, Quando::Sempre, Tamanhos::Todos)
                && !f(Tipos::Todos, Quando::Sempre, Tamanhos::Medios)
        );
    }
    #[test]
    fn procura_nas_subpastas_e_para() {
        let d = std::env::temp_dir().join(format!("winshell-busca-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        for f in ["Maçã.txt", "a/maca 2.txt", "a/b/outra.txt"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let (tx, rx) = channel();
        let c = Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador() };
        buscar("maçã".into(), vec![d.clone()], Filtros::default(), false, 3, c.clone(), Parar::default());
        let mut n = vec![];
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                Novidade::Itens(3, v) => n.extend(v),
                Novidade::Fim(3, None) => break,
                _ => panic!(),
            }
        }
        assert_eq!(n.iter().map(|i| i.nome.as_str()).collect::<Vec<_>>(), ["Maçã.txt", "maca 2.txt"]);
        assert!(n[1].ex().de.ends_with(r"\a"));
        let p = Parar::default();
        p.parar();
        buscar("a".into(), vec![d.clone()], Filtros::default(), false, 4, c, p);
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    use std::sync::mpsc::channel;
    use winshell::ui::medidas::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_busca() {
        let l = nomes(100_000);
        let p = Procura::nova("orcam 7");
        cronometrar("Files: compare 100,000 names with a search", || l.iter().filter(|n| p.acha(n)).count());
        let r = arvore(2000, 30);
        cronometrar("Files: search 2,000 folders with 60,000 files", || {
            let (tx, rx) = channel();
            let c = Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador() };
            buscar(nomes(30)[17].clone(), vec![r.clone()], Filtros::default(), false, 3, c, Parar::default());
            let mut n = 0;
            loop {
                match rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                    Novidade::Itens(_, v) => n += v.len(),
                    Novidade::Fim(..) => break,
                    _ => {}
                }
            }
            assert!(n >= 2000);
            n
        });
    }
}
