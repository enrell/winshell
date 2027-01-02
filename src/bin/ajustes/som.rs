//! Som: aparelhos, volume geral, volume por aplicativo e níveis. O Windows avisa cada mudança; só o medidor é consultado,
//! e só enquanto algo toca com a página à vista.
//! `unsafe` aqui: objetos COM do Core Audio, usados na linha de execução que os criou. Os avisos chegam em linhas do Windows e só mandam uma mensagem.
use crate::{
    escrita::{explicar, permitido},
    nucleo::{Canal, Novidade},
    politica, processo,
};
use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
};

type Res<T> = std::result::Result<T, String>;
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Alvo {
    Geral,
    Entrada,
    Faixa(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Forma {
    Caixas,
    Fones,
    Microfone,
    Monitor,
    Digital,
    #[default]
    Outra,
}
impl Forma {
    pub fn nome(self) -> &'static str {
        match self {
            Forma::Caixas => t!("Speakers"),
            Forma::Fones => t!("Headphones"),
            Forma::Microfone => t!("Microphone"),
            Forma::Monitor => t!("Monitor"),
            Forma::Digital => t!("Digital output"),
            Forma::Outra => t!("Sound device"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Aparelho {
    pub id: String,
    pub nome: String,
    pub forma: Forma,
    pub padrao: bool,
}
/// Um aplicativo na mesa. `chave` é o caminho do programa; as várias sessões dele andam juntas.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Faixa {
    pub chave: String,
    pub nome: String,
    pub volume: f32,
    pub mudo: bool,
    pub tocando: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub saidas: Vec<Aparelho>,
    pub entradas: Vec<Aparelho>,
    /// Volume de 0 a 1 e mudo; `None` sem aparelho.
    pub geral: Option<(f32, bool)>,
    pub entrada: Option<(f32, bool)>,
    pub faixas: Vec<Faixa>,
    /// Quem está ouvindo o microfone agora.
    pub usando: Vec<String>,
    pub mono: bool,
    pub testando: bool,
}
pub const AVISOS: &str = "avisos do windows";

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
    /// O Windows avisou: mudou um aparelho ou apareceu um aplicativo.
    MudouLista,
    MudouValor,
    Volume(Alvo, f32),
    Mudo(Alvo, bool),
    Padrao(String),
    /// A mesa está à vista: medir os níveis.
    Ver(bool),
    Testar(bool),
}

/// O que a mesa de som sabe fazer. A de verdade fala com o Windows; a dos testes, com a memória.
pub trait Mesa {
    fn ler(&mut self, refazer: bool) -> Res<Estado>;
    fn volume(&mut self, a: &Alvo, v: f32) -> Res<()>;
    fn mudo(&mut self, a: &Alvo, m: bool) -> Res<()>;
    fn padrao(&mut self, id: &str) -> Res<()>;
    fn niveis(&mut self) -> Vec<(Alvo, f32)>;
    fn testar(&mut self, liga: bool) -> Res<()>;
}

/// Junta pedidos parados na fila: de um arraste, só o último volume de cada faixa interessa.
fn enxugar(v: Vec<Pedido>) -> Vec<Pedido> {
    let mut s: Vec<Pedido> = vec![];
    for p in v {
        let igual = |o: &Pedido| match (o, &p) {
            (Pedido::Volume(a, _), Pedido::Volume(b, _)) | (Pedido::Mudo(a, _), Pedido::Mudo(b, _)) => a == b,
            (a, b) => a == b,
        };
        s.retain(|o| !igual(o));
        s.push(p);
    }
    s
}

/// Atende até a janela fechar. `ja` são os pedidos que chegaram antes de a mesa abrir.
pub fn laco(mesa: &mut dyn Mesa, ja: &mut dyn Iterator<Item = Pedido>, rx: &Receiver<Pedido>, canal: &Canal) {
    let (mut ver, mut testando) = (false, false);
    for p in ja {
        if let Pedido::Ver(v) = p {
            ver = v;
        }
    }
    let mut ultimo = Estado::default();
    let mut antes: Vec<(Alvo, f32)> = vec![];
    let mut quietos = 0;
    let publicar = |mesa: &mut dyn Mesa, refazer: bool, forcar: bool, testando: bool, u: &mut Estado| match mesa.ler(refazer) {
        Ok(e) => {
            let e = Estado { testando, ..e };
            if forcar || e != *u {
                *u = e.clone();
                canal.mandar(Novidade::Som(e))
            } else {
                true
            }
        }
        Err(t) => {
            canal.falhou(t);
            true
        }
    };
    // O microfone que está aberto no teste. Vazio: ainda não se sabe qual é.
    let mut aberto: Option<Option<String>> = None;
    let entrada = |e: &Estado| e.entradas.iter().find(|a| a.padrao).map(|a| a.id.clone());
    if !publicar(mesa, true, true, false, &mut ultimo) {
        return;
    }
    loop {
        let medir = ver && (testando || ultimo.faixas.iter().any(|f| f.tocando));
        // Sem som há um tempo, mede devagar: um programa pode manter a faixa aberta em silêncio.
        let r = if medir {
            rx.recv_timeout(Duration::from_millis(if quietos > 60 { 250 } else { 33 }))
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let primeiro = match r {
            Err(RecvTimeoutError::Disconnected) => {
                let _ = mesa.testar(false);
                return;
            }
            Err(RecvTimeoutError::Timeout) => {
                let n = mesa.niveis();
                let mudou = n.len() != antes.len() || n.iter().zip(&antes).any(|(a, b)| a.0 != b.0 || (a.1 - b.1).abs() > 0.004);
                if mudou {
                    quietos = 0;
                    antes = n.clone();
                    if !canal.mandar(Novidade::Niveis(n)) {
                        return;
                    }
                } else {
                    quietos += 1;
                }
                continue;
            }
            Ok(p) => p,
        };
        if matches!(primeiro, Pedido::MudouLista | Pedido::MudouValor) {
            std::thread::sleep(Duration::from_millis(30));
        }
        let (mut refazer, mut forcar, mut reler) = (false, false, false);
        for p in enxugar(std::iter::once(primeiro).chain(rx.try_iter()).collect()) {
            let feito = match p {
                Pedido::Reler => {
                    refazer = true;
                    forcar = true;
                    reler = true;
                    Ok(())
                }
                Pedido::MudouLista => {
                    refazer = true;
                    reler = true;
                    Ok(())
                }
                Pedido::MudouValor => {
                    reler = true;
                    Ok(())
                }
                Pedido::Ver(v) => {
                    ver = v;
                    quietos = 0;
                    if !v && testando {
                        testando = false;
                        reler = true;
                        forcar = true;
                        mesa.testar(false)
                    } else {
                        Ok(())
                    }
                }
                Pedido::Testar(t) => {
                    reler = true;
                    forcar = true;
                    let r = mesa.testar(t);
                    testando = t && r.is_ok();
                    aberto = None;
                    r
                }
                Pedido::Volume(a, v) => {
                    reler = true;
                    mesa.volume(&a, v.clamp(0.0, 1.0))
                }
                Pedido::Mudo(a, m) => {
                    reler = true;
                    mesa.mudo(&a, m)
                }
                Pedido::Padrao(id) => {
                    reler = true;
                    refazer = true;
                    forcar = true;
                    mesa.padrao(&id)
                }
            };
            if let Err(t) = feito {
                forcar = true;
                canal.falhou(t);
            }
        }
        if !medir {
            antes.clear();
        }
        if reler && !publicar(mesa, refazer, forcar, testando, &mut ultimo) {
            return;
        }
        // O microfone padrão mudou no meio do teste: o medidor já é o do novo, que só anda depois de aberto.
        if testando {
            let agora = entrada(&ultimo);
            if aberto.get_or_insert_with(|| agora.clone()) != &agora {
                aberto = Some(agora);
                if let Err(t) = mesa.testar(true) {
                    testando = false;
                    canal.falhou(t);
                    if !publicar(mesa, false, true, false, &mut ultimo) {
                        return;
                    }
                }
            }
        }
    }
}
/// Abre a mesa e atende. Se o som do Windows não responde, a página fica sabendo, e cada pedido de releitura tenta de novo.
fn servir(abrir: &mut dyn FnMut() -> Res<Box<dyn Mesa>>, rx: &Receiver<Pedido>, canal: &Canal) {
    let mut ver = None;
    loop {
        match abrir() {
            Ok(mut m) => return laco(m.as_mut(), &mut std::iter::empty().chain(ver).map(Pedido::Ver), rx, canal),
            Err(e) => {
                if !canal.mandar(Novidade::Som(Estado::default())) {
                    return;
                }
                canal.falhou(e);
            }
        }
        loop {
            match rx.recv() {
                Err(_) => return,
                Ok(Pedido::Reler | Pedido::MudouLista) => break,
                Ok(Pedido::Ver(v)) => ver = Some(v),
                Ok(_) => {}
            }
        }
    }
}

// O Windows de verdade -----------------------------------------------------------------------------------------------

/// Marca das nossas mudanças, para não reagir ao próprio eco.
const NOSSA: GUID = GUID::from_u128(0x6d1b2f0e_5b1c_4a7e_9a53_77696e736865);
#[implement(IMMNotificationClient, IAudioSessionNotification, IAudioEndpointVolumeCallback, IAudioSessionEvents)]
struct Avisos {
    tx: Sender<Pedido>,
}
impl Avisos {
    fn lista(&self) -> Result<()> {
        let _ = self.tx.send(Pedido::MudouLista);
        Ok(())
    }
    fn valor(&self, g: *const GUID) -> Result<()> {
        if g.is_null() || unsafe { *g } != NOSSA {
            let _ = self.tx.send(Pedido::MudouValor);
        }
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Avisos_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.lista()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.lista()
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.lista()
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.lista()
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Avisos_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.lista()
    }
}
impl IAudioEndpointVolumeCallback_Impl for Avisos_Impl {
    fn OnNotify(&self, d: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if d.is_null() {
            return Ok(());
        }
        self.valor(unsafe { &(*d).guidEventContext })
    }
}
impl IAudioSessionEvents_Impl for Avisos_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, g: *const GUID) -> Result<()> {
        self.valor(g)
    }
    fn OnStateChanged(&self, e: AudioSessionState) -> Result<()> {
        if e == AudioSessionStateExpired {
            self.lista()
        } else {
            self.valor(std::ptr::null())
        }
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.lista()
    }
}

struct Sessao {
    controle: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
    medidor: IAudioMeterInformation,
    chave: String,
    nome: String,
}
struct Ponta {
    volume: IAudioEndpointVolume,
    medidor: IAudioMeterInformation,
    aparelho: IMMDevice,
}
pub struct MesaReal {
    en: IMMDeviceEnumerator,
    avisos: ComObject<Avisos>,
    geral: Option<Ponta>,
    entrada: Option<Ponta>,
    saidas: Vec<Aparelho>,
    entradas: Vec<Aparelho>,
    sessoes: Vec<Sessao>,
    ouvintes: Vec<Sessao>,
    gerentes: Vec<IAudioSessionManager2>,
    nomes: HashMap<u32, (String, String)>,
    teste: Option<IAudioClient>,
}

const NOME_APARELHO: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };
const DESCRICAO: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
/// "2- fifine Headset" vira "fifine Headset": o número é do Windows, para portas repetidas.
fn limpo(n: &str) -> String {
    match n.split_once("- ") {
        Some((d, r)) if !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()) => r.trim().into(),
        _ => n.trim().into(),
    }
}
/// O nome que diz algo a quem lê: o da placa, a não ser que se repita ou seja um monitor, em que vale a descrição.
fn nomear(v: &mut [(Aparelho, String, String)]) {
    let conta = |n: &str, v: &[(Aparelho, String, String)]| v.iter().filter(|x| x.1 == n).count();
    let repetidos: Vec<bool> = v.iter().map(|x| conta(&x.1, v) > 1).collect();
    for ((a, placa, desc), rep) in v.iter_mut().zip(repetidos) {
        a.nome = if placa.is_empty() || rep || matches!(a.forma, Forma::Monitor) {
            if desc.is_empty() {
                placa.clone()
            } else {
                desc.clone()
            }
        } else {
            placa.clone()
        };
        if a.nome.is_empty() {
            a.nome = a.forma.nome().into();
        }
    }
}
unsafe fn texto(p: Result<PWSTR>) -> String {
    let Ok(p) = p else { return String::new() };
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    s
}

impl MesaReal {
    pub fn nova(tx: Sender<Pedido>) -> Result<MesaReal> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let avisos = ComObject::new(Avisos { tx });
            en.RegisterEndpointNotificationCallback(&avisos.to_interface::<IMMNotificationClient>())?;
            Ok(MesaReal {
                en,
                avisos,
                geral: None,
                entrada: None,
                saidas: vec![],
                entradas: vec![],
                sessoes: vec![],
                ouvintes: vec![],
                gerentes: vec![],
                nomes: HashMap::new(),
                teste: None,
            })
        }
    }
    fn aparelhos(&self, fluxo: EDataFlow) -> Vec<(Aparelho, IMMDevice)> {
        unsafe {
            let padrao = self.en.GetDefaultAudioEndpoint(fluxo, eConsole).map(|d| texto(d.GetId())).unwrap_or_default();
            let mut v = vec![];
            let mut dev = vec![];
            let Ok(c) = self.en.EnumAudioEndpoints(fluxo, DEVICE_STATE_ACTIVE) else { return vec![] };
            for i in 0..c.GetCount().unwrap_or(0) {
                let Ok(d) = c.Item(i) else { continue };
                let id = texto(d.GetId());
                let ler = |p: &IPropertyStore, k: &PROPERTYKEY| {
                    p.GetValue(k).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.display().to_string()).unwrap_or_default()
                };
                let (placa, desc, forma) = d
                    .OpenPropertyStore(STGM_READ)
                    .map(|p| {
                        (
                            limpo(&ler(&p, &NOME_APARELHO)),
                            ler(&p, &DESCRICAO),
                            p.GetValue(&PKEY_AudioEndpoint_FormFactor).ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(10),
                        )
                    })
                    .unwrap_or_default();
                let forma = match forma {
                    1 => Forma::Caixas,
                    3 | 5 => {
                        if fluxo == eRender {
                            Forma::Fones
                        } else {
                            Forma::Microfone
                        }
                    }
                    4 => Forma::Microfone,
                    8 => Forma::Digital,
                    9 => Forma::Monitor,
                    _ => Forma::Outra,
                };
                v.push((Aparelho { padrao: id == padrao, id, nome: String::new(), forma }, placa, desc));
                dev.push(d);
            }
            nomear(&mut v);
            v.into_iter().map(|x| x.0).zip(dev).collect()
        }
    }
    /// Caminho e nome do programa de um processo, lembrados: o mesmo processo aparece em várias sessões.
    fn quem(&mut self, pid: u32) -> (String, String) {
        self.nomes
            .entry(pid)
            .or_insert_with(|| {
                let c = processo::caminho(pid);
                let n = processo::nome_do_programa(&c);
                (c.to_lowercase(), n)
            })
            .clone()
    }
    fn ponta(&self, d: &IMMDevice) -> Result<Ponta> {
        unsafe {
            let volume: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
            volume.RegisterControlChangeNotify(&self.avisos.to_interface::<IAudioEndpointVolumeCallback>())?;
            Ok(Ponta { volume, medidor: d.Activate(CLSCTX_ALL, None)?, aparelho: d.clone() })
        }
    }
    fn abrir_sessoes(&mut self, d: &IMMDevice) -> Vec<Sessao> {
        unsafe {
            let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return vec![] };
            let mut v = vec![];
            let Ok(l) = m.GetSessionEnumerator() else { return v };
            let _ = m.RegisterSessionNotification(&self.avisos.to_interface::<IAudioSessionNotification>());
            self.gerentes.push(m);
            for i in 0..l.GetCount().unwrap_or(0) {
                let Ok(s) = l.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if s.GetState() == Ok(AudioSessionStateExpired) {
                    continue;
                }
                let (Ok(volume), Ok(medidor)) = (s.cast(), s.cast()) else { continue };
                let pid = s.GetProcessId().unwrap_or(0);
                let (mut chave, mut nome) = if s.IsSystemSoundsSession() == HRESULT(0) { (AVISOS.into(), t!("Notifications").into()) } else { self.quem(pid) };
                if chave.is_empty() {
                    chave = format!("pid {pid}");
                }
                if nome.is_empty() {
                    nome = texto(s.GetDisplayName());
                    if nome.is_empty() || nome.starts_with('@') {
                        nome = t!("Another program").into();
                    }
                }
                let _ = s.RegisterAudioSessionNotification(&self.avisos.to_interface::<IAudioSessionEvents>());
                v.push(Sessao { controle: s, volume, medidor, chave, nome });
            }
            v
        }
    }
    fn soltar(&mut self) {
        unsafe {
            let e = self.avisos.to_interface::<IAudioSessionEvents>();
            for s in self.sessoes.drain(..).chain(self.ouvintes.drain(..)) {
                let _ = s.controle.UnregisterAudioSessionNotification(&e);
            }
            let n = self.avisos.to_interface::<IAudioSessionNotification>();
            for g in self.gerentes.drain(..) {
                let _ = g.UnregisterSessionNotification(&n);
            }
            let c = self.avisos.to_interface::<IAudioEndpointVolumeCallback>();
            for p in [self.geral.take(), self.entrada.take()].into_iter().flatten() {
                let _ = p.volume.UnregisterControlChangeNotify(&c);
            }
        }
    }
    fn refazer(&mut self) {
        self.soltar();
        self.nomes.clear();
        let s = self.aparelhos(eRender);
        let e = self.aparelhos(eCapture);
        self.geral = s.iter().find(|a| a.0.padrao).and_then(|a| self.ponta(&a.1).ok());
        self.entrada = e.iter().find(|a| a.0.padrao).and_then(|a| self.ponta(&a.1).ok());
        // Um programa pode tocar em uma saída que não é a padrão; a mesa mostra todos.
        for (_, d) in &s {
            let v = self.abrir_sessoes(d);
            self.sessoes.extend(v);
        }
        for (_, d) in &e {
            let v = self.abrir_sessoes(d);
            self.ouvintes.extend(v);
        }
        self.saidas = s.into_iter().map(|a| a.0).collect();
        self.entradas = e.into_iter().map(|a| a.0).collect();
    }
    fn fazer(&self, a: &Alvo, f: impl Fn(Option<&Ponta>, Option<&Sessao>) -> Result<()>) -> Res<()> {
        let nao = t!("Couldn't change the volume");
        let r = match a {
            Alvo::Geral => self.geral.as_ref().map(|p| f(Some(p), None)),
            Alvo::Entrada => self.entrada.as_ref().map(|p| f(Some(p), None)),
            Alvo::Faixa(c) => self.sessoes.iter().filter(|s| s.chave == *c).map(|s| f(None, Some(s))).reduce(|a, b| a.or(b)),
        };
        match r {
            None => Err(t!("That sound is no longer open.").into()),
            Some(r) => r.map_err(|e| explicar(nao, &e)),
        }
    }
}
impl Drop for MesaReal {
    fn drop(&mut self) {
        self.soltar();
        unsafe {
            let _ = self.en.UnregisterEndpointNotificationCallback(&self.avisos.to_interface::<IMMNotificationClient>());
        }
    }
}

impl Mesa for MesaReal {
    fn ler(&mut self, refazer: bool) -> Res<Estado> {
        unsafe {
            if refazer {
                self.refazer();
            }
            let ponta = |p: &Option<Ponta>| p.as_ref().and_then(|p| Some((p.volume.GetMasterVolumeLevelScalar().ok()?, p.volume.GetMute().ok()?.as_bool())));
            let mut faixas: Vec<Faixa> = vec![];
            for s in &self.sessoes {
                let (v, m, t) = (
                    s.volume.GetMasterVolume().unwrap_or(1.0),
                    s.volume.GetMute().is_ok_and(|m| m.as_bool()),
                    s.controle.GetState() == Ok(AudioSessionStateActive),
                );
                match faixas.iter_mut().find(|f| f.chave == s.chave) {
                    Some(f) => {
                        if t && !f.tocando {
                            f.volume = v;
                            f.mudo = m;
                        }
                        f.tocando |= t;
                    }
                    None => faixas.push(Faixa { chave: s.chave.clone(), nome: s.nome.clone(), volume: v, mudo: m, tocando: t }),
                }
            }
            // Quem toca vem primeiro; os avisos do Windows ficam no fim, como na prévia.
            faixas.sort_by_key(|f| (f.chave == AVISOS, !f.tocando, f.nome.to_lowercase()));
            let eu = std::process::id();
            let mut usando: Vec<String> = self
                .ouvintes
                .iter()
                .filter(|s| s.controle.GetState() == Ok(AudioSessionStateActive) && s.controle.GetProcessId() != Ok(eu))
                .map(|s| s.nome.clone())
                .collect();
            usando.sort();
            usando.dedup();
            let mono =
                winshell::registro::Chave::usuario().abrir(r"Software\Microsoft\Multimedia\Audio").ok().and_then(|k| k.numero("AccessibilityMonoMixState"))
                    == Some(1);
            Ok(Estado {
                saidas: self.saidas.clone(),
                entradas: self.entradas.clone(),
                geral: ponta(&self.geral),
                entrada: ponta(&self.entrada),
                faixas,
                usando,
                mono,
                testando: false,
            })
        }
    }
    fn volume(&mut self, a: &Alvo, v: f32) -> Res<()> {
        permitido()?;
        self.fazer(a, |p, s| unsafe {
            if let Some(p) = p {
                p.volume.SetMasterVolumeLevelScalar(v, &NOSSA)?;
                if v > 0.0 && *a == Alvo::Geral {
                    p.volume.SetMute(false, &NOSSA)?;
                }
            }
            if let Some(s) = s {
                s.volume.SetMasterVolume(v, &NOSSA)?;
            }
            Ok(())
        })
    }
    fn mudo(&mut self, a: &Alvo, m: bool) -> Res<()> {
        permitido()?;
        self.fazer(a, |p, s| unsafe {
            if let Some(p) = p {
                p.volume.SetMute(m, &NOSSA)?;
            }
            if let Some(s) = s {
                s.volume.SetMute(m, &NOSSA)?;
            }
            Ok(())
        })
    }
    fn padrao(&mut self, id: &str) -> Res<()> {
        permitido()?;
        politica::tornar_padrao(id).map_err(|_| t!("Windows didn't allow changing it from here. Use the Windows sound screen.").to_string())?;
        // A função não é documentada: só vale se o Windows confirmar a troca.
        let agora =
            [eRender, eCapture].iter().any(|f| unsafe { self.en.GetDefaultAudioEndpoint(*f, eConsole).map(|d| texto(d.GetId())).is_ok_and(|x| x == id) });
        if agora {
            Ok(())
        } else {
            Err(t!("Windows didn't confirm the device change.").into())
        }
    }
    fn niveis(&mut self) -> Vec<(Alvo, f32)> {
        unsafe {
            let mut v: Vec<(Alvo, f32)> = vec![];
            if let Some(p) = &self.geral {
                v.push((Alvo::Geral, p.medidor.GetPeakValue().unwrap_or(0.0)));
            }
            if self.teste.is_some() {
                if let Some(p) = &self.entrada {
                    v.push((Alvo::Entrada, p.medidor.GetPeakValue().unwrap_or(0.0)));
                }
            }
            for s in &self.sessoes {
                let n = s.medidor.GetPeakValue().unwrap_or(0.0);
                let a = Alvo::Faixa(s.chave.clone());
                match v.iter_mut().find(|x| x.0 == a) {
                    Some(x) => x.1 = x.1.max(n),
                    None => v.push((a, n)),
                }
            }
            v
        }
    }
    /// O medidor do microfone só anda com ele aberto. O som não é lido nem guardado: fica no Windows e é descartado.
    fn testar(&mut self, liga: bool) -> Res<()> {
        unsafe {
            if let Some(c) = self.teste.take() {
                let _ = c.Stop();
            }
            if !liga {
                return Ok(());
            }
            permitido()?;
            let Some(p) = &self.entrada else { return Err(t!("No microphone connected.").into()) };
            let abrir = || -> Result<IAudioClient> {
                let c: IAudioClient = p.aparelho.Activate(CLSCTX_ALL, None)?;
                let f = c.GetMixFormat()?;
                let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, f, None);
                CoTaskMemFree(Some(f as _));
                r?;
                c.Start()?;
                Ok(c)
            };
            match abrir() {
                Ok(c) => {
                    self.teste = Some(c);
                    Ok(())
                }
                Err(e) if e.code().0 as u32 == 0x80070005 => {
                    Err(t!("Windows doesn't let apps use the microphone. Check Windows, Microphone use.").into())
                }
                Err(e) => Err(explicar(t!("Couldn't open the microphone"), &e)),
            }
        }
    }
}
/// Liga a mesa de verdade em outra linha de execução.
pub fn iniciar(canal: &Canal, tx: Sender<Pedido>, rx: Receiver<Pedido>) {
    canal.rodar(move |c| {
        let mut abrir = || -> Res<Box<dyn Mesa>> {
            MesaReal::nova(tx.clone()).map(|m| Box::new(m) as _).map_err(|e| explicar(t!("Windows sound didn't respond"), &e))
        };
        servir(&mut abrir, &rx, c)
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::{cell::RefCell, rc::Rc, sync::mpsc};
    /// Uma mesa na memória, que anota o que lhe pedem.
    #[derive(Default)]
    struct Falsa {
        e: Estado,
        anotado: Rc<RefCell<Vec<String>>>,
        /// A cada releitura da lista, o próximo microfone padrão.
        proximos: Vec<&'static str>,
        recusa_microfone: Option<&'static str>,
        volumes: Vec<f32>,
    }
    fn microfone(id: &str) -> Estado {
        Estado { entradas: vec![Aparelho { id: id.into(), padrao: true, ..Default::default() }], geral: Some((0.5, false)), ..Default::default() }
    }
    impl Mesa for Falsa {
        fn ler(&mut self, refazer: bool) -> Res<Estado> {
            if refazer && !self.proximos.is_empty() {
                let geral = self.e.geral;
                self.e = Estado { geral, ..microfone(self.proximos.remove(0)) };
            }
            Ok(self.e.clone())
        }
        fn volume(&mut self, _: &Alvo, v: f32) -> Res<()> {
            self.volumes.push(v);
            self.anotado.borrow_mut().push(format!("volume {v}"));
            self.e.geral = Some((v, false));
            Ok(())
        }
        fn mudo(&mut self, _: &Alvo, _: bool) -> Res<()> {
            Err("recusado".into())
        }
        fn padrao(&mut self, id: &str) -> Res<()> {
            self.e = microfone(id);
            Ok(())
        }
        fn niveis(&mut self) -> Vec<(Alvo, f32)> {
            vec![]
        }
        fn testar(&mut self, liga: bool) -> Res<()> {
            let qual = self.e.entradas.first().map_or("nenhum".into(), |a| a.id.clone());
            self.anotado.borrow_mut().push(format!("{} {qual}", if liga { "abriu" } else { "fechou" }));
            if liga && self.recusa_microfone.is_some_and(|r| r == qual) { Err("recusado".into()) } else { Ok(()) }
        }
    }
    /// Roda o laço com estes pedidos, um por volta, e devolve o que a janela recebeu e o que a mesa ouviu.
    fn correr(mut m: Falsa, pedidos: Vec<Pedido>) -> (Vec<Novidade>, Vec<String>) {
        let (canal, r) = crate::nucleo::canal_de_teste();
        let (tx, rx) = mpsc::channel();
        let ouvido = m.anotado.clone();
        // Os da fila são juntados: para cada um ter a sua volta, vão um a um, cada qual depois da resposta do anterior.
        let h = std::thread::spawn(move || {
            for p in pedidos {
                let _ = tx.send(p);
                std::thread::sleep(Duration::from_millis(60));
            }
        });
        laco(&mut m, &mut std::iter::empty(), &rx, &canal);
        h.join().unwrap();
        drop(canal);
        let v = ouvido.borrow().clone();
        (r.iter().collect(), v)
    }
    fn testando(n: &[Novidade]) -> Vec<bool> {
        n.iter().filter_map(|x| if let Novidade::Som(e) = x { Some(e.testando) } else { None }).collect()
    }
    #[test]
    fn o_teste_segue_o_microfone_padrao() {
        // Ligaram outro microfone no meio do teste: o medidor passa a ser o dele.
        let m = Falsa { proximos: vec!["a", "b"], ..Default::default() };
        let (n, ouvido) = correr(m, vec![Pedido::Testar(true), Pedido::MudouLista, Pedido::MudouValor, Pedido::Testar(false)]);
        assert_eq!(ouvido, ["abriu a", "abriu b", "fechou b", "fechou b"]);
        assert_eq!(testando(&n), [false, true, true, false]);
        // O novo não abre: o teste acaba, e a janela fica sabendo.
        let m = Falsa { proximos: vec!["a", "b"], recusa_microfone: Some("b"), ..Default::default() };
        let (n, _) = correr(m, vec![Pedido::Testar(true), Pedido::MudouLista]);
        assert_eq!(testando(&n).last(), Some(&false));
        assert!(n.iter().any(|x| matches!(x, Novidade::Falhou(_))));
        // Sem teste em curso, trocar de microfone não abre nenhum.
        let m = Falsa { proximos: vec!["a", "b"], ..Default::default() };
        assert_eq!(correr(m, vec![Pedido::MudouLista]).1, ["fechou b"]);
    }
    #[test]
    fn volume_recusa_e_saida_da_pagina() {
        let m = || Falsa { proximos: vec!["a"], ..Default::default() };
        let (n, ouvido) = correr(m(), vec![Pedido::Volume(Alvo::Geral, 3.0), Pedido::Volume(Alvo::Geral, -1.0)]);
        assert_eq!(ouvido[..2], ["volume 1", "volume 0"], "fora da escala, vale a ponta");
        assert!(matches!(n.last(), Some(Novidade::Som(e)) if e.geral == Some((0.0, false))));
        // Uma recusa devolve o estado de verdade, mesmo que ele não tenha mudado.
        let (n, _) = correr(m(), vec![Pedido::Mudo(Alvo::Geral, true)]);
        assert_eq!(n.iter().filter(|x| matches!(x, Novidade::Som(_))).count(), 2);
        assert!(n.iter().any(|x| matches!(x, Novidade::Falhou(_))));
        // Sair da página larga o microfone.
        let (n, ouvido) = correr(m(), vec![Pedido::Ver(true), Pedido::Testar(true), Pedido::Ver(false)]);
        assert_eq!(ouvido[..2], ["abriu a", "fechou a"]);
        assert_eq!(testando(&n).last(), Some(&false));
    }
    /// O serviço de som do Windows pode estar reiniciando quando os Ajustes abrem.
    #[test]
    fn som_que_nao_responde_e_tentado_de_novo() {
        let (canal, r) = crate::nucleo::canal_de_teste();
        let (tx, rx) = mpsc::channel();
        for p in [Pedido::Ver(true), Pedido::Mudo(Alvo::Geral, true), Pedido::Reler, Pedido::Reler] {
            tx.send(p).unwrap();
        }
        drop(tx);
        let mut vez = 0;
        servir(
            &mut || {
                vez += 1;
                if vez < 3 { Err("sem som".into()) } else { Ok(Box::new(Falsa { proximos: vec!["a"], ..Default::default() })) }
            },
            &rx,
            &canal,
        );
        drop(canal);
        let n: Vec<_> = r.iter().collect();
        assert_eq!(vez, 3);
        assert!(matches!(&n[..4], [Novidade::Som(a), Novidade::Falhou(_), Novidade::Som(b), Novidade::Falhou(_)] if *a == Estado::default() && a == b));
        assert!(matches!(n.last(), Some(Novidade::Som(e)) if e.entradas.len() == 1));
    }
    #[test]
    fn so_o_ultimo_volume_importa() {
        let v = |a: f32| Pedido::Volume(Alvo::Geral, a);
        let f = |a: f32| Pedido::Volume(Alvo::Faixa("x".into()), a);
        assert_eq!(enxugar(vec![v(0.1), f(0.5), v(0.2), Pedido::MudouValor, v(0.3), Pedido::MudouValor]), vec![f(0.5), v(0.3), Pedido::MudouValor]);
    }
    #[test]
    fn nomes_dos_aparelhos() {
        assert_eq!(limpo("2- fifine Headset"), "fifine Headset");
        assert_eq!(limpo("HD-Audio"), "HD-Audio");
        assert_eq!(limpo("- x"), "- x");
        let a = |f| Aparelho { forma: f, ..Default::default() };
        let mut v = vec![
            (a(Forma::Fones), "fifine".to_string(), "Speakers".to_string()),
            (a(Forma::Caixas), "Cable".into(), "Input".into()),
            (a(Forma::Caixas), "Cable".into(), "In 16ch".into()),
            (a(Forma::Monitor), "HD Audio".into(), "22B1WG5".into()),
            (a(Forma::Digital), "".into(), "".into()),
        ];
        nomear(&mut v);
        assert_eq!(v.iter().map(|x| x.0.nome.as_str()).collect::<Vec<_>>(), ["fifine", "Input", "In 16ch", "22B1WG5", "Saída digital"]);
    }
}
