//! Toca músicas pela Media Foundation, em uma linha própria. Sem tocar nada, a linha dorme e nada fica aberto.
//! `unsafe` aqui: chamadas COM do tocador; ele nasce, trabalha e morre nesta linha.
use super::{fundo::*, transferencia::em_teste};
use std::{
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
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
    Parar(Sender<()>),
    Fim,
    Erro(HRESULT),
}
pub struct Tocador(Sender<Ordem>);

/// O arquivo que o tocador está largando.
pub struct Soltando(Receiver<()>, PathBuf);
impl Soltando {
    /// Espera o arquivo ficar livre, no máximo uns segundos. Chame fora da linha da janela.
    pub fn esperar(self) {
        let _ = self.0.recv_timeout(Duration::from_secs(5));
        // O Windows fecha o arquivo um pouco depois de o tocador responder.
        let fim = Instant::now() + Duration::from_secs(2);
        while Instant::now() < fim && std::fs::OpenOptions::new().read(true).share_mode(0).open(&self.1).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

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
                    Ok(Ordem::Parar(feito)) => {
                        if let Some(p) = p.take() {
                            let _ = p.Shutdown();
                        }
                        e = Estado::default();
                        let _ = feito.send(());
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
    /// Fecha o arquivo que está tocando. Ele só pode ser movido ou apagado depois de [`Soltando::esperar`].
    pub fn parar(&self, arquivo: PathBuf) -> Soltando {
        let (feito, resposta) = channel();
        let _ = self.0.send(Ordem::Parar(feito));
        Soltando(resposta, arquivo)
    }
}

#[cfg(test)]
pub mod provas {
    use super::*;
    use winshell::ui::Punho;
    /// Um .wav de silêncio.
    pub fn silencio(ms: u32) -> Vec<u8> {
        let n = ms * 16;
        let formato = [&16u32.to_le_bytes()[..], &[1, 0, 1, 0], &8_000u32.to_le_bytes(), &16_000u32.to_le_bytes(), &[2, 0, 16, 0]].concat();
        let mut v = [b"RIFF", &(36 + n).to_le_bytes()[..], b"WAVEfmt ", &formato, b"data", &n.to_le_bytes()].concat();
        v.resize(v.len() + n as usize, 0);
        v
    }
    /// Há por onde sair som? Um servidor, como o do GitHub, não tem.
    pub fn ha_saida() -> bool {
        use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).and_then(|e| e.GetDefaultAudioEndpoint(eRender, eConsole)).is_ok()
        }
    }
    #[test]
    fn toca_pausa_acaba_e_conta_o_erro() {
        if !ha_saida() {
            return println!("sem saída de som neste PC");
        }
        let m = crate::operacoes::provas::Mesa::nova("som", &[("ruim.mp3", "isto não é música")]);
        std::fs::write(m.join("a.wav"), silencio(400)).unwrap();
        let (tx, rx) = channel();
        let t = Tocador::novo(Canal { tx, av: Punho { h: Default::default() }.avisador() });
        let ate = |o_que: &str, f: &dyn Fn(&Estado) -> bool| {
            let mut vistos = vec![];
            loop {
                match rx.recv_timeout(Duration::from_secs(10)) {
                    Ok(Novidade::Som(e)) if f(&e) => return e,
                    Ok(Novidade::Som(e)) => vistos.push(e),
                    Ok(_) => {}
                    Err(_) => panic!("não aconteceu: {o_que}; o tocador contou {vistos:?}"),
                }
            }
        };
        t.tocar(m.caminho("a.wav"));
        let e = ate("tocar", &|e| e.tocando || e.erro.is_some());
        if let Some(e) = e.erro {
            return println!("sem som neste PC: {e}");
        }
        assert_eq!(e.qual, Some(m.caminho("a.wav")));
        t.pausar(true);
        ate("pausar", &|e| !e.tocando && !e.acabou);
        t.pausar(false);
        let e = ate("acabar", &|e| e.acabou);
        assert!(!e.tocando && (0.35..0.5).contains(&e.dur), "{e:?}");
        t.tocar(m.caminho("ruim.mp3"));
        let e = ate("dar erro", &|e| e.erro.is_some());
        assert!(!e.tocando && e.qual == Some(m.caminho("ruim.mp3")), "{e:?}");
        t.parar(m.caminho("ruim.mp3")).esperar();
        assert_eq!(Estado { desde: None, ..ate("parar", &|e| e.qual.is_none()) }, Estado::default());
    }
}
