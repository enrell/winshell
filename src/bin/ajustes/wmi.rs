//! Consultas pequenas ao WMI, para o que só ele sabe: brilho de notebook, pentes de memória e nome do antivírus.
//! `unsafe` aqui: objetos COM contados pelo próprio `windows`; quem chama já iniciou o COM.
use windows::{
    core::*,
    Win32::System::{Com::*, Rpc::*, Variant::*, Wmi::*},
};

pub fn ligar(espaco: &str) -> Result<IWbemServices> {
    unsafe {
        let nada = BSTR::new();
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let s = l.ConnectServer(&BSTR::from(espaco), &nada, &nada, &nada, WBEM_FLAG_CONNECT_USE_MAX_WAIT.0, &nada, None)?;
        CoSetProxyBlanket(&s, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_PKT_PRIVACY, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(s)
    }
}
pub fn objetos(s: &IWbemServices, consulta: &str) -> Result<Vec<IWbemClassObject>> {
    unsafe {
        let e = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(consulta), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        CoSetProxyBlanket(&e, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_PKT_PRIVACY, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        let mut v = vec![];
        while v.len() < 64 {
            let (mut o, mut n) = ([None], 0);
            if e.Next(5000, &mut o, &mut n).ok().is_err() || n == 0 {
                break;
            }
            v.extend(o[0].take());
        }
        Ok(v)
    }
}
pub fn campo(o: &IWbemClassObject, nome: &str) -> Option<VARIANT> {
    let mut v = VARIANT::default();
    unsafe {
        o.Get(&HSTRING::from(nome), 0, &mut v, None, None).ok()?;
    }
    Some(v)
}
/// Números grandes chegam como texto; os pequenos, como número.
pub fn numero(o: &IWbemClassObject, nome: &str) -> Option<u64> {
    let v = campo(o, nome)?;
    BSTR::try_from(&v)
        .ok()
        .and_then(|b| b.display().to_string().parse().ok())
        .or_else(|| i32::try_from(&v).ok().map(|n| n as u32 as u64))
        .or_else(|| u32::try_from(&v).ok().map(u64::from)) // inclui os de 8 e 16 bits
}
pub fn texto(o: &IWbemClassObject, nome: &str) -> Option<String> {
    BSTR::try_from(&campo(o, nome)?).ok().map(|b| b.display().to_string()).filter(|t| !t.trim().is_empty())
}
