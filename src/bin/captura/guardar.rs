//! Para onde a foto vai: área de transferência, pasta de capturas e o que você lembra entre uma vez e outra.
//! `unsafe` aqui: pastas conhecidas, relógio, lixeira e o diálogo de salvar do Windows.
use std::path::{Path, PathBuf};
use windows::{
    core::*,
    Win32::{
        Foundation::HWND,
        System::{Com::*, SystemInformation::GetLocalTime},
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    },
};
use winshell::{tela::Preferencias, transferencia::ParaCopiar, ui::Pixels};

const NOME: &str = "Captura";
pub fn lembrado(n: &str, padrao: u32) -> u32 {
    Preferencias::abrir(NOME).and_then(|p| p.numero(n)).unwrap_or(padrao)
}
pub fn lembrar(n: &str, v: u32) {
    if let Some(p) = Preferencias::abrir(NOME) {
        p.gravar_numero(n, v);
    }
}
/// Além de copiar, guarda um arquivo a cada foto.
pub fn salva_sozinho() -> bool {
    lembrado("Salvar", 1) != 0
}

/// A pasta de capturas do Windows, a mesma que ele usa.
fn pasta() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None).ok()?;
        let t = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        t.map(PathBuf::from)
    }
}
fn com_a_hora(nome: &str) -> String {
    let t = unsafe { GetLocalTime() };
    format!("{nome} {:04}-{:02}-{:02} {:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
fn agora() -> String {
    com_a_hora(t!("Screenshot"))
}
/// Um nome que ainda não existe na pasta.
fn livre(pasta: &Path, nome: &str, fim: &str) -> PathBuf {
    (1..).map(|i| pasta.join(if i == 1 { format!("{nome}.{fim}") } else { format!("{nome} ({i}).{fim}") })).find(|p| !p.exists()).unwrap_or_default()
}

/// Onde o vídeo vai ficar: "Gravações de Tela" na pasta de vídeos, a mesma que a captura do Windows usa.
pub fn novo_video() -> Option<PathBuf> {
    let videos = unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_CREATE, None).ok()?;
        let t = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        t.map(PathBuf::from)
    }?;
    video_em(&videos.join("Screen Recordings"))
}
fn video_em(pasta: &Path) -> Option<PathBuf> {
    std::fs::create_dir_all(pasta).ok()?;
    let nome = com_a_hora(t!("Screen recording"));
    // O nome provisório ao lado também precisa estar livre.
    (1..).map(|i| pasta.join(if i == 1 { format!("{nome}.mp4") } else { format!("{nome} ({i}).mp4") })).find(|p| !p.exists() && !p.with_extension("partial.mp4").exists())
}

/// Tudo o que uma foto precisa depois de tirada. Demora um pouco: sempre em outra linha de execução.
pub struct Pronta {
    pub copia: Option<ParaCopiar>,
    pub arquivo: Option<PathBuf>,
    /// Era para guardar e não deu.
    pub falhou: bool,
}
pub fn preparar(p: &Pixels, salvar: bool) -> Pronta {
    let copia = ParaCopiar::de(p);
    let arquivo = salvar.then(|| guardar_em(&pasta()?, &copia.as_ref()?.png)).flatten();
    Pronta { falhou: salvar && arquivo.is_none(), copia, arquivo }
}
fn guardar_em(pasta: &Path, png: &[u8]) -> Option<PathBuf> {
    let c = livre(pasta, &agora(), "png");
    std::fs::write(&c, png).ok().map(|_| c)
}
/// Troca o arquivo inteiro de uma vez: se faltar espaço no meio, o antigo continua lá.
pub fn trocar(p: &Pixels, c: &Path) -> bool {
    let novo = c.with_extension("png.novo");
    let ok = p.gravar_png(&novo).is_ok() && std::fs::rename(&novo, c).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&novo);
    }
    ok
}
/// Manda para a Lixeira.
pub fn apagar(c: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let v: Vec<u16> = c.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut o = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(v.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut o) == 0 && !o.fAnyOperationsAborted.as_bool() }
}
/// Abre a pasta do arquivo, no nosso explorador se ele estiver instalado.
pub fn mostrar(c: &Path) {
    let nosso = std::env::current_exe().ok().map(|p| p.with_file_name("winshell-arquivos.exe")).filter(|p| p.exists());
    match (nosso, c.parent()) {
        (Some(n), Some(d)) => winshell::programas::abrir(&n.to_string_lossy(), Some(&format!("\"{}\"", d.display())), false),
        _ => winshell::programas::abrir("explorer.exe", Some(&format!("/select,\"{}\"", c.display())), false),
    }
}
/// Pergunta onde salvar. Fica parado até você responder: só fora do quadro.
pub fn salvar_como(dono: HWND) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("PNG"), pszSpec: w!("*.png") }]).ok()?;
        d.SetDefaultExtension(w!("png")).ok()?;
        // Um nome com outro final ganha o .png: o que sai daqui é sempre PNG.
        d.SetOptions(d.GetOptions().ok()? | FOS_STRICTFILETYPES).ok()?;
        d.SetFileName(&HSTRING::from(agora())).ok()?;
        if let Some(i) = pasta().and_then(|p| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None).ok()) {
            let _ = d.SetDefaultFolder(&i);
        }
        d.Show(Some(dono)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let t = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        t.map(PathBuf::from)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn nomes_nao_se_atropelam() {
        let d = std::env::temp_dir().join(format!("winshell-captura-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = Pixels { l: 2, a: 1, dados: vec![1, 2, 3, 255, 4, 5, 6, 255] };
        assert_eq!(livre(&d, "a", "png"), d.join("a.png"));
        p.gravar_png(&d.join("a.png")).unwrap();
        assert_eq!(livre(&d, "a", "png"), d.join("a (2).png"));
        // Trocar mantém o nome e não deixa sobras.
        let q = Pixels { l: 1, a: 1, dados: vec![9, 9, 9, 255] };
        assert!(trocar(&q, &d.join("a.png")));
        assert_eq!(winshell::ui::imagem::abrir_arquivo(&d.join("a.png"), None).unwrap().dados, q.dados);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        assert!(!trocar(&q, &d.join("nao").join("ha.png")));
        assert!(guardar_em(&d.join("nao"), b"x").is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn o_nome_do_video_nao_passa_por_cima_de_nada() {
        let d = std::env::temp_dir().join(format!("winshell-captura-video-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = video_em(&d).unwrap();
        assert_eq!(a.extension().unwrap(), "mp4");
        assert!(a.file_name().unwrap().to_string_lossy().starts_with(t!("Screen recording")));
        // Enquanto grava, só o provisório existe: o próximo nome é outro, mesmo no mesmo segundo.
        std::fs::write(a.with_extension("partial.mp4"), b"").unwrap();
        let b = video_em(&d).unwrap();
        assert_ne!(a, b);
        std::fs::write(&b, b"").unwrap();
        let c = video_em(&d).unwrap();
        assert!(c != a && c != b);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
