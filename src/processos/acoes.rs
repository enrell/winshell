//! O que dá para fazer com um processo. Tudo confere antes, no mesmo handle, se ele ainda é quem você escolheu.
//! `unsafe` aqui: abrir e mexer em processos. Os essenciais para o Windows são sempre recusados.
use super::Id;
use std::time::{Duration, Instant};
use windows::{
    core::*,
    Win32::{Foundation::*, Security::*, System::Threading::*},
};

windows::core::link!("ntdll.dll" "system" fn NtSuspendProcess(processo: HANDLE) -> i32);
windows::core::link!("ntdll.dll" "system" fn NtResumeProcess(processo: HANDLE) -> i32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recusa {
    JaTerminou,
    Essencial,
    SemAcesso,
    Outra(String),
}
impl From<Error> for Recusa {
    fn from(e: Error) -> Self {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            Recusa::SemAcesso
        } else if e.code() == ERROR_INVALID_PARAMETER.to_hresult() {
            Recusa::JaTerminou
        } else {
            Recusa::Outra(e.message())
        }
    }
}
pub(super) struct Aberto(pub HANDLE);
impl Drop for Aberto {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// Abre só para consulta, conferindo que é o mesmo processo.
pub(super) fn conferir(id: Id) -> std::result::Result<Aberto, Recusa> {
    unsafe {
        let q = Aberto(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id.pid)?);
        let (mut c, mut s, mut k, mut u) = Default::default();
        GetProcessTimes(q.0, &mut c, &mut s, &mut k, &mut u)?;
        if ((c.dwHighDateTime as i64) << 32 | c.dwLowDateTime as i64) != id.criacao {
            return Err(Recusa::JaTerminou);
        }
        // Terminado, ele ainda abre enquanto alguém guardar um handle dele, e recusaria tudo como "sem acesso".
        if acabou(q.0) {
            return Err(Recusa::JaTerminou);
        }
        Ok(q)
    }
}
fn acabou(h: HANDLE) -> bool {
    let mut codigo = 0;
    unsafe { GetExitCodeProcess(h, &mut codigo) }.is_ok() && codigo != STILL_ACTIVE.0 as u32
}
/// Já foi encerrado, mas ainda está na lista: alguma linha dele não saiu de dentro do Windows.
pub(super) fn acabando(pid: u32) -> bool {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.is_ok_and(|h| acabou(Aberto(h).0))
}
/// Espera os processos saírem de verdade e devolve os que ficaram. Encerrar é um pedido: quem está dentro de um driver que não
/// responde só sai quando ele soltar.
pub fn sobrou(ids: &[Id], ate: Duration) -> Vec<Id> {
    let fim = Instant::now() + ate;
    loop {
        let v: Vec<Id> = super::leitura::brutos().into_iter().map(|b| b.id).filter(|i| ids.contains(i)).collect();
        if v.is_empty() || Instant::now() >= fim {
            return v;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}
/// Com administrador, alcança também os processos de outras contas que recusam até ele. Os protegidos pelo Windows continuam fora.
pub fn alcancar_todos() {
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut t).is_err() {
            return;
        }
        let t = Aberto(t);
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        if LookupPrivilegeValueW(None, SE_DEBUG_NAME, &mut p.Privileges[0].Luid).is_ok() {
            let _ = AdjustTokenPrivileges(t.0, false, Some(&p), 0, None, None);
        }
    }
}
fn com(id: Id, acesso: PROCESS_ACCESS_RIGHTS, f: impl FnOnce(HANDLE) -> Result<()>) -> std::result::Result<(), Recusa> {
    if id.pid <= 4 {
        return Err(Recusa::Essencial);
    }
    // Aberto até o fim: assim o número não é reaproveitado entre a conferência e a ação.
    let q = conferir(id)?;
    unsafe {
        let mut critico = BOOL(0);
        IsProcessCritical(q.0, &mut critico)?;
        if critico.as_bool() {
            return Err(Recusa::Essencial);
        }
        let h = Aberto(OpenProcess(acesso, false, id.pid)?);
        Ok(f(h.0)?)
    }
}

pub fn encerrar(id: Id) -> std::result::Result<(), Recusa> {
    com(id, PROCESS_TERMINATE, |h| unsafe { TerminateProcess(h, 1) })
}

/// Parados, estes travam a tela, o teclado ou o próprio Windows.
const SEM_PAUSA: [&str; 14] = [
    "dwm.exe", "winlogon.exe", "explorer.exe", "ctfmon.exe", "sihost.exe", "fontdrvhost.exe", "csrss.exe", "lsass.exe", "conhost.exe", "taskhostw.exe",
    "textinputhost.exe", "winshell.exe", "winshell-tarefas.exe", "audiodg.exe",
];
pub fn pode_pausar(nome: &str, sessao: u32) -> bool {
    sessao != 0 && !SEM_PAUSA.contains(&nome.to_ascii_lowercase().as_str())
}
/// Congela ou solta. Quem chama confere antes `pode_pausar`; aqui se confere de novo pelo nome do arquivo.
pub fn pausar(id: Id, sim: bool) -> std::result::Result<(), Recusa> {
    let c = super::caminho(id.pid);
    if sim && (id.pid == std::process::id() || !pode_pausar(crate::comando::nome_do_arquivo(&c), 1)) {
        return Err(Recusa::Essencial);
    }
    com(id, PROCESS_SUSPEND_RESUME, |h| unsafe { NTSTATUS(if sim { NtSuspendProcess(h) } else { NtResumeProcess(h) }).ok() })
}

/// Quem passa na frente quando o processador está cheio. "Tempo real" fica de fora: pode travar o mouse e o teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prioridade {
    Alta,
    Acima,
    Normal,
    Abaixo,
    Baixa,
}
impl Prioridade {
    pub const TODAS: [Prioridade; 5] = [Prioridade::Alta, Prioridade::Acima, Prioridade::Normal, Prioridade::Abaixo, Prioridade::Baixa];
    pub fn nome(self) -> &'static str {
        [t!("High"), t!("Above normal"), t!("Normal"), t!("Below normal"), t!("Low")][self as usize]
    }
    fn classe(self) -> PROCESS_CREATION_FLAGS {
        [HIGH_PRIORITY_CLASS, ABOVE_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, IDLE_PRIORITY_CLASS][self as usize]
    }
    pub(super) fn de(h: HANDLE) -> Option<Prioridade> {
        let c = unsafe { GetPriorityClass(h) };
        Self::TODAS.into_iter().find(|p| p.classe().0 == c)
    }
}
pub fn por_prioridade(id: Id, p: Prioridade) -> std::result::Result<(), Recusa> {
    com(id, PROCESS_SET_INFORMATION, |h| unsafe { SetPriorityClass(h, p.classe()) })
}
/// Modo eficiência do Windows 11: roda nos núcleos econômicos e devagar, por último na fila.
pub fn economizar(id: Id, sim: bool) -> std::result::Result<(), Recusa> {
    let v = PROCESS_POWER_THROTTLING_STATE { Version: 1, ControlMask: sim as u32, StateMask: sim as u32 };
    com(id, PROCESS_SET_INFORMATION, |h| unsafe {
        SetProcessInformation(h, ProcessPowerThrottling, &v as *const _ as _, size_of_val(&v) as u32)?;
        SetPriorityClass(h, if sim { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS })
    })
}
pub(super) fn economizando(h: HANDLE) -> bool {
    let mut v = PROCESS_POWER_THROTTLING_STATE { Version: 1, ..Default::default() };
    unsafe { GetProcessInformation(h, ProcessPowerThrottling, &mut v as *mut _ as _, size_of_val(&v) as u32).is_ok() && v.ControlMask & v.StateMask & 1 != 0 }
}

/// Uma ação, para repetir com administrador. `acao` e `ler` são uma o inverso da outra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    Encerrar,
    /// O mesmo fim, sem deixar nenhuma barreira que dê para passar, e conferindo até ele sair.
    Forcar,
    Pausar(bool),
    Prioridade(Prioridade),
    Economizar(bool),
}
impl Acao {
    pub fn fazer(self, id: Id) -> std::result::Result<(), Recusa> {
        match self {
            Acao::Encerrar | Acao::Forcar => encerrar(id),
            Acao::Pausar(s) => pausar(id, s),
            Acao::Prioridade(p) => por_prioridade(id, p),
            Acao::Economizar(s) => economizar(id, s),
        }
    }
    pub fn texto(self) -> String {
        match self {
            Acao::Encerrar => "encerrar".into(),
            Acao::Forcar => "forcar".into(),
            Acao::Pausar(s) => format!("pausar={}", s as u8),
            Acao::Prioridade(p) => format!("prioridade={}", p as u8),
            Acao::Economizar(s) => format!("economizar={}", s as u8),
        }
    }
    pub fn ler(t: &str) -> Option<Acao> {
        if t == "encerrar" {
            return Some(Acao::Encerrar);
        }
        if t == "forcar" {
            return Some(Acao::Forcar);
        }
        let (n, v) = t.split_once('=')?;
        let v: usize = v.parse().ok()?;
        Some(match (n, v) {
            ("pausar", 0..=1) => Acao::Pausar(v == 1),
            ("economizar", 0..=1) => Acao::Economizar(v == 1),
            ("prioridade", v) => Acao::Prioridade(*Prioridade::TODAS.get(v)?),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::processos::{leitura::brutos, Medidor};
    use std::process::{Child, Command, Stdio};
    /// Um `ping` nosso, que dura 30 segundos se ninguém o encerrar.
    fn cobaia() -> (Child, Id) {
        let f = Command::new(r"C:\Windows\System32\ping.exe").args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        let id = brutos().into_iter().find(|b| b.id.pid == f.id()).unwrap().id;
        (f, id)
    }
    #[test]
    fn so_mexe_no_processo_certo() {
        let (mut f, id) = cobaia();
        let outro = Id { criacao: id.criacao + 1, ..id };
        for a in [Acao::Encerrar, Acao::Pausar(true), Acao::Prioridade(Prioridade::Baixa), Acao::Economizar(true)] {
            assert_eq!(a.fazer(outro), Err(Recusa::JaTerminou));
        }
        assert!(f.try_wait().unwrap().is_none());
        encerrar(id).unwrap();
        assert_eq!(f.wait().unwrap().code(), Some(1));
        assert_eq!(encerrar(id), Err(Recusa::JaTerminou));
    }
    /// Pausado, ele não responde a nada. É o mais perto de um programa travado que dá para fabricar.
    #[test]
    fn forca_o_parado_e_confere_que_saiu() {
        let (mut f, id) = cobaia();
        pausar(id, true).unwrap();
        assert!(!acabando(id.pid));
        assert_eq!(sobrou(&[id], Duration::from_millis(80)), [id]);
        Acao::Forcar.fazer(id).unwrap();
        // `f` ainda segura o processo: ele acabou, mas não conta como preso porque saiu da lista.
        assert!(sobrou(&[id], Duration::from_secs(5)).is_empty());
        assert!(acabando(id.pid));
        let _ = f.wait();
    }
    #[test]
    fn pausa_e_muda_a_prioridade() {
        let (mut f, id) = cobaia();
        let visto = |m: &mut Medidor| m.medir().processos.into_iter().find(|p| p.id == id).unwrap().pausado;
        let mut m = Medidor::default();
        // Cada thread só se suspende quando for escalonada: com a máquina cheia, isso leva um instante.
        let chega = |m: &mut Medidor, sim: bool| {
            let fim = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while visto(m) != sim {
                assert!(std::time::Instant::now() < fim, "pausado não chegou a {sim}");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        chega(&mut m, false);
        pausar(id, true).unwrap();
        chega(&mut m, true);
        pausar(id, false).unwrap();
        chega(&mut m, false);
        por_prioridade(id, Prioridade::Abaixo).unwrap();
        let h = conferir(id).unwrap();
        assert_eq!(Prioridade::de(h.0), Some(Prioridade::Abaixo));
        economizar(id, true).unwrap();
        assert!(economizando(h.0) && Prioridade::de(h.0) == Some(Prioridade::Baixa));
        economizar(id, false).unwrap();
        assert!(!economizando(h.0) && Prioridade::de(h.0) == Some(Prioridade::Normal));
        encerrar(id).unwrap();
        let _ = f.wait();
    }
    #[test]
    fn recusa_os_essenciais() {
        assert_eq!(encerrar(Id { pid: 4, criacao: 0 }), Err(Recusa::Essencial));
        let eu = brutos().into_iter().find(|b| b.id.pid == std::process::id()).unwrap().id;
        assert_eq!(pausar(eu, true), Err(Recusa::Essencial));
        assert!(!pode_pausar("DWM.exe", 1) && !pode_pausar("svchost.exe", 0) && pode_pausar("firefox.exe", 1));
    }
    #[test]
    fn ida_e_volta() {
        let mut v = vec![Acao::Encerrar, Acao::Forcar, Acao::Pausar(true), Acao::Pausar(false), Acao::Economizar(true), Acao::Economizar(false)];
        v.extend(Prioridade::TODAS.map(Acao::Prioridade));
        for a in v {
            assert_eq!(Acao::ler(&a.texto()), Some(a));
        }
        for t in ["", "prioridade=5", "pausar=2", "pausar", "apagar=1", "prioridade=-1"] {
            assert_eq!(Acao::ler(t), None, "{t}");
        }
    }
}
