//! O que é cada arquivo: tipo, desenho, e como nome, tamanho e data aparecem.
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Globalization::*,
        Storage::FileSystem::*,
        System::{SystemInformation::GetSystemTimeAsFileTime, Time::*},
    },
};
use winshell::ui::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tipo {
    Pasta,
    Documento,
    Pdf,
    Planilha,
    Apresentacao,
    Codigo,
    Imagem,
    Musica,
    Video,
    Compactado,
    ImagemDisco,
    App,
    Fonte,
    Disco,
    Computador,
    Aparelho,
    Sistema,
    Outro,
}

const FOLHA: &str = "M5 2h10l4 4v16H5z";
impl Tipo {
    pub fn de_nome(nome: &str) -> Tipo {
        let Some((_, e)) = nome.rsplit_once('.') else { return Tipo::Outro };
        // A maior terminação daqui tem 10 letras. Sem criar um texto novo: isto roda uma vez por arquivo.
        let mut b = [0u8; 10];
        let Some(m) = b.get_mut(..e.len()) else { return Tipo::Outro };
        m.copy_from_slice(e.as_bytes());
        m.make_ascii_lowercase();
        match std::str::from_utf8(m).unwrap_or_default() {
            "txt" | "md" | "markdown" | "doc" | "docx" | "docm" | "odt" | "rtf" | "log" | "epub" | "mobi" | "tex" | "pages" | "eml" | "msg" | "one" => {
                Tipo::Documento
            }
            "pdf" | "xps" | "oxps" => Tipo::Pdf,
            "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "csv" | "tsv" | "numbers" => Tipo::Planilha,
            "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "odp" | "key" => Tipo::Apresentacao,
            "jpg" | "jpeg" | "jfif" | "png" | "gif" | "bmp" | "webp" | "heic" | "heif" | "avif" | "tif" | "tiff" | "ico" | "svg" | "dng" | "cr2" | "cr3"
            | "nef" | "arw" | "raf" | "rw2" | "orf" | "psd" | "jxl" | "jxr" => Tipo::Imagem,
            "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "oga" | "opus" | "wma" | "aiff" | "aif" | "mid" | "midi" | "ape" | "alac" => Tipo::Musica,
            "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "flv" | "3gp" | "mts" | "m2ts" | "ogv" | "vob" => Tipo::Video,
            "zip" | "7z" | "rar" | "gz" | "tgz" | "tar" | "bz2" | "xz" | "zst" | "cab" | "lz" => Tipo::Compactado,
            "iso" | "img" | "vhd" | "vhdx" | "vmdk" | "vdi" => Tipo::ImagemDisco,
            "exe" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle" | "lnk" | "url" | "appref-ms" | "com" | "scr" | "apk" => Tipo::App,
            "ttf" | "otf" | "woff" | "woff2" | "ttc" | "fon" => Tipo::Fonte,
            "rs" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java" | "kt" | "swift" | "go" | "py" | "rb" | "php" | "js" | "mjs" | "cjs" | "ts" | "tsx"
            | "jsx" | "vue" | "svelte" | "html" | "htm" | "css" | "scss" | "less" | "json" | "jsonc" | "xml" | "xaml" | "yaml" | "yml" | "toml" | "sql"
            | "sh" | "bash" | "zsh" | "fish" | "ps1" | "psm1" | "bat" | "cmd" | "lua" | "r" | "dart" | "zig" | "asm" | "s" | "glsl" | "hlsl" | "wgsl"
            | "vert" | "frag" | "gradle" | "cmake" | "ipynb" | "ex" | "exs" | "hs" | "ml" | "clj" | "scala" | "pl" | "m" | "vb" | "vbs" | "diff" | "patch" => {
                Tipo::Codigo
            }
            "dll" | "sys" | "ini" | "inf" | "cfg" | "conf" | "reg" | "drv" | "ocx" | "cpl" | "msc" | "dat" | "bin" | "lock" | "manifest" | "pdb" => {
                Tipo::Sistema
            }
            _ => Tipo::Outro,
        }
    }
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Pasta => t!("Folder"),
            Tipo::Documento => t!("Document"),
            Tipo::Pdf => "PDF",
            Tipo::Planilha => t!("Spreadsheet"),
            Tipo::Apresentacao => t!("Presentation"),
            Tipo::Codigo => t!("Code"),
            Tipo::Imagem => t!("Image"),
            Tipo::Musica => t!("Music|file"),
            Tipo::Video => t!("Video"),
            Tipo::Compactado => t!("Archive"),
            Tipo::ImagemDisco => t!("Disk image"),
            Tipo::App => t!("App"),
            Tipo::Fonte => t!("Font"),
            Tipo::Disco => t!("Disk"),
            Tipo::Computador => t!("Computer"),
            Tipo::Aparelho => t!("Device"),
            Tipo::Sistema => t!("System file"),
            Tipo::Outro => t!("File"),
        }
    }
    /// Duas formas cheias em uma caixa de 24 × 24 e a cor de cada uma.
    fn formas(self) -> (&'static str, Cor, &'static str, Cor) {
        let cinza = Cor::hex(0x8c8c9a);
        match self {
            Tipo::Pasta => ("M2 5h7l2 3h11v12H2z", Cor::hex(0xc79a00), "M2 10h20v10H2z", AMARELO),
            Tipo::Documento => (FOLHA, BRANCO, "M8 10h8v2H8zM8 14h8v2H8zM8 18h5v2H8z", AZUL),
            Tipo::Pdf => (FOLHA, BRANCO, "M3 11h13v7H3z", CORAL),
            Tipo::Planilha => ("M5 2h14v20H5z", BRANCO, "M7 5h4v4H7zM13 5h4v4h-4zM7 11h4v4H7zM13 11h4v4h-4z", VERDE),
            Tipo::Apresentacao => ("M2 4h20v14h-9v4h-2v-4H2z", BRANCO, "M5 7h7v8H5zM14 7h5v2h-5zM14 11h5v2h-5z", LARANJA),
            Tipo::Codigo => (FOLHA, BRANCO, "M11 9.500v3L9.200 14.500 11 16.500v3L6.500 14.500zM13 9.500v3l1.800 2-1.800 2v3l4.500-5z", VIOLETA),
            Tipo::Imagem => ("M2 4h20v16H2z", VIOLETA, "M4 18l6-8 4 5 3-3 4 6z", BRANCO),
            Tipo::Musica => ("M3 3h18v18H3z", CORAL, "M9 7l8-2v9h-3v-5l-3 1v7H8v-3h1z", BRANCO),
            Tipo::Video => ("M2 4h20v16H2z", AZUL, "M10 8l6 4-6 4z", BRANCO),
            Tipo::Compactado => ("M3 4h18v17H3z", LARANJA, "M11 4h2v3h-2zM11 9h2v3h-2zM10 14h4v4h-4z", TINTA),
            Tipo::ImagemDisco => ("M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20z", LARANJA, "M12 8.500a3.500 3.500 0 1 1 0 7 3.500 3.500 0 0 1 0-7z", TINTA),
            Tipo::App => ("M3 3h18v18H3z", VERDE, "M7 7h4v4H7zM13 13h4v4h-4zM13 7h4v4h-4z", TINTA),
            Tipo::Fonte => (FOLHA, BRANCO, "M11 9h2l3.500 10h-2.300l-.6-2h-3.200l-.6 2H7.500zM12 12l-1 3h2z", LARANJA),
            Tipo::Disco => ("M3 4h18v16H3z", AZUL, "M3 14h18v2H3zM16 17h2v2h-2z", TINTA),
            Tipo::Computador => ("M2 4h20v13h-9v2h3v2H8v-2h3v-2H2z", AZUL, "M4 6h16v9H4z", MARINHO),
            Tipo::Aparelho => ("M7 2h10v20H7z", VERDE, "M8.500 4.500h7v12h-7zM11 18.500h2v1.500h-2z", TINTA),
            Tipo::Sistema => {
                (FOLHA, Cor::hex(0xcdcdd8), "M12 10a4 4 0 1 1 0 8 4 4 0 0 1 0-8zM12 12.500a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3z", Cor::hex(0x55555f))
            }
            Tipo::Outro => (FOLHA, BRANCO, "M8 12h8v2H8zM8 16h5v2H8z", cinza),
        }
    }
    /// `sobre` é a cor de destaque quando o item está escolhido em uma linha cheia: a pasta amarela sumiria no amarelo.
    pub fn desenhar(self, d: &Desenho, r: Ret, sobre: Option<Cor>, tampa: f32) {
        let (a, mut ca, b, mut cb) = self.formas();
        if let Some(f) = sobre {
            if self == Tipo::Pasta {
                ca = f.tinta();
                cb = f.tinta().misturar(f, 0.3);
            }
        }
        let cb = if self == Tipo::Pasta { cb } else { cb.sobre(ca) };
        d.forma(a, (24.0, 24.0), r, ca);
        // Na pasta, a frente se inclina um pouco quando o mouse passa: ela "abre".
        if tampa > 0.001 && self == Tipo::Pasta {
            let (x, e) = (r.meio().0, r.l / 24.0);
            let (y1, y0, l, s) = (r.y + 20.0 * e, r.y + (10.0 + 1.6 * tampa) * e, 10.0 * e, 1.1 * tampa * e);
            d.poligono(&[(x - l + s, y0), (x + l + s, y0), (x + l, y1), (x - l, y1)], cb);
        } else {
            d.forma(b, (24.0, 24.0), r, cb);
        }
    }
}

/// O que só se descobre abrindo o arquivo, e chega depois.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    pub itens: Option<u32>,
    pub origem: String,
    pub dim: Option<(u32, u32)>,
    /// Em segundos.
    pub dur: Option<u32>,
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub ano: u32,
    pub faixa: u32,
    /// Pasta de origem, para itens da Lixeira e resultados de busca.
    pub de: String,
    /// Quando a foto foi tirada, ou quando o item foi para a Lixeira.
    pub quando: i64,
    /// Total e livre, para discos.
    pub espaco: Option<(u64, u64)>,
    /// Foi achado pelo conteúdo, não pelo nome.
    pub conteudo: bool,
    /// O arquivo já foi aberto para saber o resto.
    pub lido: bool,
    /// Quanto a pasta ocupa no disco.
    pub ocupa: Option<super::tamanhos::Ocupa>,
}
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub id: u32,
    pub nome: String,
    /// Endereço completo quando não é "pasta atual + nome".
    pub caminho: Option<Box<str>>,
    pub pasta: bool,
    pub tam: u64,
    /// Tempo do Windows: centenas de nanossegundos desde 1601, em UTC.
    pub modif: i64,
    pub criado: i64,
    pub atrib: u32,
    /// Atalho de pasta: entrar nele leva a outro lugar, ou em círculos.
    pub ponte: bool,
    pub tipo: Tipo,
    /// Chave de ordenação natural já pronta: "2" antes de "10", acentos no lugar certo.
    pub chave: Box<[u8]>,
    pub sel: bool,
    pub extra: Option<Box<Extra>>,
    /// Identificador do shell, para o que não tem caminho comum (Lixeira, celulares).
    pub pidl: Option<Box<[u8]>>,
}
/// Listar uma pasta que só existe na nuvem a traria para o PC.
pub const SO_NA_NUVEM: u32 = FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_OFFLINE.0;
/// Junções e atalhos de pasta levam a outro lugar. As pastas do OneDrive também têm a marca de desvio, mas são de verdade.
pub fn ponte(atrib: u32, desvio: u32) -> bool {
    atrib & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && desvio & 0x2000_0000 != 0
}
impl Default for Tipo {
    fn default() -> Self {
        Tipo::Outro
    }
}
impl Item {
    pub fn novo(nome: String, pasta: bool, tam: u64, modif: i64, criado: i64, atrib: u32) -> Item {
        let mut i = Item::sem_chave(nome, pasta, tam, modif, criado, atrib);
        i.chave = chave_natural(&i.nome);
        i
    }
    /// Quem lê uma pasta inteira faz as chaves depois, todas juntas.
    pub fn sem_chave(nome: String, pasta: bool, tam: u64, modif: i64, criado: i64, atrib: u32) -> Item {
        let tipo = if pasta { Tipo::Pasta } else { Tipo::de_nome(nome_final(&nome)) };
        Item { nome, pasta, tam, modif, criado, atrib, tipo, ..Default::default() }
    }
    pub fn de_caminho(p: &Path) -> std::io::Result<Item> {
        use std::os::windows::fs::MetadataExt;
        let m = std::fs::metadata(longo(p))?;
        let nome = p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
        let mut i = Item::novo(nome, m.is_dir(), m.len(), m.last_write_time() as i64, m.creation_time() as i64, m.file_attributes());
        i.caminho = Some(p.to_string_lossy().into());
        Ok(i)
    }
    pub fn onde(&self, pasta: &Path) -> PathBuf {
        match &self.caminho {
            Some(c) => PathBuf::from(&**c),
            None => pasta.join(&self.nome),
        }
    }
    pub fn oculto(&self) -> bool {
        self.atrib & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0
    }
    /// Só está na nuvem: abrir ou ler baixaria o arquivo.
    pub fn na_nuvem(&self) -> bool {
        self.atrib & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_OFFLINE.0) != 0
    }
    /// Ao percorrer tudo o que há aqui dentro, vale entrar nesta pasta?
    pub fn entra(&self) -> bool {
        self.pasta && !self.ponte && self.atrib & SO_NA_NUVEM == 0
    }
    pub fn atalho(&self) -> bool {
        !self.pasta && self.nome.len() > 4 && self.nome.is_char_boundary(self.nome.len() - 4) && self.nome[self.nome.len() - 4..].eq_ignore_ascii_case(".lnk")
    }
    pub fn baixando(&self) -> bool {
        !self.pasta && sem_download(&self.nome).is_some()
    }
    /// O nome como aparece. Sem `extensoes`, esconde a terminação; atalhos nunca mostram `.lnk`.
    pub fn visivel(&self, extensoes: bool) -> &str {
        if self.pasta || matches!(self.tipo, Tipo::Disco | Tipo::Computador | Tipo::Aparelho) {
            return &self.nome;
        }
        if let Some(n) = sem_download(&self.nome) {
            return n;
        }
        if !extensoes || self.atalho() {
            let n = tamanho_base(&self.nome);
            if n > 0 {
                return &self.nome[..n];
            }
        }
        &self.nome
    }
    pub fn ex(&self) -> &Extra {
        const NADA: &Extra = &Extra {
            itens: None,
            origem: String::new(),
            dim: None,
            dur: None,
            titulo: String::new(),
            artista: String::new(),
            album: String::new(),
            ano: 0,
            faixa: 0,
            de: String::new(),
            quando: 0,
            espaco: None,
            conteudo: false,
            lido: false,
            ocupa: None,
        };
        self.extra.as_deref().unwrap_or(NADA)
    }
    /// "Imagem · JPG"
    pub fn descricao(&self) -> String {
        if self.pasta {
            return self.tipo.nome().into();
        }
        if self.atalho() {
            return t!("Shortcut").into();
        }
        match nome_final(&self.nome).rsplit_once('.') {
            Some((n, e)) if !n.is_empty() && e.len() <= 6 && !e.is_empty() && self.tipo != Tipo::Pdf => format!("{} · {}", self.tipo.nome(), e.to_uppercase()),
            _ => self.tipo.nome().into(),
        }
    }
}

/// Nome sem a marca de "ainda baixando" dos navegadores.
pub fn sem_download(n: &str) -> Option<&str> {
    [".crdownload", ".part", ".partial", ".opdownload", ".download"].iter().find_map(|f| {
        let c = n.len().checked_sub(f.len())?;
        (c > 0 && n.is_char_boundary(c) && n[c..].eq_ignore_ascii_case(f)).then(|| &n[..c])
    })
}
fn nome_final(n: &str) -> &str {
    sem_download(n).unwrap_or(n)
}
/// Quantos bytes do nome vêm antes da extensão. `.gitignore` e `Leia-me` não têm extensão; `a.tar.gz` tem uma só, dupla.
pub fn tamanho_base(n: &str) -> usize {
    let Some(i) = n.rfind('.') else { return n.len() };
    if i == 0 || i + 1 == n.len() || n.len() - i > 12 || n[i..].contains(' ') {
        return n.len();
    }
    if let Some(j) = n[..i].rfind('.') {
        if j > 0 && n[j..i].eq_ignore_ascii_case(".tar") {
            return j;
        }
    }
    i
}
/// O Windows comum tira o ponto e o espaço do fim de cada nome, e `x.` vira outro arquivo, `x`.
pub fn torto(p: &Path) -> bool {
    p.to_string_lossy().split(['\\', '/']).any(|c| c.ends_with(['.', ' ']) && c != "." && c != "..")
}
/// Caminho que o Windows usa como está, mesmo com mais de 260 letras ou com um nome que ele mudaria.
pub fn longo(p: &Path) -> PathBuf {
    let s = p.as_os_str().to_string_lossy();
    if (s.len() < 240 && !torto(p)) || s.starts_with(r"\\?\") || s.starts_with(r"\\.\") {
        return p.to_path_buf();
    }
    if let Some(r) = s.strip_prefix(r"\\") {
        return PathBuf::from(format!(r"\\?\UNC\{r}"));
    }
    if s.as_bytes().get(1) == Some(&b':') {
        return PathBuf::from(format!(r"\\?\{}", s.replace('/', "\\")));
    }
    p.to_path_buf()
}
pub fn largo(p: &Path) -> HSTRING {
    HSTRING::from(longo(p).as_path())
}

/// Bytes que, comparados um a um, dão a ordem natural do idioma do Windows. Calcular uma vez por item deixa a ordenação de 50 mil nomes instantânea.
pub fn chave_natural(n: &str) -> Box<[u8]> {
    if n.is_empty() {
        return Box::default();
    }
    // Um nome de arquivo cabe aqui: só um texto maior pede memória.
    let (mut pu, mut pb) = ([0u16; 256], [0u16; 1568]);
    let (mut gu, mut gb) = (vec![], vec![]);
    let (u, b) = if n.len() <= pu.len() {
        let mut k = 0;
        for c in n.encode_utf16() {
            pu[k] = c;
            k += 1;
        }
        (&pu[..k], &mut pb[..k * 6 + 32])
    } else {
        gu.extend(n.encode_utf16());
        gb.resize(gu.len() * 6 + 32, 0);
        (&gu[..], &mut gb[..])
    };
    let m = LCMAP_SORTKEY | SORT_DIGITSASNUMBERS.0 | LINGUISTIC_IGNORECASE.0;
    // SAFETY: os dois tamanhos informados são os reais. Com LCMAP_SORTKEY o Windows conta o destino em bytes, sempre menos que o espaço reservado.
    let k = unsafe { LCMapStringEx(PCWSTR::null(), m, u, Some(b), None, None, LPARAM(0)) };
    if k > 0 {
        let k = k as usize;
        let mut r = Vec::with_capacity(k + 1);
        for v in &b[..k.div_ceil(2)] {
            r.extend_from_slice(&v.to_le_bytes());
        }
        r.truncate(k);
        return r.into();
    }
    n.to_lowercase().into_bytes().into()
}

// Tamanhos, datas e números ----------------------------------------------------------------------------------------
/// "2 KB", "5,4 MB", "840 MB", "1,2 GB".
pub fn tamanho(b: u64) -> String {
    if b < 1024 {
        return if b == 1 { "1 byte".into() } else { format!("{b} bytes") };
    }
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1023.5 && u < 5 {
        v /= 1024.0;
        u += 1;
    }
    let n = ["bytes", "KB", "MB", "GB", "TB", "PB"][u];
    if u >= 2 && v < 9.95 {
        winshell::idioma::decimal(format!("{:.1} {n}", v).replace(".0 ", " "))
    } else {
        format!("{:.0} {n}", v)
    }
}
/// "12.345"
pub fn milhar(n: u64) -> String {
    let s = n.to_string();
    let mut r = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            r.push(winshell::idioma::separadores().0);
        }
        r.push(c);
    }
    r
}
pub fn itens(n: u64) -> String {
    if n == 1 {
        t!("1 item").into()
    } else {
        tf!("{} items"; milhar(n))
    }
}
/// "3:42" ou "1:02:09"
pub fn duracao(s: u32) -> String {
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub const SEGUNDO: i64 = 10_000_000;
pub const DIA: i64 = 86_400 * SEGUNDO;
pub fn agora() -> i64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Data {
    pub ano: u16,
    pub mes: u16,
    pub dia: u16,
    pub hora: u16,
    pub min: u16,
    /// 0 é domingo.
    pub semana: u16,
}
fn de_ft(t: i64) -> FILETIME {
    FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }
}
/// A data no fuso do PC.
pub fn local(t: i64) -> Data {
    let (mut u, mut l) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&de_ft(t), &mut u);
        let _ = SystemTimeToTzSpecificLocalTime(None, &u, &mut l);
    }
    Data { ano: l.wYear, mes: l.wMonth, dia: l.wDay, hora: l.wHour, min: l.wMinute, semana: l.wDayOfWeek }
}
/// Pedaços de meses já vistos, para `Relogio::chave`.
#[derive(Default)]
pub struct Meses(Vec<(std::ops::Range<i64>, u32)>);
/// O instante em que começou, no fuso do PC, o dia `dias` antes do dia de `t`.
pub fn inicio_do_dia(t: i64, dias: i64) -> i64 {
    let d = local(t - dias * DIA);
    let s = SYSTEMTIME { wYear: d.ano, wMonth: d.mes, wDay: d.dia, ..Default::default() };
    let (mut u, mut f) = (SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        let _ = TzSpecificLocalTimeToSystemTime(None, &s, &mut u);
        let _ = SystemTimeToFileTime(&u, &mut f);
    }
    (f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64
}
const MESES: [&str; 12] = [marca!("January|title"), marca!("February|title"), marca!("March|title"), marca!("April|title"), marca!("May|title"), marca!("June|title"), marca!("July|title"), marca!("August|title"), marca!("September|title"), marca!("October|title"), marca!("November|title"), marca!("December|title")];
const CURTOS: [&str; 12] = [marca!("Jan"), marca!("Feb"), marca!("Mar"), marca!("Apr"), marca!("May|short"), marca!("Jun"), marca!("Jul"), marca!("Aug"), marca!("Sep"), marca!("Oct"), marca!("Nov"), marca!("Dec")];
/// "Dezembro de 2026"
pub fn mes_por_extenso(ano: u16, mes: u16) -> String {
    tf!("{} {ano}", ano; t!(MESES[(mes as usize).clamp(1, 12) - 1]))
}
/// As fronteiras do dia de hoje, calculadas uma vez para escrever e agrupar muitas datas.
#[derive(Clone, Copy, Debug)]
pub struct Relogio {
    pub agora: i64,
    pub hoje: i64,
    pub ontem: i64,
    pub semana: i64,
    pub passada: i64,
}
impl Relogio {
    pub fn em(agora: i64) -> Relogio {
        let s = local(agora).semana as i64;
        Relogio { agora, hoje: inicio_do_dia(agora, 0), ontem: inicio_do_dia(agora, 1), semana: inicio_do_dia(agora, s), passada: inicio_do_dia(agora, s + 7) }
    }
    pub fn novo() -> Relogio {
        Relogio::em(agora())
    }
    /// "Hoje, 23:10", "Ontem, 18:42" ou "22 dez. 2026".
    pub fn escrever(&self, t: i64) -> String {
        if t <= 0 {
            return String::new();
        }
        let d = local(t);
        let amanha = self.hoje + DIA;
        if t >= self.hoje && t < amanha {
            return tf!("Today, {}:{}"; format_args!("{:02}", d.hora), format_args!("{:02}", d.min));
        }
        if t >= self.ontem && t < self.hoje {
            return tf!("Yesterday, {}:{}"; format_args!("{:02}", d.hora), format_args!("{:02}", d.min));
        }
        tf!("{mes} {dia}, {ano}", dia = d.dia, mes = t!(CURTOS[(d.mes as usize).clamp(1, 12) - 1]), ano = d.ano)
    }
    /// O número de `grupo`, sem o nome. O mês é procurado antes entre os já vistos: perguntar ao Windows o dia de cada item é lento.
    pub fn chave(&self, t: i64, m: &mut Meses) -> u32 {
        if t >= self.passada {
            return self.grupo(t).0;
        }
        if let Some(x) = m.0.iter().rev().find(|x| x.0.contains(&t)) {
            return x.1;
        }
        let d = local(t);
        let k = self.grupo(t).0;
        // Dois dias de folga em cada ponta: a hora de verão nunca põe um item no mês errado.
        let dia = t - (d.dia as i64 - 1) * DIA;
        let faixa = dia + 2 * DIA..dia + 26 * DIA;
        if faixa.contains(&t) {
            m.0.push((faixa, k));
        }
        k
    }
    /// Em que grupo a data cai: um número que cresce do mais novo para o mais antigo, e o nome dele.
    pub fn grupo(&self, t: i64) -> (u32, String) {
        if t >= self.hoje {
            return (0, t!("Today").into());
        }
        if t >= self.ontem {
            return (1, t!("Yesterday").into());
        }
        if t >= self.semana {
            return (2, t!("This week").into());
        }
        if t >= self.passada {
            return (3, t!("Last week").into());
        }
        let d = local(t);
        (100_000 - (d.ano as u32 * 12 + d.mes as u32), mes_por_extenso(d.ano, d.mes))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn o_numero_do_grupo_e_o_mesmo_sem_o_nome() {
        let r = Relogio::novo();
        let mut m = Meses::default();
        for i in 0..6000 {
            let t = r.agora - i * (DIA / 5 + 7_654_321);
            assert_eq!(r.chave(t, &mut m), r.grupo(t).0, "{i}");
        }
    }
    #[test]
    fn tipos_e_nomes() {
        assert_eq!(Tipo::de_nome("FOTO.JPG"), Tipo::Imagem);
        assert_eq!(Tipo::de_nome("a.tar.gz"), Tipo::Compactado);
        assert_eq!(Tipo::de_nome("semponto"), Tipo::Outro);
        assert_eq!(Item::novo("filme.mkv.crdownload".into(), false, 1, 0, 0, 0).tipo, Tipo::Video);
        for (n, b) in
            [("foto.jpg", 4), (".gitignore", 10), ("Leia-me", 7), ("a.tar.gz", 1), ("ação.é", 6), ("v1.0 final do ano", 17), ("x.", 2), ("versão 2.0 beta", 16)]
        {
            assert_eq!(tamanho_base(n), b, "{n}");
        }
        let i = Item::novo("Navegador.lnk".into(), false, 1, 0, 0, 0);
        assert_eq!(i.visivel(true), "Navegador");
        assert_eq!(i.descricao(), "Atalho");
        assert_eq!(Item::novo("a.b.png".into(), false, 1, 0, 0, 0).visivel(false), "a.b");
        assert_eq!(Item::novo("pasta.v2".into(), true, 0, 0, 0, 0).visivel(false), "pasta.v2");
        assert_eq!(sem_download("x.iso.part"), Some("x.iso"));
        assert_eq!(sem_download(".part"), None);
        assert_eq!(sem_download("é.PART"), Some("é"));
    }
    #[test]
    fn ordem_natural() {
        let mut v = vec!["foto 10", "Foto 2", "ábaco", "zebra", "foto 1", "Abacate", "arquivo_9", "arquivo_10"];
        v.sort_by_key(|n| chave_natural(n));
        assert_eq!(v, ["Abacate", "ábaco", "arquivo_9", "arquivo_10", "foto 1", "Foto 2", "foto 10", "zebra"]);
        assert!(chave_natural("").is_empty());
    }
    #[test]
    fn numeros() {
        for (b, t) in [
            (0, "0 bytes"),
            (1, "1 byte"),
            (1023, "1023 bytes"),
            (1024, "1 KB"),
            (12_300, "12 KB"),
            (5_662_310, "5,4 MB"),
            (1 << 20, "1 MB"),
            (880_803_840, "840 MB"),
            (1_288_490_189, "1,2 GB"),
            (1023 * 1024 + 900, "1 MB"),
            (u64::MAX, "16384 PB"),
        ] {
            assert_eq!(tamanho(b), t);
        }
        assert_eq!(milhar(1_234_567), "1.234.567");
        assert_eq!(milhar(999), "999");
        assert_eq!(itens(1), "1 item");
        assert_eq!(itens(50_000), "50.000 itens");
        assert_eq!(duracao(222), "3:42");
        assert_eq!(duracao(3729), "1:02:09");
    }
    #[test]
    fn datas() {
        // Quarta-feira, 23 de dezembro de 2026, ao meio-dia no fuso do PC.
        let meio_dia = |a, m, d| {
            let s = SYSTEMTIME { wYear: a, wMonth: m, wDay: d, wHour: 12, wMinute: 5, ..Default::default() };
            let (mut u, mut f) = (SYSTEMTIME::default(), FILETIME::default());
            unsafe {
                TzSpecificLocalTimeToSystemTime(None, &s, &mut u).unwrap();
                SystemTimeToFileTime(&u, &mut f).unwrap();
            }
            (f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64
        };
        let r = Relogio::em(meio_dia(2026, 12, 23));
        assert_eq!(r.escrever(r.agora), "Hoje, 12:05");
        assert_eq!(r.escrever(meio_dia(2026, 12, 22)), "Ontem, 12:05");
        assert_eq!(r.escrever(meio_dia(2026, 3, 1)), "1 mar. 2026");
        assert_eq!(r.escrever(0), "");
        for (d, n) in [
            ((2026, 12, 23), "Hoje"),
            ((2026, 12, 22), "Ontem"),
            ((2026, 12, 20), "Esta semana"),
            ((2026, 12, 19), "Semana passada"),
            ((2026, 12, 13), "Semana passada"),
            ((2026, 12, 12), "Dezembro de 2026"),
            ((2025, 2, 3), "Fevereiro de 2025"),
        ] {
            assert_eq!(r.grupo(meio_dia(d.0, d.1, d.2)).1, n);
        }
        assert!(r.grupo(meio_dia(2026, 11, 30)).0 < r.grupo(meio_dia(2026, 10, 1)).0);
    }
    #[test]
    fn caminhos_longos() {
        let c = format!(r"C:\{}", "a".repeat(300));
        assert_eq!(longo(Path::new(&c)).to_string_lossy(), format!(r"\\?\{c}"));
        let r = format!(r"\\casa\{}", "b".repeat(300));
        assert!(longo(Path::new(&r)).to_string_lossy().starts_with(r"\\?\UNC\casa\b"));
        assert_eq!(longo(Path::new(r"C:\x")), Path::new(r"C:\x"));
        for (p, certo) in [(r"C:\x.", r"\\?\C:\x."), (r"C:\a \b", r"\\?\C:\a \b"), (r"\\casa\b\x.", r"\\?\UNC\casa\b\x."), (r"C:\.\x", r"C:\.\x"), (r"C:\a\..\x.y", r"C:\a\..\x.y")] {
            assert_eq!(longo(Path::new(p)), Path::new(certo));
        }
    }
}
