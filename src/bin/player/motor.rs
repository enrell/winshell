//! O tocador do Windows por trás da nossa tela: abre o arquivo, toca o som e entrega cada quadro do vídeo pronto para desenhar.
//!
//! `unsafe` aqui: Media Foundation e Direct3D. O tocador trabalha em outras linhas, então tem uma placa de vídeo só dele; cada quadro
//! passa para a nossa por uma textura dividida entre as duas.
use std::{path::Path, sync::mpsc::*};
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
use winshell::ui::{gpu, imagem, Avisador, Imagem};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aviso {
    /// Já se sabe a duração, o tamanho e as faixas.
    Pronto,
    Acabou,
    /// Achou o lugar pedido.
    Chegou,
    Falhou(Motivo),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motivo {
    /// O Windows não tem o que é preciso para este formato.
    Formato,
    Leitura,
    /// Este Windows veio sem os recursos de mídia.
    SemMidia,
}
#[implement(IMFMediaEngineNotify)]
struct Ouvido(Sender<Aviso>, Avisador);
impl IMFMediaEngineNotify_Impl for Ouvido_Impl {
    fn EventNotify(&self, e: u32, p1: usize, _: u32) -> Result<()> {
        let a = match MF_MEDIA_ENGINE_EVENT(e as i32) {
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => Aviso::Pronto,
            MF_MEDIA_ENGINE_EVENT_ENDED => Aviso::Acabou,
            MF_MEDIA_ENGINE_EVENT_SEEKED => Aviso::Chegou,
            MF_MEDIA_ENGINE_EVENT_ERROR => Aviso::Falhou(if p1 as i32 == MF_MEDIA_ENGINE_ERR_NETWORK.0 { Motivo::Leitura } else { Motivo::Formato }),
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY | MF_MEDIA_ENGINE_EVENT_FRAMESTEPCOMPLETED | MF_MEDIA_ENGINE_EVENT_PLAYING | MF_MEDIA_ENGINE_EVENT_PAUSE => {
                self.1.avisar();
                return Ok(());
            }
            _ => return Ok(()),
        };
        let _ = self.0.send(a);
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
    /// Para onde ir assim que o tocador acabar o pulo em andamento.
    falta: Option<f64>,
    /// O último pulo pedido, até ele chegar: é a posição que se mostra.
    indo: Option<f64>,
}

/// Um arquivo aberto para o tocador.
pub struct Corrente(IMFByteStream);
// SAFETY: as correntes da Media Foundation podem ser usadas de qualquer linha; o próprio tocador as lê das dele.
unsafe impl Send for Corrente {}
/// Abre o arquivo. Em outra linha: um disco dormindo ou de rede pode demorar. Pelo arquivo aberto, e não pelo endereço, nomes com
/// # ou % não confundem ninguém.
pub fn corrente(c: &Path) -> Result<Corrente> {
    unsafe { MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, &HSTRING::from(c)).map(Corrente) }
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
            let at = atributos(4)?;
            at.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &ouvido)?;
            at.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &g)?;
            at.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let f: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let e: IMFMediaEngineEx = f.CreateInstance(0, &at)?.cast()?;
            Ok(Motor { e, d3d, avisos, quadro: None, falta: None, indo: None })
        }
    }
    /// Começa a preparar um arquivo já aberto por `corrente`. O resultado chega por `aviso`.
    pub fn por(&mut self, s: Corrente, c: &Path) -> Result<()> {
        (self.falta, self.indo, self.quadro) = (None, None, None);
        // Avisos do arquivo anterior.
        while self.avisos.try_recv().is_ok() {}
        unsafe {
            self.e.SetSourceFromByteStream(&s.0, &BSTR::from(c.to_string_lossy().as_ref()))?;
            self.e.Load()
        }
    }
    pub fn aviso(&mut self) -> Option<Aviso> {
        let a = self.avisos.try_recv().ok()?;
        if a == Aviso::Chegou {
            match self.falta.take() {
                Some(t) => self.pular(t, false),
                None => self.indo = None,
            }
        }
        Some(a)
    }
    pub fn tocar(&self, sim: bool) {
        unsafe {
            let _ = if sim { self.e.Play() } else { self.e.Pause() };
        }
    }
    pub fn tocando(&self) -> bool {
        unsafe { !self.e.IsPaused().as_bool() && !self.e.IsEnded().as_bool() }
    }
    pub fn tem_video(&self) -> bool {
        unsafe { self.e.HasVideo().as_bool() }
    }
    pub fn duracao(&self) -> f64 {
        let d = unsafe { self.e.GetDuration() };
        if d.is_finite() {
            d.max(0.0)
        } else {
            0.0
        }
    }
    /// Onde está; durante um pulo, para onde vai.
    pub fn posicao(&self) -> f64 {
        self.falta.or(self.indo).unwrap_or_else(|| unsafe { self.e.GetCurrentTime() }.max(0.0))
    }
    /// `perto`: vai ao quadro completo mais próximo, bem mais rápido. Serve para arrastar. Um pedido novo espera o anterior chegar.
    pub fn ir(&mut self, t: f64, perto: bool) {
        let t = t.clamp(0.0, (self.duracao() - 0.05).max(0.0));
        if self.indo.is_some() {
            self.falta = Some(t);
        } else {
            self.pular(t, perto);
        }
    }
    fn pular(&mut self, t: f64, perto: bool) {
        self.indo = Some(t);
        if unsafe { self.e.SetCurrentTimeEx(t, if perto { MF_MEDIA_ENGINE_SEEK_MODE_APPROXIMATE } else { MF_MEDIA_ENGINE_SEEK_MODE_NORMAL }) }.is_err() {
            self.indo = None;
        }
    }
    pub fn volume(&self, v: f32, mudo: bool) {
        unsafe {
            let _ = self.e.SetVolume(v.clamp(0.0, 1.0) as f64);
            let _ = self.e.SetMuted(mudo);
        }
    }
    pub fn velocidade(&self, v: f64) {
        unsafe {
            // O padrão também: o próximo arquivo começa igual.
            let _ = self.e.SetDefaultPlaybackRate(v);
            let _ = self.e.SetPlaybackRate(v);
        }
    }
    pub fn passo(&self, adiante: bool) {
        unsafe {
            let _ = self.e.Pause();
            let _ = self.e.FrameStep(adiante);
        }
    }
    /// O vídeo como deve aparecer, já com a proporção certa.
    pub fn medida(&self) -> Option<(f32, f32)> {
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
    pub fn faixas(&self) -> Vec<Faixa> {
        unsafe {
            let texto = |i: u32, g: &GUID| self.e.GetStreamAttribute(i, g).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
            let n = self.e.GetNumberOfStreams().unwrap_or(0);
            (0..n)
                .filter(|i| self.e.GetStreamAttribute(*i, &MF_MT_MAJOR_TYPE).ok().and_then(|v| guid(&v)) == Some(MFMediaType_Audio))
                .map(|i| Faixa { indice: i, lingua: texto(i, &MF_SD_LANGUAGE), nome: texto(i, &MF_SD_STREAM_NAME), ligada: self.e.GetStreamSelection(i).is_ok_and(|b| b.as_bool()) })
                .collect()
        }
    }
    /// Troca a língua do som sem parar o vídeo.
    pub fn escolher(&self, faixa: u32) {
        unsafe {
            for f in self.faixas() {
                let _ = self.e.SetStreamSelection(f.indice, f.indice == faixa);
            }
            let _ = self.e.ApplyStreamSelections();
        }
    }
    /// Pega o quadro da vez, se houver um novo. Só na linha da janela.
    pub fn atualizar(&mut self) -> bool {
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
    pub fn imagem(&self) -> Option<&Imagem> {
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
