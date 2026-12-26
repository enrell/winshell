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
    /// Aviso do serviço: terminou de procurar, conectou ou caiu.
    Acabou(bool),
    Falhou,
    Conectar(String),
    Desconectar,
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

pub struct Placa {
    h: HANDLE,
    guid: Option<GUID>,
    procurando: bool,
    conectando: Option<String>,
    _tx: Option<Box<Sender<Pedido>>>,
}
// Os nomes em minúsculas são os do Windows.
#[allow(non_upper_case_globals)]
unsafe extern "system" fn aviso(d: *mut L2_NOTIFICATION_DATA, c: *mut c_void) {
    let (Some(d), Some(tx)) = (d.as_ref(), (c as *const Sender<Pedido>).as_ref()) else { return };
    if d.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM {
        return;
    }
    let n = WLAN_NOTIFICATION_ACM(d.NotificationCode as i32);
    let _ = match n {
        wlan_notification_acm_scan_complete | wlan_notification_acm_scan_fail => tx.send(Pedido::Acabou(false)),
        wlan_notification_acm_connection_complete | wlan_notification_acm_disconnected => tx.send(Pedido::Acabou(true)),
        wlan_notification_acm_connection_attempt_fail => tx.send(Pedido::Falhou),
        wlan_notification_acm_interface_arrival | wlan_notification_acm_interface_removal => tx.send(Pedido::Reler),
        _ => Ok(()),
    };
}
impl Placa {
    /// Sem o serviço de Wi-Fi (comum em PCs de mesa) tudo responde "não existe".
    fn abrir(tx: Sender<Pedido>) -> Placa {
        unsafe {
            let (mut v, mut h) = (0, HANDLE::default());
            if !winshell::sistema::tem(windows::core::w!("wlanapi.dll")) || WlanOpenHandle(2, None, &mut v, &mut h) != 0 {
                return Placa { h: HANDLE::default(), guid: None, procurando: false, conectando: None, _tx: None };
            }
            let tx = Box::new(tx);
            WlanRegisterNotification(h, WLAN_NOTIFICATION_SOURCE_ACM, true, Some(aviso), Some(&*tx as *const _ as _), None, None);
            Placa { h, guid: None, procurando: false, conectando: None, _tx: Some(tx) }
        }
    }
    fn achar(&mut self) {
        self.guid = None;
        if self.h.is_invalid() {
            return;
        }
        unsafe {
            let mut l = std::ptr::null_mut();
            if WlanEnumInterfaces(self.h, None, &mut l) != 0 || l.is_null() {
                return;
            }
            let v = std::slice::from_raw_parts((*l).InterfaceInfo.as_ptr(), (*l).dwNumberOfItems as usize);
            self.guid = v.iter().find(|i| i.isState == wlan_interface_state_connected).or(v.first()).map(|i| i.InterfaceGuid);
            WlanFreeMemory(l as _);
        }
    }
    fn ligado(&self, g: &GUID) -> bool {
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
    fn redes(&self, g: &GUID) -> std::result::Result<Vec<RedeSemFio>, u32> {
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
}
impl Drop for Placa {
    fn drop(&mut self) {
        if !self.h.is_invalid() {
            unsafe {
                WlanCloseHandle(self.h, None);
            }
        }
    }
}
impl Servico for Placa {
    type Pedido = Pedido;
    fn atender(&mut self, p: Pedido) -> std::result::Result<Option<(String, Option<Acao>)>, String> {
        self.achar();
        match p {
            Pedido::Reler => {}
            Pedido::Acabou(rede) => {
                self.procurando = false;
                if rede {
                    self.conectando = None;
                }
            }
            Pedido::Falhou => {
                if let Some(n) = self.conectando.take() {
                    return Err(tf!("Couldn't join {n}. The password may have changed.", n));
                }
            }
            // Procurar só escuta as redes em volta: não conecta nem muda nada.
            Pedido::Procurar => {
                if let Some(g) = &self.guid {
                    self.procurando = unsafe { WlanScan(self.h, g, None, None, None) } == 0;
                }
            }
            Pedido::Conectar(perfil) => {
                permitido()?;
                let g = self.guid.ok_or(t!("No Wi-Fi adapter connected."))?;
                let n = HSTRING::from(&perfil);
                let c = WLAN_CONNECTION_PARAMETERS {
                    wlanConnectionMode: wlan_connection_mode_profile,
                    strProfile: PCWSTR(n.as_ptr()),
                    dot11BssType: dot11_BSS_type_any,
                    ..Default::default()
                };
                let e = unsafe { WlanConnect(self.h, &g, &c, None) };
                if e != 0 {
                    return Err(frase(&tf!("Couldn't join {perfil}", perfil), e));
                }
                self.conectando = Some(perfil);
            }
            Pedido::Desconectar => {
                permitido()?;
                let g = self.guid.ok_or(t!("No Wi-Fi adapter connected."))?;
                let e = unsafe { WlanDisconnect(self.h, &g, None) };
                if e != 0 {
                    return Err(frase(t!("Couldn't disconnect"), e));
                }
            }
        }
        Ok(None)
    }
    fn estado(&mut self) -> Option<Novidade> {
        if self.guid.is_none() {
            self.achar();
        }
        let Some(g) = self.guid else { return Some(Novidade::Wifi(Estado::default())) };
        let ligado = self.ligado(&g);
        let (redes, lista) = match self.redes(&g) {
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
    canal.rodar(move |c| servir(&mut Placa::abrir(tx), &rx, c));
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
    }
}
