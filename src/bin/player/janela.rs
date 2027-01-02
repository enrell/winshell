//! A conversa com o Windows que não é tocar: uma janela só, arquivos soltos nela, escolher arquivos e mover a janela pelo vídeo.
//! `unsafe` aqui: mensagens entre janelas e diálogos do Windows; o que chega de fora é conferido antes de ser lido.
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Globalization::*,
        System::{Com::*, DataExchange::COPYDATASTRUCT, Threading::*},
        UI::{Shell::{Common::*, *}, WindowsAndMessaging::*},
    },
};

pub const CLASSE: &str = "WinshellPlayer";
/// Marca as nossas mensagens: outra janela pode mandar WM_COPYDATA com qualquer coisa.
const MARCA: usize = 0x5753_504C;
/// `|` não pode existir em um caminho do Windows, então serve de separador.
const ENTRE: char = '|';
const MAIOR: u32 = 1 << 20;

pub struct Dona(HANDLE);
impl Drop for Dona {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// `None`: outra janela já está aberta e ficou com os arquivos.
pub fn tomar(pedidos: &[PathBuf]) -> Option<Dona> {
    unsafe {
        let nome = if cfg!(debug_assertions) { w!("Local\\winshell-player-teste") } else { w!("Local\\winshell-player") };
        let Ok(m) = CreateMutexW(None, false, nome) else { return Some(Dona(HANDLE::default())) };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Some(Dona(m));
        }
        let texto: String = pedidos.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(&ENTRE.to_string());
        // A outra pode estar abrindo agora: a janela dela aparece em instantes.
        for _ in 0..40 {
            if let Ok(h) = FindWindowW(&HSTRING::from(CLASSE), None) {
                if entregar(h, texto.as_bytes()) {
                    let _ = CloseHandle(m);
                    return None;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // Travada ou fechando: melhor abrir outra do que não abrir nada.
        Some(Dona(m))
    }
}
unsafe fn entregar(h: HWND, b: &[u8]) -> bool {
    let d = COPYDATASTRUCT { dwData: MARCA, cbData: b.len() as u32, lpData: b.as_ptr() as _ };
    let mut r = 0usize;
    if SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut r)).0 == 0 || r != 1 {
        return false;
    }
    if IsIconic(h).as_bool() {
        let _ = ShowWindow(h, SW_RESTORE);
    }
    // Quem o usuário chamou é este processo: é ele que pode trazer a janela para a frente.
    let _ = SetForegroundWindow(h);
    true
}
/// Os arquivos de uma mensagem nossa; `None` para as dos outros.
pub fn recebidos(l: isize) -> Option<Vec<PathBuf>> {
    if l == 0 {
        return None;
    }
    // SAFETY: o Windows copia a mensagem para este processo antes de entregá-la.
    let d = unsafe { &*(l as *const COPYDATASTRUCT) };
    if d.dwData != MARCA || d.cbData > MAIOR {
        return None;
    }
    if d.cbData == 0 || d.lpData.is_null() {
        return Some(vec![]);
    }
    let b = unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) };
    // Só caminhos completos: a outra janela pode estar em outra pasta.
    Some(String::from_utf8_lossy(b).split(ENTRE).map(PathBuf::from).filter(|p| p.is_absolute()).collect())
}

pub fn aceitar_soltos(h: HWND) {
    if !h.is_invalid() {
        unsafe { DragAcceptFiles(h, true) };
    }
}
/// O que soltaram na janela (`WM_DROPFILES`).
pub fn soltos(w: usize) -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        let d = HDROP(w as _);
        let v = (0..DragQueryFileW(d, u32::MAX, None))
            .map(|i| {
                let mut b = vec![0; DragQueryFileW(d, i, None) as usize + 1];
                let n = DragQueryFileW(d, i, Some(&mut b)) as usize;
                PathBuf::from(std::ffi::OsString::from_wide(&b[..n]))
            })
            .collect();
        DragFinish(d);
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escolha {
    Arquivos,
    Pasta,
    Legenda,
}
/// Janela do Windows para escolher. Chame só fora do quadro. Vazio: a pessoa desistiu.
pub fn escolher(h: HWND, o_que: Escolha, comeca: Option<&Path>) -> Vec<PathBuf> {
    let f = || -> Result<Vec<PathBuf>> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
            let base = d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST;
            let lista = |v: &[&str]| HSTRING::from(v.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
            let (titulo, nome, tipos) = match o_que {
                Escolha::Arquivos => (t!("Open videos or music"), t!("Videos and music"), lista(&[&crate::fila::VIDEOS[..], &crate::fila::SONS[..]].concat())),
                Escolha::Legenda => (t!("Open subtitles"), t!("Subtitles"), lista(&crate::legenda::EXTENSOES)),
                Escolha::Pasta => (t!("Choose a folder"), "", HSTRING::new()),
            };
            d.SetTitle(&HSTRING::from(titulo))?;
            if o_que == Escolha::Pasta {
                d.SetOptions(base | FOS_PICKFOLDERS)?;
            } else {
                d.SetOptions(if o_que == Escolha::Arquivos { base | FOS_ALLOWMULTISELECT } else { base })?;
                let (n, todos) = (HSTRING::from(nome), HSTRING::from(t!("All files")));
                d.SetFileTypes(&[
                    COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(tipos.as_ptr()) },
                    COMDLG_FILTERSPEC { pszName: PCWSTR(todos.as_ptr()), pszSpec: w!("*.*") },
                ])?;
            }
            if let Some(i) = comeca.and_then(|c| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(c), None).ok()) {
                let _ = d.SetFolder(&i);
            }
            d.Show(Some(h))?;
            let l = d.GetResults()?;
            let caminho = |i: IShellItem| {
                let t = i.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let s = t.to_string().ok();
                CoTaskMemFree(Some(t.0 as _));
                s.map(PathBuf::from)
            };
            Ok((0..l.GetCount()?).filter_map(|i| l.GetItemAt(i).ok().and_then(caminho)).collect())
        }
    };
    f().unwrap_or_default()
}
/// Mostra o arquivo na pasta dele.
pub fn mostrar_na_pasta(c: &Path) {
    unsafe {
        if let Ok(p) = SHParseDisplayName_(c) {
            let _ = SHOpenFolderAndSelectItems(p, None, 0);
            ILFree(Some(p));
        }
    }
}
#[allow(non_snake_case)]
unsafe fn SHParseDisplayName_(c: &Path) -> Result<*const ITEMIDLIST> {
    let mut p = std::ptr::null_mut();
    SHParseDisplayName(&HSTRING::from(c), None, &mut p, 0, None)?;
    Ok(p)
}
/// A lista do Windows de programas que podem abrir este arquivo.
pub fn abrir_com(h: HWND, c: &Path) {
    let c = HSTRING::from(c);
    let i = OPENASINFO { pcszFile: PCWSTR(c.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC };
    unsafe {
        let _ = SHOpenWithDialog(Some(h), &i);
    }
}
pub fn por_cima(h: HWND, sim: bool) {
    if !h.is_invalid() {
        unsafe {
            let _ = SetWindowPos(h, Some(if sim { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// "por", "pt-BR" e "Portuguese.forced" viram "pt". Arquivos usam todas as formas.
pub fn lingua_curta(l: &str) -> String {
    let l = l.split(['-', '_', '.', ' ']).next().unwrap_or("").to_lowercase();
    match l.as_str() {
        "por" | "pob" | "portuguese" => "pt",
        "eng" | "english" => "en",
        "spa" | "spanish" => "es",
        "jpn" | "japanese" => "ja",
        "fre" | "fra" | "french" => "fr",
        "ger" | "deu" | "german" => "de",
        "ita" | "italian" => "it",
        "rus" | "russian" => "ru",
        "kor" | "korean" => "ko",
        "chi" | "zho" | "chinese" => "zh",
        "ara" => "ar",
        "dut" | "nld" => "nl",
        "pol" => "pl",
        "tur" => "tr",
        "swe" => "sv",
        "und" => "",
        x => x,
    }
    .to_string()
}
/// "Português", na língua do Windows. Vazio quando não se sabe.
pub fn nome_da_lingua(l: &str) -> String {
    let c = lingua_curta(l);
    // As siglas têm duas ou três letras. O que sobra do nome de um arquivo, como "1080p", nem sempre é uma língua.
    if !matches!(c.len(), 2 | 3) || !c.chars().all(char::is_alphabetic) {
        return String::new();
    }
    // As mais comuns na língua do winshell; as outras, na do Windows.
    let nosso = match c.as_str() {
        "pt" => t!("Portuguese"),
        "en" => t!("English"),
        "es" => t!("Spanish"),
        "ja" => t!("Japanese"),
        "fr" => t!("French"),
        "de" => t!("German"),
        "it" => t!("Italian"),
        "ko" => t!("Korean"),
        "zh" => t!("Chinese"),
        "ru" => t!("Russian"),
        _ => "",
    };
    if !nosso.is_empty() {
        return nosso.into();
    }
    let mut b = [0u16; 96];
    // Só o nome de línguas que o Windows conhece; para as outras ele devolveria a própria sigla.
    let n = unsafe { GetLocaleInfoEx(&HSTRING::from(c.as_str()), LOCALE_SLOCALIZEDLANGUAGENAME, Some(&mut b)) };
    let t = String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    let mut i = t.chars();
    i.next().map(|p| p.to_uppercase().chain(i).collect()).unwrap_or_else(|| c.to_uppercase())
}

#[cfg(test)]
pub mod testes {
    use super::*;
    /// A mensagem de outro player com estes caminhos. O texto precisa viver enquanto ela for usada.
    pub fn nossa(t: &str) -> COPYDATASTRUCT {
        COPYDATASTRUCT { dwData: MARCA, cbData: t.len() as u32, lpData: t.as_ptr() as _ }
    }
    #[test]
    fn so_le_as_nossas() {
        let t = r"C:\a b.mp4|relativo.mp3|D:\ç.mkv";
        let mut d = nossa(t);
        let de = |d: &COPYDATASTRUCT| recebidos(d as *const _ as isize);
        assert_eq!(de(&d), Some(vec![r"C:\a b.mp4".into(), r"D:\ç.mkv".into()]));
        d.cbData = 0;
        assert_eq!(de(&d), Some(vec![]));
        d.cbData = MAIOR + 1;
        assert_eq!(de(&d), None);
        d.dwData = 1;
        d.cbData = 4;
        assert_eq!(de(&d), None);
        assert_eq!(recebidos(0), None);
    }
    #[test]
    fn linguas() {
        assert_eq!((lingua_curta("por"), lingua_curta("pt-BR"), lingua_curta("und"), lingua_curta("xyz")), ("pt".into(), "pt".into(), "".into(), "xyz".into()));
        assert_eq!(["Portuguese.forced", "pob", "English (SDH)", "en.sdh"].map(lingua_curta), ["pt", "pt", "en", "en"]);
        assert!(!nome_da_lingua("jpn").is_empty());
        assert_eq!(["und", "2", "1080p.BluRay", "versão do diretor"].map(nome_da_lingua), [""; 4].map(String::from));
    }
}
