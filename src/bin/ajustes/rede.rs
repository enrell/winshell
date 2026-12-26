//! Rede: adaptadores, endereços, roteador, internet e tráfego. Só lê, e só o que o Windows já sabe: nada é enviado para testar.
//! `unsafe` aqui: listas que o Windows aloca, lidas enquanto valem e devolvidas na mesma função.
use crate::nucleo::{Canal, Novidade};
use std::{
    ffi::c_void,
    net::{Ipv4Addr, Ipv6Addr},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        NetworkManagement::{IpHelper::*, Ndis::*},
        Networking::{NetworkListManager::*, WinSock::*},
        System::Com::*,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tipo {
    Cabo,
    SemFio,
    Bluetooth,
    Celular,
    #[default]
    Virtual,
}
impl Tipo {
    pub fn nome(self) -> &'static str {
        [t!("Cable"), "Wi-Fi", "Bluetooth", t!("Mobile network"), t!("Virtual")][self as usize]
    }
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Adaptador {
    pub nome: String,
    pub modelo: String,
    pub tipo: Tipo,
    pub ligado: bool,
    /// Bits por segundo combinados com o outro lado.
    pub velocidade: u64,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub mac: String,
    pub gateway: String,
    pub dns: Vec<String>,
    pub automatico: bool,
    pub luid: u64,
    pub guid: GUID,
    pub metrica: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Internet {
    Sim,
    /// Há rede, mas o Windows não vê internet.
    SoLocal,
    /// Falta entrar em uma página, como em hotéis.
    Portal,
    #[default]
    Nao,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Categoria {
    Publica,
    Particular,
    Dominio,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Roteador {
    #[default]
    Nenhum,
    Responde,
    NaoResponde,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub adaptadores: Vec<Adaptador>,
    /// O adaptador por onde a internet sai.
    pub principal: Option<usize>,
    pub roteador: Roteador,
    pub internet: Internet,
    pub rede: String,
    pub categoria: Option<Categoria>,
    pub limitada: bool,
}
impl Estado {
    pub fn em_uso(&self) -> Option<&Adaptador> {
        self.principal.and_then(|i| self.adaptadores.get(i))
    }
}
/// Bytes por segundo que passaram agora.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Amostra {
    pub baixa: f64,
    pub sobe: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
    Mudou,
    Ver(bool),
}

/// Ip e máscara em texto. IPv6 de uso interno do cabo (fe80) não ajuda ninguém e fica de fora.
fn endereco(s: &SOCKET_ADDRESS) -> Option<(String, bool)> {
    if s.lpSockaddr.is_null() {
        return None;
    }
    unsafe {
        match (*s.lpSockaddr).sa_family {
            AF_INET => {
                let a = &*(s.lpSockaddr as *const SOCKADDR_IN);
                Some((Ipv4Addr::from(a.sin_addr.S_un.S_addr.to_ne_bytes()).to_string(), true))
            }
            AF_INET6 => {
                let a = &*(s.lpSockaddr as *const SOCKADDR_IN6);
                let ip = Ipv6Addr::from(a.sin6_addr.u.Byte);
                (ip.segments()[0] & 0xffc0 != 0xfe80 && ip.segments()[0] & 0xffc0 != 0xfec0).then(|| (ip.to_string(), false))
            }
            _ => None,
        }
    }
}
unsafe fn largo(p: PWSTR) -> String {
    if p.is_null() {
        String::new()
    } else {
        p.to_string().unwrap_or_default()
    }
}
fn hardware(luid: &NET_LUID_LH) -> bool {
    let mut r = MIB_IF_ROW2 { InterfaceLuid: *luid, ..Default::default() };
    unsafe { GetIfEntry2(&mut r).is_ok() && r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 }
}

fn adaptadores() -> Vec<Adaptador> {
    unsafe {
        let mut n = 32768u32;
        let mut b: Vec<u64>; // u64 alinha a estrutura
        loop {
            b = vec![0; n as usize / 8 + 1];
            match WIN32_ERROR(GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST,
                None,
                Some(b.as_mut_ptr() as _),
                &mut n,
            )) {
                ERROR_SUCCESS => break,
                ERROR_BUFFER_OVERFLOW if n < 1 << 22 => {}
                _ => return vec![],
            }
        }
        let mut v = vec![];
        let mut p = b.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(a) = p.as_ref() {
            p = a.Next;
            if a.IfType == IF_TYPE_SOFTWARE_LOOPBACK || a.IfType == IF_TYPE_TUNNEL {
                continue;
            }
            let modelo = largo(a.Description);
            let tipo = if !hardware(&a.Luid) {
                Tipo::Virtual
            } else if modelo.to_lowercase().contains("bluetooth") {
                Tipo::Bluetooth
            } else {
                match a.IfType {
                    IF_TYPE_IEEE80211 => Tipo::SemFio,
                    243 | 244 => Tipo::Celular,
                    _ => Tipo::Cabo,
                }
            };
            let (mut v4, mut v6, mut gw, mut dns) = (vec![], vec![], String::new(), vec![]);
            let mut u = a.FirstUnicastAddress;
            while let Some(x) = u.as_ref() {
                if let Some((ip, e4)) = endereco(&x.Address) {
                    if e4 {
                        v4.push(ip)
                    } else {
                        v6.push(ip)
                    }
                }
                u = x.Next;
            }
            let mut g = a.FirstGatewayAddress;
            while let Some(x) = g.as_ref() {
                if let Some((ip, e4)) = endereco(&x.Address) {
                    if e4 || gw.is_empty() {
                        gw = ip;
                    }
                }
                g = x.Next;
            }
            let mut d = a.FirstDnsServerAddress;
            while let Some(x) = d.as_ref() {
                if let Some((ip, _)) = endereco(&x.Address) {
                    if !dns.contains(&ip) {
                        dns.push(ip);
                    }
                }
                d = x.Next;
            }
            let ligado = a.OperStatus == IfOperStatusUp;
            let mac = a.PhysicalAddress[..(a.PhysicalAddressLength as usize).min(8)].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("-");
            let guid = a.AdapterName.to_string().ok().and_then(|t| GUID::try_from(t.trim_matches(['{', '}'])).ok()).unwrap_or_default();
            let velocidade = if ligado { a.ReceiveLinkSpeed.min(a.TransmitLinkSpeed) } else { 0 };
            v.push(Adaptador {
                nome: largo(a.FriendlyName),
                modelo,
                tipo,
                ligado,
                velocidade: if velocidade == u64::MAX { 0 } else { velocidade },
                ipv4: if ligado { v4 } else { vec![] },
                ipv6: if ligado { v6 } else { vec![] },
                mac,
                gateway: gw,
                dns,
                automatico: a.Anonymous2.Flags & IP_ADAPTER_DHCP_ENABLED != 0,
                luid: a.Luid.Value,
                guid,
                metrica: a.Ipv4Metric,
            });
        }
        v
    }
}
/// O Windows manda pela saída com roteador e menor custo.
fn principal(v: &[Adaptador]) -> Option<usize> {
    v.iter().enumerate().filter(|(_, a)| a.ligado && !a.gateway.is_empty()).min_by_key(|(_, a)| a.metrica).map(|(i, _)| i)
}

/// O roteador responde? Vem da tabela de vizinhos que o Windows já mantém.
fn vizinho(gw: &str, luid: u64) -> Roteador {
    let Ok(ip) = gw.parse::<Ipv4Addr>() else { return if gw.is_empty() { Roteador::Nenhum } else { Roteador::Responde } };
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIpNetTable2(AF_INET, &mut t).is_err() || t.is_null() {
            return Roteador::Responde;
        }
        let l = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // Sem linha na tabela não há prova de falha: só acusa quando o Windows tentou e não achou.
        let r = l
            .iter()
            .find(|r| r.InterfaceLuid.Value == luid && r.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes() == ip.octets())
            .is_none_or(|r| r.State != NlnsUnreachable && r.State != NlnsIncomplete);
        FreeMibTable(t as _);
        if r {
            Roteador::Responde
        } else {
            Roteador::NaoResponde
        }
    }
}
/// O que o Windows diz da internet, do nome da rede e se ela é pública.
fn do_windows(guid: GUID) -> Result<(Internet, String, Option<Categoria>)> {
    unsafe {
        let m: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let c = m.GetConnectivity()?.0;
        let (mut nome, mut cat) = (String::new(), None);
        let l = m.GetNetworkConnections()?;
        loop {
            let mut i = [None];
            let mut n = 0;
            if l.Next(&mut i, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(k) = i[0].take() else { break };
            if k.GetAdapterId().ok() == Some(guid) {
                let r = k.GetNetwork()?;
                nome = r.GetName().map(|b| b.display().to_string()).unwrap_or_default();
                cat = r.GetCategory().ok().map(|c| {
                    if c == NLM_NETWORK_CATEGORY_PRIVATE {
                        Categoria::Particular
                    } else if c == NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED {
                        Categoria::Dominio
                    } else {
                        Categoria::Publica
                    }
                });
                break;
            }
        }
        Ok((
            if c & (NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0) != 0 {
                Internet::Sim
            } else if c != 0 {
                Internet::SoLocal
            } else {
                Internet::Nao
            },
            nome,
            cat,
        ))
    }
}
/// Custo e página de entrada, do mesmo aviso que acorda esta linha de execução.
fn dica() -> NL_NETWORK_CONNECTIVITY_HINT {
    let mut h = NL_NETWORK_CONNECTIVITY_HINT::default();
    unsafe {
        let _ = GetNetworkConnectivityHint(&mut h);
    }
    h
}

pub fn ler() -> Estado {
    let v = adaptadores();
    let p = principal(&v);
    let h = dica();
    let (mut internet, rede, categoria) = do_windows(p.map(|i| v[i].guid).unwrap_or_default()).unwrap_or_default();
    if internet != Internet::Sim && h.ConnectivityLevel == NetworkConnectivityLevelHintConstrainedInternetAccess {
        internet = Internet::Portal;
    }
    Estado {
        roteador: p.map_or(Roteador::Nenhum, |i| vizinho(&v[i].gateway, v[i].luid)),
        principal: p,
        internet,
        rede,
        categoria,
        limitada: h.ConnectivityCost == NetworkConnectivityCostHintFixed || h.ConnectivityCost == NetworkConnectivityCostHintVariable,
        adaptadores: v,
    }
}
fn bytes(luid: u64) -> Option<(u64, u64)> {
    let mut r = MIB_IF_ROW2 { InterfaceLuid: NET_LUID_LH { Value: luid }, ..Default::default() };
    unsafe { GetIfEntry2(&mut r) }.is_ok().then_some((r.InOctets, r.OutOctets))
}
/// Entre duas leituras. Se o contador voltou (adaptador reiniciado), conta como zero.
pub fn ritmo(a: (u64, u64), b: (u64, u64), s: f64) -> Amostra {
    if s <= 0.0 {
        return Amostra::default();
    }
    Amostra { baixa: b.0.saturating_sub(a.0) as f64 / s, sobe: b.1.saturating_sub(a.1) as f64 / s }
}

/// Avisos do Windows de que algo na rede mudou. O remetente vive até o último aviso ser cancelado.
struct Avisos {
    h: Vec<HANDLE>,
    _tx: Box<Sender<Pedido>>,
}
unsafe extern "system" fn mudou_ip(c: *const c_void, _: *const MIB_IPINTERFACE_ROW, _: MIB_NOTIFICATION_TYPE) {
    let _ = (*(c as *const Sender<Pedido>)).send(Pedido::Mudou);
}
unsafe extern "system" fn mudou_endereco(c: *const c_void, _: *const MIB_UNICASTIPADDRESS_ROW, _: MIB_NOTIFICATION_TYPE) {
    let _ = (*(c as *const Sender<Pedido>)).send(Pedido::Mudou);
}
unsafe extern "system" fn mudou_internet(c: *const c_void, _: NL_NETWORK_CONNECTIVITY_HINT) {
    let _ = (*(c as *const Sender<Pedido>)).send(Pedido::Mudou);
}
impl Avisos {
    fn novo(tx: Sender<Pedido>) -> Avisos {
        let tx = Box::new(tx);
        let c = Some(&*tx as *const _ as *const c_void);
        let mut h = vec![HANDLE::default(); 3];
        unsafe {
            let _ = NotifyIpInterfaceChange(AF_UNSPEC, Some(mudou_ip), c, 0, &mut h[0]);
            let _ = NotifyUnicastIpAddressChange(AF_UNSPEC, Some(mudou_endereco), c, 0, &mut h[1]);
            let _ = NotifyNetworkConnectivityHintChange(Some(mudou_internet), c, 0, &mut h[2]);
        }
        Avisos { h, _tx: tx }
    }
}
impl Drop for Avisos {
    fn drop(&mut self) {
        for h in &self.h {
            if !h.is_invalid() {
                unsafe {
                    let _ = CancelMibChangeNotify2(*h);
                }
            }
        }
    }
}

pub fn iniciar(canal: &Canal, tx: Sender<Pedido>, rx: Receiver<Pedido>) {
    canal.rodar(move |c| {
        let _avisos = Avisos::novo(tx);
        laco(&mut ler, &mut bytes, &rx, c);
    });
}
pub fn laco(ler: &mut dyn FnMut() -> Estado, bytes: &mut dyn FnMut(u64) -> Option<(u64, u64)>, rx: &Receiver<Pedido>, canal: &Canal) {
    let mut e = ler();
    let mut ver = false;
    let mut antes: Option<(u64, (u64, u64), Instant)> = None;
    if !canal.mandar(Novidade::Rede(Box::new(e.clone()))) {
        return;
    }
    loop {
        // O tráfego não tem aviso: uma leitura por segundo, só com a página à vista.
        let r = if ver && e.principal.is_some() { rx.recv_timeout(Duration::from_secs(1)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match r {
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let Some(l) = e.em_uso().map(|a| a.luid) else { continue };
                let Some(b) = bytes(l) else {
                    antes = None;
                    continue;
                };
                let q = Instant::now();
                if let Some((k, a, t)) = antes {
                    if k == l && !canal.mandar(Novidade::Trafego(ritmo(a, b, (q - t).as_secs_f64()))) {
                        return;
                    }
                }
                antes = Some((l, b, q));
            }
            Ok(Pedido::Ver(v)) => {
                ver = v;
                antes = e.em_uso().and_then(|a| Some((a.luid, bytes(a.luid)?, Instant::now())));
            }
            Ok(p) => {
                if p == Pedido::Mudou {
                    std::thread::sleep(Duration::from_millis(250));
                }
                for p in rx.try_iter() {
                    if let Pedido::Ver(v) = p {
                        ver = v;
                    }
                }
                let n = ler();
                if n != e || p == Pedido::Reler {
                    e = n;
                    if !canal.mandar(Novidade::Rede(Box::new(e.clone()))) {
                        return;
                    }
                }
            }
        }
    }
}
/// 1000000000 vira "1 Gbps".
pub fn velocidade(b: u64) -> String {
    let v = b as f64;
    let (n, u) = if v >= 1e9 {
        (v / 1e9, "Gbps")
    } else if v >= 1e6 {
        (v / 1e6, "Mbps")
    } else {
        (v / 1e3, "Kbps")
    };
    format!("{} {u}", crate::pecas::numero(n, if (n - n.round()).abs() > 0.05 && n < 10.0 { 1 } else { 0 }))
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc;
    #[test]
    fn velocidades() {
        assert_eq!(velocidade(1_000_000_000), "1 Gbps");
        assert_eq!(velocidade(2_500_000_000), "2,5 Gbps");
        assert_eq!(velocidade(866_700_000), "867 Mbps");
    }
    #[test]
    fn ritmos() {
        assert_eq!(ritmo((0, 0), (2000, 500), 2.0), Amostra { baixa: 1000.0, sobe: 250.0 });
        assert_eq!(ritmo((9, 9), (1, 1), 1.0), Amostra::default());
        assert_eq!(ritmo((0, 0), (1, 1), 0.0), Amostra::default());
    }
    #[test]
    fn sai_pelo_mais_barato() {
        let a = |l: bool, g: &str, m| Adaptador { ligado: l, gateway: g.into(), metrica: m, ..Default::default() };
        assert_eq!(principal(&[a(true, "", 1), a(true, "1.1.1.1", 50), a(true, "1.1.1.1", 25), a(false, "1.1.1.1", 5)]), Some(2));
        assert_eq!(principal(&[]), None);
    }
    #[test]
    fn so_avisa_o_que_mudou() {
        let (tx, rx) = mpsc::channel();
        let (c, r) = crate::nucleo::canal_de_teste();
        for p in [Pedido::Mudou, Pedido::Reler] {
            tx.send(p).unwrap();
        }
        drop(tx);
        let mut n = 0;
        laco(
            &mut || {
                n += 1;
                Estado { rede: "Casa".into(), ..Default::default() }
            },
            &mut |_| None,
            &rx,
            &c,
        );
        drop(c);
        assert!(n >= 2);
        assert!(r.iter().count() <= 2);
    }
}
