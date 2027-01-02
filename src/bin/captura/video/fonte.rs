//! De onde vêm os quadros: um monitor, pela captura do Windows (a mesma das fotos de tela), ficando só com a área escolhida.
//! `unsafe` aqui: Direct3D. A memória lida é a do quadro mapeado, uma linha de cada vez, dentro do tamanho informado por ele.
use std::time::{Duration, Instant};
use windows::{
    core::*,
    Foundation::AsyncStatus,
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::HMODULE,
        Graphics::{Direct3D::*, Direct3D11::*, Dxgi::{Common::*, IDXGIDevice}, Gdi::*},
        System::WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop},
    },
};

/// O que o gravador precisa de quem fornece as imagens.
pub trait Fonte {
    /// Pega o que a tela mostrou por último. `true` se chegou algo novo.
    fn atualizar(&mut self) -> Result<bool>;
    /// A área escolhida em BGRA e o tamanho de uma linha dela, em bytes.
    fn imagem(&self) -> (&[u8], usize);
    /// O monitor gravado foi embora.
    fn sumiu(&mut self) -> bool {
        false
    }
}

pub struct Monitor {
    monitor: HMONITOR,
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    sessao: GraphicsCaptureSession,
    tamanho: SizeInt32,
    /// A área escolhida, contada do canto do monitor.
    x: u32,
    y: u32,
    l: u32,
    a: u32,
    copia: ID3D11Texture2D,
    dados: Vec<u8>,
}

const FORMATO: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// A moldura amarela em volta do que se grava só sai para quem pede antes: sem o pedido, o Windows aceita o "sem moldura" e a desenha
/// assim mesmo. A resposta não muda o que se faz depois, e a espera tem limite: nunca segura a gravação.
fn pedir_sem_moldura() {
    let Ok(pedido) = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless) else { return };
    let ate = Instant::now() + Duration::from_secs(2);
    while pedido.Status().is_ok_and(|s| s == AsyncStatus::Started) && Instant::now() < ate {
        std::thread::sleep(Duration::from_millis(10));
    }
}

impl Monitor {
    /// `area`: canto (contado do canto do monitor) e tamanho, em pixels de verdade.
    pub fn abrir(monitor: HMONITOR, area: (u32, u32, u32, u32)) -> Result<Monitor> {
        let (x, y, l, a) = area;
        unsafe {
            let (mut device, mut ctx) = (None, None);
            // Sem placa de vídeo, ou com o driver dela quebrado, o Windows faz a cópia pelo processador.
            for tipo in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(None, tipo, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx)).is_ok() {
                    break;
                }
            }
            let (device, ctx) = (device.ok_or_else(Error::empty)?, ctx.ok_or_else(Error::empty)?);
            let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let item: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForMonitor(monitor)?;
            let tamanho = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, FORMATO, 2, tamanho)?;
            let sessao = pool.CreateCaptureSession(&item)?;
            // Sem a moldura amarela onde o Windows deixa (11); no 10 ela fica.
            pedir_sem_moldura();
            let _ = sessao.SetIsBorderRequired(false);
            sessao.StartCapture()?;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: l.max(1),
                Height: a.max(1),
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut copia = None;
            device.CreateTexture2D(&desc, None, Some(&mut copia))?;
            let copia = copia.ok_or_else(Error::empty)?;
            Ok(Monitor { monitor, device, ctx, winrt, pool, sessao, tamanho, x, y, l: l.max(1), a: a.max(1), copia, dados: vec![0; l.max(1) as usize * a.max(1) as usize * 4] })
        }
    }

    fn copiar(&mut self, quadro: &Direct3D11CaptureFrame) -> Result<()> {
        unsafe {
            let tex: ID3D11Texture2D = quadro.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut d);
            // Se o monitor mudou de tamanho, o que ficou de fora da área sai preto.
            let (direita, base) = ((self.x + self.l).min(d.Width), (self.y + self.a).min(d.Height));
            self.dados.fill(0);
            if self.x >= direita || self.y >= base {
                return Ok(());
            }
            let caixa = D3D11_BOX { left: self.x, top: self.y, front: 0, right: direita, bottom: base, back: 1 };
            self.ctx.CopySubresourceRegion(&self.copia, 0, 0, 0, 0, &tex, 0, Some(&caixa));
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&self.copia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let (largura, linha) = ((direita - self.x) as usize * 4, self.l as usize * 4);
            for i in 0..(base - self.y) as usize {
                let de = std::slice::from_raw_parts((m.pData as *const u8).add(i * m.RowPitch as usize), largura);
                self.dados[i * linha..i * linha + largura].copy_from_slice(de);
            }
            self.ctx.Unmap(&self.copia, 0);
        }
        Ok(())
    }
}

impl Fonte for Monitor {
    fn atualizar(&mut self) -> Result<bool> {
        // Só o mais novo interessa.
        let mut ultimo = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            ultimo = Some(f);
        }
        let Some(f) = ultimo else { return Ok(false) };
        let t = f.ContentSize()?;
        if t != self.tamanho {
            self.tamanho = t;
            self.pool.Recreate(&self.winrt, FORMATO, 2, t)?;
        }
        let r = self.copiar(&f);
        let _ = f.Close();
        r.map(|()| true)
    }
    fn imagem(&self) -> (&[u8], usize) {
        (&self.dados, self.l as usize * 4)
    }
    fn sumiu(&mut self) -> bool {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: a estrutura tem o tamanho informado.
        !unsafe { GetMonitorInfoW(self.monitor, &mut i) }.as_bool() || unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.sessao.Close();
        let _ = self.pool.Close();
    }
}
