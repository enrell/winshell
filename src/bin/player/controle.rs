//! O que o Windows mostra e comanda de fora: teclas de música, o painel de mídia, a barra do winshell e a tela sempre acesa durante um vídeo.
//! `unsafe` aqui: a ponte entre a janela e o controle de mídia, e o pedido para não apagar a tela.
use std::sync::mpsc::Sender;
use windows::{
    core::*,
    Foundation::{TimeSpan, TypedEventHandler},
    Media::*,
    Win32::{Foundation::HWND, System::Power::*, System::WinRT::ISystemMediaTransportControlsInterop, UI::Shell::SHCreateMemStream},
};
use winshell::ui::{Avisador, Pixels};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tecla {
    Tocar,
    Pausar,
    Proximo,
    Anterior,
}
pub struct Controle(SystemMediaTransportControls);
impl Controle {
    pub fn novo(h: HWND, manda: Sender<Tecla>, avisa: Avisador) -> Result<Controle> {
        let c: SystemMediaTransportControls = unsafe { factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?.GetForWindow(h)? };
        c.SetIsPlayEnabled(true)?;
        c.SetIsPauseEnabled(true)?;
        c.ButtonPressed(&TypedEventHandler::new(move |_, e: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let t = match e.ok()?.Button()? {
                SystemMediaTransportControlsButton::Play => Tecla::Tocar,
                SystemMediaTransportControlsButton::Pause | SystemMediaTransportControlsButton::Stop => Tecla::Pausar,
                SystemMediaTransportControlsButton::Next => Tecla::Proximo,
                SystemMediaTransportControlsButton::Previous => Tecla::Anterior,
                _ => return Ok(()),
            };
            let _ = manda.send(t);
            avisa.avisar();
            Ok(())
        }))?;
        Ok(Controle(c))
    }
    pub fn mostrar(&self, titulo: &str, artista: &str, video: bool, capa: Option<&Pixels>) -> Result<()> {
        let d = self.0.DisplayUpdater()?;
        d.ClearAll()?;
        if video {
            d.SetType(MediaPlaybackType::Video)?;
            d.VideoProperties()?.SetTitle(&HSTRING::from(titulo))?;
        } else {
            d.SetType(MediaPlaybackType::Music)?;
            let m = d.MusicProperties()?;
            m.SetTitle(&HSTRING::from(titulo))?;
            m.SetArtist(&HSTRING::from(artista))?;
        }
        if let Some(r) = capa.and_then(referencia) {
            d.SetThumbnail(&r)?;
        }
        d.Update()
    }
    pub fn vizinhos(&self, anterior: bool, proximo: bool) {
        let _ = self.0.SetIsPreviousEnabled(anterior);
        let _ = self.0.SetIsNextEnabled(proximo);
    }
    pub fn estado(&self, tocando: bool, pos: f64, dura: f64) {
        let _ = self.0.SetPlaybackStatus(if tocando { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused });
        let t = |s: f64| TimeSpan { duration: (s * 1e7) as i64 };
        if let Ok(l) = SystemMediaTransportControlsTimelineProperties::new() {
            let _ = l.SetEndTime(t(dura));
            let _ = l.SetMaxSeekTime(t(dura));
            let _ = l.SetPosition(t(pos));
            let _ = self.0.UpdateTimelineProperties(&l);
        }
    }
    pub fn parado(&self) {
        let _ = self.0.SetPlaybackStatus(MediaPlaybackStatus::Closed);
    }
}
fn referencia(p: &Pixels) -> Option<windows::Storage::Streams::RandomAccessStreamReference> {
    use windows::{
        Storage::Streams::*,
        Win32::System::WinRT::{CreateRandomAccessStreamOverStream, BSOS_DEFAULT},
    };
    let png = winshell::transferencia::em_png(p).ok()?;
    unsafe {
        let s = SHCreateMemStream(Some(&png))?;
        let r: IRandomAccessStream = CreateRandomAccessStreamOverStream(&s, BSOS_DEFAULT).ok()?;
        RandomAccessStreamReference::CreateFromStream(&r).ok()
    }
}
/// Enquanto um vídeo toca, a tela não apaga. Vale para esta linha e acaba com o programa.
pub fn acordado(sim: bool) {
    unsafe {
        SetThreadExecutionState(if sim { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}
