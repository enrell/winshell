//! A música ou o vídeo que está tocando em qualquer programa. Só é acompanhada enquanto o painel rápido está aberto.
//! `unsafe` aqui: decodificação da capa pelo Windows, com objetos que vivem só dentro da função.
use super::{
    correio::{Correio, Novidade},
    oficina::Linha,
};
use std::cell::RefCell;
use windows::{
    core::*,
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Sessao, GlobalSystemMediaTransportControlsSessionManager as Gerente,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Estado,
    },
    Storage::Streams::IRandomAccessStreamReference,
    Win32::{
        Graphics::Imaging::WICDecodeMetadataCacheOnDemand,
        System::{Com::IStream, WinRT::CreateStreamOverRandomAccessStream},
    },
};
use winshell::ui::{imagem, Pixels};

#[derive(Clone, Debug, Default)]
pub struct Musica {
    pub titulo: String,
    pub artista: String,
    pub capa: Option<Pixels>,
    pub tocando: bool,
    pub volta: bool,
    pub avanca: bool,
    pub pausa: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comando {
    Alternar,
    Proxima,
    Anterior,
}

struct Ligado {
    correio: Correio,
    linha: Linha,
    gerente: Gerente,
    trocou: i64,
    atual: Option<(Sessao, i64, i64)>,
}
impl Ligado {
    fn soltar(&mut self) {
        if let Some((s, a, b)) = self.atual.take() {
            let _ = s.RemoveMediaPropertiesChanged(a);
            let _ = s.RemovePlaybackInfoChanged(b);
        }
    }
}
impl Drop for Ligado {
    fn drop(&mut self) {
        self.soltar();
        let _ = self.gerente.RemoveCurrentSessionChanged(self.trocou);
    }
}
thread_local! {
    /// Na linha dos aparelhos: a que só cuida da mídia.
    static LINHA: RefCell<Option<Linha>> = const { RefCell::new(None) };
    static MIDIA: RefCell<Option<Ligado>> = const { RefCell::new(None) };
}

/// Quem pergunta algo a um programa de mídia travado fica esperando, sem prazo. Por isso a mídia tem uma linha só dela: as três funções que o painel
/// chama, na linha dos aparelhos, apenas passam o pedido adiante, e o resto do painel não espera.
pub fn ligar(correio: Correio) {
    abrir(move |l| comecar(correio, l));
}
fn abrir(comecar: impl FnOnce(Linha) + Send + 'static) {
    let l = Linha::nova("midia", false);
    let dela = l.clone();
    l.fazer(move || comecar(dela));
    LINHA.set(Some(l));
}
pub fn desligar() {
    if let Some(l) = LINHA.take() {
        l.fazer(|| drop(MIDIA.take()));
    }
}
pub fn mandar(c: Comando) {
    LINHA.with_borrow(|l| {
        if let Some(l) = l {
            l.fazer(move || comandar(c));
        }
    });
}
fn comecar(correio: Correio, linha: Linha) {
    let r = (|| {
        let gerente = Gerente::RequestAsync()?.join()?;
        let l = linha.clone();
        let trocou = gerente.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            l.fazer(seguir);
            Ok(())
        }))?;
        Result::Ok(Ligado { correio: correio.clone(), linha, gerente, trocou, atual: None })
    })();
    match r {
        Ok(g) => {
            MIDIA.with(|m| *m.borrow_mut() = Some(g));
            seguir();
        }
        Err(_) => {
            correio.mandar(Novidade::Musica(None));
        }
    }
}
/// Passa a acompanhar o programa que o Windows considera o atual.
fn seguir() {
    MIDIA.with(|m| {
        let mut m = m.borrow_mut();
        let Some(g) = m.as_mut() else { return };
        g.soltar();
        if let Ok(s) = g.gerente.GetCurrentSession() {
            let (a, b) = (g.linha.clone(), g.linha.clone());
            let a = s
                .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    a.fazer(ler);
                    Ok(())
                }))
                .unwrap_or(0);
            let b = s
                .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                    b.fazer(ler);
                    Ok(())
                }))
                .unwrap_or(0);
            g.atual = Some((s, a, b));
        }
    });
    ler();
}
fn ler() {
    MIDIA.with(|m| {
        let m = m.borrow();
        let Some(g) = m.as_ref() else { return };
        g.correio.mandar(Novidade::Musica(g.atual.as_ref().and_then(|s| musica(&s.0).ok()).filter(|m| !m.titulo.is_empty())));
    });
}
fn musica(s: &Sessao) -> Result<Musica> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let artista = p.Artist()?.to_string_lossy();
    Ok(Musica {
        titulo: p.Title()?.to_string_lossy(),
        artista: if artista.is_empty() { p.AlbumArtist()?.to_string_lossy() } else { artista },
        capa: p.Thumbnail().and_then(|t| capa(&t)).ok(),
        tocando: i.PlaybackStatus()? == Estado::Playing,
        volta: c.IsPreviousEnabled()?,
        avanca: c.IsNextEnabled()?,
        pausa: c.IsPlayPauseToggleEnabled()? || c.IsPauseEnabled()? || c.IsPlayEnabled()?,
    })
}
fn capa(t: &IRandomAccessStreamReference) -> Result<Pixels> {
    unsafe {
        let f: IStream = CreateStreamOverRandomAccessStream(&t.OpenReadAsync()?.join()?)?;
        let d = imagem::wic()?.CreateDecoderFromStream(&f, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        imagem::ler_fonte(&d.GetFrame(0)?.cast()?, Some(224))
    }
}
fn comandar(c: Comando) {
    MIDIA.with(|m| {
        if let Some((s, ..)) = m.borrow().as_ref().and_then(|g| g.atual.as_ref()) {
            let _ = match c {
                Comando::Alternar => s.TryTogglePlayPauseAsync(),
                Comando::Proxima => s.TrySkipNextAsync(),
                Comando::Anterior => s.TrySkipPreviousAsync(),
            };
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::{sync::mpsc::*, time::Duration};
    thread_local!(static ATE_O_FIM: RefCell<Option<Sender<&'static str>>> = const { RefCell::new(None) });
    /// Com o programa travado, abrir o painel, apertar os botões dele e fechá-lo voltam na hora. Quando ele responde, nada fica para trás.
    #[test]
    fn programa_travado_nao_segura_o_painel() {
        let prazo = Duration::from_secs(10);
        let (solta, travado) = channel::<()>();
        let (diz, disse) = channel();
        abrir(move |_| {
            let _ = travado.recv_timeout(prazo);
            let _ = diz.send("respondeu");
            ATE_O_FIM.set(Some(diz));
        });
        mandar(Comando::Alternar);
        desligar();
        // Depois de fechado, um clique atrasado não faz nada.
        mandar(Comando::Proxima);
        assert_eq!(disse.try_recv(), Err(TryRecvError::Empty));
        solta.send(()).unwrap();
        assert_eq!(disse.recv_timeout(prazo), Ok("respondeu"));
        // A linha acabou: ninguém mais a segura.
        assert_eq!(disse.recv_timeout(prazo), Err(RecvTimeoutError::Disconnected));
    }
}
