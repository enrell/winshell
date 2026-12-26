//! Tarefas agendadas, WMI e atalhos: as três fontes que só existem por COM.
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Rpc::*, TaskScheduler::*, Variant::*, Wmi::*}, UI::Shell::*}};

/// O Windows tem esta biblioteca? As versões N vêm sem as de mídia, e o Server, sem as de Wi-Fi e da Central de Segurança. Pergunte antes de
/// chamar o que está em uma das bibliotecas tardias de `build.rs`.
pub fn tem(dll: PCWSTR) -> bool {
    use windows::Win32::System::LibraryLoader::*;
    // SAFETY: só a pasta do Windows é procurada; a biblioteca fica aberta, pronta para quem perguntou.
    unsafe { LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok() }
}

pub struct Com(bool);
impl Com {
    // SAFETY: cada início que deu certo é desfeito uma vez, na mesma thread (o tipo não é `Send` na prática: vive em uma função).
    pub fn iniciar() -> Com { Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() }) }
}
impl Drop for Com { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize() } } } }

#[derive(Debug, Default)]
pub struct Tarefa {
    pub caminho: String, pub ativa: bool, pub conta: String, pub maximo: bool, pub quando: Vec<&'static str>,
    /// (programa, argumentos)
    pub acoes: Vec<(String, String)>, pub com: Vec<String>,
}

fn bstr(f: impl FnOnce(*mut BSTR) -> Result<()>) -> String { let mut b = BSTR::new(); if f(&mut b).is_ok() { String::from_utf16_lossy(&b) } else { String::new() } }

/// Lê todas as tarefas visíveis para quem roda o programa. `erros` recebe pastas e tarefas que falharam.
pub fn tarefas(erros: &mut Vec<String>) -> Vec<Tarefa> {
    let mut v = vec![]; let vazio = VARIANT::default();
    // SAFETY: COM foi iniciado por quem chama; os objetos são contados pelo próprio `windows`.
    let r: Result<()> = (|| unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?; s.Connect(&vazio, &vazio, &vazio, &vazio)?;
        let mut fila = vec![s.GetFolder(&BSTR::from("\\"))?];
        while let Some(p) = fila.pop() {
            let nome = p.Path().map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
            match p.GetFolders(0) {
                Ok(c) => for i in 1..=c.Count()? { if let Ok(f) = c.get_Item(&VARIANT::from(i)) { fila.push(f); } },
                Err(_) => erros.push(tf!("Task folder {nome}", nome)),
            }
            match p.GetTasks(TASK_ENUM_HIDDEN.0) {
                Ok(c) => for i in 1..=c.Count()? { match c.get_Item(&VARIANT::from(i)).and_then(|t| tarefa(&t)) { Ok(t) => v.push(t), Err(_) => erros.push(tf!("A task in {nome}", nome)) } },
                Err(_) => erros.push(tf!("Tasks in {nome}", nome)),
            }
        }
        Ok(())
    })();
    if r.is_err() { erros.push(t!("Task Scheduler").into()); }
    v
}

/// # Safety
/// COM precisa estar iniciado nesta thread.
unsafe fn tarefa(t: &IRegisteredTask) -> Result<Tarefa> {
    let d = t.Definition()?; let mut s = Tarefa { caminho: String::from_utf16_lossy(&t.Path()?), ativa: t.Enabled()?.as_bool(), ..Default::default() };
    let p = d.Principal()?; let mut n = TASK_RUNLEVEL_TYPE::default(); p.RunLevel(&mut n)?; s.maximo = n == TASK_RUNLEVEL_HIGHEST;
    s.conta = bstr(|b| p.UserId(b)); if s.conta.is_empty() { s.conta = bstr(|b| p.GroupId(b)); }
    let g = d.Triggers()?; let mut n = 0; g.Count(&mut n)?;
    for i in 1..=n {
        let g = g.get_Item(i)?; let mut l = VARIANT_BOOL(0); g.Enabled(&mut l)?; if !l.as_bool() { continue; }
        let mut k = TASK_TRIGGER_TYPE2::default(); g.Type(&mut k)?;
        let q = match k {
            TASK_TRIGGER_LOGON => t!("At sign-in"), TASK_TRIGGER_BOOT => t!("At startup"), TASK_TRIGGER_IDLE => t!("When the PC is idle"), TASK_TRIGGER_SESSION_STATE_CHANGE => t!("On lock or unlock"),
            TASK_TRIGGER_REGISTRATION => t!("When created"), TASK_TRIGGER_EVENT => t!("On an event"),
            TASK_TRIGGER_TIME | TASK_TRIGGER_DAILY | TASK_TRIGGER_WEEKLY | TASK_TRIGGER_MONTHLY | TASK_TRIGGER_MONTHLYDOW => t!("On a schedule"), _ => t!("When Windows signals it"),
        };
        if !s.quando.contains(&q) { s.quando.push(q); }
    }
    let a = d.Actions()?; let mut n = 0; a.Count(&mut n)?;
    for i in 1..=n {
        let a = a.get_Item(i)?;
        if let Ok(e) = a.cast::<IExecAction>() { s.acoes.push((bstr(|b| e.Path(b)), bstr(|b| e.Arguments(b)))); }
        else if let Ok(c) = a.cast::<IComHandlerAction>() { s.com.push(bstr(|b| c.ClassId(b))); }
    }
    Ok(s)
}

#[derive(Debug, Default)]
pub struct Consumidor { pub espaco: &'static str, pub classe: String, pub nome: String, pub comando: String }

/// Consumidores permanentes do WMI: é neles que fica o que será executado.
pub fn wmi(erros: &mut Vec<String>) -> Vec<Consumidor> {
    let mut v = vec![]; let nada = BSTR::new();
    for espaco in ["root\\subscription", "root\\default", "root\\cimv2"] {
        // SAFETY: COM iniciado por quem chama; `Next` recebe um vetor de um elemento.
        let r: Result<()> = (|| unsafe {
            let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let s = l.ConnectServer(&BSTR::from(espaco), &nada, &nada, &nada, WBEM_FLAG_CONNECT_USE_MAX_WAIT.0, &nada, None)?;
            CoSetProxyBlanket(&s, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_PKT_PRIVACY, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            let e = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from("SELECT * FROM __EventConsumer"), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
            CoSetProxyBlanket(&e, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_PKT_PRIVACY, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            loop {
                let (mut o, mut n) = ([None], 0); let h = e.Next(10_000, &mut o, &mut n); h.ok()?;
                let Some(o) = o[0].take() else { if h.0 == WBEM_S_TIMEDOUT.0 { return Err(h.into()); } break };
                let campo = |c: PCWSTR| { let mut x = VARIANT::default(); if o.Get(c, 0, &mut x, None, None).is_err() { return String::new(); } BSTR::try_from(&x).map(|b| String::from_utf16_lossy(&b)).unwrap_or_default() };
                let comando = [w!("CommandLineTemplate"), w!("ExecutablePath"), w!("ScriptFileName"), w!("ScriptText")].into_iter().map(campo).find(|c| !c.is_empty()).unwrap_or_default();
                v.push(Consumidor { espaco, classe: campo(w!("__CLASS")), nome: campo(w!("Name")), comando });
            }
            Ok(())
        })();
        if r.is_err() { erros.push(tf!("WMI subscriptions in {espaco}", espaco)); }
    }
    v
}

/// Lê para onde um atalho aponta, sem procurar o alvo na rede nem corrigir o atalho.
pub fn atalho(caminho: &str) -> Option<(String, String)> {
    // SAFETY: os vetores têm o tamanho passado (pelo próprio slice).
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?; l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(caminho), STGM_READ).ok()?;
        let (mut p, mut a) = (vec![0u16; 32768], vec![0u16; 32768]); l.GetPath(&mut p, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?; let _ = l.GetArguments(&mut a);
        let t = |b: &[u16]| String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[])); Some((t(&p), t(&a)))
    }
}
pub fn pasta(id: &GUID) -> Option<String> {
    // SAFETY: o texto devolvido é copiado e liberado uma vez.
    unsafe { let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s }
}
