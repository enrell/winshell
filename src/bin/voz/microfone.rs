//! O microfone, aberto só enquanto a faixa está ouvindo: 16 kHz, um canal, já convertido pelo Windows.
//! `unsafe` aqui: objetos COM do Core Audio, criados, usados e soltos na mesma linha de execução.
use std::sync::{
    atomic::{AtomicU8, Ordering::Relaxed},
    Arc,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{Com::*, Threading::*},
    },
};
use winshell::sistema::Com;

pub const HZ: u32 = 16_000;
/// Ponto flutuante, na numeração dos formatos de som.
const FLOAT: u16 = 3;
/// O fim da última palavra ainda está no ar quando as teclas sobem: 120 ms a mais, contados no próprio som. Um relógio da janela
/// esperaria a animação da faixa.
const RABO: usize = HZ as usize * 120 / 1000;

pub const OUVINDO: u8 = 0;
pub const ACABANDO: u8 = 1;
pub const PARADO: u8 = 2;

pub enum Som {
    Pedaco(Vec<f32>),
    /// Você soltou as teclas e o rabo já veio.
    Acabou,
    Falhou(String),
}
/// Soltar isto fecha o microfone na hora, sem `Acabou`.
pub struct Microfone(Arc<AtomicU8>);
impl Microfone {
    /// `entrega` é chamada na linha do microfone, a cada 10 ms.
    pub fn abrir(id: Option<String>, mut entrega: impl FnMut(Som) + Send + 'static) -> Microfone {
        let parar = Arc::new(AtomicU8::new(OUVINDO));
        let p = parar.clone();
        let _ = std::thread::Builder::new().name("microfone".into()).spawn(move || {
            let _com = Com::iniciar();
            let mut ouviu = false;
            let r = unsafe {
                gravar(id.as_deref(), &p, &mut |v| {
                    ouviu = true;
                    entrega(Som::Pedaco(v));
                })
            };
            if let Some(s) = fim(p.load(Relaxed), ouviu, r.err().map(|e| explicar(e.code()))) {
                entrega(s);
            }
        });
        Microfone(parar)
    }
    /// Nada é aberto: quem testa olha o estado e entrega o som.
    #[cfg(test)]
    pub fn de_mentira() -> (Microfone, Arc<AtomicU8>) {
        let p = Arc::new(AtomicU8::new(OUVINDO));
        (Microfone(p.clone()), p)
    }
    /// Ouve só mais o rabo e entrega `Acabou`.
    pub fn acabar(&self) {
        let _ = self.0.compare_exchange(OUVINDO, ACABANDO, Relaxed, Relaxed);
    }
}
impl Drop for Microfone {
    fn drop(&mut self) {
        self.0.store(PARADO, Relaxed);
    }
}
/// O que dizer quando a gravação termina. `ouviu`: chegou algum som.
fn fim(estado: u8, ouviu: bool, falha: Option<String>) -> Option<Som> {
    match falha {
        _ if estado == PARADO => None,
        // Falhou já no rabo: o que veio antes vale. Se nem abriu, é isso que você precisa saber.
        Some(t) if estado != ACABANDO || !ouviu => Some(Som::Falhou(t)),
        _ => Some(Som::Acabou),
    }
}
fn explicar(e: HRESULT) -> String {
    if e == E_ACCESSDENIED {
        t!("Windows isn't letting programs use the microphone. Allow it in Windows Settings, Privacy, Microphone.").into()
    } else if e == ERROR_NOT_FOUND.to_hresult() || e == AUDCLNT_E_DEVICE_INVALIDATED {
        t!("No microphone connected").into()
    } else if e == AUDCLNT_E_DEVICE_IN_USE {
        t!("Another program is using the microphone alone").into()
    } else {
        t!("The microphone didn't open").into()
    }
}
struct Evento(HANDLE);
impl Drop for Evento {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
unsafe fn gravar(id: Option<&str>, parar: &AtomicU8, entrega: &mut dyn FnMut(Vec<f32>)) -> Result<()> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    // O escolhido pode ter sido desligado: vale o do Windows.
    let vivo = |d: &IMMDevice| d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE);
    let d = match id.and_then(|i| e.GetDevice(&HSTRING::from(i)).ok()).filter(vivo) {
        Some(d) => d,
        None => e.GetDefaultAudioEndpoint(eCapture, eConsole)?,
    };
    let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
    let f = WAVEFORMATEX { wFormatTag: FLOAT, nChannels: 1, nSamplesPerSec: HZ, nAvgBytesPerSec: HZ * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };
    // O Windows converte do formato do aparelho para o nosso. 200 ms de folga, em unidades de 100 ns.
    let marcas = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, marcas, 2_000_000, 0, &f, None)?;
    let ev = Evento(CreateEventW(None, false, false, None)?);
    c.SetEventHandle(ev.0)?;
    let g: IAudioCaptureClient = c.GetService()?;
    c.Start()?;
    let mut rabo = 0;
    while parar.load(Relaxed) != PARADO && rabo < RABO {
        // Um aparelho parado não avisa: sem novidade em 100 ms, confere se é hora de sair, e esse tempo conta como rabo.
        let calado = WaitForSingleObject(ev.0, 100) != WAIT_OBJECT_0;
        let acabando = parar.load(Relaxed) == ACABANDO;
        if calado && acabando {
            rabo += RABO / 2;
        }
        loop {
            let (mut p, mut n, mut m) = (std::ptr::null_mut(), 0, 0);
            if g.GetNextPacketSize()? == 0 {
                break;
            }
            g.GetBuffer(&mut p, &mut n, &mut m, None, None)?;
            // Marcado como silêncio, o conteúdo do espaço não vale nada.
            let v = if m & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                vec![0.0; n as usize]
            } else {
                std::slice::from_raw_parts(p as *const f32, n as usize).to_vec()
            };
            g.ReleaseBuffer(n)?;
            if acabando {
                rabo += v.len();
            }
            entrega(v);
        }
    }
    let _ = c.Stop();
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    fn diz(estado: u8, ouviu: bool, falha: bool) -> &'static str {
        match fim(estado, ouviu, falha.then(|| "x".into())) {
            None => "nada",
            Some(Som::Acabou) => "acabou",
            Some(Som::Falhou(_)) => "falhou",
            Some(Som::Pedaco(_)) => "som",
        }
    }
    #[test]
    fn como_a_gravacao_termina() {
        // Fechado por quem abriu: ninguém quer saber.
        for (ouviu, falha) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(diz(PARADO, ouviu, falha), "nada");
        }
        assert_eq!(diz(ACABANDO, true, false), "acabou");
        assert_eq!(diz(ACABANDO, false, false), "acabou");
        // Falhou no rabo: o que veio antes vale. Sem nada antes, ele não abriu.
        assert_eq!(diz(ACABANDO, true, true), "acabou");
        assert_eq!(diz(ACABANDO, false, true), "falhou");
        assert_eq!(diz(OUVINDO, true, true), "falhou");
        assert_eq!(diz(OUVINDO, false, true), "falhou");
    }
}
