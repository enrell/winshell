//! A miniatura que aparece ao passar pela linha do tempo. Um segundo leitor do arquivo, em outra linha, que só acorda quando é chamado.
//! `unsafe` aqui: Media Foundation; os pixels são copiados com o tamanho que o próprio leitor informa.
use std::{path::PathBuf, sync::mpsc::*};
use windows::{
    core::*,
    Win32::{Media::MediaFoundation::*, System::Com::*},
};
use winshell::ui::{Avisador, Pixels};

const LARGURA: u32 = 240;
pub struct Previa {
    pede: Sender<f64>,
    recebe: Receiver<(f64, Pixels)>,
    pedido: Option<i64>,
    pub ultima: Option<(f64, Pixels)>,
}
impl Previa {
    /// A linha termina quando isto é solto. Se o arquivo não puder ser lido de novo, as miniaturas só não aparecem.
    pub fn nova(c: PathBuf, avisa: Avisador) -> Previa {
        let (pede, pedidos) = channel::<f64>();
        let (manda, recebe) = channel();
        std::thread::spawn(move || {
            // Só abre o arquivo no primeiro pedido.
            let Ok(mut t) = pedidos.recv() else { return };
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let Ok(l) = Leitor::novo(&c) else { return };
            loop {
                // O ponteiro anda mais rápido que o leitor: só o último lugar interessa.
                while let Ok(n) = pedidos.try_recv() {
                    t = n;
                }
                if let Some(p) = l.em(t) {
                    if manda.send((t, p)).is_err() {
                        return;
                    }
                    avisa.avisar();
                }
                let Ok(n) = pedidos.recv() else { return };
                t = n;
            }
        });
        Previa { pede, recebe, pedido: None, ultima: None }
    }
    pub fn pedir(&mut self, t: f64) {
        // De segundo em segundo já basta.
        if self.pedido != Some(t as i64) {
            self.pedido = Some(t as i64);
            let _ = self.pede.send(t);
        }
    }
    /// Chegou uma nova?
    pub fn receber(&mut self) -> bool {
        let v = self.recebe.try_iter().last();
        let sim = v.is_some();
        if sim {
            self.ultima = v;
        }
        sim
    }
}

/// Uma cena só, para arquivos sem miniatura no Windows. Fora da linha da janela.
pub fn cena(c: &std::path::Path, t: f64) -> Option<Pixels> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    Leitor::novo(c).ok()?.em(t)
}

struct Leitor {
    r: IMFSourceReader,
    l: u32,
    a: u32,
}
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
impl Leitor {
    fn novo(c: &std::path::Path) -> Result<Leitor> {
        unsafe {
            let mut at = None;
            MFCreateAttributes(&mut at, 1)?;
            let at = at.ok_or(windows::Win32::Foundation::E_POINTER)?;
            at.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let s = MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, &winshell::nomes::largo(c))?;
            let r = MFCreateSourceReaderFromByteStream(&s, &at)?;
            r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            r.SetStreamSelection(VIDEO, true)?;
            let t = r.GetNativeMediaType(VIDEO, 0)?.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (ol, oa) = ((t >> 32) as u32, t as u32);
            // Lados pares, como os conversores pedem.
            let l = LARGURA.min(ol).max(2) & !1;
            let a = (((l as u64 * oa as u64) / ol.max(1) as u64) as u32).clamp(2, 480) & !1;
            let m = MFCreateMediaType()?;
            m.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            m.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            m.SetUINT64(&MF_MT_FRAME_SIZE, (l as u64) << 32 | a as u64)?;
            r.SetCurrentMediaType(VIDEO, None, &m)?;
            Ok(Leitor { r, l, a })
        }
    }
    /// O quadro completo mais perto deste momento.
    fn em(&self, t: f64) -> Option<Pixels> {
        unsafe {
            let v = StructuredStorage::PROPVARIANT::from((t.max(0.0) * 1e7) as i64);
            self.r.SetCurrentPosition(&GUID::zeroed(), &v).ok()?;
            // Alguns formatos entregam avisos antes do quadro.
            for _ in 0..40 {
                let (mut marcas, mut s) = (0, None);
                self.r.ReadSample(VIDEO, 0, None, Some(&mut marcas), None, Some(&mut s)).ok()?;
                if let Some(s) = s {
                    return self.copiar(&s);
                }
                if marcas & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                    return None;
                }
            }
            None
        }
    }
    unsafe fn copiar(&self, s: &IMFSample) -> Option<Pixels> {
        let b = s.ConvertToContiguousBuffer().ok()?;
        let (mut p, mut n) = (std::ptr::null_mut(), 0);
        b.Lock(&mut p, None, Some(&mut n)).ok()?;
        let certo = n as usize >= (self.l * self.a * 4) as usize && !p.is_null();
        let mut dados = if certo { std::slice::from_raw_parts(p, (self.l * self.a * 4) as usize).to_vec() } else { vec![] };
        let _ = b.Unlock();
        for c in dados.chunks_exact_mut(4) {
            c[3] = 255;
        }
        certo.then_some(Pixels { l: self.l, a: self.a, dados })
    }
}
