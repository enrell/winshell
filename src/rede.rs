//! Um GET por HTTPS com a biblioteca do Windows. Só duas partes do winshell usam a rede: a versão nova e o modelo de voz.
//! `unsafe` aqui: a biblioteca de rede do Windows. Cada identificador é fechado por quem o abriu, e cada resposta tem tamanho máximo.
use std::ffi::c_void;
use windows::{core::*, Win32::Networking::WinHttp::*};

struct Punho(*mut c_void);
impl Punho {
    fn novo(h: *mut c_void) -> Option<Punho> {
        (!h.is_null()).then_some(Punho(h))
    }
}
impl Drop for Punho {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
pub struct Resposta {
    pub codigo: u32,
    /// Para onde ele manda ir.
    pub destino: String,
    pub corpo: Vec<u8>,
}
fn numero(h: &Punho, qual: u32) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { WinHttpQueryHeaders(h.0, qual | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut v as *mut _ as _), &mut n, std::ptr::null_mut()) }.ok().map(|_| v)
}
/// Um GET por HTTPS. `segue`: vai para onde a resposta mandar, sem nunca sair do HTTPS. `conta` recebe de 0 a 1.
pub fn pedir(sitio: &str, caminho: &str, segue: bool, maximo: usize, conta: &dyn Fn(f32)) -> Option<Resposta> {
    unsafe {
        let s = Punho::novo(WinHttpOpen(w!("winshell"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 20_000).ok()?;
        let c = Punho::novo(WinHttpConnect(s.0, &HSTRING::from(sitio), 443, 0))?;
        let r = Punho::novo(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(caminho), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        let sem = WINHTTP_DISABLE_COOKIES | if segue { 0 } else { WINHTTP_DISABLE_REDIRECTS };
        WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&sem.to_le_bytes())).ok()?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).ok()?;
        let codigo = numero(&r, WINHTTP_QUERY_STATUS_CODE)?;
        let (mut b, mut n) = ([0u16; 2048], 4096u32);
        let destino = match WinHttpQueryHeaders(r.0, WINHTTP_QUERY_LOCATION, None, Some(b.as_mut_ptr() as _), &mut n, std::ptr::null_mut()) {
            Ok(_) => String::from_utf16_lossy(&b[..n as usize / 2]),
            Err(_) => String::new(),
        };
        let total = numero(&r, WINHTTP_QUERY_CONTENT_LENGTH);
        let mut corpo = vec![];
        let mut parte = vec![0u8; 64 << 10];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, parte.as_mut_ptr() as _, parte.len() as u32, &mut n).ok()?;
            if n == 0 {
                break;
            }
            corpo.extend_from_slice(&parte[..n as usize]);
            if corpo.len() > maximo {
                return None;
            }
            if let Some(t) = total.filter(|t| *t > 0) {
                conta((corpo.len() as f32 / t as f32).min(1.0));
            }
        }
        // Uma ligação que caiu no meio também termina em zero.
        if total.is_some_and(|t| t as usize != corpo.len()) {
            return None;
        }
        Some(Resposta { codigo, destino, corpo })
    }
}
