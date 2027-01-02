//! Busca na pasta e em tudo dentro dela, sem travar: os resultados chegam aos poucos e param quando você muda o texto.
//! Primeiro os nomes; depois, se o Windows tiver a pasta no índice, também o que está escrito dentro dos arquivos.
use super::{enderecos::*, fundo::*, itens::*, listar};
use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, MutexGuard},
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
use winshell::procura::{contem, simples, termina};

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
            Quando::Sempre => i64::MIN,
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
        self.fim.as_ref().is_none_or(|f| termina(nome, f)) && self.palavras.iter().all(|p| contem(nome, p))
    }
}
/// No máximo tantos resultados: mais que isso pede uma busca melhor, não uma lista maior.
pub const TETO: usize = 5000;

pub fn buscar(texto: String, raizes: Vec<PathBuf>, filtros: Filtros, ocultos: bool, carga: u32, canal: Canal, parar: Parar) {
    trabalhar("busca", move || {
        // Quem digita rápido deixa buscas para trás: esta espera evita começar todas.
        std::thread::sleep(ESPERA);
        if parar.parou() {
            return;
        }
        let b = Busca {
            p: Procura::nova(&texto),
            f: filtros,
            r: Relogio::novo(),
            ocultos,
            carga,
            canal: &canal,
            parar: &parar,
            saida: Mutex::new(Saida { lote: vec![], desde: Instant::now(), espera: 25, total: 0, vistos: HashSet::new() }),
        };
        b.andar(&raizes);
        b.mandar(&mut b.abrir());
        if texto.trim().chars().count() >= 3 {
            for d in &raizes {
                b.conteudo(d, &texto);
            }
        }
        b.mandar(&mut b.abrir());
        if !parar.parou() {
            canal.mandar(Novidade::Fim(carga, None));
        }
    });
}
pub const ESPERA: Duration = Duration::from_millis(60);
struct Busca<'a> {
    p: Procura,
    f: Filtros,
    r: Relogio,
    ocultos: bool,
    carga: u32,
    canal: &'a Canal,
    parar: &'a Parar,
    saida: Mutex<Saida>,
}
/// O que já foi achado, dividido por quem procura.
struct Saida {
    lote: Vec<Item>,
    desde: Instant,
    /// O primeiro lote sai logo; os outros, mais espaçados.
    espera: u64,
    total: usize,
    vistos: HashSet<String>,
}
/// As pastas que faltam. Acaba quando a fila está vazia e ninguém está lendo uma que ainda pode ter subpastas.
#[derive(Default)]
struct Fila {
    pastas: VecDeque<PathBuf>,
    lendo: usize,
}
impl Busca<'_> {
    fn abrir(&self) -> MutexGuard<'_, Saida> {
        self.saida.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn mandar(&self, s: &mut Saida) {
        (s.desde, s.espera) = (Instant::now(), 120);
        if !s.lote.is_empty() && !self.parar.parou() {
            self.canal.mandar(Novidade::Itens(self.carga, std::mem::take(&mut s.lote)));
        }
    }
    fn achou(&self, s: &mut Saida, mut i: Item, pasta: &Path) {
        let c = pasta.join(&i.nome).to_string_lossy().into_owned();
        if !s.vistos.insert(c.to_lowercase()) {
            return;
        }
        i.caminho = Some(c.into());
        i.extra = Some(Box::new(Extra { de: pasta.to_string_lossy().into_owned(), conteudo: i.ex().conteudo, ..Default::default() }));
        s.total += 1;
        s.lote.push(i);
    }
    /// Por camadas, em vários núcleos: o que está perto aparece primeiro.
    fn andar(&self, raizes: &[PathBuf]) {
        let fila = Mutex::new(Fila { pastas: raizes.iter().cloned().collect(), lendo: 0 });
        let chegou = Condvar::new();
        std::thread::scope(|s| {
            for _ in 1..listar::maos() {
                s.spawn(|| self.ler(&fila, &chegou));
            }
            self.ler(&fila, &chegou);
        });
    }
    fn ler(&self, fila: &Mutex<Fila>, chegou: &Condvar) {
        let abrir = || fila.lock().unwrap_or_else(|e| e.into_inner());
        let (mut espaco, mut nome) = (listar::espaco(), String::new());
        loop {
            let d = {
                let mut f = abrir();
                loop {
                    if let Some(d) = f.pastas.pop_front() {
                        f.lendo += 1;
                        break d;
                    }
                    if f.lendo == 0 {
                        return;
                    }
                    f = chegou.wait(f).unwrap_or_else(|e| e.into_inner());
                }
            };
            let (mut achados, mut dentro) = (vec![], vec![]);
            let _ = listar::cru(&d, &mut espaco, &mut |c| {
                if self.ocultos || c.atrib & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) == 0 {
                    nome.clear();
                    nome.extend(char::decode_utf16(c.nome.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));
                    if c.entra() {
                        dentro.push(d.join(&nome));
                    }
                    // Só o que combina vira item de lista.
                    if self.p.acha(&nome) {
                        let mut i = c.item(nome.clone());
                        if self.f.aceita(&i, &self.r) {
                            i.chave = chave_natural(&i.nome);
                            achados.push(i);
                        }
                    }
                }
                !self.parar.parou()
            });
            let cheia = {
                let mut s = self.abrir();
                for i in achados {
                    self.achou(&mut s, i, &d);
                }
                if s.desde.elapsed().as_millis() as u64 > s.espera && !s.lote.is_empty() {
                    self.mandar(&mut s);
                }
                s.total >= TETO
            };
            let mut f = abrir();
            f.lendo -= 1;
            if cheia || self.parar.parou() {
                f.pastas.clear();
            } else {
                f.pastas.extend(dentro);
            }
            drop(f);
            chegou.notify_all();
        }
    }
    fn conteudo(&self, raiz: &Path, texto: &str) {
        let Some(v) = no_indice(raiz, texto, self.parar) else { return };
        for p in v {
            if self.parar.parou() || self.abrir().total >= TETO {
                return;
            }
            let (Some(pasta), Some(mut i)) = (p.parent().map(Path::to_path_buf), listar::um(&p)) else { continue };
            if i.pasta || (!self.ocultos && i.oculto()) || !self.f.aceita(&i, &self.r) {
                continue;
            }
            i.extra = Some(Box::new(Extra { conteudo: true, ..Default::default() }));
            self.achou(&mut self.abrir(), i, &pasta);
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
    /// Nos limites: cada arquivo cabe em um tamanho só, e o que mudou bem na virada do dia é de hoje.
    #[test]
    fn filtros_nos_limites() {
        let r = Relogio::novo();
        let item = |nome: &str, pasta, tam, modif| Item::novo(nome.into(), pasta, tam, modif, 0, 0);
        let tamanhos = |tam, pasta| [Tamanhos::Pequenos, Tamanhos::Medios, Tamanhos::Grandes].map(|tamanho| Filtros { tamanho, ..Default::default() }.aceita(&item("a", pasta, tam, 1), &r));
        let (mb, cem) = (1u64 << 20, 100u64 << 20);
        for (tam, qual) in [(0, 0), (mb - 1, 0), (mb, 1), (cem - 1, 1), (cem, 2), (u64::MAX, 2)] {
            assert_eq!(tamanhos(tam, false), [0, 1, 2].map(|k| k == qual), "{tam}");
        }
        assert_eq!(tamanhos(0, true), [false; 3]);
        // Do mais largo para o mais estreito. Uma data estragada, antes de todas, não esconde o arquivo de quem não filtrou por data.
        let quando = |modif| [Quando::Sempre, Quando::Ano, Quando::Mes, Quando::Semana, Quando::Hoje].map(|quando| Filtros { quando, ..Default::default() }.aceita(&item("a", false, 1, modif), &r));
        let atras = |dias| r.agora - dias * DIA;
        for (modif, quantos) in [(atras(-1), 5), (r.hoje, 5), (r.hoje - 1, 4), (atras(7), 4), (atras(7) - 1, 3), (atras(31), 3), (atras(31) - 1, 2), (atras(366), 2), (atras(366) - 1, 1), (0, 1), (-1, 1)] {
            assert_eq!(quando(modif), [0, 1, 2, 3, 4].map(|k| k < quantos), "{modif}");
        }
        let tipos = [Tipos::Todos, Tipos::Pastas, Tipos::Documentos, Tipos::Imagens, Tipos::Musicas, Tipos::Videos, Tipos::Compactados];
        for (nome, pasta, qual) in [
            ("a", true, 1),
            ("fotos.zip", true, 1),
            ("a.pdf", false, 2),
            ("a.docx", false, 2),
            ("a.xlsx", false, 2),
            ("a.pptx", false, 2),
            ("a.JPG", false, 3),
            ("a.mp3", false, 4),
            ("a.mkv", false, 5),
            ("a.zip", false, 6),
            ("a.iso", false, 6),
            ("a.exe", false, 0),
            ("sem ponto", false, 0),
        ] {
            let aceitos = tipos.map(|tipo| Filtros { tipo, ..Default::default() }.aceita(&item(nome, pasta, 1, 1), &r));
            assert_eq!(aceitos, [0, 1, 2, 3, 4, 5, 6].map(|k| k == 0 || k == qual), "{nome}");
        }
    }
    #[test]
    fn procura_nas_pastas_do_onedrive() {
        let m = crate::operacoes::provas::com_onedrive("busca onedrive");
        let (tx, rx) = channel();
        let c = Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador() };
        buscar("*.txt".into(), vec![m.join("raiz")], Filtros::default(), false, 3, c, Parar::default());
        let mut n: Vec<String> = vec![];
        while let Novidade::Itens(_, v) = rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            n.extend(v.into_iter().map(|i| i.nome));
        }
        n.sort();
        assert_eq!(n, ["contrato.txt", "nota.txt", "solto.txt"]);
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
