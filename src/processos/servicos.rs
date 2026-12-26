//! Serviços do Windows: o que roda sem janela, mesmo antes de alguém entrar. Aqui se lê, inicia e para; não se cria nem se apaga.
//! `unsafe` aqui: o gerenciador de serviços do Windows. Cada handle aberto é fechado por `Aberto`.
use std::time::{Duration, Instant};
use windows::{
    core::*,
    Win32::{Foundation::*, System::Services::*},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Situacao {
    #[default]
    Parado,
    Rodando,
    Mudando,
    Pausado,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inicio {
    #[default]
    Desconhecido,
    Automatico,
    Manual,
    Desativado,
}
impl Inicio {
    pub fn nome(self) -> &'static str {
        match self {
            Inicio::Desconhecido => "",
            Inicio::Automatico => t!("With Windows"),
            Inicio::Manual => t!("When needed"),
            Inicio::Desativado => t!("Disabled"),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Servico {
    /// Nome curto, usado nos comandos.
    pub nome: String,
    pub titulo: String,
    pub pid: u32,
    pub situacao: Situacao,
    pub inicio: Inicio,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pedido {
    Iniciar,
    Parar,
    Reiniciar,
}
impl Pedido {
    pub fn texto(self) -> &'static str {
        ["iniciar", "parar", "reiniciar"][self as usize]
    }
    pub fn ler(t: &str) -> Option<Pedido> {
        [Pedido::Iniciar, Pedido::Parar, Pedido::Reiniciar].into_iter().find(|p| p.texto() == t)
    }
}

struct Aberto(SC_HANDLE);
impl Drop for Aberto {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}
fn gerente(acesso: u32) -> Result<Aberto> {
    unsafe { OpenSCManagerW(None, None, acesso).map(Aberto) }
}
fn abrir(g: &Aberto, nome: &str, acesso: u32) -> Result<Aberto> {
    unsafe { OpenServiceW(g.0, &HSTRING::from(nome), acesso).map(Aberto) }
}

/// Todos os serviços, sem o modo de início, que custa uma consulta por serviço: veja `inicio`.
pub fn listar() -> Vec<Servico> {
    let Ok(g) = gerente(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE) else { return vec![] };
    let (mut falta, mut n) = (0, 0);
    let mut b: Vec<u64> = vec![0; 1 << 15];
    loop {
        // SAFETY: `b` tem o alinhamento da estrutura, e os textos apontam para dentro dele.
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(b.as_mut_ptr() as *mut u8, b.len() * 8);
            let r = EnumServicesStatusExW(g.0, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, Some(bytes), &mut falta, &mut n, None, PCWSTR::null());
            if r.is_ok() {
                return std::slice::from_raw_parts(b.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, n as usize)
                    .iter()
                    .map(|s| Servico {
                        nome: s.lpServiceName.to_string().unwrap_or_default(),
                        titulo: s.lpDisplayName.to_string().unwrap_or_default(),
                        pid: s.ServiceStatusProcess.dwProcessId,
                        situacao: situacao(s.ServiceStatusProcess.dwCurrentState),
                        inicio: Inicio::Desconhecido,
                    })
                    .collect();
            }
        }
        if falta == 0 || b.len() > 1 << 20 {
            return vec![];
        }
        b = vec![0; b.len() + falta as usize / 8 + 1024];
    }
}
fn situacao(s: SERVICE_STATUS_CURRENT_STATE) -> Situacao {
    match s {
        SERVICE_RUNNING => Situacao::Rodando,
        SERVICE_STOPPED => Situacao::Parado,
        SERVICE_PAUSED => Situacao::Pausado,
        _ => Situacao::Mudando,
    }
}
pub fn inicio(nome: &str) -> Inicio {
    let ler = || -> Result<Inicio> {
        let g = gerente(SC_MANAGER_CONNECT)?;
        let s = abrir(&g, nome, SERVICE_QUERY_CONFIG)?;
        let mut b = vec![0u64; 1024]; // 8 KB é o máximo que esta consulta devolve
        let mut n = 0;
        unsafe {
            QueryServiceConfigW(s.0, Some(b.as_mut_ptr() as _), 8192, &mut n)?;
            Ok(match (*(b.as_ptr() as *const QUERY_SERVICE_CONFIGW)).dwStartType {
                SERVICE_AUTO_START | SERVICE_BOOT_START | SERVICE_SYSTEM_START => Inicio::Automatico,
                SERVICE_DEMAND_START => Inicio::Manual,
                SERVICE_DISABLED => Inicio::Desativado,
                _ => Inicio::Desconhecido,
            })
        }
    };
    ler().unwrap_or_default()
}
/// A explicação que o próprio serviço traz.
pub fn descricao(nome: &str) -> String {
    let ler = || -> Result<String> {
        let g = gerente(SC_MANAGER_CONNECT)?;
        let s = abrir(&g, nome, SERVICE_QUERY_CONFIG)?;
        let mut b = vec![0u64; 1024];
        let mut n = 0;
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(b.as_mut_ptr() as *mut u8, 8192);
            QueryServiceConfig2W(s.0, SERVICE_CONFIG_DESCRIPTION, Some(bytes), &mut n)?;
            let p = (*(b.as_ptr() as *const SERVICE_DESCRIPTIONW)).lpDescription;
            Ok(if p.is_null() { String::new() } else { p.to_string().unwrap_or_default() })
        }
    };
    ler().unwrap_or_default()
}

fn agora(s: &Aberto) -> Result<Situacao> {
    let mut b = [0u8; size_of::<SERVICE_STATUS_PROCESS>()];
    let mut n = 0;
    unsafe {
        QueryServiceStatusEx(s.0, SC_STATUS_PROCESS_INFO, Some(&mut b), &mut n)?;
        Ok(situacao(std::ptr::read_unaligned(b.as_ptr() as *const SERVICE_STATUS_PROCESS).dwCurrentState))
    }
}
fn esperar(s: &Aberto, quer: Situacao) -> Result<()> {
    let t = Instant::now();
    while agora(s)? != quer {
        if t.elapsed() > Duration::from_secs(20) {
            return Err(ERROR_SERVICE_REQUEST_TIMEOUT.into());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Ok(())
}
/// Pode levar até 40 segundos: chame fora da janela. Quase todos pedem administrador.
pub fn fazer(nome: &str, p: Pedido) -> std::result::Result<(), Falha> {
    let g = gerente(SC_MANAGER_CONNECT)?;
    let acesso = SERVICE_QUERY_STATUS
        | match p {
            Pedido::Iniciar => SERVICE_START,
            Pedido::Parar => SERVICE_STOP,
            Pedido::Reiniciar => SERVICE_START | SERVICE_STOP,
        };
    let s = abrir(&g, nome, acesso)?;
    if p != Pedido::Iniciar && agora(&s)? != Situacao::Parado {
        let mut e = SERVICE_STATUS::default();
        unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut e) }?;
        esperar(&s, Situacao::Parado)?;
    }
    if p != Pedido::Parar && agora(&s)? != Situacao::Rodando {
        unsafe { StartServiceW(s.0, None) }?;
        esperar(&s, Situacao::Rodando)?;
    }
    Ok(())
}
/// Código do Windows, para passar de um processo a outro e virar frase no fim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Falha(pub u32);
impl From<Error> for Falha {
    fn from(e: Error) -> Self {
        Falha(e.code().0 as u32 & 0xFFFF)
    }
}
impl Falha {
    pub fn sem_acesso(self) -> bool {
        self.0 == ERROR_ACCESS_DENIED.0
    }
    pub fn frase(self) -> String {
        match WIN32_ERROR(self.0) {
            ERROR_ACCESS_DENIED => t!("Windows protects this service and won't let anyone change it.").into(),
            ERROR_DEPENDENT_SERVICES_RUNNING => t!("Other running services need this one. Stop those first.").into(),
            ERROR_SERVICE_DISABLED => t!("This service is disabled.").into(),
            ERROR_INVALID_SERVICE_CONTROL | ERROR_SERVICE_CANNOT_ACCEPT_CTRL => t!("This service can't be stopped.").into(),
            ERROR_SERVICE_REQUEST_TIMEOUT => t!("The service didn't respond in time.").into(),
            ERROR_SERVICE_DOES_NOT_EXIST => t!("This service no longer exists.").into(),
            e => tf!("Windows refused: {}"; e.to_hresult().message().trim_end_matches('.')) + ".",
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn le_os_servicos() {
        let v = listar();
        assert!(v.len() > 50 && v.iter().any(|s| s.situacao == Situacao::Rodando && s.pid > 0));
        let e = v.iter().find(|s| s.nome.eq_ignore_ascii_case("EventLog")).unwrap();
        assert_eq!(inicio(&e.nome), Inicio::Automatico);
        assert!(descricao(&e.nome).len() > 20 && !descricao(&e.nome).starts_with('@'));
    }
    #[test]
    fn recusa_com_frase() {
        let f = fazer("winshell-nao-existe", Pedido::Parar).unwrap_err();
        assert!(!f.sem_acesso() && f.frase().contains("não existe"));
        assert_eq!(Pedido::ler("parar"), Some(Pedido::Parar));
        assert_eq!(Pedido::ler("apagar"), None);
    }
}
