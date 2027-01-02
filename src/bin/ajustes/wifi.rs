//! Wi-Fi: redes à vista e conexão nas que o Windows já conhece. Senha nova só pela tela do Windows.
//! `unsafe` aqui: listas alocadas pelo serviço de Wi-Fi, copiadas e devolvidas na mesma função.
use crate::{
    escrita::{frase, permitido},
    nucleo::{servir, Acao, Canal, Novidade, Servico},
};
use std::{
    ffi::c_void,
    sync::mpsc::{Receiver, Sender},
};
use windows::{
    core::*,
    Win32::{Foundation::*, NetworkManagement::WiFi::*},
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct RedeSemFio {
    pub nome: String,
    /// 0 a 100.
    pub sinal: u32,
    pub protegida: bool,
    /// Nome do perfil gravado; vazio se é nova.
    pub perfil: String,
    pub conectada: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lista {
    #[default]
    Pronta,
    /// O Windows só mostra redes a quem pode ver a localização.
    SemPermissao,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub existe: bool,
    pub ligado: bool,
    pub redes: Vec<RedeSemFio>,
    pub lista: Lista,
    pub procurando: bool,
    pub conectando: Option<String>,
}
impl Estado {
    pub fn atual(&self) -> Option<&RedeSemFio> {
        self.redes.iter().find(|r| r.conectada)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
    Procurar,
    /// O serviço contou: terminou de procurar.
    Procurou,
    /// O serviço contou: a conexão com este perfil terminou, com o motivo do Windows. Zero é "deu certo".
    Terminou(String, u32),
    /// O serviço contou: este perfil desconectou. Ao trocar de rede, é a antiga que sai.
    Caiu(String),
    Conectar(String),
    Desconectar,
}

/// O serviço de Wi-Fi do Windows. O de verdade fala com ele; o dos testes, com a memória. Os erros são os números do Windows.
pub trait Antena {
    /// Procura a placa de novo: ela pode ter acabado de ser ligada ou tirada. `false`: não há.
    fn achar(&mut self) -> bool;
    fn ligada(&self) -> bool;
    fn redes(&self) -> std::result::Result<Vec<RedeSemFio>, u32>;
    /// Só escuta as redes em volta: não conecta nem muda nada.
    fn procurar(&self) -> bool;
    fn conectar(&self, perfil: &str) -> u32;
    fn desconectar(&self) -> u32;
    /// Por que uma conexão não deu certo, nas palavras do Windows.
    fn motivo(&self, n: u32) -> String;
}

/// Junta as repetições (a mesma rede aparece com e sem perfil, e uma vez por antena) e ordena: a atual, as conhecidas, o sinal.
fn arrumar(v: Vec<RedeSemFio>) -> Vec<RedeSemFio> {
    let mut s: Vec<RedeSemFio> = vec![];
    for r in v {
        if r.nome.trim().is_empty() {
            continue;
        }
        match s.iter_mut().find(|x| x.nome == r.nome && x.protegida == r.protegida) {
            Some(x) => {
                x.sinal = x.sinal.max(r.sinal);
                x.conectada |= r.conectada;
                if x.perfil.is_empty() {
                    x.perfil = r.perfil;
                }
            }
            None => s.push(r),
        }
    }
    s.sort_by_key(|r| (!r.conectada, r.perfil.is_empty(), std::cmp::Reverse(r.sinal), r.nome.to_lowercase()));
    s
}
fn texto(b: &[u16]) -> String {
    String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[]))
}

/// A placa de verdade, pelo serviço de Wi-Fi.
struct Real {
    h: HANDLE,
    guid: Option<GUID>,
    /// Quem ouve os avisos: o endereço vai para o serviço e vale enquanto `h` estiver aberto.
    tx: Box<Sender<Pedido>>,
}
// Os nomes em minúsculas são os do Windows.
#[allow(non_upper_case_globals)]
unsafe extern "system" fn aviso(d: *mut L2_NOTIFICATION_DATA, c: *mut c_void) {
    let (Some(d), Some(tx)) = (d.as_ref(), (c as *const Sender<Pedido>).as_ref()) else { return };
    if d.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM {
        return;
    }
    // Só os avisos de conexão trazem estes dados, e o tamanho vem junto.
    let dados = (!d.pData.is_null() && d.dwDataSize as usize >= size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>()).then(|| &*(d.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA));
    let (perfil, motivo) = dados.map_or((String::new(), 0), |x| (texto(&x.strProfileName), x.wlanReasonCode));
    let n = WLAN_NOTIFICATION_ACM(d.NotificationCode as i32);
    let _ = match n {
        wlan_notification_acm_scan_complete | wlan_notification_acm_scan_fail => tx.send(Pedido::Procurou),
        wlan_notification_acm_connection_complete => tx.send(Pedido::Terminou(perfil, motivo)),
        // Aqui o Windows nem sempre diz o motivo.
        wlan_notification_acm_connection_attempt_fail => tx.send(Pedido::Terminou(perfil, if motivo == 0 { WLAN_REASON_CODE_UNKNOWN } else { motivo })),
        wlan_notification_acm_disconnected => tx.send(Pedido::Caiu(perfil)),
        wlan_notification_acm_interface_arrival | wlan_notification_acm_interface_removal => tx.send(Pedido::Reler),
        _ => Ok(()),
    };
}
impl Real {
    fn nova(tx: Sender<Pedido>) -> Real {
        Real { h: HANDLE::default(), guid: None, tx: Box::new(tx) }
    }
    /// Sem placa o serviço fica parado (comum em PCs de mesa) e não abre. Ligar um adaptador USB o acorda: por isso tenta de novo a cada pergunta.
    fn abrir(&mut self) -> bool {
        if self.h.is_invalid() && winshell::sistema::tem(windows::core::w!("wlanapi.dll")) {
            let (mut v, mut h) = (0, HANDLE::default());
            unsafe {
                if WlanOpenHandle(2, None, &mut v, &mut h) == 0 {
                    WlanRegisterNotification(h, WLAN_NOTIFICATION_SOURCE_ACM, true, Some(aviso), Some(&*self.tx as *const _ as _), None, None);
                    self.h = h;
                }
            }
        }
        !self.h.is_invalid()
    }
    fn fechar(&mut self) {
        if !self.h.is_invalid() {
            // Só volta depois que o último aviso acabou de ser entregue.
            unsafe {
                WlanCloseHandle(self.h, None);
            }
            self.h = HANDLE::default();
        }
    }
    fn placa(&self) -> Option<GUID> {
        unsafe {
            let mut l = std::ptr::null_mut();
            if WlanEnumInterfaces(self.h, None, &mut l) != 0 || l.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts((*l).InterfaceInfo.as_ptr(), (*l).dwNumberOfItems as usize);
            let g = v.iter().find(|i| i.isState == wlan_interface_state_connected).or(v.first()).map(|i| i.InterfaceGuid);
            WlanFreeMemory(l as _);
            g
        }
    }
}
impl Drop for Real {
    fn drop(&mut self) {
        self.fechar();
    }
}
impl Antena for Real {
    fn achar(&mut self) -> bool {
        self.guid = if self.abrir() { self.placa() } else { None };
        if self.guid.is_none() {
            // O serviço pode ter reiniciado, e aí o acesso antigo não vale mais: abre outro uma vez.
            self.fechar();
            self.guid = if self.abrir() { self.placa() } else { None };
        }
        self.guid.is_some()
    }
    fn ligada(&self) -> bool {
        let Some(g) = &self.guid else { return false };
        unsafe {
            let (mut n, mut p) = (0, std::ptr::null_mut());
            if WlanQueryInterface(self.h, g, wlan_intf_opcode_radio_state, None, &mut n, &mut p, None) != 0 || p.is_null() {
                return true;
            }
            let r = &*(p as *const WLAN_RADIO_STATE);
            let on = r
                .PhyRadioState
                .iter()
                .take(r.dwNumberOfPhys as usize)
                .any(|x| x.dot11SoftwareRadioState == dot11_radio_state_on && x.dot11HardwareRadioState == dot11_radio_state_on);
            WlanFreeMemory(p);
            on
        }
    }
    fn redes(&self) -> std::result::Result<Vec<RedeSemFio>, u32> {
        let Some(g) = &self.guid else { return Ok(vec![]) };
        unsafe {
            let mut l = std::ptr::null_mut();
            let e = WlanGetAvailableNetworkList(self.h, g, 0, None, &mut l);
            if e != 0 || l.is_null() {
                return Err(e);
            }
            let v = std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize)
                .iter()
                .map(|r| RedeSemFio {
                    nome: String::from_utf8_lossy(&r.dot11Ssid.ucSSID[..(r.dot11Ssid.uSSIDLength as usize).min(32)]).into_owned(),
                    sinal: r.wlanSignalQuality.min(100),
                    protegida: r.bSecurityEnabled.as_bool(),
                    perfil: texto(&r.strProfileName),
                    conectada: r.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                })
                .collect();
            WlanFreeMemory(l as _);
            Ok(v)
        }
    }
    fn procurar(&self) -> bool {
        self.guid.as_ref().is_some_and(|g| unsafe { WlanScan(self.h, g, None, None, None) } == 0)
    }
    fn conectar(&self, perfil: &str) -> u32 {
        let Some(g) = &self.guid else { return ERROR_NOT_FOUND.0 };
        let n = HSTRING::from(perfil);
        let c = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(n.as_ptr()),
            dot11BssType: dot11_BSS_type_any,
            ..Default::default()
        };
        unsafe { WlanConnect(self.h, g, &c, None) }
    }
    fn desconectar(&self) -> u32 {
        self.guid.as_ref().map_or(ERROR_NOT_FOUND.0, |g| unsafe { WlanDisconnect(self.h, g, None) })
    }
    fn motivo(&self, n: u32) -> String {
        let mut b = [0u16; 512];
        // O Windows escreve em `b`, embora a assinatura diga que só lê.
        let p = b.as_mut_ptr();
        let r = unsafe { WlanReasonCodeToString(n, std::slice::from_raw_parts(p, 512), None) };
        if r == 0 { texto(&b).trim().into() } else { String::new() }
    }
}

/// O que se sabe da placa e o que está em andamento nela.
struct Placa<A: Antena> {
    antena: A,
    procurando: bool,
    /// O perfil pedido aqui que ainda não terminou de conectar.
    conectando: Option<String>,
}
impl<A: Antena> Servico for Placa<A> {
    type Pedido = Pedido;
    fn atender(&mut self, p: Pedido) -> std::result::Result<Option<(String, Option<Acao>)>, String> {
        let tem = self.antena.achar();
        match p {
            Pedido::Reler => {}
            Pedido::Procurou => self.procurando = false,
            // Aviso de outra rede, ou de uma conexão que o próprio Windows resolveu fazer: a lista relida já conta.
            Pedido::Terminou(perfil, _) | Pedido::Caiu(perfil) if self.conectando.as_ref() != Some(&perfil) => {}
            Pedido::Caiu(_) => self.conectando = None,
            Pedido::Terminou(n, motivo) => {
                self.conectando = None;
                if motivo == WLAN_REASON_CODE_SUCCESS {
                    return Ok(None);
                }
                // Senha trocada no roteador aparece como "suspeita de senha errada" ou sem motivo nenhum.
                let porque = self.antena.motivo(motivo);
                return Err(if porque.is_empty() || matches!(motivo, WLAN_REASON_CODE_UNKNOWN | WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED) {
                    tf!("Couldn't join {n}. The password may have changed.", n)
                } else {
                    tf!("Couldn't join {n}. Windows says: {porque}", n, porque)
                });
            }
            Pedido::Procurar => self.procurando = tem && self.antena.procurar(),
            Pedido::Conectar(perfil) => {
                permitido()?;
                if !tem {
                    return Err(t!("No Wi-Fi adapter connected.").into());
                }
                let e = self.antena.conectar(&perfil);
                if e != 0 {
                    return Err(frase(&tf!("Couldn't join {perfil}", perfil), e));
                }
                self.conectando = Some(perfil);
            }
            Pedido::Desconectar => {
                permitido()?;
                if !tem {
                    return Err(t!("No Wi-Fi adapter connected.").into());
                }
                let e = self.antena.desconectar();
                if e != 0 {
                    return Err(frase(t!("Couldn't disconnect"), e));
                }
            }
        }
        Ok(None)
    }
    fn estado(&mut self) -> Option<Novidade> {
        if !self.antena.achar() {
            (self.procurando, self.conectando) = (false, None);
            return Some(Novidade::Wifi(Estado::default()));
        }
        let ligado = self.antena.ligada();
        let (redes, lista) = match self.antena.redes() {
            Ok(v) => (arrumar(v), Lista::Pronta),
            Err(5) => (vec![], Lista::SemPermissao),
            Err(_) => (vec![], Lista::Pronta),
        };
        Some(Novidade::Wifi(Estado {
            existe: true,
            ligado,
            redes: if ligado { redes } else { vec![] },
            lista,
            procurando: self.procurando && ligado,
            conectando: self.conectando.clone(),
        }))
    }
}
pub fn iniciar(canal: &Canal, tx: Sender<Pedido>, rx: Receiver<Pedido>) {
    canal.rodar(move |c| servir(&mut Placa { antena: Real::nova(tx), procurando: false, conectando: None }, &rx, c));
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn lista_sem_repetir_e_em_ordem() {
        let r = |n: &str, s, p: &str, c| RedeSemFio { nome: n.into(), sinal: s, protegida: true, perfil: p.into(), conectada: c };
        let v = arrumar(vec![
            r("Vizinho", 90, "", false),
            r("Casa", 40, "", true),
            r("", 99, "", false),
            r("Trabalho", 20, "Trabalho", false),
            r("Casa", 70, "Casa", true),
        ]);
        assert_eq!(v.iter().map(|x| (x.nome.as_str(), x.sinal)).collect::<Vec<_>>(), [("Casa", 70), ("Trabalho", 20), ("Vizinho", 90)]);
        assert_eq!(v[0].perfil, "Casa");
        // Uma rede aberta com o nome de uma protegida é outra rede: pode ser alguém se passando por ela.
        let v = arrumar(vec![r("Café", 50, "Café", false), RedeSemFio { protegida: false, ..r("Café", 90, "", false) }]);
        assert_eq!(v.iter().map(|x| (x.sinal, x.protegida)).collect::<Vec<_>>(), [(50, true), (90, false)]);
    }

    #[derive(Default)]
    struct Falsa {
        tem: bool,
        desligada: bool,
        recusa: u32,
        sem_permissao: bool,
        pedidos: std::cell::RefCell<Vec<String>>,
    }
    impl Antena for Falsa {
        fn achar(&mut self) -> bool {
            self.tem
        }
        fn ligada(&self) -> bool {
            !self.desligada
        }
        fn redes(&self) -> std::result::Result<Vec<RedeSemFio>, u32> {
            if self.sem_permissao { Err(5) } else { Ok(vec![RedeSemFio { nome: "Casa".into(), perfil: "Casa".into(), ..Default::default() }]) }
        }
        fn procurar(&self) -> bool {
            self.pedidos.borrow_mut().push("procurar".into());
            true
        }
        fn conectar(&self, p: &str) -> u32 {
            self.pedidos.borrow_mut().push(format!("conectar {p}"));
            self.recusa
        }
        fn desconectar(&self) -> u32 {
            self.pedidos.borrow_mut().push("desconectar".into());
            self.recusa
        }
        fn motivo(&self, n: u32) -> String {
            if n == WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE { "a rede não está por perto.".into() } else { String::new() }
        }
    }
    fn placa(a: Falsa) -> Placa<Falsa> {
        Placa { antena: a, procurando: false, conectando: None }
    }
    fn visto(p: &mut Placa<Falsa>) -> Estado {
        let Some(Novidade::Wifi(e)) = p.estado() else { panic!() };
        e
    }
    /// Trocar da rede A para a B: o aviso de que a A caiu chega no meio, e não pode encerrar a espera pela B.
    #[test]
    fn trocar_de_rede_conta_o_que_houve_com_a_nova() {
        let nova = || {
            let mut p = placa(Falsa { tem: true, ..Default::default() });
            // Como nos Ajustes de verdade: sem permissão para mudar nada, pula direto para a espera.
            p.conectando = Some("B".into());
            p.atender(Pedido::Caiu("A".into())).unwrap();
            assert_eq!(visto(&mut p).conectando.as_deref(), Some("B"));
            p
        };
        // Deu certo.
        let mut p = nova();
        assert!(p.atender(Pedido::Terminou("B".into(), 0)).unwrap().is_none());
        assert!(visto(&mut p).conectando.is_none());
        // Falhou, com e sem motivo. O segundo aviso da mesma falha não repete a frase.
        for (motivo, diz) in [
            (WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE, "a rede não está por perto."),
            (WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED, "senha"),
            (WLAN_REASON_CODE_UNKNOWN, "senha"),
            (12345, "senha"),
        ] {
            let mut p = nova();
            let e = p.atender(Pedido::Terminou("B".into(), motivo)).unwrap_err();
            assert!(e.contains('B') && e.contains(diz), "{motivo}: {e}");
            assert!(p.atender(Pedido::Terminou("B".into(), motivo)).unwrap().is_none());
            assert!(visto(&mut p).conectando.is_none());
        }
        // A que caiu era a que estava entrando: acabou a espera.
        let mut p = nova();
        p.atender(Pedido::Caiu("B".into())).unwrap();
        assert!(visto(&mut p).conectando.is_none());
    }
    #[test]
    fn sem_placa_sem_radio_e_sem_permissao() {
        // Sem placa; aí alguém liga um adaptador USB.
        let mut p = placa(Falsa::default());
        p.atender(Pedido::Procurar).unwrap();
        assert_eq!(visto(&mut p), Estado::default());
        p.antena.tem = true;
        p.atender(Pedido::Procurar).unwrap();
        let e = visto(&mut p);
        assert!(e.existe && e.ligado && e.procurando && e.redes.len() == 1);
        assert_eq!(*p.antena.pedidos.borrow(), ["procurar"]);
        p.atender(Pedido::Procurou).unwrap();
        assert!(!visto(&mut p).procurando);
        p.antena.sem_permissao = true;
        assert_eq!((visto(&mut p).lista, visto(&mut p).redes.len()), (Lista::SemPermissao, 0));
        p.antena.desligada = true;
        p.procurando = true;
        let e = visto(&mut p);
        assert!(e.existe && !e.ligado && !e.procurando && e.redes.is_empty());
        // Tiraram o adaptador no meio de uma conexão: ninguém mais espera por ela.
        p.conectando = Some("B".into());
        p.antena.tem = false;
        assert_eq!(visto(&mut p), Estado::default());
        p.antena.tem = true;
        assert!(visto(&mut p).conectando.is_none());
    }
    /// O serviço de verdade: aqui só se pergunta. Num PC sem Wi-Fi a resposta é "não há".
    #[test]
    fn o_servico_de_verdade_responde() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut p = Placa { antena: Real::nova(tx), procurando: false, conectando: None };
        let Some(Novidade::Wifi(e)) = p.estado() else { panic!() };
        assert!(e.existe || e == Estado::default());
        // O texto do motivo vem do Windows, com ou sem placa.
        if winshell::sistema::tem(w!("wlanapi.dll")) {
            assert!(!p.antena.motivo(WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE).is_empty());
        }
    }
}
