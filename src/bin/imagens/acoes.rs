//! O que mexe em arquivos e no Windows: Lixeira, renomear, abrir com, mostrar na pasta, papel de parede e imprimir.
//! `unsafe` aqui: chamadas do shell. Cada uma corre em uma linha de execução própria do tipo que o shell exige, para a
//! janela não travar, e só acontece por ordem de quem usa.
use std::{path::{Path, PathBuf}, sync::{Arc, Mutex}};
use windows::{
    core::*,
    Win32::{
        Foundation::*, Storage::FileSystem::*, System::{Com::*, Power::*, Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy}},
        UI::{Shell::{Common::COMDLG_FILTERSPEC, *}, WindowsAndMessaging::{IsIconic, SW_SHOWNORMAL}}
    }
};

use winshell::nomes::largo;
use crate::{ler::{extensoes, Falha}, lista::nome};

type Res<T> = std::result::Result<T, String>;

/// Corre `f` em uma linha de execução preparada para o shell.
pub fn no_shell(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        f();
        if ok { CoUninitialize(); }
    });
}
fn frase(e: &Error) -> String {
    match e.code() {
        E_ACCESSDENIED => t!("Windows didn't give permission.").into(),
        c if c.0 as u32 >> 16 == 0x8007 => match Falha::de_io(&std::io::Error::from_raw_os_error(c.0 & 0xFFFF)) {
            Falha::Outra(t) => t,
            f => format!("{}.", f.titulo())
        },
        _ => { let t = e.message(); if t.is_empty() { t!("Windows couldn't do it.").into() } else { t } }
    }
}
fn item(p: &Path) -> Result<IShellItem> { unsafe { SHCreateItemFromParsingName(&HSTRING::from(p), None) } }

/// Um arquivo que foi para a Lixeira e pode voltar.
#[derive(Clone, Debug, PartialEq)]
pub struct Apagada { pub era: PathBuf, pub na_lixeira: PathBuf }

/// Anota onde o arquivo foi parar na Lixeira.
#[implement(IFileOperationProgressSink)]
struct Anotador { foi: Arc<Mutex<Option<PathBuf>>> }
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Anotador_Impl {
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, r: HRESULT, novo: Ref<IShellItem>) -> Result<()> {
        if r.is_ok() { if let Some(n) = novo.as_ref() { *self.foi.lock().unwrap_or_else(|e| e.into_inner()) = caminho(n); } }
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { Ok(()) }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}
fn caminho(i: &IShellItem) -> Option<PathBuf> {
    unsafe { let t = i.GetDisplayName(SIGDN_FILESYSPATH).ok()?; let p = t.to_string().ok().map(PathBuf::from); CoTaskMemFree(Some(t.0 as _)); p }
}
fn operacao(h: isize, sinais: FILEOPERATION_FLAGS) -> Result<IFileOperation> {
    unsafe {
        let o: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        o.SetOperationFlags(sinais)?;
        if h != 0 { o.SetOwnerWindow(HWND(h as _))?; }
        Ok(o)
    }
}

/// Manda para a Lixeira. `Ok(None)`: a pessoa desistiu. Se o disco não tem Lixeira, o próprio Windows pergunta antes de apagar de vez.
pub fn lixeira(h: isize, p: &Path) -> Res<Option<Apagada>> { unsafe {
    if !p.exists() { return Err(t!("The file is no longer here.").into()); }
    let foi = Arc::new(Mutex::new(None));
    let r = || -> Result<bool> {
        let o = operacao(h, FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING | FOF_NOCONFIRMATION | FOF_SILENT)?;
        let a: IFileOperationProgressSink = Anotador { foi: foi.clone() }.into();
        o.DeleteItem(&item(p)?, &a)?;
        o.PerformOperations()?;
        Ok(!o.GetAnyOperationsAborted()?.as_bool())
    };
    match r() {
        Ok(true) if !p.exists() => {
            let na_lixeira = foi.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
            Ok(Some(Apagada { era: p.to_path_buf(), na_lixeira }))
        }
        Ok(_) => Ok(None),
        Err(e) if e.code() == COPYENGINE_E_USER_CANCELLED || e.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
        Err(e) => Err(frase(&e)),
    }
} }
impl Apagada {
    /// Apagada de vez não volta.
    pub fn volta(&self) -> bool { !self.na_lixeira.as_os_str().is_empty() }
    pub fn desfazer(&self, h: isize) -> Res<()> { unsafe {
        let (Some(pasta), Some(nome)) = (self.era.parent(), self.era.file_name()) else { return Err(t!("The original place no longer exists.").into()) };
        if self.era.exists() { return Err(t!("Another file with this name is already there.").into()); }
        let r = || -> Result<()> {
            let o = operacao(h, FOF_NOCONFIRMATION | FOF_SILENT)?;
            o.MoveItem(&item(&self.na_lixeira)?, &item(pasta)?, &HSTRING::from(nome), None::<&IFileOperationProgressSink>)?;
            o.PerformOperations()
        };
        r().map_err(|e| frase(&e))?;
        if !self.era.exists() { return Err(t!("The file didn't come back from the Recycle Bin.").into()); }
        // A Lixeira guarda um bilhete ao lado do arquivo ($I… para $R…). Sem o arquivo, ele só ocuparia a lista.
        if let Some(b) = self.na_lixeira.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("$R")) {
            let _ = std::fs::remove_file(self.na_lixeira.with_file_name(format!("$I{b}")));
        }
        Ok(())
    } }
}

/// O que impede um nome de arquivo de valer no Windows. `ext`: a extensão que ainda vai ser posta nele, com o ponto.
pub fn nome_ruim(n: &str, ext: &str) -> Option<&'static str> {
    let t = n.trim_end();
    if t.trim().is_empty() { return Some(t!("Type a name.")); }
    if n.chars().any(|c| r#"\/:*?"<>|"#.contains(c) || c.is_control()) { return Some(t!("Can't contain \\ / : * ? \" < > |")); }
    if t.ends_with('.') { return Some(t!("It can't end with a period.")); }
    let base = t.split('.').next().unwrap_or("").trim().to_uppercase();
    let porta = |p: &str| base.strip_prefix(p).is_some_and(|r| r.len() == 1 && r.chars().all(|c| c.is_ascii_digit()));
    if ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || porta("COM") || porta("LPT") { return Some(t!("Windows reserves this name.")); }
    if t.encode_utf16().count() + ext.encode_utf16().count() > 255 { return Some(t!("The name is too long.")); }
    None
}
/// Muda o nome sem passar por cima de outro arquivo.
pub fn renomear(de: &Path, novo: &str) -> Res<PathBuf> {
    let novo = novo.trim();
    if let Some(r) = nome_ruim(novo, "") { return Err(r.into()); }
    let para = de.with_file_name(novo);
    if para == de { return Ok(para); }
    // Mudar só maiúsculas é o mesmo arquivo; fora isso, um nome ocupado é recusado.
    if para.exists() && !crate::prefs::mesmo(&para, de) { return Err(t!("There's already a file with this name.").into()); }
    unsafe { MoveFileExW(&largo(de), &largo(&para), MOVE_FILE_FLAGS(0)) }.map_err(|e| frase(&e))?;
    Ok(para)
}

/// Verbo do shell sobre um arquivo, como "print".
fn executar(h: isize, verbo: &str, alvo: &str) -> Res<()> { unsafe {
    let (v, a) = (HSTRING::from(verbo), HSTRING::from(alvo));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC, hwnd: HWND(h as _), lpVerb: PCWSTR(v.as_ptr()),
        lpFile: PCWSTR(a.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default()
    };
    ShellExecuteExW(&mut i).map_err(|e| frase(&e))
} }
pub fn imprimir(h: isize, p: &Path) -> Res<()> {
    executar(h, "print", &p.to_string_lossy()).map_err(|_| t!("No program on this computer can print this type of image.").into())
}
/// Abre uma página da Microsoft Store. Só recebe endereços fixos deste programa.
pub fn loja(endereco: &'static str) -> Res<()> { executar(0, "open", endereco) }
pub fn abrir_com(h: isize, p: &Path) -> Res<()> { unsafe {
    let f = HSTRING::from(p);
    let i = OPENASINFO { pcszFile: PCWSTR(f.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC | OAIF_HIDE_REGISTRATION };
    match SHOpenWithDialog(Some(HWND(h as _)), &i) { Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => Err(frase(&e)), _ => Ok(()) }
} }
/// Abre a pasta com o arquivo escolhido, no winshell-arquivos se ele estiver ao lado deste programa.
pub fn mostrar_na_pasta(p: &Path) -> Res<()> {
    use std::os::windows::process::CommandExt;
    let nosso = std::env::current_exe().ok().map(|e| e.with_file_name("winshell-arquivos.exe")).filter(|e| e.is_file());
    let programa = nosso.unwrap_or_else(|| PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("explorer.exe"));
    // Aspas não existem em nomes de arquivo, então o caminho não tem como escapar delas.
    std::process::Command::new(programa).raw_arg(format!("/select,\"{}\"", p.display())).spawn().map(drop).map_err(|_| t!("Couldn't open the folder.").into())
}
pub fn papel_de_parede(p: &Path) -> Res<()> {
    unsafe {
        let f = || -> Result<()> {
            let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            d.SetWallpaper(PCWSTR::null(), &HSTRING::from(p))
        };
        f().map_err(|e| frase(&e))
    }
}

/// Janela do Windows para escolher imagens (`pasta` falso) ou uma pasta. Chame só fora do quadro. Vazio: a pessoa desistiu.
pub fn escolher(h: isize, pasta: bool, comeca: Option<&Path>) -> Vec<PathBuf> { unsafe {
    let f = || -> Result<Vec<PathBuf>> {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        let base = d.GetOptions()? | FOS_FORCEFILESYSTEM;
        if pasta { d.SetOptions(base | FOS_PICKFOLDERS)?; d.SetTitle(&HSTRING::from(t!("Choose a folder")))?; } else {
            d.SetOptions(base | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST)?;
            d.SetTitle(&HSTRING::from(t!("Open images")))?;
            let mut e: Vec<&String> = extensoes().iter().collect();
            e.sort();
            let t = HSTRING::from(e.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
            d.SetFileTypes(&[
                COMDLG_FILTERSPEC { pszName: PCWSTR(HSTRING::from(t!("Images")).as_ptr()), pszSpec: PCWSTR(t.as_ptr()) },
                COMDLG_FILTERSPEC { pszName: PCWSTR(HSTRING::from(t!("All files")).as_ptr()), pszSpec: w!("*.*") }
            ])?;
        }
        if let Some(i) = comeca.and_then(|c| item(c).ok()) { let _ = d.SetFolder(&i); }
        d.Show(Some(HWND(h as _)))?;
        let l = d.GetResults()?;
        Ok((0..l.GetCount()?).filter_map(|i| l.GetItemAt(i).ok().and_then(|i| caminho(&i))).collect())
    };
    f().unwrap_or_default()
} }

/// O arquivo fica em outro computador, direto ou em uma letra de disco. Com ele desligado, qualquer pergunta sobre o arquivo demora.
pub fn de_outro_pc(p: &Path) -> bool {
    let t = p.to_string_lossy();
    let raiz = t.get(..3).filter(|r| r.ends_with(r":\"));
    // SAFETY: só pergunta o tipo do disco, com um texto que vive durante a chamada.
    winshell::comando::de_rede(&t) || raiz.is_some_and(|r| unsafe { GetDriveTypeW(&HSTRING::from(r)) } == 4 /* DRIVE_REMOTE */)
}
/// SEGURO: só pergunta; uma janela que não existe responde "não".
pub fn minimizada(h: HWND) -> bool { unsafe { IsIconic(h).as_bool() } }
/// O motivo que o Windows mostra para não ter desligado ainda; `None` o tira. Chame na linha da janela.
pub fn segurar_desligamento(h: HWND, motivo: Option<&str>) {
    // SAFETY: o Windows copia o texto, e com uma janela que não existe só recusa.
    unsafe { let _ = match motivo { Some(t) => ShutdownBlockReasonCreate(h, &HSTRING::from(t)), None => ShutdownBlockReasonDestroy(h) }; }
}
/// Impede a tela de apagar durante a apresentação. Vale para esta linha de execução e acaba junto com ela.
pub fn acordado(sim: bool) { unsafe { SetThreadExecutionState(if sim { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }); } }

/// Título curto para um caminho: o nome da pasta, ou a letra do disco.
pub fn nome_da_pasta(p: &Path) -> String { p.file_name().map_or_else(|| p.display().to_string(), |_| nome(p)) }

#[cfg(test)]
mod testes {
    use super::*;
    use crate::ler::testes::Pasta;
    #[test]
    fn nomes_que_o_windows_recusa() {
        for n in ["", "  ", "a/b.jpg", "a:b", "x?.png", "con", "CON.jpg", "com1.png", "fim.", &"x".repeat(300)] { assert!(nome_ruim(n, "").is_some(), "{n}"); }
        for n in ["Foto 1.jpg", "árvore.png", "console.jpg", "com10.jpg", ".oculto", "a.b.c"] { assert_eq!(nome_ruim(n, ""), None, "{n}"); }
        // O limite é do nome inteiro, com a extensão.
        assert!(nome_ruim(&"ç".repeat(251), ".jpg").is_none() && nome_ruim(&"ç".repeat(252), ".jpg").is_some());
    }
    #[test]
    fn renomeia_sem_passar_por_cima() {
        let d = Pasta::nova("renomear"); let a = d.0.join("a.jpg"); std::fs::write(&a, "a").unwrap(); std::fs::write(d.0.join("b.jpg"), "b").unwrap();
        assert!(renomear(&a, "b.jpg").is_err()); assert!(renomear(&a, "x|y.jpg").is_err()); assert_eq!(std::fs::read(d.0.join("b.jpg")).unwrap(), b"b");
        let n = renomear(&a, " A.JPG ").unwrap();
        assert_eq!(std::fs::read_dir(&d.0).unwrap().flatten().filter(|e| e.file_name() == "A.JPG").count(), 1);
        let n = renomear(&n, "c.jpg").unwrap();
        assert_eq!(std::fs::read(n).unwrap(), b"a");
        assert!(renomear(&a, "d.jpg").is_err());
    }
    /// Usa a Lixeira de verdade com um arquivo criado aqui, e o tira de lá em seguida.
    #[test]
    #[ignore = "mexe na Lixeira do computador; rode à mão"]
    fn lixeira_vai_e_volta() {
        let d = Pasta::nova("lixeira");
        let a = d.0.join("amostra do teste.jpg");
        std::fs::write(&a, "conteudo").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let b = a.clone();
        no_shell(move || {
            let r = lixeira(0, &b);
            let sumiu = !b.exists();
            let volta = r.as_ref().ok().and_then(|r| r.clone()).map(|r| (r.volta(), r.desfazer(0), r.na_lixeira.exists()));
            tx.send((r.is_ok(), sumiu, volta)).unwrap();
        });
        assert_eq!(rx.recv().unwrap(), (true, true, Some((true, Ok(()), false)))); assert_eq!(std::fs::read(&a).unwrap(), b"conteudo");
    }
}
