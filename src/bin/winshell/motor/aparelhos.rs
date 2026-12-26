//! Rede, rádios (Bluetooth e Wi-Fi), brilho e luz noturna. Tudo aqui pode demorar: roda em linha própria.
//! `unsafe` aqui: punhos de monitor abertos e fechados na mesma função, leitura do registro e objetos COM do WMI.
use super::{
    correio::{Correio, Novidade},
    oficina::Linha,
};
use windows::{
    core::*,
    Devices::Radios::{Radio as RadioDoWindows, RadioKind, RadioState},
    Networking::Connectivity::*,
    Win32::{
        Devices::Display::*,
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, Registry::*, Rpc::*, Variant::*, Wmi::*},
    },
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rede {
    /// Vazio sem conexão.
    pub nome: String,
    /// Barras do Wi-Fi, de 0 a 5. `None` com fio.
    pub barras: Option<u8>,
    /// Chega à internet, e não só à rede local.
    pub internet: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Radio {
    pub bluetooth: bool,
    pub ligado: bool,
}

pub fn rede() -> Rede {
    let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else { return Rede::default() };
    Rede {
        nome: p.ProfileName().map(|n| n.to_string_lossy()).unwrap_or_default(),
        barras: p.IsWlanConnectionProfile().unwrap_or(false).then(|| p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(0).min(5)),
        internet: p.GetNetworkConnectivityLevel() == Ok(NetworkConnectivityLevel::InternetAccess),
    }
}
/// Lê agora e de novo a cada aviso do Windows.
pub fn vigiar_rede(c: Correio, l: Linha) {
    let c2 = c.clone();
    let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
        let c = c2.clone();
        l.fazer(move || {
            c.mandar(Novidade::Rede(rede()));
        });
        Ok(())
    }));
    c.mandar(Novidade::Rede(rede()));
}

fn lista_de_radios() -> Vec<RadioDoWindows> {
    RadioDoWindows::GetRadiosAsync().and_then(|o| o.join()).map(|l| l.into_iter().collect()).unwrap_or_default()
}
pub fn radios() -> Vec<Radio> {
    lista_de_radios()
        .iter()
        .filter_map(|r| {
            let k = r.Kind().ok()?;
            (k == RadioKind::Bluetooth || k == RadioKind::WiFi)
                .then(|| Radio { bluetooth: k == RadioKind::Bluetooth, ligado: r.State() == Ok(RadioState::On) })
        })
        .collect()
}
pub fn ligar_bluetooth(sim: bool) {
    for r in lista_de_radios() {
        if r.Kind() == Ok(RadioKind::Bluetooth) {
            let _ = r.SetStateAsync(if sim { RadioState::On } else { RadioState::Off }).and_then(|o| o.join());
        }
    }
}

/// Só o estado: o Windows não oferece como ligar. O registro onde ele guarda isso não é documentado, então um conteúdo desconhecido vira `None`.
pub fn luz_noturna() -> Option<bool> {
    unsafe {
        const LUGAR: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
        let mut b = [0u8; 512];
        let mut n = b.len() as u32;
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(LUGAR), w!("Data"), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n))
            .ok()
            .ok()?;
        estado_da_luz(&b[..n as usize])
    }
}
fn estado_da_luz(b: &[u8]) -> Option<bool> {
    if !b.starts_with(&[0x43, 0x42, 0x01, 0x00]) {
        return None;
    }
    match b.get(18)? {
        0x15 => Some(true),
        0x13 => Some(false),
        _ => None,
    }
}

// Brilho -------------------------------------------------------------------------------------------------------------------
fn com_monitor<T>(f: impl Fn(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let h = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).ok()?;
        if n == 0 || n > 16 {
            return None;
        }
        let mut v = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(h, &mut v).ok()?;
        let r = v.iter().find_map(|m| f(m.hPhysicalMonitor));
        let _ = DestroyPhysicalMonitors(&v);
        r
    }
}
fn limites(m: HANDLE) -> Option<(u32, u32, u32)> {
    let (mut a, mut b, mut c) = (0, 0, 0);
    (unsafe { GetMonitorBrightness(m, &mut a, &mut b, &mut c) } != 0 && c > a).then_some((a, b, c))
}
fn wmi() -> Result<IWbemServices> {
    unsafe {
        let nada = BSTR::new();
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let s = l.ConnectServer(&BSTR::from("root\\wmi"), &nada, &nada, &nada, WBEM_FLAG_CONNECT_USE_MAX_WAIT.0, &nada, None)?;
        CoSetProxyBlanket(
            &s,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(s)
    }
}
fn primeiro(s: &IWbemServices, q: &str) -> Result<IWbemClassObject> {
    unsafe {
        let e = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        CoSetProxyBlanket(
            &e,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        let (mut o, mut n) = ([None], 0);
        e.Next(3000, &mut o, &mut n).ok()?;
        o[0].take().ok_or_else(|| E_FAIL.into())
    }
}
/// Tela de notebook, que não responde pelo cabo.
fn interna() -> Option<f32> {
    let o = primeiro(&wmi().ok()?, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE").ok()?;
    let mut v = VARIANT::default();
    unsafe {
        o.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
    }
    u32::try_from(&v).ok().or_else(|| u16::try_from(&v).ok().map(u32::from)).map(|v| (v as f32 / 100.0).min(1.0))
}
fn por_interna(p: u8) -> Result<()> {
    unsafe {
        let s = wmi()?;
        let o = primeiro(&s, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active = TRUE")?;
        let mut caminho = VARIANT::default();
        o.Get(w!("__PATH"), 0, &mut caminho, None, None)?;
        let mut classe = None;
        s.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut classe), None)?;
        let mut entrada = None;
        classe.ok_or(Error::from(E_FAIL))?.GetMethod(w!("WmiSetBrightness"), 0, &mut entrada, std::ptr::null_mut())?;
        let i = entrada.ok_or(Error::from(E_FAIL))?.SpawnInstance(0)?;
        i.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        i.Put(w!("Brightness"), 0, &VARIANT::from(p), 0)?;
        s.ExecMethod(&BSTR::try_from(&caminho)?, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &i, None, None)
    }
}
/// De 0 a 1, no monitor principal. `None` se ele não aceita mudar por programa.
pub fn brilho() -> Option<f32> {
    com_monitor(|m| {
        let (a, b, c) = limites(m)?;
        Some((b.clamp(a, c) - a) as f32 / (c - a) as f32)
    })
    .or_else(interna)
}
pub fn por_brilho(v: f32) {
    let v = v.clamp(0.0, 1.0);
    if com_monitor(|m| {
        let (a, _, c) = limites(m)?;
        (unsafe { SetMonitorBrightness(m, a + ((c - a) as f32 * v).round() as u32) } != 0).then_some(())
    })
    .is_none()
    {
        let _ = por_interna((v * 100.0).round() as u8);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn luz_so_quando_reconhece() {
        let mut b = vec![0u8; 30];
        assert_eq!(estado_da_luz(&b), None);
        b[..4].copy_from_slice(&[0x43, 0x42, 1, 0]);
        assert_eq!(estado_da_luz(&b), None);
        b[18] = 0x15;
        assert_eq!(estado_da_luz(&b), Some(true));
        b[18] = 0x13;
        assert_eq!(estado_da_luz(&b), Some(false));
        assert_eq!(estado_da_luz(&b[..10]), None);
    }
    #[test]
    fn le_sem_quebrar() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let r = rede();
        assert!(!r.internet || !r.nome.is_empty());
        radios();
        luz_noturna();
        if let Some(b) = brilho() {
            assert!((0.0..=1.0).contains(&b));
        }
    }
}
