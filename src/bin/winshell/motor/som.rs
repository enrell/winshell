//! Som: volume geral, de cada programa e por onde ele sai. Nada é consultado de tempos em tempos: o Windows avisa cada mudança.
//! `unsafe` aqui: objetos COM do som, usados só na linha que os criou; os avisos chegam em linhas do Windows e só mandam mensagens.
use super::{
    apps,
    correio::{Correio, Novidade},
    oficina::Linha,
    politica,
};
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Media::Audio::{Endpoints::*, *},
        System::{
            Com::{StructuredStorage, *},
            Threading::*,
        },
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
};

/// De 0 a 1. `saida` é o nome do aparelho por onde o som sai.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Volume {
    pub nivel: f32,
    pub mudo: bool,
    pub saida: String,
}
/// Um programa com som. As várias sessões dele andam juntas.
#[derive(Clone, Debug, PartialEq)]
pub struct Canal {
    pub chave: String,
    pub nome: String,
    pub nivel: f32,
    pub mudo: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Saida {
    pub id: String,
    pub nome: String,
    pub atual: bool,
}
pub const SONS_DO_SISTEMA: &str = "sistema";

struct Geral {
    vol: IAudioEndpointVolume,
    aviso: IAudioEndpointVolumeCallback,
}
impl Drop for Geral {
    fn drop(&mut self) {
        unsafe {
            let _ = self.vol.UnregisterControlChangeNotify(&self.aviso);
        }
    }
}
struct Mesa {
    gerente: IAudioSessionManager2,
    nova: IAudioSessionNotification,
    sessoes: Vec<(String, IAudioSessionControl, IAudioSessionEvents)>,
}
impl Drop for Mesa {
    fn drop(&mut self) {
        unsafe {
            for (_, c, e) in &self.sessoes {
                let _ = c.UnregisterAudioSessionNotification(e);
            }
            let _ = self.gerente.UnregisterSessionNotification(&self.nova);
        }
    }
}
struct Ligado {
    correio: Correio,
    linha: Linha,
    enumera: IMMDeviceEnumerator,
    cliente: IMMNotificationClient,
    geral: Option<Geral>,
    mesa: Option<Mesa>,
    /// Já há uma releitura dos canais na fila.
    fila: Arc<AtomicBool>,
}
impl Drop for Ligado {
    fn drop(&mut self) {
        unsafe {
            let _ = self.enumera.UnregisterEndpointNotificationCallback(&self.cliente);
        }
    }
}
thread_local!(static SOM: RefCell<Option<Ligado>> = const { RefCell::new(None) });
fn com<R>(f: impl FnOnce(&mut Ligado) -> R) -> Option<R> {
    SOM.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn letras(p: PWSTR) -> String {
    unsafe {
        let t = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        t
    }
}
fn nome_do_aparelho(d: &IMMDevice) -> String {
    unsafe {
        const NOME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
        d.OpenPropertyStore(STGM_READ)
            .and_then(|p: IPropertyStore| p.GetValue(&NOME))
            .and_then(|v| StructuredStorage::PropVariantToBSTR(&v))
            .map(|b| String::from_utf16_lossy(&b))
            .unwrap_or_default()
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct AvisoGeral {
    correio: Correio,
    saida: String,
}
impl IAudioEndpointVolumeCallback_Impl for AvisoGeral_Impl {
    fn OnNotify(&self, p: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(d) = unsafe { p.as_ref() } {
            self.correio.mandar(Novidade::Som(Some(Volume { nivel: d.fMasterVolume, mudo: d.bMuted.as_bool(), saida: self.saida.clone() })));
        }
        Ok(())
    }
}
#[implement(IMMNotificationClient)]
struct AvisoAparelho(Linha);
impl IMMNotificationClient_Impl for AvisoAparelho_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.0.fazer(religar);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, f: EDataFlow, r: ERole, _: &PCWSTR) -> Result<()> {
        if f == eRender && r == eConsole {
            self.0.fazer(religar);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
/// Um programa começou, parou ou mudou de volume. Várias mudanças seguidas viram uma releitura só.
#[implement(IAudioSessionNotification, IAudioSessionEvents)]
struct AvisoCanal {
    linha: Linha,
    fila: Arc<AtomicBool>,
}
impl AvisoCanal_Impl {
    fn reler(&self) -> Result<()> {
        if !self.fila.swap(true, Relaxed) {
            let f = self.fila.clone();
            self.linha.fazer(move || {
                std::thread::sleep(std::time::Duration::from_millis(60));
                f.store(false, Relaxed);
                ler_canais();
            });
        }
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for AvisoCanal_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.reler()
    }
}
impl IAudioSessionEvents_Impl for AvisoCanal_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        self.reler()
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.reler()
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.reler()
    }
}

/// Começa a acompanhar o volume geral. Todas as funções daqui para baixo rodam na `linha` do som.
pub fn ligar(correio: Correio, linha: Linha) {
    unsafe {
        let Ok(enumera) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            correio.mandar(Novidade::Som(None));
            return;
        };
        let cliente: IMMNotificationClient = AvisoAparelho(linha.clone()).into();
        let _ = enumera.RegisterEndpointNotificationCallback(&cliente);
        SOM.with(|s| *s.borrow_mut() = Some(Ligado { correio, linha, enumera, cliente, geral: None, mesa: None, fila: Default::default() }));
        religar();
    }
}
#[cfg(test)]
pub fn desligar() {
    let s = SOM.with(|s| s.borrow_mut().take());
    drop(s);
}
/// O aparelho mudou: acompanha o novo.
fn religar() {
    let com_mesa = com(|s| {
        s.geral = None;
        let v = (|| unsafe {
            let d = s.enumera.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let vol: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
            let saida = nome_do_aparelho(&d);
            let aviso: IAudioEndpointVolumeCallback = AvisoGeral { correio: s.correio.clone(), saida: saida.clone() }.into();
            vol.RegisterControlChangeNotify(&aviso)?;
            let v = Volume { nivel: vol.GetMasterVolumeLevelScalar()?, mudo: vol.GetMute()?.as_bool(), saida };
            s.geral = Some(Geral { vol, aviso });
            Result::Ok(v)
        })()
        .ok();
        s.correio.mandar(Novidade::Som(v));
        s.mesa.is_some()
    })
    .unwrap_or(false);
    if com_mesa {
        abrir_mesa();
    }
}
pub fn por_volume(v: f32) {
    com(|s| {
        if let Some(g) = &s.geral {
            unsafe {
                let _ = g.vol.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
                if v > 0.0 && g.vol.GetMute().is_ok_and(|m| m.as_bool()) {
                    let _ = g.vol.SetMute(false, std::ptr::null());
                }
            }
        }
    });
}
pub fn por_mudo(m: bool) {
    com(|s| {
        if let Some(g) = &s.geral {
            unsafe {
                let _ = g.vol.SetMute(m, std::ptr::null());
            }
        }
    });
}

/// Com o painel aberto: acompanha também o volume de cada programa e a lista de aparelhos.
pub fn abrir_mesa() {
    com(|s| unsafe {
        s.mesa = None;
        let nova: IAudioSessionNotification = AvisoCanal { linha: s.linha.clone(), fila: s.fila.clone() }.into();
        let g = s.enumera.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None));
        let Ok(gerente) = g else {
            s.correio.mandar(Novidade::Canais(vec![]));
            return;
        };
        let _ = gerente.RegisterSessionNotification(&nova);
        s.mesa = Some(Mesa { gerente, nova, sessoes: vec![] });
    });
    ler_canais();
    com(|s| {
        let l = saidas(&s.enumera);
        s.correio.mandar(Novidade::Saidas(l));
    });
}
pub fn fechar_mesa() {
    com(|s| s.mesa = None);
}
fn saidas(e: &IMMDeviceEnumerator) -> Vec<Saida> {
    unsafe {
        let atual = e.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| d.GetId()).map(letras).unwrap_or_default();
        let Ok(c) = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return vec![] };
        (0..c.GetCount().unwrap_or(0))
            .filter_map(|i| {
                let d = c.Item(i).ok()?;
                let id = letras(d.GetId().ok()?);
                Some(Saida { nome: nome_do_aparelho(&d), atual: id == atual, id })
            })
            .collect()
    }
}
fn programa(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}
fn ler_canais() {
    com(|s| unsafe {
        let Some(m) = &mut s.mesa else { return };
        let Ok(l) = m.gerente.GetSessionEnumerator() else { return };
        for (_, c, e) in m.sessoes.drain(..) {
            let _ = c.UnregisterAudioSessionNotification(&e);
        }
        let mut v = vec![];
        for i in 0..l.GetCount().unwrap_or(0) {
            let Ok(c) = l.GetSession(i) else { continue };
            if c.GetState().is_ok_and(|e| e == AudioSessionStateExpired) {
                continue;
            }
            let Ok(c2) = c.cast::<IAudioSessionControl2>() else { continue };
            let Ok(vol) = c.cast::<ISimpleAudioVolume>() else { continue };
            let (chave, nome) = if c2.IsSystemSoundsSession() == S_OK {
                (SONS_DO_SISTEMA.to_string(), "Sons do Windows".to_string())
            } else {
                let Some(p) = c2.GetProcessId().ok().and_then(programa) else { continue };
                let nome = apps::descricao(&p)
                    .unwrap_or_else(|| std::path::Path::new(&p).file_stem().map_or(p.clone(), |s| s.to_string_lossy().into_owned()));
                (p.to_lowercase(), nome)
            };
            let e: IAudioSessionEvents = AvisoCanal { linha: s.linha.clone(), fila: s.fila.clone() }.into();
            if c.RegisterAudioSessionNotification(&e).is_ok() {
                m.sessoes.push((chave.clone(), c, e));
            }
            v.push(Canal { chave, nome, nivel: vol.GetMasterVolume().unwrap_or(1.0), mudo: vol.GetMute().is_ok_and(|m| m.as_bool()) });
        }
        s.correio.mandar(Novidade::Canais(juntar(v)));
    });
}
/// As várias sessões de um programa viram um canal só, com o volume da primeira. Os sons do Windows ficam no fim.
fn juntar(sessoes: Vec<Canal>) -> Vec<Canal> {
    let mut v: Vec<Canal> = vec![];
    for s in sessoes {
        if v.iter().all(|c| c.chave != s.chave) {
            v.push(s);
        }
    }
    v.sort_by_key(|c| (c.chave == SONS_DO_SISTEMA, apps::simples(&c.nome)));
    v
}
/// `nivel` ou `mudo` do programa inteiro.
pub fn por_canal(chave: &str, nivel: Option<f32>, mudo: Option<bool>) {
    com(|s| {
        if let Some(m) = &s.mesa {
            for (k, c, _) in &m.sessoes {
                if k != chave {
                    continue;
                }
                if let Ok(v) = c.cast::<ISimpleAudioVolume>() {
                    unsafe {
                        if let Some(n) = nivel {
                            let _ = v.SetMasterVolume(n.clamp(0.0, 1.0), std::ptr::null());
                        }
                        if let Some(m) = mudo {
                            let _ = v.SetMute(m, std::ptr::null());
                        }
                    }
                }
            }
        }
    });
}
/// Troca o aparelho. Se o Windows recusar, abre a tela de som dele.
pub fn trocar_saida(id: &str) {
    if politica::tornar_padrao(id).is_err() {
        apps::abrir("ms-settings:sound", None, false);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn um_canal_por_programa() {
        let c = |chave: &str, nome: &str, nivel| Canal { chave: chave.into(), nome: nome.into(), nivel, mudo: false };
        let v = juntar(vec![
            c(SONS_DO_SISTEMA, "Sons do Windows", 1.0),
            c("z.exe", "Zebra", 0.5),
            c("a.exe", "água", 0.2),
            c("z.exe", "Zebra", 0.9),
            c("m.exe", "Mapa", 0.3),
            c("a.exe", "água", 0.7),
        ]);
        assert_eq!(v.iter().map(|c| (c.nome.as_str(), c.nivel)).collect::<Vec<_>>(), [("água", 0.2), ("Mapa", 0.3), ("Zebra", 0.5), ("Sons do Windows", 1.0)]);
        assert!(juntar(vec![]).is_empty());
    }
    /// Só leituras: nada do som do PC muda.
    #[test]
    fn le_sem_quebrar() {
        let (tx, rx) = std::sync::mpsc::channel();
        let c = Correio::novo(tx);
        let l = Linha::nova("som de teste", false);
        let (c2, l2) = (c, l.clone());
        l.fazer(move || {
            ligar(c2, l2);
            abrir_mesa();
            fechar_mesa();
            desligar();
        });
        let espera = std::time::Duration::from_secs(5);
        match rx.recv_timeout(espera) {
            Ok(Novidade::Som(Some(v))) => {
                assert!((0.0..=1.0).contains(&v.nivel) && !v.saida.is_empty());
                assert!(matches!(rx.recv_timeout(espera), Ok(Novidade::Canais(_))));
                assert!(matches!(rx.recv_timeout(espera), Ok(Novidade::Saidas(s)) if s.iter().filter(|s| s.atual).count() == 1));
            }
            Ok(Novidade::Som(None)) => {}
            _ => panic!("sem resposta"),
        }
    }
}
