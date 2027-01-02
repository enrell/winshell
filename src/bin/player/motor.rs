//! O tocador do Windows por trás da nossa tela: abre o arquivo, toca o som e entrega cada quadro do vídeo pronto para desenhar.
//!
//! `unsafe` aqui: Media Foundation e Direct3D. O tocador trabalha em outras linhas, então tem uma placa de vídeo só dele; cada quadro
//! passa para a nossa por uma textura dividida entre as duas.
use std::{
    path::Path,
    sync::mpsc::*,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        Media::MediaFoundation::*,
        System::Com::*,
    },
};
use windows_core::implement;
use winshell::{
    nomes::largo,
    ui::{gpu, imagem, Avisador, Imagem},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aviso {
    /// Já se sabe a duração, o tamanho e as faixas.
    Pronto,
    Acabou,
    /// Achou o lugar pedido.
    Chegou,
    /// O Windows não abre esta parte do arquivo; o resto toca.
    SemParte(Parte),
    Falhou(Motivo),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parte {
    Som,
    Imagem,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motivo {
    /// O Windows não tem o que é preciso para este formato.
    Formato,
    Leitura,
    /// A placa de vídeo saiu ou reiniciou. O arquivo está bom.
    Placa,
    /// O tocador do Windows nem chegou a abrir.
    Tocador,
    /// Este Windows veio sem os recursos de mídia.
    SemMidia,
}
impl Motivo {
    /// O tocador diz "não sei decodificar" até quando o pen drive sai no meio: quem conta a verdade é o código.
    fn de(classe: MF_MEDIA_ENGINE_ERR, codigo: u32) -> Motivo {
        match HRESULT(codigo as i32) {
            DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_HUNG | DXGI_ERROR_DEVICE_RESET | DXGI_ERROR_DRIVER_INTERNAL_ERROR => Motivo::Placa,
            // Estes dois também saem de um arquivo estragado.
            E_INVALIDARG | E_OUTOFMEMORY => Motivo::Formato,
            // Os outros códigos do Windows que não são da mídia vêm do disco ou da rede.
            _ if codigo >> 16 == 0x8007 || classe == MF_MEDIA_ENGINE_ERR_NETWORK => Motivo::Leitura,
            _ => Motivo::Formato,
        }
    }
    /// Por que o tocador nem abriu.
    pub fn sem_tocador(e: &Error) -> Motivo {
        if e.code() == REGDB_E_CLASSNOTREG { Motivo::SemMidia } else { Motivo::Tocador }
    }
}
/// O que um aviso do tocador quer dizer para a tela. Em um erro, `p1` é a classe e `p2` o código; em uma parte recusada, `p2` é qual delas.
fn aviso_de(e: MF_MEDIA_ENGINE_EVENT, p1: usize, p2: u32) -> Option<Aviso> {
    Some(match e {
        MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => Aviso::Pronto,
        MF_MEDIA_ENGINE_EVENT_ENDED => Aviso::Acabou,
        MF_MEDIA_ENGINE_EVENT_SEEKED => Aviso::Chegou,
        MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR => Aviso::SemParte(match MF_MEDIA_ENGINE_STREAMTYPE_FAILED(p2 as i32) {
            MF_MEDIA_ENGINE_STREAMTYPE_FAILED_AUDIO => Parte::Som,
            MF_MEDIA_ENGINE_STREAMTYPE_FAILED_VIDEO => Parte::Imagem,
            _ => return None,
        }),
        MF_MEDIA_ENGINE_EVENT_ERROR => Aviso::Falhou(Motivo::de(MF_MEDIA_ENGINE_ERR(p1 as i32), p2)),
        _ => return None,
    })
}
#[implement(IMFMediaEngineNotify)]
struct Ouvido(Sender<Aviso>, Avisador);
impl IMFMediaEngineNotify_Impl for Ouvido_Impl {
    fn EventNotify(&self, e: u32, p1: usize, p2: u32) -> Result<()> {
        let e = MF_MEDIA_ENGINE_EVENT(e as i32);
        match aviso_de(e, p1, p2) {
            Some(a) => {
                let _ = self.0.send(a);
            }
            // Um quadro novo, ou a troca entre tocar e pausar: só desenhar de novo.
            None if matches!(e, MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY | MF_MEDIA_ENGINE_EVENT_FRAMESTEPCOMPLETED | MF_MEDIA_ENGINE_EVENT_PLAYING | MF_MEDIA_ENGINE_EVENT_PAUSE) => {}
            None => return Ok(()),
        }
        self.1.avisar();
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Faixa {
    pub indice: u32,
    pub lingua: String,
    pub nome: String,
    pub ligada: bool,
}

/// O que a tela pede a quem toca. Nos testes da janela inteira, um de mentira fica no lugar do Windows.
pub trait Tocador {
    /// Começa a preparar um arquivo já aberto por `corrente`. O resultado chega por `aviso`.
    fn por(&mut self, s: Corrente, c: &Path) -> Result<()>;
    fn aviso(&mut self) -> Option<Aviso>;
    fn tocar(&self, sim: bool);
    fn tocando(&self) -> bool;
    fn tem_video(&self) -> bool;
    /// `None`: o arquivo não diz, ou diz menos do que já tocou.
    fn duracao(&self) -> Option<f64>;
    /// Onde está; durante um pulo, para onde vai.
    fn posicao(&self) -> f64;
    /// Dá para ir a outro lugar do arquivo.
    fn pula(&self) -> bool;
    /// `perto`: vai ao quadro completo mais próximo, bem mais rápido. Serve para arrastar. Um pedido novo espera o anterior chegar.
    /// `false`: neste arquivo não dá para ir até lá.
    fn ir(&mut self, t: f64, perto: bool) -> bool;
    fn volume(&self, v: f32, mudo: bool);
    fn velocidade(&self, v: f64);
    fn passo(&self, adiante: bool);
    /// O vídeo como deve aparecer, já com a proporção certa.
    fn medida(&self) -> Option<(f32, f32)>;
    fn faixas(&self) -> Vec<Faixa>;
    /// Troca a língua do som sem parar o vídeo.
    fn escolher(&self, faixa: u32);
    /// Pega o quadro da vez, se houver um novo. Só na linha da janela.
    fn atualizar(&mut self) -> bool;
    fn imagem(&self) -> Option<&Imagem>;
}

/// Um disco lento leva alguns segundos para pular. Passando disto o pulo não vem mais, e o relógio, a barra e a legenda ficariam presos nele.
const DESISTE: Duration = Duration::from_secs(8);
/// Os pulos pedidos, um de cada vez. Só contas.
#[derive(Default)]
struct Pulos {
    /// O pulo em andamento e quando foi pedido: até chegar, é a posição que se mostra.
    indo: Option<(f64, Instant)>,
    /// Para onde ir assim que ele chegar.
    falta: Option<f64>,
}
impl Pulos {
    /// Para onde mandar o tocador agora. `None`: espera o pulo em andamento.
    fn pedir(&mut self, t: f64, agora: Instant) -> Option<f64> {
        if self.onde(agora).is_some() {
            self.falta = Some(t);
            return None;
        }
        (self.indo, self.falta) = (Some((t, agora)), None);
        Some(t)
    }
    /// O pulo chegou. Devolve o próximo, se pediram outro no caminho.
    fn chegou(&mut self, agora: Instant) -> Option<f64> {
        self.indo = None;
        let t = self.falta.take()?;
        self.indo = Some((t, agora));
        Some(t)
    }
    /// A posição que se mostra durante um pulo.
    fn onde(&self, agora: Instant) -> Option<f64> {
        let (t, em) = self.indo?;
        (agora.duration_since(em) < DESISTE).then(|| self.falta.unwrap_or(t))
    }
}
/// A duração que o tocador diz, quando dá para acreditar: uma gravação interrompida não tem fim, e um .mp4 em pedaços só conta o primeiro.
/// Passar um pouco dela ainda vale: em um .ts o relógio não começa bem do zero.
fn dura_de(dita: f64, pos: f64) -> Option<f64> {
    (dita.is_finite() && dita > 0.0 && pos < dita + dita.min(2.0)).then_some(dita)
}
/// Para onde um pulo vai de verdade. `alcance`: até onde o tocador consegue ir. Além dele o pedido é aceito calado, e nunca chega ou volta
/// ao começo.
fn destino(t: f64, dura: Option<f64>, alcance: Option<f64>) -> Option<f64> {
    let ate = alcance?;
    match dura {
        Some(d) => Some(t.clamp(0.0, (d - 0.05).max(0.0))),
        None => Some(t.max(0.0)).filter(|t| *t <= ate),
    }
}

/// A mesma textura vista pelas duas placas.
struct Quadro {
    deles: ID3D11Texture2D,
    nossa: Imagem,
    tam: (u32, u32),
}
pub struct Motor {
    e: IMFMediaEngineEx,
    d3d: ID3D11Device,
    avisos: Receiver<Aviso>,
    quadro: Option<Quadro>,
    pulos: Pulos,
}

/// Um arquivo aberto para o tocador.
pub struct Corrente(IMFByteStream);
// SAFETY: as correntes da Media Foundation podem ser usadas de qualquer linha; o próprio tocador as lê das dele.
unsafe impl Send for Corrente {}
/// Abre o arquivo. Em outra linha: um disco dormindo ou de rede pode demorar. Pelo arquivo aberto, e não pelo endereço, nomes com
/// # ou % não confundem ninguém.
pub fn corrente(c: &Path) -> Result<Corrente> {
    unsafe { MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, &largo(c)).map(Corrente) }
}

/// Uma vez por programa, antes de qualquer outra coisa daqui.
pub fn iniciar() -> Result<()> {
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }
}
fn atributos(n: u32) -> Result<IMFAttributes> {
    let mut a = None;
    unsafe { MFCreateAttributes(&mut a, n)? };
    a.ok_or_else(|| E_POINTER.into())
}
/// Uma placa para o tocador, no mesmo adaptador da nossa: só assim a textura pode ser dividida.
fn placa() -> Result<ID3D11Device> {
    unsafe {
        let adaptador = gpu::atual()?.d3d.cast::<IDXGIDevice>()?.GetAdapter()?;
        let mut d = None;
        // Sem o decodificador da placa, como em máquinas virtuais, o processador dá conta.
        for jeito in [D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_CREATE_DEVICE_BGRA_SUPPORT] {
            if D3D11CreateDevice(&adaptador, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), jeito, None, D3D11_SDK_VERSION, Some(&mut d), None, None).is_ok() {
                break;
            }
        }
        let d: ID3D11Device = d.ok_or_else(Error::from_thread)?;
        let _ = d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        Ok(d)
    }
}

impl Motor {
    pub fn novo(a: Avisador) -> Result<Motor> {
        unsafe {
            let d3d = placa()?;
            let (mut ficha, mut g) = (0, None);
            MFCreateDXGIDeviceManager(&mut ficha, &mut g)?;
            let g = g.ok_or(E_POINTER)?;
            g.ResetDevice(&d3d, ficha)?;
            let (manda, avisos) = channel();
            let ouvido: IMFMediaEngineNotify = Ouvido(manda, a).into();
            let at = atributos(5)?;
            at.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &ouvido)?;
            at.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &g)?;
            at.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            // Sem isto uma faixa que o Windows não conhece derruba o arquivo inteiro: um filme com som AC3 ou DTS nem abria.
            at.SetUINT32(&MF_MEDIA_ENGINE_CONTINUE_ON_CODEC_ERROR, 1)?;
            let f: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let e: IMFMediaEngineEx = f.CreateInstance(0, &at)?.cast()?;
            Ok(Motor { e, d3d, avisos, quadro: None, pulos: Pulos::default() })
        }
    }
    fn alcance(&self) -> Option<f64> {
        unsafe {
            let r = self.e.GetSeekable().ok()?;
            r.GetEnd(r.GetLength().checked_sub(1)?).ok()
        }
    }
    fn pular(&mut self, t: f64, perto: bool) {
        if unsafe { self.e.SetCurrentTimeEx(t, if perto { MF_MEDIA_ENGINE_SEEK_MODE_APPROXIMATE } else { MF_MEDIA_ENGINE_SEEK_MODE_NORMAL }) }.is_err() {
            self.pulos = Pulos::default();
        }
    }
    fn dividir(&self, l: u32, a: u32) -> Result<Quadro> {
        unsafe {
            let d = D3D11_TEXTURE2D_DESC {
                Width: l,
                Height: a,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
                MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
                ..Default::default()
            };
            let mut t = None;
            self.d3d.CreateTexture2D(&d, None, Some(&mut t))?;
            let deles: ID3D11Texture2D = t.ok_or(E_POINTER)?;
            let nossa = imagem::de_outra_placa(deles.cast::<IDXGIResource>()?.GetSharedHandle()?)?;
            Ok(Quadro { deles, nossa, tam: (l, a) })
        }
    }
}
impl Tocador for Motor {
    fn por(&mut self, s: Corrente, c: &Path) -> Result<()> {
        (self.pulos, self.quadro) = (Pulos::default(), None);
        // Avisos do arquivo anterior.
        while self.avisos.try_recv().is_ok() {}
        // Já começa a carregar. Um `Load` aqui largaria a corrente e abriria de novo pelo endereço.
        unsafe { self.e.SetSourceFromByteStream(&s.0, &BSTR::from(c.to_string_lossy().as_ref())) }
    }
    fn aviso(&mut self) -> Option<Aviso> {
        let a = self.avisos.try_recv().ok()?;
        if a == Aviso::Chegou {
            if let Some(t) = self.pulos.chegou(Instant::now()) {
                self.pular(t, false);
            }
        }
        Some(a)
    }
    fn tocar(&self, sim: bool) {
        unsafe {
            let _ = if sim { self.e.Play() } else { self.e.Pause() };
        }
    }
    fn tocando(&self) -> bool {
        unsafe { !self.e.IsPaused().as_bool() && !self.e.IsEnded().as_bool() }
    }
    fn tem_video(&self) -> bool {
        unsafe { self.e.HasVideo().as_bool() }
    }
    fn duracao(&self) -> Option<f64> {
        unsafe { dura_de(self.e.GetDuration(), self.e.GetCurrentTime()) }
    }
    fn posicao(&self) -> f64 {
        self.pulos.onde(Instant::now()).unwrap_or_else(|| unsafe { self.e.GetCurrentTime() }.max(0.0))
    }
    fn pula(&self) -> bool {
        self.duracao().is_some() && self.alcance().is_some()
    }
    fn ir(&mut self, t: f64, perto: bool) -> bool {
        let Some(t) = destino(t, self.duracao(), self.alcance()) else { return false };
        if let Some(t) = self.pulos.pedir(t, Instant::now()) {
            self.pular(t, perto);
        }
        true
    }
    fn volume(&self, v: f32, mudo: bool) {
        unsafe {
            let _ = self.e.SetVolume(v.clamp(0.0, 1.0) as f64);
            let _ = self.e.SetMuted(mudo);
        }
    }
    fn velocidade(&self, v: f64) {
        unsafe {
            // O padrão também: o próximo arquivo começa igual.
            let _ = self.e.SetDefaultPlaybackRate(v);
            let _ = self.e.SetPlaybackRate(v);
        }
    }
    fn passo(&self, adiante: bool) {
        unsafe {
            let _ = self.e.Pause();
            let _ = self.e.FrameStep(adiante);
        }
    }
    fn medida(&self) -> Option<(f32, f32)> {
        unsafe {
            let (mut l, mut a, mut pl, mut pa) = (0, 0, 0, 0);
            self.e.GetNativeVideoSize(Some(&mut l), Some(&mut a)).ok()?;
            if l == 0 || a == 0 {
                return None;
            }
            // Pixels que não são quadrados: a proporção vem à parte.
            if self.e.GetVideoAspectRatio(Some(&mut pl), Some(&mut pa)).is_ok() && pl > 0 && pa > 0 {
                return Some((a as f32 * pl as f32 / pa as f32, a as f32));
            }
            Some((l as f32, a as f32))
        }
    }
    fn faixas(&self) -> Vec<Faixa> {
        unsafe {
            let texto = |i: u32, g: &GUID| self.e.GetStreamAttribute(i, g).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
            let n = self.e.GetNumberOfStreams().unwrap_or(0);
            (0..n)
                .filter(|i| self.e.GetStreamAttribute(*i, &MF_MT_MAJOR_TYPE).ok().and_then(|v| guid(&v)) == Some(MFMediaType_Audio))
                .map(|i| Faixa { indice: i, lingua: texto(i, &MF_SD_LANGUAGE), nome: texto(i, &MF_SD_STREAM_NAME), ligada: self.e.GetStreamSelection(i).is_ok_and(|b| b.as_bool()) })
                .collect()
        }
    }
    fn escolher(&self, faixa: u32) {
        unsafe {
            for f in self.faixas() {
                let _ = self.e.SetStreamSelection(f.indice, f.indice == faixa);
            }
            let _ = self.e.ApplyStreamSelections();
        }
    }
    fn atualizar(&mut self) -> bool {
        unsafe {
            let mut quando = 0i64;
            // O valor de retorno importa: `S_FALSE` quer dizer "o mesmo de antes".
            if (Interface::vtable(&*self.e).OnVideoStreamTick)(self.e.as_raw(), &mut quando) != S_OK {
                return false;
            }
            let (mut l, mut a) = (0, 0);
            if self.e.GetNativeVideoSize(Some(&mut l), Some(&mut a)).is_err() || l == 0 || a == 0 {
                return false;
            }
            if self.quadro.as_ref().is_none_or(|q| q.tam != (l, a)) {
                self.quadro = self.dividir(l, a).ok();
            }
            let Some(q) = &self.quadro else { return false };
            let r = RECT { left: 0, top: 0, right: l as i32, bottom: a as i32 };
            if self.e.TransferVideoFrame(&q.deles, None, &r, Some(&MFARGB { rgbAlpha: 255, ..Default::default() })).is_err() {
                return false;
            }
            // Sem isto a nossa placa poderia ler a textura antes de a deles terminar de escrever.
            if let Ok(c) = self.d3d.GetImmediateContext() {
                c.Flush();
            }
            true
        }
    }
    fn imagem(&self) -> Option<&Imagem> {
        self.quadro.as_ref().map(|q| &q.nossa)
    }
}
impl Drop for Motor {
    fn drop(&mut self) {
        unsafe {
            let _ = self.e.Shutdown();
        }
    }
}
fn guid(v: &windows::Win32::System::Com::StructuredStorage::PROPVARIANT) -> Option<GUID> {
    use windows::Win32::System::Variant::VT_CLSID;
    // SAFETY: o tipo é conferido antes de ler o ponteiro, que vale enquanto `v` existir.
    unsafe {
        let d = &v.Anonymous.Anonymous;
        (d.vt == VT_CLSID && !d.Anonymous.puuid.is_null()).then(|| *d.Anonymous.puuid)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Os códigos são os que o Windows mandou de verdade com um arquivo de cada tipo.
    #[test]
    fn cada_aviso_diz_o_que_houve() {
        let erro = |classe: MF_MEDIA_ENGINE_ERR, codigo: u32| match aviso_de(MF_MEDIA_ENGINE_EVENT_ERROR, classe.0 as usize, codigo) {
            Some(Aviso::Falhou(m)) => m,
            x => panic!("{x:?}"),
        };
        // O pen drive tirado e a rede que cai chegam como "não sei decodificar"; só o código diz que foi a leitura.
        for c in [0x8007048F, 0x80070040, 0x80070005] {
            assert_eq!(erro(MF_MEDIA_ENGINE_ERR_DECODE, c), Motivo::Leitura, "{c:08x}");
        }
        assert_eq!(erro(MF_MEDIA_ENGINE_ERR_NETWORK, 0), Motivo::Leitura);
        for c in [0xC00D5212, 0xC00D36C4, 0xC00D36E5, 0x80004005, 0x80070057, 0x8007000E] {
            assert_eq!(erro(MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED, c), Motivo::Formato, "{c:08x}");
        }
        for c in [0x887A0005, 0x887A0006, 0x887A0007, 0x887A0020] {
            assert_eq!(erro(MF_MEDIA_ENGINE_ERR_DECODE, c), Motivo::Placa, "{c:08x}");
        }
        let parte = |p2| aviso_de(MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR, 0xFFFF_FFFF_C00D_5212, p2);
        assert_eq!((parte(1), parte(2), parte(0)), (Some(Aviso::SemParte(Parte::Som)), Some(Aviso::SemParte(Parte::Imagem)), None));
        let outro = |e| aviso_de(e, 0, 0);
        assert_eq!([MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA, MF_MEDIA_ENGINE_EVENT_ENDED, MF_MEDIA_ENGINE_EVENT_SEEKED].map(outro), [Some(Aviso::Pronto), Some(Aviso::Acabou), Some(Aviso::Chegou)]);
        assert_eq!(outro(MF_MEDIA_ENGINE_EVENT_PLAYING), None);
    }
    #[test]
    fn um_pulo_de_cada_vez() {
        let (mut p, t0) = (Pulos::default(), Instant::now());
        assert_eq!((p.onde(t0), p.pedir(10.0, t0), p.onde(t0)), (None, Some(10.0), Some(10.0)));
        // Arrastando: só o último lugar pedido interessa, e ele espera o pulo em andamento.
        assert_eq!((p.pedir(20.0, t0), p.pedir(30.0, t0), p.onde(t0)), (None, None, Some(30.0)));
        assert_eq!((p.chegou(t0), p.onde(t0)), (Some(30.0), Some(30.0)));
        assert_eq!((p.chegou(t0), p.onde(t0)), (None, None));
    }
    /// Um pulo que nunca chega não pode prender o relógio, a barra e a legenda, nem os pulos seguintes.
    #[test]
    fn pulo_que_nao_chega_e_abandonado() {
        let (mut p, t0) = (Pulos::default(), Instant::now());
        p.pedir(10.0, t0);
        p.pedir(20.0, t0);
        let quase = t0 + Duration::from_secs(2);
        assert_eq!((p.onde(quase), p.pedir(21.0, quase)), (Some(20.0), None));
        let depois = t0 + Duration::from_secs(60);
        assert_eq!((p.onde(depois), p.pedir(40.0, depois), p.onde(depois)), (None, Some(40.0), Some(40.0)));
    }
    #[test]
    fn duracao_que_nao_da_para_acreditar() {
        assert_eq!((dura_de(6.0, 0.0), dura_de(6.0, 7.4), dura_de(0.3, 0.35)), (Some(6.0), Some(6.0), Some(0.3)));
        // Gravação interrompida, arquivo ainda sem dados, e um .mp4 em pedaços que só conta o primeiro.
        assert_eq!((dura_de(f64::INFINITY, 3.0), dura_de(f64::NAN, 0.0), dura_de(0.0, 0.0), dura_de(0.08, 0.2)), (None, None, None, None));
    }
    #[test]
    fn so_pula_para_onde_da() {
        assert_eq!((destino(3.0, Some(6.0), Some(6.0)), destino(-2.0, Some(6.0), Some(6.0))), (Some(3.0), Some(0.0)));
        assert_eq!(destino(99.0, Some(6.0), Some(6.0)), Some(5.95));
        assert_eq!(destino(1.0, Some(0.02), Some(0.02)), Some(0.0));
        // O tocador aceita calado e o pulo nunca chega.
        assert_eq!((destino(2.0, Some(6.0), None), destino(2.0, None, None)), (None, None));
        // Em pedaços: daria para voltar ao começo, mas não para andar.
        assert_eq!((destino(12.0, None, Some(0.08)), destino(0.0, None, Some(0.08))), (None, Some(0.0)));
    }
}
