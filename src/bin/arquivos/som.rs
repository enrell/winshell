//! Toca músicas pela Media Foundation, em uma linha própria. Sem tocar nada, a linha dorme e nada fica aberto.
//! `unsafe` aqui: chamadas COM do tocador; ele nasce, trabalha e morre nesta linha.
use super::{fundo::*, transferencia::em_teste};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{Foundation::E_NOTIMPL, Media::MediaFoundation::*, System::Com::*},
};
use windows_core::implement;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estado {
    pub qual: Option<PathBuf>,
    pub tocando: bool,
    /// Em segundos, no instante `desde`.
    pub pos: f64,
    pub dur: f64,
    pub desde: Option<Instant>,
    /// Chegou ao fim sozinha.
    pub acabou: bool,
    pub erro: Option<String>,
}
enum Ordem {
    Tocar(PathBuf),
    Pausar(bool),
    Parar,
    Fim,
    Erro(HRESULT),
}
pub struct Tocador(Sender<Ordem>);

#[implement(IMFPMediaPlayerCallback)]
struct Ouvido(Sender<Ordem>);
impl IMFPMediaPlayerCallback_Impl for Ouvido_Impl {
    fn OnMediaPlayerEvent(&self, e: *const MFP_EVENT_HEADER) {
        // SAFETY: o Windows garante o evento durante a chamada; aqui só se leem números.
        let (t, h) = unsafe { ((*e).eEventType, (*e).hrEvent) };
        if h.is_err() {
            let _ = self.0.send(Ordem::Erro(h));
        } else if t == MFP_EVENT_TYPE_PLAYBACK_ENDED {
            let _ = self.0.send(Ordem::Fim);
        }
    }
}
fn segundos(v: Result<StructuredStorage::PROPVARIANT>) -> f64 {
    v.ok().and_then(|v| unsafe { StructuredStorage::PropVariantToInt64(&v).ok() }).map_or(0.0, |t| t as f64 / 1e7)
}

impl Tocador {
    pub fn novo(canal: Canal) -> Tocador {
        let (tx, rx) = channel();
        let volta = tx.clone();
        let _ = std::thread::Builder::new().name("som".into()).spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mut p: Option<IMFPMediaPlayer> = None;
            let mut e = Estado::default();
            loop {
                // Tocando, acorda a cada segundo para acertar a posição; parado, só quando houver uma ordem.
                let o = if e.tocando { rx.recv_timeout(Duration::from_secs(1)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
                e.acabou = false;
                match o {
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                    Ok(Ordem::Tocar(c)) => {
                        if let Some(p) = p.take() {
                            let _ = p.Shutdown();
                        }
                        e = Estado { qual: Some(c.clone()), ..Default::default() };
                        let ouvido: IMFPMediaPlayerCallback = Ouvido(volta.clone()).into();
                        let mut novo = None;
                        let r = if winshell::sistema::tem(w!("mfplay.dll")) {
                            MFPCreateMediaPlayer(PCWSTR::null(), false, MFP_OPTION_FREE_THREADED_CALLBACK, &ouvido, None, Some(&mut novo))
                        } else {
                            Err(Error::new(E_NOTIMPL, t!("This Windows came without its media features")))
                        };
                        let r = r.and_then(|_| {
                            let n = novo.ok_or_else(Error::empty)?;
                            let mut i = None;
                            n.CreateMediaItemFromURL(&HSTRING::from(c.as_path()), true, 0, Some(&mut i))?;
                            n.SetMediaItem(&i.ok_or_else(Error::empty)?)?;
                            // Nos testes toca de verdade, mas sem som.
                            if em_teste() {
                                n.SetMute(true)?;
                            }
                            n.Play()?;
                            Ok(n)
                        });
                        match r {
                            Ok(n) => {
                                e.tocando = true;
                                p = Some(n);
                            }
                            Err(x) => e.erro = Some(texto_do_erro(&x)),
                        }
                    }
                    Ok(Ordem::Pausar(sim)) => {
                        if let Some(p) = &p {
                            e.tocando = if sim { p.Pause().is_err() } else { p.Play().is_ok() };
                        }
                    }
                    Ok(Ordem::Parar) => {
                        if let Some(p) = p.take() {
                            let _ = p.Shutdown();
                        }
                        e = Estado::default();
                    }
                    Ok(Ordem::Fim) => {
                        e.tocando = false;
                        e.acabou = true;
                    }
                    Ok(Ordem::Erro(h)) => {
                        e.tocando = false;
                        e.erro = Some(texto_do_erro(&Error::from_hresult(h)));
                    }
                }
                if let Some(p) = &p {
                    e.dur = segundos(p.GetDuration(&MFP_POSITIONTYPE_100NS)).max(e.dur);
                    if !e.acabou {
                        e.pos = segundos(p.GetPosition(&MFP_POSITIONTYPE_100NS));
                    }
                }
                e.desde = Some(Instant::now());
                if !canal.mandar(Novidade::Som(e.clone())) {
                    break;
                }
            }
            if let Some(p) = p.take() {
                let _ = p.Shutdown();
            }
        });
        Tocador(tx)
    }
    pub fn tocar(&self, p: PathBuf) {
        let _ = self.0.send(Ordem::Tocar(p));
    }
    pub fn pausar(&self, sim: bool) {
        let _ = self.0.send(Ordem::Pausar(sim));
    }
    /// Fecha o arquivo: ele pode ser movido ou apagado.
    pub fn parar(&self) {
        let _ = self.0.send(Ordem::Parar);
    }
}
