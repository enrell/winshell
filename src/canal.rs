//! Como um programa comum do winshell fala com uma parte pequena que roda como administrador. Quem liga essa parte é uma tarefa do
//! Windows sem horário, criada na instalação. O canal só aceita a sua conta, nesta sessão e neste computador, e só o programa
//! esperado, da mesma pasta (`Program Files`, que um programa comum não altera).
//! `unsafe` aqui: a criação do canal, a conferência de quem fala e o agendador do Windows, por COM.
use std::{
    ffi::OsString,
    fs::File,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::*},
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{Com::*, Pipes::*, RemoteDesktop::ProcessIdToSessionId, TaskScheduler::*, Threading::*, Variant::*},
    },
};

/// Para que lado os recados vão, visto de quem roda como administrador.
#[derive(Clone, Copy, PartialEq)]
pub enum Lado {
    SoOuve,
    SoFala,
}
/// Um canal por sessão: outra conta aberta no mesmo PC tem o dela.
fn endereco(programa: &str) -> String {
    let mut s = 0;
    unsafe {
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut s);
    }
    format!(r"\\.\pipe\{programa}-{s}")
}

// A parte comum ----------------------------------------------------------------------------------------------------------
/// Pede à tarefa que ligue o programa e abre o canal. Leva até 3 segundos.
pub fn chamar(programa: &str, lado: Lado) -> Option<File> {
    if let Err(e) = rodar_tarefa(programa) {
        eprintln!("winshell: {programa}: {e}");
        return None;
    }
    ligar(programa, lado)
}
/// Abre o canal de quem já foi ligado. Espera até 3 segundos por ele.
pub fn ligar(programa: &str, lado: Lado) -> Option<File> {
    let nome = endereco(programa);
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(50));
        // SECURITY_IDENTIFICATION: do outro lado podem ver quem somos, mas não agir em nosso nome.
        let mut o = std::fs::OpenOptions::new();
        if let Ok(f) = o.read(lado == Lado::SoFala).write(lado == Lado::SoOuve).security_qos_flags(0x10000).open(&nome) {
            return Some(f);
        }
    }
    None
}
fn rodar_tarefa(nome: &str) -> Result<()> {
    let _com = crate::sistema::Com::iniciar();
    let nada = VARIANT::default();
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        s.Connect(&nada, &nada, &nada, &nada)?;
        s.GetFolder(&BSTR::from("\\"))?.GetTask(&BSTR::from(nome))?.Run(&nada)?;
    }
    Ok(())
}

// A parte com administrador ----------------------------------------------------------------------------------------------
static FALANDO: AtomicBool = AtomicBool::new(false);
/// Abre o canal e espera um dos `clientes` (nomes de arquivo desta pasta). Sem ninguém em 20 segundos, o processo termina.
pub fn atender(programa: &str, clientes: &[&str], lado: Lado) -> Result<HANDLE> {
    atender_a(&unsafe { minha_conta() }?, programa, clientes, lado)
}
/// O mesmo para outra conta: a de quem usa o PC, quando o UAC pediu a senha de um administrador.
pub fn atender_a(conta: &str, programa: &str, clientes: &[&str], lado: Lado) -> Result<HANDLE> {
    unsafe {
        let canal = abrir(&endereco(programa), conta, lado)?;
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(20));
            if !FALANDO.load(Acquire) {
                std::process::exit(0);
            }
        });
        if let Err(e) = ConnectNamedPipe(canal, None) {
            if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                return Err(e);
            }
        }
        if !e_ele(canal, clientes) {
            let _ = CloseHandle(canal);
            return Err(E_ACCESSDENIED.into());
        }
        FALANDO.store(true, Release);
        Ok(canal)
    }
}
/// Só a sua conta abre, nada de outro computador, e só um canal existe por vez.
unsafe fn abrir(endereco: &str, conta: &str, lado: Lado) -> Result<HANDLE> {
    let regra = HSTRING::from(format!("D:P(A;;GRGW;;;{conta})S:(ML;;NW;;;ME)"));
    let mut d = PSECURITY_DESCRIPTOR::default();
    ConvertStringSecurityDescriptorToSecurityDescriptorW(&regra, SDDL_REVISION_1, &mut d, None)?;
    let s = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: d.0, bInheritHandle: false.into() };
    let h = CreateNamedPipeW(
        &HSTRING::from(endereco),
        FILE_FLAG_FIRST_PIPE_INSTANCE | if lado == Lado::SoOuve { PIPE_ACCESS_INBOUND } else { PIPE_ACCESS_OUTBOUND },
        PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
        1,
        4096,
        64 * 1024,
        0,
        Some(&s),
    );
    let r = if h.is_invalid() { Err(Error::from_thread()) } else { Ok(h) };
    let _ = LocalFree(Some(HLOCAL(d.0)));
    r
}
unsafe fn minha_conta() -> Result<String> {
    let mut t = HANDLE::default();
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t)?;
    // Alinhado para a estrutura que o Windows escreve no começo.
    let (mut b, mut n) = ([0u64; 32], 0);
    let r = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n);
    let _ = CloseHandle(t);
    r?;
    let u = &*(b.as_ptr() as *const TOKEN_USER);
    let mut p = PWSTR::null();
    ConvertSidToStringSidW(u.User.Sid, &mut p)?;
    let s = p.to_string().unwrap_or_default();
    let _ = LocalFree(Some(HLOCAL(p.0 as _)));
    Ok(s)
}
/// O mesmo caminho com os nomes por extenso. Quem é aberto por um nome curto do DOS (`C:\Users\FULANO~1`, comum na pasta temporária) se apresenta por
/// ele. Só troca cada nome pelo seu, no lugar: atalhos de pasta não são seguidos, porque quem chama poderia apontar um deles para cá.
fn por_extenso(c: &Path) -> PathBuf {
    let c16 = HSTRING::from(c.as_os_str());
    let mut b = vec![0u16; 1024];
    match unsafe { GetLongPathNameW(&c16, Some(&mut b)) } as usize {
        n if n > 0 && n < b.len() => PathBuf::from(OsString::from_wide(&b[..n])),
        _ => c.to_path_buf(),
    }
}
unsafe fn e_ele(canal: HANDLE, clientes: &[&str]) -> bool {
    let mut pid = 0;
    if GetNamedPipeClientProcessId(canal, &mut pid).is_err() {
        return false;
    }
    let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
    let (mut b, mut n) = ([0u16; 1024], 1024);
    let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
    let _ = CloseHandle(h);
    if r.is_err() {
        return false;
    }
    let quem = por_extenso(Path::new(&OsString::from_wide(&b[..n as usize])));
    let Ok(eu) = std::env::current_exe().map(|e| por_extenso(&e)) else { return false };
    clientes.iter().any(|c| quem.as_os_str().eq_ignore_ascii_case(eu.with_file_name(c)))
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::{Read, Write};
    #[test]
    fn nome_curto_e_o_mesmo_lugar() {
        let d = std::env::temp_dir().join(format!("winshell canal comprido {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("Programa com nome comprido.exe");
        std::fs::write(&p, b"x").unwrap();
        let p = por_extenso(&p);
        let mut b = [0u16; 1024];
        let n = unsafe { GetShortPathNameW(&HSTRING::from(p.as_os_str()), Some(&mut b)) } as usize;
        let curto = PathBuf::from(OsString::from_wide(&b[..n]));
        // Há discos sem nomes curtos; neles os dois já são iguais.
        assert_eq!(por_extenso(&curto), p, "{}", curto.display());
        // O que não existe fica como veio.
        assert_eq!(por_extenso(&d.join("nao ha.exe")), d.join("nao ha.exe"));
        // Um atalho de pasta não leva a comparação para outro lugar.
        let desvio = d.with_extension("desvio");
        if std::os::windows::fs::symlink_dir(&d, &desvio).is_ok() {
            assert_ne!(por_extenso(&desvio.join("Programa com nome comprido.exe")), p);
            std::fs::remove_dir(&desvio).unwrap();
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Um canal de verdade, neste processo: o programa certo entra; um com outro nome é recusado.
    #[test]
    fn so_entra_quem_e_esperado() {
        let eu = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        for (i, (cliente, entra)) in [(eu.as_str(), true), ("outro.exe", false)].into_iter().enumerate() {
            let nome = format!("winshell-teste-{}-{i}", std::process::id());
            let e = endereco(&nome);
            let l = std::thread::spawn(move || loop {
                if let Ok(mut f) = std::fs::OpenOptions::new().read(true).security_qos_flags(0x10000).open(&e) {
                    let mut b = [0u8; 16];
                    return f.read(&mut b).map(|n| b[..n].to_vec()).unwrap_or_default();
                }
                std::thread::sleep(Duration::from_millis(5));
            });
            let r = atender(&nome, &["nenhum.exe", cliente], Lado::SoFala);
            assert_eq!(r.is_ok(), entra);
            if let Ok(h) = r {
                use std::os::windows::io::FromRawHandle;
                let mut f = unsafe { File::from_raw_handle(h.0) };
                f.write_all(b"oi").unwrap();
                assert_eq!(l.join().unwrap(), b"oi");
            } else {
                assert!(l.join().unwrap().is_empty());
            }
        }
    }
}
