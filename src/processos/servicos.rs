//! Serviços do Windows: o que roda sem janela, mesmo antes de alguém entrar. Aqui se lê, inicia e para; não se cria nem se apaga.
//! `unsafe` aqui: o gerenciador de serviços do Windows. Cada handle aberto é fechado por `Aberto`.
use std::time::Duration;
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
    /// Um serviço pausado continua aberto: iniciar o Windows recusa.
    Continuar,
}
impl Pedido {
    pub const TODOS: [Pedido; 4] = [Pedido::Iniciar, Pedido::Parar, Pedido::Reiniciar, Pedido::Continuar];
    pub fn texto(self) -> &'static str {
        ["iniciar", "parar", "reiniciar", "continuar"][self as usize]
    }
    pub fn ler(t: &str) -> Option<Pedido> {
        Self::TODOS.into_iter().find(|p| p.texto() == t)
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

/// Como o serviço está e com que código ele parou, se parou.
fn agora(s: &Aberto) -> Result<(Situacao, u32)> {
    let mut b = [0u8; size_of::<SERVICE_STATUS_PROCESS>()];
    let mut n = 0;
    unsafe {
        QueryServiceStatusEx(s.0, SC_STATUS_PROCESS_INFO, Some(&mut b), &mut n)?;
        let e = std::ptr::read_unaligned(b.as_ptr() as *const SERVICE_STATUS_PROCESS);
        Ok((situacao(e.dwCurrentState), e.dwWin32ExitCode))
    }
}
/// Até 20 segundos, ou até dar para saber que não vem: quem devia rodar e aparece parado já caiu.
fn esperar(quer: Situacao, mut ler: impl FnMut() -> Result<(Situacao, u32)>, mut dormir: impl FnMut(Duration)) -> std::result::Result<(), Falha> {
    for _ in 0..134 {
        match ler()? {
            (s, _) if s == quer => return Ok(()),
            (Situacao::Parado, codigo) => return Err(Falha(Falha::CAIU | codigo & 0xFFFF)),
            _ => dormir(Duration::from_millis(150)),
        }
    }
    Err(Falha(ERROR_SERVICE_REQUEST_TIMEOUT.0))
}
/// Pode levar até 40 segundos: chame fora da janela. Quase todos pedem administrador.
pub fn fazer(nome: &str, p: Pedido) -> std::result::Result<(), Falha> {
    let g = gerente(SC_MANAGER_CONNECT)?;
    let acesso = SERVICE_QUERY_STATUS
        | match p {
            Pedido::Iniciar => SERVICE_START,
            Pedido::Parar => SERVICE_STOP,
            Pedido::Reiniciar => SERVICE_START | SERVICE_STOP,
            Pedido::Continuar => SERVICE_PAUSE_CONTINUE,
        };
    let s = abrir(&g, nome, acesso)?;
    let mandar = |c| unsafe { ControlService(s.0, c, &mut SERVICE_STATUS::default()) };
    let chegar = |quer| esperar(quer, || agora(&s), std::thread::sleep);
    if p == Pedido::Continuar {
        mandar(SERVICE_CONTROL_CONTINUE)?;
        return chegar(Situacao::Rodando);
    }
    if p != Pedido::Iniciar && agora(&s)?.0 != Situacao::Parado {
        mandar(SERVICE_CONTROL_STOP)?;
        chegar(Situacao::Parado)?;
    }
    if p != Pedido::Parar && agora(&s)?.0 != Situacao::Rodando {
        unsafe { StartServiceW(s.0, None) }?;
        chegar(Situacao::Rodando)?;
    }
    Ok(())
}
/// Código do Windows, para passar de um processo a outro e virar frase no fim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Falha(pub u32);
impl Falha {
    /// O código é do próprio serviço, que iniciou e parou logo.
    const CAIU: u32 = 1 << 29;
}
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
        if self.0 & Falha::CAIU != 0 {
            return match self.0 & 0xFFFF {
                0 => t!("It started and then stopped by itself. Some services only run while there's work for them.").into(),
                e => tf!("It started, but stopped right away: {}"; motivo(WIN32_ERROR(e))) + ".",
            };
        }
        match WIN32_ERROR(self.0) {
            ERROR_ACCESS_DENIED => t!("Windows protects this service and won't let anyone change it.").into(),
            ERROR_DEPENDENT_SERVICES_RUNNING => t!("Other running services need this one. Stop those first.").into(),
            ERROR_SERVICE_DISABLED => t!("This service is disabled.").into(),
            ERROR_INVALID_SERVICE_CONTROL | ERROR_SERVICE_CANNOT_ACCEPT_CTRL => t!("This service can't be stopped.").into(),
            ERROR_SERVICE_REQUEST_TIMEOUT => t!("The service didn't respond in time.").into(),
            ERROR_SERVICE_DOES_NOT_EXIST => t!("This service no longer exists.").into(),
            e => tf!("Windows refused: {}"; motivo(e)) + ".",
        }
    }
}
/// Como o Windows explica o código, ou o número dele se nem o Windows souber.
fn motivo(e: WIN32_ERROR) -> String {
    let m = e.to_hresult().message();
    match m.trim().trim_end_matches('.') {
        "" => tf!("Error {}"; e.0),
        m => m.into(),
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
        for p in Pedido::TODOS {
            assert_eq!(Pedido::ler(p.texto()), Some(p));
        }
        assert_eq!(Pedido::ler("apagar"), None);
    }
    /// Cada recusa comum tem uma explicação nossa, diferente das outras, e sem o número.
    #[test]
    fn recusas_comuns() {
        let codigos = [ERROR_ACCESS_DENIED, ERROR_DEPENDENT_SERVICES_RUNNING, ERROR_SERVICE_DISABLED, ERROR_INVALID_SERVICE_CONTROL, ERROR_SERVICE_REQUEST_TIMEOUT, ERROR_SERVICE_DOES_NOT_EXIST];
        let frases: std::collections::HashSet<String> = codigos.iter().map(|c| Falha(c.0).frase()).collect();
        assert_eq!(frases.len(), codigos.len());
        assert!(frases.iter().all(|f| f.ends_with('.') && !f.contains("Windows recusou") && !f.chars().any(|c| c.is_ascii_digit())), "{frases:?}");
        assert_eq!(Falha(ERROR_SERVICE_CANNOT_ACCEPT_CTRL.0).frase(), Falha(ERROR_INVALID_SERVICE_CONTROL.0).frase());
        // Só a falta de acesso vale a pena tentar de novo como administrador, e as outras contam o que o Windows disse.
        assert!(codigos.iter().all(|c| Falha(c.0).sem_acesso() == (*c == ERROR_ACCESS_DENIED)));
        assert!(Falha(ERROR_SERVICE_DATABASE_LOCKED.0).frase().len() > 30);
    }
    /// Lê uma por vez, e a última se repete. Devolve também quanto teria dormido.
    fn espera(quer: Situacao, vistas: &[(Situacao, u32)]) -> (std::result::Result<(), Falha>, Duration) {
        let (mut i, mut total) = (0, Duration::ZERO);
        let ler = || {
            i += 1;
            Ok(vistas[(i - 1).min(vistas.len() - 1)])
        };
        let r = esperar(quer, ler, |d| total += d);
        (r, total)
    }
    #[test]
    fn nao_espera_por_quem_ja_caiu() {
        use Situacao::*;
        let um = Duration::from_millis(150);
        assert_eq!(espera(Rodando, &[(Mudando, 0), (Rodando, 0)]), (Ok(()), um));
        let (r, t) = espera(Rodando, &[(Mudando, 0), (Mudando, 0), (Parado, 1067)]);
        assert_eq!((r, t), (Err(Falha(Falha::CAIU | 1067)), um * 2));
        // Com o código 5, ele caiu por falta de acesso a alguma coisa dele: pedir administrador de novo não muda nada.
        assert!(!espera(Rodando, &[(Parado, 5)]).0.unwrap_err().sem_acesso());
        // Parando, o que se espera é justamente vê-lo parado, com o código que for.
        assert_eq!(espera(Parado, &[(Rodando, 0), (Mudando, 0), (Parado, 1067)]), (Ok(()), um * 2));
        // Um que não responde cansa, e um que some conta por quê.
        let (r, t) = espera(Rodando, &[(Mudando, 0)]);
        assert!(r == Err(Falha(1053)) && t >= Duration::from_secs(20) && t < Duration::from_secs(21), "{t:?}");
        assert_eq!(esperar(Parado, || Err(ERROR_SERVICE_DOES_NOT_EXIST.into()), |_| {}), Err(Falha(1060)));
    }
    #[test]
    fn conta_por_que_ele_caiu() {
        let f = |c| Falha(Falha::CAIU | c).frase();
        assert!(f(0).contains("só rodam enquanto"), "{}", f(0));
        assert!(f(1067).starts_with("Ele iniciou, mas parou logo") && f(1067).len() > 50, "{}", f(1067));
        // Um código que o Windows não conhece aparece como número.
        assert!(f(64999).contains("64999") && Falha(64999).frase().contains("64999"), "{} {}", f(64999), Falha(64999).frase());
    }
}
