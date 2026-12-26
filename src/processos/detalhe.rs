//! O que se lê só do processo escolhido: comando, conta, prioridade, quem assinou e com quem ele está conectado.
//! `unsafe` aqui: consultas ao Windows com blocos reservados por nós; o tamanho é conferido antes de cada leitura.
use super::{acoes::*, leitura::texto_do_executavel, Id};
use crate::arquivo::Assinatura;
use std::{collections::HashMap, ffi::c_void, net::*};
use windows::{
    core::*,
    Win32::{Foundation::*, NetworkManagement::IpHelper::*, Security::*, System::Threading::*},
};

windows::core::link!("ntdll.dll" "system" fn NtQueryInformationProcess(processo: HANDLE, classe: i32, dados: *mut c_void, tamanho: u32, devolvido: *mut u32) -> i32);

#[derive(Clone, Debug, Default)]
pub struct Detalhe {
    pub comando: String,
    pub conta: String,
    pub administrador: Option<bool>,
    pub prioridade: Option<Prioridade>,
    pub economizando: bool,
    pub conexoes: Vec<Conexao>,
}
/// O que se sabe do arquivo do programa.
#[derive(Clone, Debug)]
pub struct Ficha {
    pub empresa: String,
    pub versao: String,
    pub assinatura: Assinatura,
}
/// Lê o arquivo inteiro para conferir a assinatura: chame fora da janela e guarde.
pub fn ficha(caminho: &str) -> Ficha {
    let mut t = texto_do_executavel(caminho, &["CompanyName", "FileVersion"]);
    Ficha { versao: t.pop().unwrap_or_default(), empresa: t.pop().unwrap_or_default(), assinatura: crate::arquivo::examinar(caminho).assinatura }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conexao {
    pub pid: u32,
    pub local: SocketAddr,
    pub remoto: SocketAddr,
    pub estado: u32,
}
impl Conexao {
    /// Fica dentro deste PC.
    pub fn interna(&self) -> bool {
        self.remoto.ip().to_canonical().is_loopback()
    }
    pub fn aberta(&self) -> bool {
        self.estado == 5
    }
}

/// `ids` são todos os processos da linha; o primeiro é o principal.
pub fn detalhe(ids: &[Id]) -> Detalhe {
    let mut d = Detalhe::default();
    let Some(principal) = ids.first() else { return d };
    if let Ok(q) = conferir(*principal) {
        d.comando = comando(q.0);
        (d.conta, d.administrador) = conta(q.0);
        d.prioridade = Prioridade::de(q.0);
        d.economizando = economizando(q.0);
    }
    d.conexoes = conexoes().into_iter().filter(|c| ids.iter().any(|i| i.pid == c.pid)).collect();
    d.conexoes.sort_by_key(|c| (!c.aberta(), c.interna(), c.remoto));
    d
}

fn comando(h: HANDLE) -> String {
    let mut n = 0;
    unsafe {
        NtQueryInformationProcess(h, 60, std::ptr::null_mut(), 0, &mut n);
        if !(16..=1 << 17).contains(&n) {
            return String::new();
        }
        let mut b = vec![0u64; n as usize / 8 + 1];
        if NtQueryInformationProcess(h, 60, b.as_mut_ptr() as _, n, &mut n) != 0 {
            return String::new();
        }
        // Um UNICODE_STRING seguido do próprio texto.
        let u = &*(b.as_ptr() as *const UNICODE_STRING);
        let (inicio, p, l) = (b.as_ptr() as usize, u.Buffer.0 as usize, u.Length as usize);
        if p < inicio || p + l > inicio + b.len() * 8 {
            return String::new();
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(u.Buffer.0, l / 2))
    }
}
fn conta(h: HANDLE) -> (String, Option<bool>) {
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(h, TOKEN_QUERY, &mut t).is_err() {
            return (String::new(), None);
        }
        let t = Aberto(t);
        let mut e = TOKEN_ELEVATION::default();
        let mut n = 0;
        let elevado = GetTokenInformation(t.0, TokenElevation, Some(&mut e as *mut _ as _), size_of_val(&e) as u32, &mut n).is_ok().then_some(e.TokenIsElevated != 0);
        let mut b = [0u64; 32];
        if GetTokenInformation(t.0, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n).is_err() {
            return (String::new(), elevado);
        }
        let sid = (*(b.as_ptr() as *const TOKEN_USER)).User.Sid;
        let (mut nome, mut dominio) = ([0u16; 256], [0u16; 256]);
        let (mut ln, mut ld, mut uso) = (256, 256, SID_NAME_USE::default());
        let r = LookupAccountSidW(None, sid, Some(PWSTR(nome.as_mut_ptr())), &mut ln, Some(PWSTR(dominio.as_mut_ptr())), &mut ld, &mut uso);
        (if r.is_ok() { String::from_utf16_lossy(&nome[..(ln as usize).min(256)]) } else { String::new() }, elevado)
    }
}

/// Uma tabela TCP inteira. As linhas começam 4 bytes depois do início, logo após a quantidade.
fn tabela<T: Copy>(familia: u32) -> Vec<T> {
    unsafe {
        let mut n = 0;
        for _ in 0..4 {
            let mut b = vec![0u32; n as usize / 4 + 1];
            let r = GetExtendedTcpTable((n > 0).then_some(b.as_mut_ptr() as _), &mut n, false, familia, TCP_TABLE_OWNER_PID_CONNECTIONS, 0);
            if r == 0 && b.len() > 1 {
                let quantas = (b[0] as usize).min((b.len() * 4 - 4) / size_of::<T>());
                return std::slice::from_raw_parts(b.as_ptr().add(1) as *const T, quantas).to_vec();
            }
            if r != ERROR_INSUFFICIENT_BUFFER.0 {
                return vec![];
            }
            n += 4096; // a tabela pode crescer entre uma chamada e outra
        }
        vec![]
    }
}
fn porta(p: u32) -> u16 {
    u16::from_be(p as u16)
}
pub fn conexoes() -> Vec<Conexao> {
    let v4 = |a: u32, p| SocketAddr::from((Ipv4Addr::from(a.to_ne_bytes()), porta(p)));
    let v6 = |a: [u8; 16], p| SocketAddr::from((Ipv6Addr::from(a).to_canonical(), porta(p)));
    let mut v: Vec<Conexao> = tabela::<MIB_TCPROW_OWNER_PID>(2)
        .into_iter()
        .map(|l| Conexao { pid: l.dwOwningPid, local: v4(l.dwLocalAddr, l.dwLocalPort), remoto: v4(l.dwRemoteAddr, l.dwRemotePort), estado: l.dwState })
        .collect();
    v.extend(tabela::<MIB_TCP6ROW_OWNER_PID>(23).into_iter().map(|l| Conexao {
        pid: l.dwOwningPid,
        local: v6(l.ucLocalAddr, l.dwLocalPort),
        remoto: v6(l.ucRemoteAddr, l.dwRemotePort),
        estado: l.dwState,
    }));
    v
}
/// Quantas conexões abertas com outros computadores cada processo tem.
pub(super) fn por_processo() -> HashMap<u32, u32> {
    let mut m = HashMap::new();
    for c in conexoes().iter().filter(|c| c.aberta() && !c.interna()) {
        *m.entry(c.pid).or_default() += 1;
    }
    m
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn le_este_processo() {
        let eu = crate::processos::leitura::brutos().into_iter().find(|b| b.id.pid == std::process::id()).unwrap().id;
        let d = detalhe(&[eu]);
        assert!(d.comando.contains(".exe"), "{}", d.comando);
        assert!(d.conta.eq_ignore_ascii_case(&std::env::var("USERNAME").unwrap()));
        assert!(d.administrador.is_some() && d.prioridade.is_some());
        let f = ficha(r"C:\Windows\System32\ping.exe");
        assert!(f.empresa.contains("Microsoft") && !f.versao.is_empty());
        assert!(matches!(f.assinatura, Assinatura::Valida { microsoft: true, .. }));
        let outro = detalhe(&[Id { criacao: 1, ..eu }]);
        assert!(outro.comando.is_empty() && outro.conta.is_empty());
    }
    #[test]
    fn ve_a_conexao_que_abrimos() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let v = conexoes();
        let minha = v.iter().find(|x| x.local == c.local_addr().unwrap()).unwrap();
        assert!(minha.pid == std::process::id() && minha.remoto == l.local_addr().unwrap() && minha.aberta() && minha.interna());
    }
}
