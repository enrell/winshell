//! O que o winshell só mostra: atualizações, conta, privacidade, segurança, idioma, data e hora. Mudar é nas telas do Windows.
//! `unsafe` aqui: perguntas ao Windows com espaço de tamanho informado; nada é escrito.
use crate::{
    nucleo::{servir, Acao, Canal, Novidade, Servico},
    partida, processo, wmi,
};
use std::sync::mpsc::Receiver;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Globalization::*,
        Security::*,
        System::{Threading::*, Time::*},
        UI::Shell::{PropertiesSystem::*, *},
    },
};
use winshell::registro::Chave;

// Estas três não estão nas partes do crate `windows` que o projeto usa.
windows::core::link!("wscapi.dll" "system" fn WscGetSecurityProviderHealth(quais: u32, saude: *mut i32) -> HRESULT);
windows::core::link!("secur32.dll" "system" fn GetUserNameExW(formato: i32, nome: PWSTR, tamanho: *mut u32) -> bool);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Saude {
    Boa,
    Ruim,
    #[default]
    SemResposta,
}
/// Uma permissão e o último aplicativo que a usou.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Uso {
    pub permitido: Option<bool>,
    pub ultimo: String,
    /// Segundos desde 1970; `None` com `ultimo` preenchido quer dizer agora.
    pub quando: Option<i64>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub reiniciar: bool,
    /// Texto da data até quando as atualizações estão pausadas.
    pub pausadas_ate: String,
    pub horas_ativas: Option<(u32, u32)>,
    pub conta: String,
    pub conta_microsoft: bool,
    pub administrador: bool,
    pub antivirus: Saude,
    pub nome_antivirus: String,
    pub firewall: Saude,
    pub cripto: Option<Cripto>,
    pub camera: Uso,
    pub microfone: Uso,
    pub local: Uso,
    pub idioma: String,
    pub regiao: String,
    pub teclados: Vec<String>,
    pub fuso: String,
    pub hora_automatica: bool,
    pub fuso_automatico: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cripto {
    Ligada,
    Desligada,
    EmAndamento,
    Suspensa,
}

fn ate_zero(b: &[u16]) -> String {
    String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[]))
}
fn saude(qual: u32) -> Saude {
    let mut s = -1;
    if !winshell::sistema::tem(windows::core::w!("wscapi.dll")) {
        return Saude::SemResposta;
    }
    if unsafe { WscGetSecurityProviderHealth(qual, &mut s) }.0 != 0 {
        return Saude::SemResposta;
    }
    match s {
        0 => Saude::Boa,
        2 => Saude::Ruim,
        _ => Saude::SemResposta,
    }
}
/// Data das marcas do Windows (centenas de nanossegundos desde 1601) em segundos desde 1970.
fn desde_1970(t: u64) -> i64 {
    (t / 10_000_000) as i64 - 11_644_473_600
}
fn oito(k: &Chave, n: &str) -> Option<u64> {
    Some(u64::from_le_bytes(k.valor(n)?.dados.try_into().ok()?))
}
fn uso(o_que: &str) -> Uso {
    let p = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{o_que}");
    let de = |k: Chave| k.abrir(&p).ok().and_then(|k| k.texto("Value")).map(|t| t == "Allow");
    let permitido = match (de(Chave::maquina()), de(Chave::usuario())) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (None, None) => None,
        _ => Some(true),
    };
    let mut melhor: Option<(u64, bool, String)> = None;
    let mut ver = |k: &Chave, nome: String| {
        let (Some(i), f) = (oito(k, "LastUsedTimeStart"), oito(k, "LastUsedTimeStop").unwrap_or(1)) else { return };
        if i == 0 {
            return;
        }
        let agora = f == 0;
        let v = (if agora { u64::MAX } else { f.max(i) }, agora, nome);
        if melhor.as_ref().is_none_or(|m| v.0 > m.0) {
            melhor = Some(v);
        }
    };
    if let Ok(k) = Chave::usuario().abrir(&p) {
        for s in k.subchaves().unwrap_or_default() {
            let Ok(a) = k.abrir(&s) else { continue };
            if s == "NonPackaged" {
                for c in a.subchaves().unwrap_or_default() {
                    if let Ok(x) = a.abrir(&c) {
                        ver(&x, c.replace('#', "\\"));
                    }
                }
            } else {
                ver(&a, s);
            }
        }
    }
    let (ultimo, quando) = melhor
        .map(|(t, agora, n)| {
            (
                if n.contains('\\') {
                    processo::nome_do_programa(&n)
                } else {
                    partida::nome_da_loja(&n).unwrap_or_else(|| n.split('_').next().unwrap_or("").rsplit('.').next().unwrap_or("").to_string())
                },
                (!agora).then(|| desde_1970(t)),
            )
        })
        .unwrap_or_default();
    Uso { permitido, ultimo, quando }
}
/// O Explorer mostra o mesmo cadeado: a pergunta não exige administrador.
fn cripto() -> Option<Cripto> {
    unsafe {
        let d = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let i: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!(r"{d}\")), None).ok()?;
        let mut k = PROPERTYKEY::default();
        PSGetPropertyKeyFromName(w!("System.Volume.BitLockerProtection"), &mut k).ok()?;
        match i.GetInt32(&k).ok()? {
            1 => Some(Cripto::Ligada),
            2 => Some(Cripto::Desligada),
            3 | 4 => Some(Cripto::EmAndamento),
            5 => Some(Cripto::Suspensa),
            _ => None,
        }
    }
}
fn nome_do_local(l: &str, tipo: u32) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetLocaleInfoEx(&HSTRING::from(l), tipo, Some(&mut b)) };
    if n > 1 {
        let t = ate_zero(&b);
        let mut c = t.chars();
        c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
    } else {
        l.into()
    }
}
fn idioma() -> String {
    unsafe {
        let (mut n, mut t) = (0, 0);
        let _ = GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, None, &mut t);
        let mut b = vec![0u16; t as usize + 1];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(PWSTR(b.as_mut_ptr())), &mut t).is_err() {
            return String::new();
        }
        nome_do_local(&ate_zero(&b), LOCALE_SLOCALIZEDDISPLAYNAME)
    }
}
fn regiao() -> String {
    unsafe {
        let mut b = [0u16; 16];
        if GetUserDefaultGeoName(&mut b) == 0 {
            return String::new();
        }
        let mut n = [0u16; 128];
        if GetGeoInfoEx(PCWSTR(b.as_ptr()), GEO_FRIENDLYNAME, Some(&mut n)) > 1 {
            ate_zero(&n)
        } else {
            String::new()
        }
    }
}
fn teclados() -> Vec<String> {
    let u = Chave::usuario();
    let Ok(k) = u.abrir(r"Keyboard Layout\Preload") else { return vec![] };
    let troca = u.abrir(r"Keyboard Layout\Substitutes").ok();
    let mut v: Vec<(u32, String)> = k.valores().unwrap_or_default().into_iter().filter_map(|x| Some((x.nome.parse().ok()?, x.texto()?))).collect();
    v.sort();
    let mut s = vec![];
    for (_, id) in v {
        let id = troca.as_ref().and_then(|t| t.texto(&id)).unwrap_or(id);
        let Ok(l) = Chave::maquina().abrir(&format!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{id}")) else { continue };
        let n = l
            .texto("Layout Display Name")
            .and_then(|t| {
                let mut b = [0u16; 256];
                unsafe { SHLoadIndirectString(&HSTRING::from(t), &mut b, None) }.is_ok().then(|| ate_zero(&b))
            })
            .or_else(|| l.texto("Layout Text"))
            .unwrap_or_default();
        if !n.is_empty() && !s.contains(&n) {
            s.push(n);
        }
    }
    s
}
fn fuso() -> String {
    let mut d = DYNAMIC_TIME_ZONE_INFORMATION::default();
    let r = unsafe { GetDynamicTimeZoneInformation(&mut d) };
    let verao = r == 2;
    let min = -(d.Bias + if verao { d.DaylightBias } else { d.StandardBias });
    let n = ate_zero(if verao { &d.DaylightName } else { &d.StandardName });
    format!("UTC{}, {n}", desvio(min))
}
fn desvio(min: i32) -> String {
    if min == 0 {
        return String::new();
    }
    let a = min.abs();
    format!("{}{}{}", if min < 0 { "−" } else { "+" }, a / 60, if a % 60 > 0 { format!(":{:02}", a % 60) } else { String::new() })
}
/// Uma conta de administrador comum roda com a chave guardada até o UAC pedir; a conta "Administrador" e o UAC desligado já rodam com ela na mão.
fn administrador() -> bool {
    winshell::arquivo::elevado() || unsafe {
        let mut h = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h).is_err() {
            return false;
        }
        let mut t = TOKEN_ELEVATION_TYPE::default();
        let mut n = 0;
        let r = GetTokenInformation(h, TokenElevationType, Some(&mut t as *mut _ as _), 4, &mut n);
        let _ = CloseHandle(h);
        r.is_ok() && t != TokenElevationTypeDefault
    }
}
fn conta() -> String {
    let mut b = [0u16; 256];
    let mut n = 256;
    if unsafe { GetUserNameExW(3, PWSTR(b.as_mut_ptr()), &mut n) } && b[0] != 0 {
        ate_zero(&b)
    } else {
        std::env::var("USERNAME").unwrap_or_default()
    }
}
/// "2026-12-30T10:00:00Z" vira "30/12/2026".
fn dia(t: &str) -> String {
    match (t.get(0..4), t.get(5..7), t.get(8..10)) {
        (Some(a), Some(m), Some(d)) if t.as_bytes()[4] == b'-' => tf!("{a}-{m}-{d}", d, m, a),
        _ => String::new(),
    }
}

pub fn ler() -> Estado {
    let m = Chave::maquina();
    let ux = m.abrir(r"SOFTWARE\Microsoft\WindowsUpdate\UX\Settings").ok();
    let pausa = ux.as_ref().and_then(|k| k.texto("PauseUpdatesExpiryTime")).unwrap_or_default();
    let nome_antivirus = wmi::ligar(r"root\SecurityCenter2")
        .and_then(|s| wmi::objetos(&s, "SELECT displayName, productState FROM AntiVirusProduct"))
        .ok()
        .and_then(|v| {
            // o bit 0x1000 marca quem está ativo quando há mais de um
            v.iter().find(|o| wmi::numero(o, "productState").is_some_and(|s| s & 0x1000 != 0)).or(v.first()).and_then(|o| wmi::texto(o, "displayName"))
        })
        .unwrap_or_default();
    Estado {
        reiniciar: m.abrir(r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired").is_ok(),
        pausadas_ate: dia(&pausa),
        horas_ativas: ux.as_ref().and_then(|k| Some((k.numero("ActiveHoursStart")?, k.numero("ActiveHoursEnd")?))),
        conta: conta(),
        conta_microsoft: Chave::usuario()
            .abrir(r"Software\Microsoft\IdentityCRL\UserExtendedProperties")
            .ok()
            .and_then(|k| k.subchaves().ok())
            .is_some_and(|v| !v.is_empty()),
        administrador: administrador(),
        antivirus: saude(4),
        nome_antivirus,
        firewall: saude(1),
        cripto: cripto(),
        camera: uso("webcam"),
        microfone: uso("microphone"),
        local: uso("location"),
        idioma: idioma(),
        regiao: regiao(),
        teclados: teclados(),
        fuso: fuso(),
        hora_automatica: m.abrir(r"SYSTEM\CurrentControlSet\Services\W32Time\Parameters").ok().and_then(|k| k.texto("Type")).is_some_and(|t| t != "NoSync"),
        fuso_automatico: m.abrir(r"SYSTEM\CurrentControlSet\Services\tzautoupdate").ok().and_then(|k| k.numero("Start")) == Some(3),
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
}
pub struct Real;
impl Servico for Real {
    type Pedido = Pedido;
    fn atender(&mut self, _: Pedido) -> std::result::Result<Option<(String, Option<Acao>)>, String> {
        Ok(None)
    }
    fn estado(&mut self) -> Option<Novidade> {
        Some(Novidade::Windows(Box::new(ler())))
    }
}
pub fn iniciar(canal: &Canal, rx: Receiver<Pedido>) {
    canal.rodar(move |c| servir(&mut Real, &rx, c));
}

/// "há 5 minutos", "ontem", "há 3 dias".
pub fn ha_quanto(antes: i64, agora: i64) -> String {
    use crate::pecas::plural;
    let s = (agora - antes).max(0) as usize;
    match s {
        0..=89 => t!("1 minute ago").into(),
        90..=3599 => tf!("{} ago"; plural(s / 60, t!("minute"), t!("minutes"))),
        3600..=86399 => tf!("{} ago"; plural(s / 3600, t!("hour"), t!("hours"))),
        86400..=172799 => t!("yesterday").into(),
        _ => tf!("{} ago"; plural(s / 86400, t!("day"), t!("days"))),
    }
}
pub fn agora() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn textos() {
        assert_eq!(desvio(-180), "−3");
        assert_eq!(desvio(330), "+5:30");
        assert_eq!(desvio(0), "");
        assert_eq!(dia("2026-12-30T10:00:00Z"), "30/12/2026");
        assert_eq!(dia("lixo"), "");
        assert_eq!(dia(""), "");
    }
    #[test]
    fn tempos() {
        assert_eq!(ha_quanto(0, 5), "há 1 minuto");
        assert_eq!(ha_quanto(0, 7300), "há 2 horas");
        assert_eq!(ha_quanto(0, 90000), "ontem");
        assert_eq!(ha_quanto(0, 86400 * 9), "há 9 dias");
        assert_eq!(ha_quanto(10, 0), "há 1 minuto");
        assert_eq!(desde_1970(116_444_736_000_000_000), 0);
    }
}
