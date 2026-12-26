//! Relógio, energia, conta e área de transferência de estados simples do Windows.
use super::correio::{Correio, Novidade};
use windows::{
    core::*,
    Storage::Streams::IRandomAccessStreamReference,
    System::{KnownUserProperties, User, UserPictureSize},
    Win32::{
        Globalization::*,
        Graphics::Imaging::WICDecodeMetadataCacheOnDemand,
        System::{Com::*, Power::*, Shutdown::*, WinRT::CreateStreamOverRandomAccessStream},
        UI::Shell::*,
    },
};
use winshell::ui::{imagem, Pixels};

pub const CLASSE: PCWSTR = w!("WinshellBarra");
/// Porcentagem e se está na tomada. `None` em PC sem bateria.
pub fn bateria() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe {
        GetSystemPowerStatus(&mut s).ok()?;
    }
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}
/// No formato que você escolheu no Windows: 23:42 ou 11:42 PM.
pub fn relogio() -> String {
    unsafe {
        let mut b = [0u16; 80];
        let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, None, None, Some(&mut b));
        String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
    }
}

/// Nome e foto da conta. Demora um pouco: chame fora da linha da tela, em uma linha comum.
pub fn usuario(c: &Correio) {
    let r = User::FindAllAsync().and_then(|o| o.join()).ok().and_then(|l| l.into_iter().next());
    let nome = r
        .as_ref()
        .and_then(|u| u.GetPropertyAsync(&KnownUserProperties::DisplayName().ok()?).ok()?.join().ok())
        .and_then(|v| v.cast::<windows::Foundation::IPropertyValue>().ok()?.GetString().ok())
        .map(|n| n.to_string_lossy())
        .filter(|n| !n.trim().is_empty());
    let foto = r.and_then(|u| u.GetPictureAsync(UserPictureSize::Size64x64).ok()?.join().ok()).and_then(|f| foto(&f).ok());
    c.mandar(Novidade::Usuario { nome: nome.or_else(|| std::env::var("USERNAME").ok()).unwrap_or_default(), foto });
}
fn foto(t: &IRandomAccessStreamReference) -> Result<Pixels> {
    unsafe {
        let f: IStream = CreateStreamOverRandomAccessStream(&t.OpenReadAsync()?.join()?)?;
        let d = imagem::wic()?.CreateDecoderFromStream(&f, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        imagem::ler_fonte(&d.GetFrame(0)?.cast()?, Some(96))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Energia {
    Bloquear,
    Suspender,
    Sair,
    Reiniciar,
    Desligar,
}
impl Energia {
    pub fn nome(self) -> &'static str {
        match self {
            Energia::Bloquear => t!("Lock"),
            Energia::Suspender => t!("Sleep"),
            Energia::Sair => t!("Sign out"),
            Energia::Reiniciar => t!("Restart"),
            Energia::Desligar => t!("Shut down"),
        }
    }
    /// Fecha os seus programas: pede confirmação.
    pub fn fecha_programas(self) -> bool {
        matches!(self, Energia::Sair | Energia::Reiniciar | Energia::Desligar)
    }
}
/// Sem forçar: um programa com trabalho não salvo ainda pode segurar o desligamento.
pub fn energia(e: Energia) {
    std::thread::spawn(move || {
        let shutdown = |a: &str| {
            let _ = std::process::Command::new(r"C:\Windows\System32\shutdown.exe").args(a.split(' ')).spawn();
        };
        unsafe {
            match e {
                Energia::Bloquear => {
                    let _ = LockWorkStation();
                }
                Energia::Suspender => {
                    let _ = SetSuspendState(0, 0, 0);
                }
                Energia::Sair => {
                    let _ = ExitWindowsEx(EWX_LOGOFF, SHUTDOWN_REASON(0));
                }
                Energia::Reiniciar => shutdown("/r /t 0"),
                Energia::Desligar => shutdown("/s /hybrid /t 0"),
            }
        }
    });
}
/// Minimiza tudo ou traz tudo de volta, como Win+D.
pub fn area_de_trabalho() {
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Ok(s) = CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_ALL) {
            let _ = s.ToggleDesktop();
        }
        CoUninitialize();
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn le_sem_quebrar() {
        bateria();
        assert!(relogio().len() >= 4);
        assert!(Energia::Sair.fecha_programas() && !Energia::Bloquear.fecha_programas());
    }
}
