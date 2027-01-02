//! Lugares do explorador: o que foi digitado vira um lugar, e cada lugar sabe seu nome, sua trilha e o que fica acima.
//! `unsafe` aqui: perguntas ao shell e aos discos; todo texto devolvido pelo Windows é copiado e liberado na hora.
use super::itens::*;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{Com::*, Environment::ExpandEnvironmentStringsW, Ioctl::*, IO::DeviceIoControl},
        UI::Shell::{Common::ITEMIDLIST, PropertiesSystem::*, *},
    },
};
use winshell::ui::{self, ic, Cor, AZUL, CORAL, LARANJA, VERDE, VIOLETA};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Local {
    Inicio,
    Computador,
    Lixeira,
    Rede,
    Pasta(PathBuf),
    /// Lugar que só o shell conhece: celular, servidor da rede, pesquisa salva.
    Casca {
        nome: String,
        endereco: String,
    },
}

/// Uma pasta conhecida do Windows, no caminho em que ela está de verdade.
#[derive(Debug)]
pub struct Conhecida {
    /// Em inglês, igual em qualquer idioma.
    pub chave: &'static str,
    pub nome: &'static str,
    pub icone: &'static str,
    pub cor: Cor,
    pub escura: Cor,
    pub caminho: PathBuf,
}
const MODELOS: [(&str, &GUID, &str, Cor, u32); 6] = [
    (marca!("Desktop"), &FOLDERID_Desktop, "M3 5h18v14H3zM3 15h18", ui::BRANCO, 0xb4b4c0),
    (marca!("Documents"), &FOLDERID_Documents, ic::DOCUMENTO, AZUL, 0x2b62c4),
    ("Downloads", &FOLDERID_Downloads, ic::BAIXAR, VERDE, 0x17a56c),
    (marca!("Pictures"), &FOLDERID_Pictures, ic::IMAGEM, VIOLETA, 0x7646d6),
    (marca!("Music"), &FOLDERID_Music, ic::MUSICA, CORAL, 0xcc3338),
    (marca!("Videos"), &FOLDERID_Videos, ic::VIDEO, LARANJA, 0xcc6405),
];

/// Só em compilações de teste: uma pasta de amostra no lugar das pastas do dono, para as fotos não mostrarem nada pessoal. Os testes
/// automáticos têm a deles, que só existe enquanto uma janela de mentira está aberta.
pub fn amostra() -> Option<&'static Path> {
    static A: OnceLock<Option<PathBuf>> = OnceLock::new();
    A.get_or_init(|| {
        if cfg!(test) {
            return Some(std::env::temp_dir().join(format!("winshell-arquivos-{}", std::process::id())).join("Ana"));
        }
        if cfg!(debug_assertions) { std::env::var_os("WINSHELL_AMOSTRA").map(PathBuf::from) } else { None }
    })
    .as_deref()
}
/// Pastas conhecidas que existem, na ordem da lateral. Uma só consulta por execução.
pub fn conhecidas() -> &'static [Conhecida] {
    static C: OnceLock<Vec<Conhecida>> = OnceLock::new();
    C.get_or_init(|| {
        MODELOS
            .iter()
            .filter_map(|(nome, g, icone, cor, escura)| {
                let caminho = match amostra() {
                    Some(a) => Some(a.join(t!(*nome))).filter(|p| cfg!(test) || p.is_dir()),
                    None => pasta_conhecida(g),
                }?;
                Some(Conhecida { chave: nome, nome: t!(*nome), icone, cor: *cor, escura: Cor::hex(*escura), caminho })
            })
            .collect()
    })
}
/// A sua pasta de usuário: onde o explorador abre.
pub fn casa() -> Local {
    static C: OnceLock<PathBuf> = OnceLock::new();
    let c = C.get_or_init(|| amostra().map(Path::to_path_buf).or_else(|| pasta_conhecida(&FOLDERID_Profile)).unwrap_or_else(|| PathBuf::from(r"C:\")));
    Local::Pasta(c.clone())
}
pub fn conhecida(p: &Path) -> Option<&'static Conhecida> {
    conhecidas().iter().find(|c| mesmo(&c.caminho, p))
}
/// Sem diferença de maiúsculas, de barra no fim nem do lado da barra.
pub fn igualado(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}
pub fn mesmo(a: &Path, b: &Path) -> bool {
    a == b || igualado(a) == igualado(b)
}
/// `b` está dentro de `a`, ou é a própria.
pub fn dentro(a: &Path, b: &Path) -> bool {
    format!("{}\\", igualado(b)).starts_with(&format!("{}\\", igualado(a)))
}

/// Copia e libera um texto que o Windows reservou.
pub fn tomar(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let s = String::from_utf16_lossy(p.as_wide());
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
pub fn pasta_conhecida(g: &GUID) -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(g, KF_FLAG_DEFAULT, None).ok() }.map(tomar).filter(|s| !s.is_empty()).map(PathBuf::from)
}
pub fn nome_shell(i: &IShellItem, f: SIGDN) -> Option<String> {
    unsafe { i.GetDisplayName(f).ok() }.map(tomar).filter(|s| !s.is_empty())
}

/// Identificador do shell, liberado sozinho.
pub struct Pidl(pub *mut ITEMIDLIST);
impl Pidl {
    pub fn de_item(i: &IShellItem) -> Result<Pidl> {
        unsafe { SHGetIDListFromObject(i).map(Pidl) }
    }
    /// Em bytes, para guardar e passar a outra linha de execução.
    pub fn bytes(&self) -> Box<[u8]> {
        unsafe {
            let n = ILGetSize(Some(self.0)) as usize;
            std::slice::from_raw_parts(self.0 as *const u8, n).into()
        }
    }
}
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe {
            CoTaskMemFree(Some(self.0 as _));
        }
    }
}
/// O objeto do shell para um item: pelo identificador guardado, se houver, ou pelo endereço.
pub fn item_shell(caminho: &str, pidl: Option<&[u8]>) -> Result<IShellItem> {
    unsafe {
        // SAFETY: os bytes vieram de `Pidl::bytes`, então terminam como o shell espera; a cópia garante o alinhamento.
        if let Some(b) = pidl {
            let mut v = vec![0u64; b.len() / 8 + 2];
            std::ptr::copy_nonoverlapping(b.as_ptr(), v.as_mut_ptr() as *mut u8, b.len());
            return SHCreateItemFromIDList(v.as_ptr() as *const ITEMIDLIST);
        }
        SHCreateItemFromParsingName(&HSTRING::from(caminho), None)
    }
}

impl Local {
    pub fn pasta(&self) -> Option<&Path> {
        match self {
            Local::Pasta(p) => Some(p),
            _ => None,
        }
    }
    /// Texto que leva de volta a este lugar. Também identifica a pasta nas preferências.
    pub fn endereco(&self) -> String {
        match self {
            Local::Inicio => t!("Home").into(),
            Local::Computador => t!("This PC").into(),
            Local::Lixeira => t!("Recycle Bin").into(),
            Local::Rede => t!("Network").into(),
            Local::Pasta(p) => p.to_string_lossy().into_owned(),
            Local::Casca { endereco, .. } => endereco.clone(),
        }
    }
    /// Com que nome as escolhas deste lugar são guardadas: o mesmo em qualquer idioma.
    pub fn chave(&self) -> String {
        match self {
            Local::Inicio => "início".into(),
            Local::Computador => "este computador".into(),
            Local::Lixeira => "lixeira".into(),
            Local::Rede => "rede".into(),
            Local::Pasta(p) => igualado(p),
            Local::Casca { endereco, .. } => endereco.to_lowercase(),
        }
    }
    pub fn nome(&self) -> String {
        match self {
            Local::Pasta(p) => {
                if let Some(c) = conhecida(p) {
                    return c.nome.into();
                }
                match p.file_name() {
                    Some(n) => n.to_string_lossy().into_owned(),
                    None => p.to_string_lossy().trim_end_matches('\\').to_string(),
                }
            }
            Local::Casca { nome, .. } => nome.clone(),
            o => o.endereco(),
        }
    }
    /// Do começo até aqui, cada parte com o lugar a que ela leva.
    pub fn trilha(&self) -> Vec<(String, Local)> {
        let mut v = match self {
            Local::Inicio => vec![],
            Local::Pasta(p) => {
                let base = conhecidas().iter().filter(|c| dentro(&c.caminho, p)).max_by_key(|c| c.caminho.as_os_str().len());
                let mut v = vec![];
                let casa = casa();
                let em_casa = casa.pasta().filter(|c| base.is_none() && dentro(c, p) && !mesmo(c, p));
                let topo = base.map(|c| c.caminho.as_path()).or(em_casa);
                let mut a = p.parent();
                while let Some(x) = a {
                    if topo.is_some_and(|t| mesmo(t, p) || !dentro(t, x)) {
                        break;
                    }
                    v.push((Local::Pasta(x.into()).nome(), Local::Pasta(x.into())));
                    a = x.parent();
                }
                if base.is_some() {
                    v.push((casa.nome(), casa.clone()));
                } else if em_casa.is_some() {
                    // O próprio laço já chegou à sua pasta.
                } else if p.to_string_lossy().starts_with(r"\\") {
                    let s = p.to_string_lossy();
                    let casa = s.trim_start_matches('\\').split('\\').next().unwrap_or_default().to_string();
                    // `\\casa\fotos` é a raiz para o Windows; o servidor vira uma parte própria.
                    if let Some((n, _)) = v.last_mut() {
                        if let Some(f) = n.rsplit('\\').next() {
                            *n = f.to_string();
                        }
                    }
                    v.push((casa.clone(), Local::Casca { nome: casa.clone(), endereco: format!(r"\\{casa}") }));
                    v.push((t!("Network").into(), Local::Rede));
                } else {
                    v.push((t!("This PC").into(), Local::Computador));
                }
                v.reverse();
                v
            }
            Local::Casca { endereco, .. } if endereco.starts_with(r"\\") => vec![(t!("Network").into(), Local::Rede)],
            Local::Casca { .. } => vec![(t!("This PC").into(), Local::Computador)],
            _ => vec![(casa().nome(), casa())],
        };
        let mut n = self.nome();
        if let Local::Pasta(p) = self {
            if p.parent().is_none() && n.starts_with(r"\\") {
                n = n.rsplit('\\').next().unwrap_or_default().into();
            }
        }
        v.push((n, self.clone()));
        v
    }
    pub fn acima(&self) -> Option<Local> {
        let mut t = self.trilha();
        t.pop();
        t.pop().map(|x| x.1)
    }
}

/// Aspas de sobra, `%USERPROFILE%` e `/select,` como o Explorer aceita. O segundo valor é o nome a selecionar na pasta.
pub fn pedido(s: &str) -> (String, Option<String>) {
    let limpo = |s: &str| {
        let s = s.trim().trim_matches('"').trim().to_string();
        if !s.contains('%') {
            return s;
        }
        let mut b = vec![0u16; 32768];
        let n = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(&s), Some(&mut b)) } as usize;
        if n > 1 {
            String::from_utf16_lossy(&b[..n - 1])
        } else {
            s
        }
    };
    let t = s.trim();
    if t.len() >= 8 && t.as_bytes()[..8].eq_ignore_ascii_case(b"/select,") {
        let a = limpo(&t[8..]);
        let a = Path::new(&a);
        if let Some(p) = a.parent() {
            return (p.to_string_lossy().into_owned(), a.file_name().map(|n| n.to_string_lossy().into_owned()));
        }
        // A raiz de um disco não está em pasta nenhuma: mostra o que há nela.
        return (a.to_string_lossy().into_owned(), None);
    }
    let mut d = limpo(t);
    if d.len() == 2 && d.ends_with(':') {
        d.push('\\');
    }
    (d, None)
}
#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    Ir(Local, Option<String>),
    Abrir(String),
    Falha(String),
}
/// O que fazer com um endereço digitado. Pode demorar (rede, disco dormindo): chame fora da linha da janela.
pub fn resolver(texto: &str, atual: &Local) -> Destino {
    let (d, sel) = pedido(texto);
    if d.is_empty() {
        return Destino::Ir(casa(), None);
    }
    let b = d.to_lowercase();
    match b.as_str() {
        "início" | "inicio" | "home" | "shell:home" | "::{f874310e-b6b7-47dc-bc84-b9e6b38f5903}" => return Destino::Ir(casa(), None),
        "este computador" | "this pc" | "shell:mycomputerfolder" | "::{20d04fe0-3aea-1069-a2d8-08002b30309d}" => return Destino::Ir(Local::Computador, None),
        "lixeira" | "recycle bin" | "shell:recyclebinfolder" | "::{645ff040-5081-101b-9f08-00aa002f954e}" => return Destino::Ir(Local::Lixeira, None),
        "rede" | "network" | "shell:networkplacesfolder" | "::{f02c1a0d-be21-4350-88b0-7367fc96ef3c}" => return Destino::Ir(Local::Rede, None),
        _ => {}
    }
    if b.starts_with("http://") || b.starts_with("https://") {
        return Destino::Abrir(d);
    }
    let shell = b.starts_with("shell:") || b.starts_with("::{") || b.starts_with("search-ms:");
    if !shell {
        // Só o nome do servidor: a lista de pastas dele vem do shell.
        if let Some(r) = d.strip_prefix(r"\\") {
            let r = r.trim_end_matches('\\');
            if !r.is_empty() && !r.contains('\\') && !r.starts_with(['?', '.']) {
                return Destino::Ir(Local::Casca { nome: r.into(), endereco: format!(r"\\{r}") }, None);
            }
        }
        let mut p = PathBuf::from(d.replace('/', "\\"));
        if !p.has_root() || (p.is_relative() && !d.starts_with(r"\\")) {
            // Fora de uma pasta, conta da casa. Ao abrir o programa (Início), conta de onde o chamaram, como em qualquer comando.
            let casa = casa();
            if let Some(a) = atual.pasta().or_else(|| casa.pasta().filter(|_| *atual != Local::Inicio)) {
                p = a.join(p);
            }
        }
        // Sem a barra do fim: com ela, a mesma pasta seria outra para as abas e para as escolhas guardadas.
        let p = std::path::absolute(&p).unwrap_or(p).components().collect::<PathBuf>();
        return match std::fs::metadata(longo(&p)) {
            Ok(m) if m.is_dir() => Destino::Ir(Local::Pasta(p), sel),
            Ok(_) => Destino::Abrir(p.to_string_lossy().into_owned()),
            // Sem permissão ou disco fora: a própria pasta explica, com o que dá para fazer.
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Destino::Ir(Local::Pasta(p), sel),
            Err(_) if p.is_absolute() => Destino::Ir(Local::Pasta(p), None),
            Err(_) => Destino::Falha(tf!("Couldn't find {texto}", texto)),
        };
    }
    match item_shell(&d, None) {
        Ok(i) => {
            if let Some(p) = nome_shell(&i, SIGDN_FILESYSPATH) {
                return if Path::new(&p).is_dir() { Destino::Ir(Local::Pasta(p.into()), sel) } else { Destino::Abrir(p) };
            }
            let e = nome_shell(&i, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or(d);
            Destino::Ir(Local::Casca { nome: nome_shell(&i, SIGDN_NORMALDISPLAY).unwrap_or_else(|| e.clone()), endereco: e }, None)
        }
        Err(_) => Destino::Falha(tf!("Couldn't find {texto}", texto)),
    }
}
/// Há algo com este nome, mesmo que seja um atalho de pasta que não leva mais a lugar nenhum.
pub fn ha(p: &Path) -> bool {
    std::fs::symlink_metadata(longo(p)).is_ok()
}
/// Primeiro nome livre, como o Explorer: "Nova pasta", "Nova pasta (2)"... A extensão fica no fim.
pub fn nome_livre(onde: &Path, nome: &str, pasta: bool) -> String {
    numerar(nome, pasta, |n| ha(&onde.join(n)))
}
pub fn numerar(nome: &str, pasta: bool, ocupado: impl Fn(&str) -> bool) -> String {
    let c = if pasta { nome.len() } else { tamanho_base(nome) };
    (1u32..)
        .map(|n| if n == 1 { nome.to_string() } else { format!("{} ({n}){}", &nome[..c], &nome[c..]) })
        .find(|n| !ocupado(n))
        .unwrap_or_else(|| nome.into())
}
/// O que o Windows não aceita em um nome, dito de um jeito que ajuda.
pub fn nome_invalido(n: &str) -> Option<&'static str> {
    let t = n.trim();
    if t.is_empty() {
        return Some(t!("Type a name."));
    }
    if n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Some(t!("A name can't contain \\ / : * ? \" < > |"));
    }
    if t.ends_with('.') || t == ".." {
        return Some(t!("A name can't end with a period."));
    }
    let b = t.split('.').next().unwrap_or_default().trim().to_uppercase();
    if ["CON", "PRN", "AUX", "NUL"].contains(&b.as_str())
        || (b.len() == 4 && (b.starts_with("COM") || b.starts_with("LPT")) && b.ends_with(|c: char| ('1'..='9').contains(&c)))
    {
        return Some(t!("That name is reserved by Windows."));
    }
    (n.encode_utf16().count() > 255).then_some(t!("The name is over 255 characters."))
}

// Discos -----------------------------------------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDisco {
    Fixo,
    Pendrive,
    Rede,
    Optico,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Disco {
    /// `C:\`
    pub raiz: String,
    pub nome: String,
    pub tipo: TipoDisco,
    /// Dá para ejetar.
    pub solto: bool,
    pub total: u64,
    pub livre: u64,
}
impl Disco {
    /// "Dados (D:)". Há quem ponha a letra no próprio nome do disco: ela não se repete.
    pub fn titulo(&self) -> String {
        let letra = format!("({})", self.raiz.trim_end_matches('\\'));
        if self.nome.contains(&letra) { self.nome.clone() } else { format!("{} {letra}", self.nome) }
    }
    pub fn icone(&self) -> &'static str {
        match self.tipo {
            TipoDisco::Pendrive => ic::CHAVE_USB,
            TipoDisco::Rede => ic::REDE,
            _ if self.solto => ic::CHAVE_USB,
            _ => ic::DISCO,
        }
    }
    pub fn cheio(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            1.0 - self.livre as f32 / self.total as f32
        }
    }
}

/// Os discos ligados agora. Um disco de rede parado pode segurar a resposta: chame fora da linha da janela.
pub fn discos() -> Vec<Disco> {
    unsafe {
        if let Some(a) = amostra() {
            let l = std::fs::read_to_string(a.join("discos.txt")).unwrap_or_default();
            return l
                .lines()
                .filter_map(|l| {
                    let c: Vec<&str> = l.split('|').collect();
                    Some(Disco {
                        raiz: c.first()?.to_string(),
                        nome: c.get(1)?.to_string(),
                        tipo: match *c.get(2)? {
                            "pendrive" => TipoDisco::Pendrive,
                            "rede" => TipoDisco::Rede,
                            _ => TipoDisco::Fixo,
                        },
                        solto: c[2] == "pendrive",
                        total: c.get(3)?.parse().ok()?,
                        livre: c.get(4)?.parse().ok()?,
                    })
                })
                .collect();
        }
        let m = GetLogicalDrives();
        let mut v = vec![];
        for i in 0..26u8 {
            if m >> i & 1 == 0 {
                continue;
            }
            let letra = (b'A' + i) as char;
            let raiz = format!("{letra}:\\");
            let h = HSTRING::from(&raiz);
            let tipo = match GetDriveTypeW(&h) {
                2 => TipoDisco::Pendrive,
                3 | 6 => TipoDisco::Fixo,
                4 => TipoDisco::Rede,
                5 => TipoDisco::Optico,
                _ => continue,
            };
            let mut b = [0u16; 261];
            let pronto = GetVolumeInformationW(&h, Some(&mut b), None, None, None, None).is_ok();
            let rotulo = String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[]));
            // Leitor de cartão ou de DVD vazio não ajuda ninguém na lateral.
            if !pronto && matches!(tipo, TipoDisco::Pendrive | TipoDisco::Optico) {
                continue;
            }
            let (mut livre, mut total) = (0, 0);
            if pronto {
                let _ = GetDiskFreeSpaceExW(&h, Some(&mut livre), Some(&mut total), None);
            }
            let nome = if !rotulo.trim().is_empty() {
                rotulo
            } else {
                match tipo {
                    TipoDisco::Fixo => t!("Local disk"),
                    TipoDisco::Pendrive => t!("USB drive"),
                    TipoDisco::Rede => t!("Network drive"),
                    TipoDisco::Optico => t!("Optical drive"),
                }
                .into()
            };
            v.push(Disco {
                nome: format!("{nome} ({letra}:)"),
                solto: tipo == TipoDisco::Pendrive || (tipo == TipoDisco::Fixo && por_usb(letra)),
                raiz,
                tipo,
                total,
                livre,
            });
        }
        v
    }
}
/// HD externo aparece como disco fixo; o tipo de ligação diz que dá para tirar.
unsafe fn por_usb(letra: char) -> bool {
    let Ok(h) =
        CreateFileW(&HSTRING::from(format!(r"\\.\{letra}:")), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)
    else {
        return false;
    };
    let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, ..Default::default() };
    let mut b = [0u32; 256];
    let mut n = 0;
    let r = DeviceIoControl(
        h,
        IOCTL_STORAGE_QUERY_PROPERTY,
        Some(&q as *const _ as _),
        size_of_val(&q) as u32,
        Some(b.as_mut_ptr() as _),
        size_of_val(&b) as u32,
        Some(&mut n),
        None,
    );
    let _ = CloseHandle(h);
    // SAFETY: a resposta coube no espaço, que tem alinhamento de sobra para o descritor.
    r.is_ok() && n as usize >= size_of::<STORAGE_DEVICE_DESCRIPTOR>() && (*(b.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR)).BusType.0 == 7
}

/// Pastas que você já tinha fixado no Explorer do Windows, para começar com elas.
pub fn fixadas_do_windows() -> Vec<PathBuf> {
    unsafe {
        if amostra().is_some() {
            return vec![];
        }
        let Ok(e) =
            item_shell("shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}", None).and_then(|i| i.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems))
        else {
            return vec![];
        };
        let mut chave = PROPERTYKEY::default();
        if PSGetPropertyKeyFromName(w!("System.Home.IsPinned"), &mut chave).is_err() {
            return vec![];
        }
        let mut v = vec![];
        while v.len() < 20 {
            let mut i = [None];
            let mut n = 0;
            if e.Next(&mut i, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = i[0].take() else { break };
            if !i.cast::<IShellItem2>().and_then(|i| i.GetBool(&chave)).is_ok_and(|b| b.as_bool()) {
                continue;
            }
            if let Some(p) = nome_shell(&i, SIGDN_FILESYSPATH).map(PathBuf::from) {
                if conhecida(&p).is_none() {
                    v.push(p);
                }
            }
        }
        v
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn enderecos() {
        assert_eq!(pedido("C:\"").0, r"C:\");
        assert_eq!(pedido("d:").0, r"d:\");
        assert_eq!(pedido(r#" "C:\a b" "#), (r"C:\a b".into(), None));
        assert_eq!(pedido(r#"/Select,"C:\a\b.txt""#), (r"C:\a".into(), Some("b.txt".into())));
        assert_eq!(pedido(r"/select,c:\a b\é c\"), (r"c:\a b".into(), Some("é c".into())));
        assert_eq!(pedido(r"/select,C:\a\..").1, None);
        assert_eq!(pedido(r#"/select,"C:\""#), (r"C:\".into(), None));
        assert_eq!(pedido(r"%SystemDrive%\x").0, r"C:\x");
        assert_eq!(pedido("ação").0, "ação");
    }
    #[test]
    fn para_onde_vai() {
        let i = Local::Inicio;
        assert_eq!(resolver("", &i), Destino::Ir(casa(), None));
        assert_eq!(resolver("shell:MyComputerFolder", &i), Destino::Ir(Local::Computador, None));
        assert_eq!(resolver("LIXEIRA", &i), Destino::Ir(Local::Lixeira, None));
        assert_eq!(resolver(r"C:\Windows", &i), Destino::Ir(Local::Pasta(r"C:\Windows".into()), None));
        assert_eq!(resolver("System32", &Local::Pasta(r"C:\Windows".into())), Destino::Ir(Local::Pasta(r"C:\Windows\System32".into()), None));
        assert_eq!(resolver(r"C:/Windows/../Windows/win.ini", &i), Destino::Abrir(r"C:\Windows\win.ini".into()));
        assert_eq!(resolver(r"/select,C:\Windows\win.ini", &i), Destino::Ir(Local::Pasta(r"C:\Windows".into()), Some("win.ini".into())));
        // Uma barra a mais não faz outra pasta; a da raiz do disco é dela.
        assert_eq!(resolver(r"c:\Windows\", &i), Destino::Ir(Local::Pasta(r"c:\Windows".into()), None));
        assert_eq!(resolver(r"C:\", &i), Destino::Ir(Local::Pasta(r"C:\".into()), None));
        assert_eq!(Local::Pasta(r"C:\Users\".into()).chave(), Local::Pasta(r"c:/users".into()).chave());
        // Fora de uma pasta não há de onde contar: vale a casa, e não a pasta de onde o programa foi aberto.
        let Local::Pasta(casa) = casa() else { panic!() };
        for l in [Local::Computador, Local::Lixeira, Local::Rede] {
            assert_eq!(resolver("nao existe 123", &l), Destino::Ir(Local::Pasta(casa.join("nao existe 123")), None));
        }
        assert_eq!(resolver(r"\\casa\", &i), Destino::Ir(Local::Casca { nome: "casa".into(), endereco: r"\\casa".into() }, None));
        assert_eq!(resolver(r"C:\nao existe 123", &i), Destino::Ir(Local::Pasta(r"C:\nao existe 123".into()), None));
    }
    #[test]
    fn trilhas() {
        let n = |l: &Local| l.trilha().into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(n(&Local::Pasta(r"C:\Windows\System32".into())), ["Este computador", "C:", "Windows", "System32"]);
        assert_eq!(n(&Local::Pasta(r"\\casa\fotos\2026".into())), ["Rede", "casa", "fotos", "2026"]);
        assert_eq!(n(&Local::Pasta(r"\\casa\fotos".into())), ["Rede", "casa", "fotos"]);
        assert_eq!(n(&Local::Inicio), ["Início"]);
        assert_eq!(Local::Inicio.acima(), None);
        assert_eq!(Local::Pasta(r"C:\".into()).acima(), Some(Local::Computador));
        assert_eq!(Local::Pasta(r"C:\Windows".into()).acima(), Some(Local::Pasta(r"C:\".into())));
        if let Some(c) = conhecidas().iter().find(|c| c.nome == "Documentos") {
            assert_eq!(n(&Local::Pasta(c.caminho.join("a").join("b"))), [casa().nome().as_str(), "Documentos", "a", "b"]);
            assert_eq!(Local::Pasta(c.caminho.clone()).acima(), Some(casa()));
            let x = casa().pasta().unwrap().join("x").join("y");
            assert_eq!(n(&Local::Pasta(x)), [casa().nome().as_str(), "x", "y"]);
            assert!(casa().trilha().len() > 2);
        }
    }
    #[test]
    fn nomes() {
        let d = std::env::temp_dir().join(format!("winshell-nl-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Nova pasta")).unwrap();
        std::fs::write(d.join("a.tar.gz"), "x").unwrap();
        assert_eq!(nome_livre(&d, "Nova pasta", true), "Nova pasta (2)");
        assert_eq!(nome_livre(&d, "a.tar.gz", false), "a (2).tar.gz");
        assert_eq!(nome_livre(&d, "b.txt", false), "b.txt");
        std::fs::remove_dir_all(d).unwrap();
        for n in ["", "a/b", "a:b", "fim.", "CON", "nul.txt", "com1", "  "] {
            assert!(nome_invalido(n).is_some(), "{n}");
        }
        for n in ["a", ".gitignore", "ação 2.txt", "console", "com10"] {
            assert!(nome_invalido(n).is_none(), "{n}");
        }
        assert!(nome_invalido(&"a".repeat(256)).is_some());
    }
    #[test]
    fn dentro_de() {
        assert!(dentro(Path::new(r"C:\a"), Path::new(r"c:\A\b")));
        assert!(!dentro(Path::new(r"C:\a"), Path::new(r"C:\ab")));
        assert!(dentro(Path::new(r"C:\"), Path::new(r"C:\x")));
    }

    /// O endereço que se vê, copiado e digitado de volta, leva ao mesmo lugar; e os nomes valem nos dois idiomas.
    #[test]
    fn ida_e_volta() {
        for l in [Local::Computador, Local::Lixeira, Local::Rede, Local::Pasta(r"C:\Windows".into()), Local::Pasta(r"C:\".into()), casa()] {
            assert_eq!(resolver(&l.endereco(), &Local::Inicio), Destino::Ir(l.clone(), None));
            assert_eq!(resolver(&format!("  \"{}\" ", l.endereco()), &Local::Lixeira), Destino::Ir(l, None));
        }
        let servidor = Local::Casca { nome: "casa".into(), endereco: r"\\casa".into() };
        assert_eq!(resolver(&servidor.endereco(), &Local::Inicio), Destino::Ir(servidor, None));
        for (a, b) in [("Início", "Home"), ("Este computador", "This PC"), ("Lixeira", "Recycle Bin"), ("Rede", "Network")] {
            assert_eq!(resolver(a, &Local::Inicio), resolver(b, &Local::Inicio), "{a}");
            assert!(matches!(resolver(a, &Local::Inicio), Destino::Ir(_, None)));
        }
    }
    #[test]
    fn nomes_no_limite() {
        // O Windows conta 255 unidades, e um emoji vale duas.
        for (n, serve) in [("a".repeat(255), true), ("🎵".repeat(127), true), ("🎵".repeat(127) + "a", true), ("🎵".repeat(128), false), ("ç".repeat(255), true)] {
            assert_eq!(nome_invalido(&n).is_none(), serve, "{} unidades", n.encode_utf16().count());
        }
        for n in ["NUL", "nul .txt", "Com9.a.b", "LPT1", "a.", "..", ".", "a\"b", "a|b", "\t"] {
            assert!(nome_invalido(n).is_some(), "{n}");
        }
        for n in ["com", "com0", "nula", "🎵", ".a", "a b", "lpt", "aux1"] {
            assert!(nome_invalido(n).is_none(), "{n}");
        }
    }
}
