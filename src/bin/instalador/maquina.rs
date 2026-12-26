//! O que a instalação pede ao Windows além de arquivos e registro: tarefas, atalhos, fechar e abrir os nossos programas.
//! `unsafe` aqui: COM do agendador e dos atalhos, e consultas a processos com espaço medido.
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertSidToStringSidW, *},
        System::{Com::*, ProcessStatus::EnumProcesses, TaskScheduler::*, Threading::*, Variant::VARIANT},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

/// Os dois ajudantes que rodam como administrador. Sem horário: a barra e o Tarefas os chamam quando precisam.
pub fn tarefas() -> [(&'static str, &'static str); 2] {
    [
        ("winshell-janelas", t!("Moves administrator windows when winshell asks. Runs only while one is open.")),
        ("winshell-sensores", t!("Reads temperatures for winshell. Runs only while the Monitor screen or the usage panel is open.")),
    ]
}
fn xml(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
fn pasta_das_tarefas() -> Result<ITaskFolder> {
    let nada = VARIANT::default();
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        s.Connect(&nada, &nada, &nada, &nada)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}
pub fn por_tarefa(nome: &str, descricao: &str, exe: &Path, conta: &str) -> Result<()> {
    let x = format!(
        r#"<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><RegistrationInfo><Description>{}</Description></RegistrationInfo><Principals><Principal id="A"><UserId>{conta}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority></Settings><Actions Context="A"><Exec><Command>{}</Command></Exec></Actions></Task>"#,
        xml(descricao),
        xml(&format!("\"{}\"", exe.display()))
    );
    let nada = VARIANT::default();
    unsafe { pasta_das_tarefas()?.RegisterTask(&BSTR::from(nome), &BSTR::from(x), TASK_CREATE_OR_UPDATE.0, &nada, &nada, TASK_LOGON_INTERACTIVE_TOKEN, &nada) }.map(|_| ())
}
pub fn tirar_tarefa(nome: &str) -> Result<()> {
    match unsafe { pasta_das_tarefas()?.DeleteTask(&BSTR::from(nome), 0) } {
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
        r => r,
    }
}

pub fn por_atalho(lnk: &Path, exe: &Path) -> Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk), true)
    }
}
/// Tira da nossa pasta do menu os atalhos que apontam para os nossos programas, menos os de `fica`.
pub fn tirar_atalhos(menu: &Path, casa: &Path, fica: &[PathBuf]) {
    for p in std::fs::read_dir(menu).into_iter().flatten().flatten().map(|e| e.path()) {
        let nosso = p.to_str().and_then(winshell::sistema::atalho).is_some_and(|(alvo, _)| Path::new(&alvo).parent().is_some_and(|x| x.as_os_str().eq_ignore_ascii_case(casa)));
        if nosso && !fica.contains(&p) {
            let _ = std::fs::remove_file(p);
        }
    }
    let _ = std::fs::remove_dir(menu);
}

/// A conta de quem está usando o PC. Se o UAC pediu a senha de outra pessoa, este processo roda na conta dela.
pub fn conta() -> Option<String> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
    }
    conta_de(if pid == 0 { std::process::id() } else { pid }).or_else(|| conta_de(std::process::id()))
}
fn conta_de(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut t = HANDLE::default();
        let r = OpenProcessToken(h, TOKEN_QUERY, &mut t);
        let _ = CloseHandle(h);
        r.ok()?;
        // Alinhado para a estrutura que o Windows escreve no começo.
        let (mut b, mut n) = ([0u64; 32], 0);
        let r = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n);
        let _ = CloseHandle(t);
        r.ok()?;
        let mut p = PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut p).ok()?;
        let s = p.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(p.0 as _)));
        s
    }
}

/// Há um processo deste programa? Conta também o que mudou de nome por estar aberto na troca.
pub fn aberto(casa: &Path, exe: &str) -> bool {
    let mut v = vec![0u32; 8192];
    let mut n = 0;
    unsafe {
        if EnumProcesses(v.as_mut_ptr(), size_of_val(&v[..]) as u32, &mut n).is_err() {
            return false;
        }
        v.truncate(n as usize / 4);
        v.into_iter().any(|pid| {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
            let (mut b, mut n) = ([0u16; 1024], 1024);
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
            let _ = CloseHandle(h);
            let p = PathBuf::from(String::from_utf16_lossy(&b[..if r.is_ok() { n as usize } else { 0 }]));
            p.parent().is_some_and(|x| x.as_os_str().eq_ignore_ascii_case(casa)) && p.file_name().is_some_and(|f| f.to_string_lossy().to_lowercase().starts_with(exe))
        })
    }
}
/// Pede para sair, como uma atualização faz, e espera. A barra do Windows volta quando a nossa sai.
pub fn fechar(casa: &Path, exe: &str) -> bool {
    if !aberto(casa, exe) {
        return true;
    }
    let _ = Command::new(casa.join(exe)).arg("--sair").spawn();
    let fim = Instant::now() + Duration::from_secs(8);
    while Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(100));
        if !aberto(casa, exe) {
            return true;
        }
    }
    false
}
/// Pelo Explorer: o programa abre na sua conta comum, sem herdar o administrador daqui.
pub fn abrir(exe: &Path) {
    let _ = Command::new(winshell::arquivo::expandir(r"%SystemRoot%\explorer.exe")).arg(exe).spawn();
}
