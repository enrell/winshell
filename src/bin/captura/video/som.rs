//! O som do PC (o que sai nas caixas) e o do microfone, cada um em sua linha de execução, a 48 kHz estéreo e convertido pelo Windows.
//! `unsafe` aqui: objetos COM do Core Audio, criados, usados e soltos na mesma linha.
use super::mistura::HZ;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::Sender,
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Media::Audio::*,
        System::Com::*,
    },
};
use winshell::sistema::Com;

/// Ponto flutuante, na numeração dos formatos de som.
const FLOAT: u16 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aparelho {
    /// O que o PC está tocando.
    Pc,
    Microfone,
}

pub struct Pacote {
    pub de: Aparelho,
    /// Quando a primeira amostra foi gravada, no relógio do PC.
    pub quando: i64,
    /// Esquerda, direita, esquerda...
    pub amostras: Vec<f32>,
}

pub enum Aviso {
    Som(Pacote),
    /// Não abriu; a gravação segue sem ele.
    SemAparelho(Aparelho),
}

/// Ouve até ser solto.
pub struct Ouvido {
    parar: Arc<AtomicBool>,
    linha: Option<JoinHandle<()>>,
}
impl Drop for Ouvido {
    fn drop(&mut self) {
        self.parar.store(true, Relaxed);
        if let Some(l) = self.linha.take() {
            let _ = l.join();
        }
    }
}

pub fn ouvir(de: Aparelho, manda: Sender<Aviso>) -> Ouvido {
    let parar = Arc::new(AtomicBool::new(false));
    let p = parar.clone();
    let linha = std::thread::Builder::new()
        .name("som da gravação".into())
        .spawn(move || {
            let _com = Com::iniciar();
            let mut avisou = false;
            // O aparelho padrão pode mudar no meio (fone que se liga ou desliga): abre de novo no novo.
            while !p.load(Relaxed) {
                // SAFETY: tudo é criado e solto nesta linha.
                if unsafe { abrir(de, &p, &manda) }.is_err() && !std::mem::replace(&mut avisou, true) {
                    let _ = manda.send(Aviso::SemAparelho(de));
                }
                let fim = Instant::now() + Duration::from_millis(500);
                while !p.load(Relaxed) && Instant::now() < fim {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        })
        .ok();
    Ouvido { parar, linha }
}

unsafe fn padrao(e: &IMMDeviceEnumerator, de: Aparelho) -> Result<(IMMDevice, String)> {
    let d = e.GetDefaultAudioEndpoint(if de == Aparelho::Pc { eRender } else { eCapture }, eConsole)?;
    let id = d.GetId()?;
    let t = id.to_string().unwrap_or_default();
    CoTaskMemFree(Some(id.0 as _));
    Ok((d, t))
}

/// Ouve o aparelho padrão até parar, mudar o padrão ou dar erro. `Err` se nem abriu.
unsafe fn abrir(de: Aparelho, parar: &AtomicBool, manda: &Sender<Aviso>) -> Result<()> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let (d, id) = padrao(&e, de)?;
    let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
    let f = WAVEFORMATEX { wFormatTag: FLOAT, nChannels: 2, nSamplesPerSec: HZ, nAvgBytesPerSec: HZ * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
    let voltar = if de == Aparelho::Pc { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
    // Meio segundo de folga, em unidades de 100 ns: uma engasgada do PC não perde som.
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, voltar | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 5_000_000, 0, &f, None)?;
    let g: IAudioCaptureClient = c.GetService()?;
    c.Start()?;
    let mut olhou = Instant::now();
    'ouvindo: while !parar.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(10));
        loop {
            let Ok(n) = g.GetNextPacketSize() else { break 'ouvindo };
            if n == 0 {
                break;
            }
            let (mut p, mut quantos, mut marcas, mut quando) = (std::ptr::null_mut(), 0, 0, 0u64);
            if g.GetBuffer(&mut p, &mut quantos, &mut marcas, None, Some(&mut quando)).is_err() {
                break 'ouvindo;
            }
            // Marcado como silêncio, o conteúdo do espaço não vale nada.
            let amostras = if marcas & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                vec![0.0; quantos as usize * 2]
            } else {
                std::slice::from_raw_parts(p as *const f32, quantos as usize * 2).to_vec()
            };
            let _ = g.ReleaseBuffer(quantos);
            if manda.send(Aviso::Som(Pacote { de, quando: quando as i64, amostras })).is_err() {
                break 'ouvindo;
            }
        }
        if olhou.elapsed() > Duration::from_secs(1) {
            olhou = Instant::now();
            if padrao(&e, de).map_or(true, |(_, novo)| novo != id) {
                break;
            }
        }
    }
    let _ = c.Stop();
    Ok(())
}
