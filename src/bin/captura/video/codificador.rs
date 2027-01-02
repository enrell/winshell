//! Quem transforma quadros e som em MP4: H.264 e AAC pela Media Foundation do Windows.
//! `unsafe` aqui: chamadas COM com ponteiros que vivem durante a chamada; a memória copiada para cada amostra tem o tamanho pedido ao Windows.
use super::{medidas::{self, Medidas, QUADROS}, mistura::HZ};
use std::path::Path;
use windows::{
    core::*,
    Win32::{
        Media::MediaFoundation::*,
        System::LibraryLoader::*,
    },
};

/// Sem o Media Foundation (as edições N do Windows) não há como gravar, e chamar uma função dele derrubaria o programa.
pub fn disponivel() -> bool {
    [w!("mfplat.dll"), w!("mfreadwrite.dll")].into_iter().all(|d| unsafe { LoadLibraryExW(d, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_ok())
}
/// Uma vez por programa, antes de criar um codificador.
pub fn iniciar() -> Result<()> {
    static FEITO: std::sync::OnceLock<HRESULT> = std::sync::OnceLock::new();
    FEITO.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_or_else(|e| e.code(), |()| HRESULT(0))).ok()
}

/// Um instante no relógio do Media Foundation: décimos de microssegundo.
pub const SEGUNDO: i64 = 10_000_000;

fn pares(a: &IMFAttributes, chave: &GUID, alto: u32, baixo: u32) -> Result<()> {
    unsafe { a.SetUINT64(chave, (alto as u64) << 32 | baixo as u64) }
}
fn tipo(principal: GUID, sub: GUID) -> Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &principal)?;
        t.SetGUID(&MF_MT_SUBTYPE, &sub)?;
        Ok(t)
    }
}
/// O que os dois tipos de imagem têm em comum: tamanho, ritmo e cores BT.709 em faixa de vídeo.
fn de_imagem(sub: GUID, m: Medidas) -> Result<IMFMediaType> {
    let t = tipo(MFMediaType_Video, sub)?;
    unsafe {
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        pares(&t, &MF_MT_FRAME_SIZE, m.l, m.a)?;
        pares(&t, &MF_MT_FRAME_RATE, QUADROS, 1)?;
        pares(&t, &MF_MT_PIXEL_ASPECT_RATIO, 1, 1)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    }
    Ok(t)
}
fn de_som(sub: GUID) -> Result<IMFMediaType> {
    let t = tipo(MFMediaType_Audio, sub)?;
    unsafe {
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, HZ)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    }
    Ok(t)
}

pub struct Codificador {
    w: IMFSinkWriter,
    video: u32,
    som: u32,
}

impl Codificador {
    /// `placa`: deixa o codificador da placa de vídeo trabalhar, se houver.
    pub fn criar(arquivo: &Path, m: Medidas, placa: bool) -> Result<Codificador> {
        iniciar()?;
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 3)?;
            let a = a.ok_or_else(Error::empty)?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, placa as u32)?;
            // O nome provisório não precisa terminar em .mp4.
            a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(arquivo.as_os_str()), None, &a)?;
            let bits = medidas::taxa(m.l, m.a);

            let saida = de_imagem(MFVideoFormat_H264, m)?;
            saida.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
            // Perfil principal: o alto com quadros fora de ordem não toca em celulares antigos.
            saida.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
            let video = w.AddStream(&saida)?;

            let saida = de_som(MFAudioFormat_AAC)?;
            saida.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 16_000)?;
            let som = w.AddStream(&saida)?;

            let entrada = de_imagem(MFVideoFormat_NV12, m)?;
            entrada.SetUINT32(&MF_MT_DEFAULT_STRIDE, m.l)?;
            let mut p = None;
            MFCreateAttributes(&mut p, 4)?;
            let p = p.ok_or_else(Error::empty)?;
            p.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32)?;
            p.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, bits)?;
            p.SetUINT32(&CODECAPI_AVEncMPVGOPSize, QUADROS * 2)?;
            p.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
            w.SetInputMediaType(video, &entrada, &p)?;

            let entrada = de_som(MFAudioFormat_PCM)?;
            entrada.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            entrada.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, HZ * 4)?;
            w.SetInputMediaType(som, &entrada, None)?;
            w.BeginWriting()?;
            Ok(Codificador { w, video, som })
        }
    }

    fn escrever(&self, faixa: u32, dados: &[u8], quando: i64, dura: i64) -> Result<()> {
        unsafe {
            let b = MFCreateMemoryBuffer(dados.len() as u32)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(dados.as_ptr(), p, dados.len());
            b.Unlock()?;
            b.SetCurrentLength(dados.len() as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&b)?;
            s.SetSampleTime(quando)?;
            s.SetSampleDuration(dura)?;
            self.w.WriteSample(faixa, &s)
        }
    }
    /// O quadro número `n`, em NV12.
    pub fn video(&self, quadro: &[u8], n: u64) -> Result<()> {
        let em = |n: u64| (n as i64) * SEGUNDO / QUADROS as i64;
        self.escrever(self.video, quadro, em(n), em(n + 1) - em(n))
    }
    /// Som estéreo de 16 bits que começa na amostra `desde`.
    pub fn som(&self, s: &[i16], desde: u64) -> Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        let em = |n: u64| (n as i64) * SEGUNDO / HZ as i64;
        // SAFETY: os mesmos bytes, vistos um a um.
        let bytes = unsafe { std::slice::from_raw_parts(s.as_ptr() as *const u8, std::mem::size_of_val(s)) };
        self.escrever(self.som, bytes, em(desde), em(desde + s.len() as u64 / 2) - em(desde))
    }
    /// Fecha o arquivo. Sem isto ele não toca.
    pub fn terminar(self) -> Result<()> {
        unsafe { self.w.Finalize() }
    }
}

/// Quanto cabe ainda no disco desta pasta, em bytes.
pub fn livre_no_disco(pasta: &Path) -> Option<u64> {
    let mut n = 0u64;
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&HSTRING::from(pasta.as_os_str()), Some(&mut n), None, None) }.ok()?;
    Some(n)
}

/// O relógio do PC em décimos de microssegundo, o mesmo em que o Windows carimba os pacotes de som.
pub fn relogio() -> i64 {
    let (mut c, mut f) = (0, 0);
    unsafe {
        let _ = windows::Win32::System::Performance::QueryPerformanceCounter(&mut c);
        let _ = windows::Win32::System::Performance::QueryPerformanceFrequency(&mut f);
    }
    let f = f.max(1);
    // Em duas partes, para não estourar depois de dias ligado.
    c / f * SEGUNDO + c % f * SEGUNDO / f
}
