//! Lê o que há em cada lugar e manda aos pedaços: a pasta aparece logo, mesmo grande ou na rede.
//! `unsafe` aqui: busca de arquivos e enumeração do shell. Cada busca aberta é fechada no fim, e os textos são copiados.
use super::{enderecos::*, fundo::*, itens::*};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Storage::{EnhancedStorage::*, FileSystem::*},
        System::{Com::*, SystemServices::*},
        UI::Shell::{PropertiesSystem::PSGetPropertyKeyFromName, *},
    },
};

/// Junta itens e manda em lotes: o primeiro bem cedo, os outros mais espaçados.
struct Lote<'a> {
    carga: u32,
    canal: &'a Canal,
    v: Vec<Item>,
    desde: Instant,
    primeiro: bool,
}
impl Lote<'_> {
    fn por(&mut self, i: Item) -> bool {
        self.v.push(i);
        let espera = if self.primeiro { 60 } else { 350 };
        if self.v.len() % 64 == 0 && self.desde.elapsed() > Duration::from_millis(espera) {
            return self.mandar();
        }
        true
    }
    fn mandar(&mut self) -> bool {
        self.primeiro = false;
        self.desde = Instant::now();
        self.v.is_empty() || self.canal.mandar(Novidade::Itens(self.carga, std::mem::take(&mut self.v)))
    }
}
pub fn carregar(local: Local, carga: u32, canal: Canal, parar: Parar) {
    trabalhar("listar", move || {
        let mut l = Lote { carga, canal: &canal, v: vec![], desde: Instant::now(), primeiro: true };
        let r = percorrer(&local, &parar, &mut |i| l.por(i));
        if parar.parou() {
            return;
        }
        l.mandar();
        canal.mandar(Novidade::Fim(carga, r.err()));
    });
}
/// Lista de novo, inteira, para comparar com o que está na tela.
pub fn recarregar(local: Local, carga: u32, canal: Canal, parar: Parar) {
    trabalhar("atualizar", move || {
        let mut v = vec![];
        let r = percorrer(&local, &parar, &mut |i| {
            v.push(i);
            true
        });
        if !parar.parou() {
            canal.mandar(Novidade::Tudo(carga, r.map(|_| v)));
        }
    });
}
fn percorrer(local: &Local, parar: &Parar, f: &mut dyn FnMut(Item) -> bool) -> std::result::Result<(), Falha> {
    match local {
        Local::Pasta(p) => pasta(p, parar, f).map_err(|e| Falha::de(&e)),
        Local::Inicio => Ok(()),
        Local::Computador => {
            computador(parar, f);
            Ok(())
        }
        // A Lixeira e a rede são de quem usa o PC: nos testes, vazias.
        Local::Lixeira | Local::Rede | Local::Casca { .. } if cfg!(test) => Ok(()),
        Local::Lixeira => casca("shell:RecycleBinFolder", parar, true, f).map_err(|e| Falha::de(&e)),
        Local::Rede => casca("shell:NetworkPlacesFolder", parar, false, f).map_err(|e| Falha::de(&e)),
        Local::Casca { endereco, .. } => casca(endereco, parar, false, f).map_err(|e| Falha::de(&e)),
    }
}

fn tempo(f: FILETIME) -> i64 {
    (f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64
}
fn de_achado(d: &WIN32_FIND_DATAW) -> Option<Item> {
    let n = d.cFileName.iter().position(|c| *c == 0).unwrap_or(d.cFileName.len());
    let nome = String::from_utf16_lossy(&d.cFileName[..n]);
    if nome == "." || nome == ".." || nome.is_empty() {
        return None;
    }
    let pasta = d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let tam = if pasta { 0 } else { (d.nFileSizeHigh as u64) << 32 | d.nFileSizeLow as u64 };
    let i = Item::novo(nome, pasta, tam, tempo(d.ftLastWriteTime), tempo(d.ftCreationTime), d.dwFileAttributes);
    Some(Item { ponte: ponte(d.dwFileAttributes, d.dwReserved0), ..i })
}
/// Um nome da pasta como o disco o guarda, antes de virar `Item`.
pub struct Cru<'a> {
    pub nome: &'a [u16],
    pub atrib: u32,
    pub tam: u64,
    /// O espaço que ocupa de verdade.
    pub ocupa: u64,
    pub modif: i64,
    pub criado: i64,
    /// Ver `Item::ponte`.
    pub ponte: bool,
}
impl Cru<'_> {
    pub fn pasta(&self) -> bool {
        self.atrib & FILE_ATTRIBUTE_DIRECTORY.0 != 0
    }
    /// Ver `Item::entra`.
    pub fn entra(&self) -> bool {
        self.pasta() && !self.ponte && self.atrib & SO_NA_NUVEM == 0
    }
    pub fn item(&self, nome: String) -> Item {
        let i = Item::sem_chave(nome, self.pasta(), if self.pasta() { 0 } else { self.tam }, self.modif, self.criado, self.atrib);
        Item { ponte: self.ponte, ..i }
    }
}
/// Espaço para `cru`: 64 KB, o maior pedaço que todo disco e toda rede aceitam.
pub fn espaco() -> Vec<u64> {
    vec![0; 8192]
}
/// A lista da pasta em pedaços grandes, sem abrir nenhum arquivo. `f` devolve `false` para parar. O `bool` diz se algo já foi entregue
/// quando deu errado.
pub fn cru(p: &Path, espaco: &mut [u64], f: &mut dyn FnMut(Cru) -> bool) -> std::result::Result<(), (Error, bool)> {
    let bytes = std::mem::size_of_val(espaco);
    let topo = std::mem::offset_of!(FILE_FULL_DIR_INFO, FileName);
    let mut algo = false;
    // SAFETY: `espaco` é alinhado a 8 e o tamanho informado é o dele. Cada registro e cada nome só são lidos se couberem no
    // espaço. A pasta é fechada em todos os caminhos.
    unsafe {
        let h = Owned::new(
            CreateFileW(&largo(p), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None)
                .map_err(|e| (e, false))?,
        );
        loop {
            if let Err(e) = GetFileInformationByHandleEx(*h, FileFullDirectoryInfo, espaco.as_mut_ptr() as _, bytes as u32) {
                // A raiz de um disco vazio não tem nem o "." para achar.
                let fim = [ERROR_NO_MORE_FILES, ERROR_FILE_NOT_FOUND].iter().any(|c| e.code() == c.to_hresult());
                return if fim { Ok(()) } else { Err((e, algo)) };
            }
            let mut em = 0usize;
            while em + size_of::<FILE_FULL_DIR_INFO>() <= bytes {
                let r = (espaco.as_ptr() as *const u8).add(em) as *const FILE_FULL_DIR_INFO;
                let i = &*r;
                let n = i.FileNameLength as usize;
                if em + topo + n > bytes {
                    break;
                }
                let nome = std::slice::from_raw_parts((r as *const u8).add(topo) as *const u16, n / 2);
                if nome != [46] && nome != [46, 46] {
                    algo = true;
                    let c = Cru {
                        nome,
                        atrib: i.FileAttributes,
                        tam: i.EndOfFile.max(0) as u64,
                        ocupa: i.AllocationSize.max(0) as u64,
                        modif: i.LastWriteTime,
                        criado: i.CreationTime,
                        // Nos desvios, este campo traz o tipo deles.
                        ponte: ponte(i.FileAttributes, i.EaSize),
                    };
                    if !f(c) {
                        return Ok(());
                    }
                }
                if i.NextEntryOffset == 0 {
                    break;
                }
                em += i.NextEntryOffset as usize;
            }
        }
    }
}
/// Quantas linhas de execução dividem um trabalho pesado: nunca mais que metade do processador.
pub fn maos() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8)
}
/// As chaves de ordenação são a parte cara de ler uma pasta grande: vão para vários núcleos.
fn por_chaves(v: &mut [Item]) {
    let faz = |v: &mut [Item]| v.iter_mut().for_each(|i| i.chave = chave_natural(&i.nome));
    if v.len() < 1500 {
        return faz(v);
    }
    let cada = v.len().div_ceil(maos());
    std::thread::scope(|s| {
        for p in v.chunks_mut(cada) {
            s.spawn(move || faz(p));
        }
    });
}
/// Percorre uma pasta sem entrar nas subpastas. `f` devolve `false` para parar.
pub fn pasta(p: &Path, parar: &Parar, f: &mut dyn FnMut(Item) -> bool) -> Result<()> {
    let (mut v, mut desde, mut segue) = (vec![], Instant::now(), true);
    let mut entregar = |v: &mut Vec<Item>| {
        por_chaves(v);
        v.drain(..).all(&mut *f)
    };
    let r = cru(p, &mut espaco(), &mut |c| {
        v.push(c.item(String::from_utf16_lossy(c.nome)));
        // Num disco lento ou na rede, o que já chegou aparece logo.
        if v.len() >= 16_384 || (v.len() % 64 == 0 && desde.elapsed() > Duration::from_millis(40)) {
            segue = entregar(&mut v);
            desde = Instant::now();
        }
        segue && !parar.parou()
    });
    match r {
        // Nem todo disco sabe responder assim. O caminho antigo também dá o motivo certo quando a pasta não abre.
        Err((_, false)) => pasta_devagar(p, parar, f),
        r => {
            if segue && !parar.parou() {
                entregar(&mut v);
            }
            r.map_err(|e| e.0)
        }
    }
}
fn pasta_devagar(p: &Path, parar: &Parar, f: &mut dyn FnMut(Item) -> bool) -> Result<()> {
    let mut d = WIN32_FIND_DATAW::default();
    // SAFETY: `d` tem o tipo que FindExInfoBasic preenche e vive até o fim; a busca é fechada em todos os caminhos.
    unsafe {
        let h = match FindFirstFileExW(
            &HSTRING::from(longo(&p.join("*")).as_path()),
            FindExInfoBasic,
            &mut d as *mut _ as _,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        ) {
            Ok(h) => h,
            // A raiz de um disco vazio não tem nem o "." para achar.
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() && p.is_dir() => return Ok(()),
            Err(e) => return Err(e),
        };
        let mut r = Ok(());
        loop {
            if let Some(i) = de_achado(&d) {
                if !f(i) {
                    break;
                }
            }
            if parar.parou() {
                break;
            }
            if let Err(e) = FindNextFileW(h, &mut d) {
                if e.code() != ERROR_NO_MORE_FILES.to_hresult() {
                    r = Err(e);
                }
                break;
            }
        }
        let _ = FindClose(h);
        r
    }
}
/// Um arquivo só, para quando chega um aviso de mudança.
pub fn um(p: &Path) -> Option<Item> {
    let mut d = WIN32_FIND_DATAW::default();
    unsafe {
        let h = FindFirstFileExW(&largo(p), FindExInfoBasic, &mut d as *mut _ as _, FindExSearchNameMatch, None, FIND_FIRST_EX_FLAGS(0)).ok()?;
        let _ = FindClose(h);
    }
    de_achado(&d)
}

fn chave(nome: PCWSTR) -> PROPERTYKEY {
    let mut k = PROPERTYKEY::default();
    unsafe {
        let _ = PSGetPropertyKeyFromName(nome, &mut k);
    }
    k
}
/// Lugares que só o shell conhece: Lixeira, rede, pastas de um servidor, celulares.
fn casca(endereco: &str, parar: &Parar, lixeira: bool, f: &mut dyn FnMut(Item) -> bool) -> Result<()> {
    let pasta = item_shell(endereco, None)?;
    let (de, quando) = (chave(w!("System.Recycle.DeletedFrom")), chave(w!("System.Recycle.DateDeleted")));
    unsafe {
        let e: IEnumShellItems = pasta.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut i = [None];
            let mut n = 0;
            // Um item com problema não esconde os outros; o fim da lista vem com zero.
            if e.Next(&mut i, Some(&mut n)).is_err() || n == 0 || parar.parou() {
                return Ok(());
            }
            let Some(i) = i[0].take() else { return Ok(()) };
            let Some(mut x) = de_shell(&i) else { continue };
            if lixeira {
                let Ok(i2) = i.cast::<IShellItem2>() else { continue };
                let origem = i2.GetString(&de).map(tomar).unwrap_or_default();
                if amostra().is_some_and(|a| a.parent().is_some_and(|a| !dentro(a, Path::new(&origem)))) {
                    continue;
                }
                x.extra = Some(Box::new(Extra { de: origem, quando: i2.GetFileTime(&quando).map(tempo).unwrap_or(0), ..Default::default() }));
                // Na Lixeira o Windows guarda com outro nome; o que vale é o original.
                x.tipo = if x.pasta { Tipo::Pasta } else { Tipo::de_nome(&x.nome) };
            }
            if !f(x) {
                return Ok(());
            }
        }
    }
}
/// Um item do shell como item de lista, com o identificador guardado.
pub fn de_shell(i: &IShellItem) -> Option<Item> {
    unsafe {
        let a = i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM | SFGAO_HIDDEN | SFGAO_FILESYSTEM).unwrap_or_default();
        // Para o shell, um .zip também é pasta.
        let pasta = a.contains(SFGAO_FOLDER) && !a.contains(SFGAO_STREAM);
        let caminho = nome_shell(i, SIGDN_FILESYSPATH).or_else(|| nome_shell(i, SIGDN_DESKTOPABSOLUTEPARSING))?;
        let i2 = i.cast::<IShellItem2>().ok();
        let nome = nome_shell(i, SIGDN_PARENTRELATIVEEDITING).or_else(|| nome_shell(i, SIGDN_NORMALDISPLAY))?;
        // O nome na tela pode vir sem a extensão; a propriedade com o nome completo resolve.
        let nome = i2
            .as_ref()
            .and_then(|i| i.GetString(&chave(w!("System.FileName"))).ok())
            .map(tomar)
            .filter(|n| !n.is_empty() && a.contains(SFGAO_FILESYSTEM) && !n.starts_with('$'))
            .unwrap_or(nome);
        let dado = |k: &PROPERTYKEY| i2.as_ref().and_then(|i| i.GetFileTime(k).ok()).map(tempo).unwrap_or(0);
        let tam = if pasta { 0 } else { i2.as_ref().and_then(|i| i.GetUInt64(&PKEY_Size).ok()).unwrap_or(0) };
        let oculto = if a.contains(SFGAO_HIDDEN) { FILE_ATTRIBUTE_HIDDEN.0 } else { 0 };
        let mut x = Item::novo(nome, pasta, tam, dado(&PKEY_DateModified), dado(&PKEY_DateCreated), oculto);
        if pasta && caminho.starts_with(r"\\") && !caminho[2..].contains('\\') {
            x.tipo = Tipo::Computador;
        }
        x.pidl = Pidl::de_item(i).ok().map(|p| p.bytes());
        x.caminho = Some(caminho.into());
        Some(x)
    }
}
fn computador(parar: &Parar, f: &mut dyn FnMut(Item) -> bool) {
    for d in discos() {
        if !f(de_disco(&d)) {
            return;
        }
    }
    if amostra().is_some() {
        return;
    }
    // Celulares e câmeras aparecem no mesmo lugar, mas sem letra de disco.
    let _ = casca("shell:MyComputerFolder", parar, false, &mut |mut i| {
        let c = i.caminho.as_deref().unwrap_or_default();
        if i.pasta && !c.is_empty() && c.as_bytes().get(1) != Some(&b':') && !c.starts_with(r"\\") {
            i.tipo = Tipo::Aparelho;
            return f(i);
        }
        true
    });
}
pub fn de_disco(d: &Disco) -> Item {
    let mut i = Item::novo(d.titulo(), true, 0, 0, 0, 0);
    i.tipo = Tipo::Disco;
    i.caminho = Some(d.raiz.clone().into());
    i.extra = Some(Box::new(Extra { espaco: (d.total > 0).then_some((d.total, d.livre)), ..Default::default() }));
    i
}

/// Últimos arquivos que você abriu, pelo histórico do próprio Windows. Vazio se você desligou esse histórico.
pub fn recentes(quantos: usize) -> Vec<Item> {
    if let Some(a) = amostra() {
        let l = std::fs::read_to_string(a.join("recentes.txt")).unwrap_or_default();
        return l.lines().filter_map(|l| Item::de_caminho(&a.join(l)).ok()).take(quantos).collect();
    }
    let Some(p) = pasta_conhecida(&FOLDERID_Recent) else { return vec![] };
    let mut l: Vec<Item> = vec![];
    let _ = pasta(&p, &Parar::default(), &mut |i| {
        if i.atalho() {
            l.push(i);
        }
        true
    });
    l.sort_by_key(|i| std::cmp::Reverse(i.modif));
    let mut v: Vec<Item> = vec![];
    for a in l.into_iter().take(80) {
        let Some(alvo) = alvo_do_atalho(&p.join(&a.nome)) else { continue };
        // Um disco de rede desligado seguraria a tela inicial por vários segundos.
        if alvo.to_string_lossy().starts_with(r"\\") || v.iter().any(|x| x.caminho.as_deref().is_some_and(|c| mesmo(Path::new(c), &alvo))) {
            continue;
        }
        if let Ok(i) = Item::de_caminho(&alvo) {
            if !i.pasta && !i.oculto() {
                v.push(i);
            }
        }
        if v.len() == quantos {
            break;
        }
    }
    v
}
/// Para onde um atalho aponta, sem procurar em outro lugar se o alvo sumiu.
pub fn alvo_do_atalho(p: &Path) -> Option<PathBuf> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(p), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let n = b.iter().position(|c| *c == 0)?;
        (n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&b[..n])))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn lista_uma_pasta_com_nome_enorme() {
        let base = std::env::temp_dir().join(format!("winshell-lista-{}", std::process::id()));
        let fundo = base.join("ação".repeat(30)).join("b".repeat(200));
        std::fs::create_dir_all(longo(&fundo)).unwrap();
        std::fs::write(longo(&fundo.join("maçã.txt")), "oi").unwrap();
        std::fs::create_dir(longo(&fundo.join("vazia"))).unwrap();
        let mut v = vec![];
        let ler = |p: &Path, v: &mut Vec<Item>| {
            pasta(p, &Parar::default(), &mut |i| {
                v.push(i);
                true
            })
        };
        ler(&fundo, &mut v).unwrap();
        v.sort_by(|a, b| a.nome.cmp(&b.nome));
        assert_eq!((v[0].nome.as_str(), v[0].tam, v[0].pasta), ("maçã.txt", 2, false));
        assert!(v[1].pasta && v[0].modif > 0);
        assert_eq!(um(&fundo.join("maçã.txt")).unwrap().tam, 2);
        assert!(um(&fundo.join("nada")).is_none());
        let mut w = vec![];
        ler(&fundo.join("vazia"), &mut w).unwrap();
        assert!(w.is_empty());
        assert_eq!(Falha::de(&ler(&base.join("nao existe"), &mut w).unwrap_err()), Falha::NaoExiste);
        std::fs::remove_dir_all(longo(&base)).unwrap();
    }
    /// A lista em pedaços, a de discos que não sabem responder assim e a de um arquivo só dizem o mesmo de cada nome.
    #[test]
    fn os_tres_jeitos_de_ler_concordam() {
        use crate::operacoes::provas::{juncao, Mesa};
        let m = Mesa::nova("listar", &[("a.txt", "12345"), ("vazio", ""), ("pasta/dentro.txt", "x"), (" espaço 😀.JPG", "1"), ("só leitura.zip", "zip")]);
        std::fs::write(longo(&m.join("x.")), "ponto").unwrap();
        juncao(&m.join("elo"), &m.join("pasta"));
        let marcar = |a| ["só leitura.zip", "pasta"].map(|n| unsafe { SetFileAttributesW(&largo(&m.join(n)), a) }.unwrap());
        marcar(FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN);
        let ver = |ler: &dyn Fn(&mut dyn FnMut(Item) -> bool) -> Result<()>| {
            let mut v = vec![];
            ler(&mut |i| {
                v.push((i.nome, i.pasta, i.tam, i.modif, i.criado, i.atrib, i.ponte, i.tipo));
                true
            })
            .unwrap();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        let p = Parar::default();
        let v = ver(&|f| pasta(&m, &p, f));
        assert_eq!(v.iter().filter(|i| i.6).map(|i| i.0.as_str()).collect::<Vec<_>>(), ["elo"]);
        assert_eq!(v.len(), 7);
        assert_eq!(v, ver(&|f| pasta_devagar(&m, &p, f)));
        assert_eq!(v, ver(&|f| Ok(v.iter().for_each(|i| assert!(f(um(&m.join(&i.0)).unwrap()))))));
        // Parar no meio para mesmo, nos dois.
        for ler in [pasta, pasta_devagar] {
            let mut n = 0;
            ler(&m, &p, &mut |_| {
                n += 1;
                false
            })
            .unwrap();
            assert_eq!(n, 1);
        }
        marcar(FILE_ATTRIBUTE_NORMAL);
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    use winshell::ui::medidas::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_listar() {
        let r = arvore(1, 20_000).join(r"raiz\grupo 0\parte 0\pasta 0");
        cronometrar("Files: read a folder with 20,000 files", || {
            let mut v = vec![];
            pasta(&r, &Parar::default(), &mut |i| {
                v.push(i);
                true
            })
            .unwrap();
            assert_eq!(v.len(), 20_000);
            v.len()
        });
    }
}
