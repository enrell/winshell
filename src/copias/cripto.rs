//! Criptografia, toda feita pelo próprio Windows (CNG e DPAPI): AES-256-GCM com chave aleatória de 256 bits e SHA-256.
//! Só há primitivas simétricas; nada aqui depende de RSA ou curvas elípticas.
//! `unsafe` aqui: chamadas a essas bibliotecas, sempre com o tamanho de cada espaço.
use std::sync::OnceLock;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::*,
        Storage::Compression::*,
    },
};

pub const NONCE: usize = 12;
pub const TAG: usize = 16;

pub fn aleatorio(b: &mut [u8]) {
    let r = unsafe { BCryptGenRandom(None, b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    // Seguir com uma chave previsível seria pior do que parar.
    assert!(r.is_ok(), "o gerador aleatório do Windows falhou");
}
pub fn sha256(d: &[u8]) -> [u8; 32] {
    let mut o = [0u8; 32];
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut o) };
    assert!(r.is_ok(), "o SHA-256 do Windows falhou");
    o
}
/// Dezesseis bytes por volta: cada tabela já traz o efeito do byte com os zeros que viriam depois dele.
pub fn crc32(d: &[u8]) -> u32 {
    static T: OnceLock<Box<[[u32; 256]; 16]>> = OnceLock::new();
    let t = T.get_or_init(|| {
        let mut t = Box::new([[0u32; 256]; 16]);
        for i in 0..256 {
            t[0][i] = (0..8).fold(i as u32, |c, _| if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 });
        }
        for k in 1..16 {
            for i in 0..256 {
                let c = t[k - 1][i];
                t[k][i] = t[0][(c & 255) as usize] ^ (c >> 8);
            }
        }
        t
    });
    let (blocos, resto) = d.as_chunks::<16>();
    let mut c = !0u32;
    for b in blocos {
        let p = c.to_le_bytes();
        c = 0;
        for k in 0..16 {
            let x = if k < 4 { b[k] ^ p[k] } else { b[k] };
            c ^= t[15 - k][x as usize];
        }
    }
    !resto.iter().fold(c, |c, b| t[0][((c ^ *b as u32) & 255) as usize] ^ (c >> 8))
}

/// A chave do histórico.
pub struct Chave {
    h: BCRYPT_KEY_HANDLE,
    crua: [u8; 32],
}
// SAFETY: o CNG aceita usar a mesma chave de qualquer linha de execução.
unsafe impl Send for Chave {}
impl Drop for Chave {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyKey(self.h);
            for b in &mut self.crua {
                std::ptr::write_volatile(b, 0);
            }
        }
    }
}
fn info(nonce: &mut [u8; NONCE], tag: &mut [u8; TAG], aad: &[u8]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: 1,
        pbNonce: nonce.as_mut_ptr(),
        cbNonce: NONCE as u32,
        pbTag: tag.as_mut_ptr(),
        cbTag: TAG as u32,
        pbAuthData: aad.as_ptr() as *mut u8,
        cbAuthData: aad.len() as u32,
        ..Default::default()
    }
}
impl Chave {
    pub fn nova() -> Self {
        let mut k = [0; 32];
        aleatorio(&mut k);
        Self::de(k)
    }
    /// A mesma chave para outra linha de execução: cada uma usa a sua, sem esperar pelas outras.
    pub fn gemea(&self) -> Self {
        Self::de(self.crua)
    }
    pub fn de(crua: [u8; 32]) -> Self {
        let mut h = BCRYPT_KEY_HANDLE::default();
        let r = unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut h, None, &crua, 0) };
        assert!(r.is_ok(), "o AES-256-GCM do Windows falhou");
        Chave { h, crua }
    }
    /// Devolve o nonce e o texto cifrado, seguido da etiqueta de autenticação. `aad` vai às claras, mas protegido contra mudança.
    pub fn cifrar(&self, claro: &[u8], aad: &[u8]) -> ([u8; NONCE], Vec<u8>) {
        let (mut nonce, mut tag, mut n) = ([0; NONCE], [0; TAG], 0);
        aleatorio(&mut nonce);
        let mut o = vec![0u8; claro.len()];
        let i = info(&mut nonce, &mut tag, aad);
        let r = unsafe { BCryptEncrypt(self.h, Some(claro), Some(&i as *const _ as _), None, Some(&mut o), &mut n, BCRYPT_FLAGS(0)) };
        assert!(r.is_ok() && n as usize == claro.len(), "o Windows não cifrou");
        o.extend_from_slice(&tag);
        (nonce, o)
    }
    /// `None` se um único bit do conteúdo, da etiqueta ou do cabeçalho mudou.
    pub fn decifrar(&self, nonce: &[u8; NONCE], cifrado: &[u8], aad: &[u8]) -> Option<Vec<u8>> {
        let corte = cifrado.len().checked_sub(TAG)?;
        let (mut nonce, mut tag, mut n) = (*nonce, cifrado[corte..].try_into().ok()?, 0);
        let mut o = vec![0u8; corte];
        let i = info(&mut nonce, &mut tag, aad);
        let r = unsafe { BCryptDecrypt(self.h, Some(&cifrado[..corte]), Some(&i as *const _ as _), None, Some(&mut o), &mut n, BCRYPT_FLAGS(0)) };
        r.is_ok().then_some(o)
    }
    /// O código para guardar fora do computador: a chave e 3 bytes de conferência.
    pub fn codigo(&self) -> String {
        let mut b = self.crua.to_vec();
        b.extend_from_slice(&sha256(&self.crua)[..3]);
        let (mut s, mut ac, mut n) = (String::new(), 0u32, 0);
        for x in b {
            ac = (ac << 8) | x as u32;
            n += 8;
            while n >= 5 {
                n -= 5;
                if s.len() % 5 == 4 {
                    s.push('-');
                }
                s.push(LETRAS[(ac >> n & 31) as usize] as char);
            }
        }
        s
    }
    pub fn de_codigo(s: &str) -> Option<Self> {
        let (mut b, mut ac, mut n) = (vec![], 0u32, 0);
        for c in s.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            ac = (ac << 5) | LETRAS.iter().position(|l| *l as char == c)? as u32;
            n += 5;
            if n >= 8 {
                n -= 8;
                b.push((ac >> n) as u8);
            }
        }
        let k: [u8; 32] = b.get(..32)?.try_into().ok()?;
        (b.len() == 35 && b[32..] == sha256(&k)[..3]).then(|| Self::de(k))
    }
    /// Protegida pela sua conta do Windows (DPAPI).
    pub fn proteger(&self) -> Option<Vec<u8>> {
        dpapi(&self.crua, true)
    }
    pub fn desproteger(b: &[u8]) -> Option<Self> {
        Some(Self::de(dpapi(b, false)?.try_into().ok()?))
    }
}
/// Sem I, L, O e U: não se confundem ao copiar à mão.
const LETRAS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn dpapi(d: &[u8], proteger: bool) -> Option<Vec<u8>> {
    unsafe {
        let e = CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as *mut u8 };
        let mut s = CRYPT_INTEGER_BLOB::default();
        if proteger {
            CryptProtectData(&e, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut s).ok()?;
        } else {
            CryptUnprotectData(&e, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut s).ok()?;
        }
        let r = std::slice::from_raw_parts(s.pbData, s.cbData as usize).to_vec();
        std::ptr::write_bytes(s.pbData, 0, s.cbData as usize);
        let _ = LocalFree(Some(HLOCAL(s.pbData as _)));
        Some(r)
    }
}

/// Compressão sem perdas do Windows (XPRESS com Huffman).
pub fn comprimir(d: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let mut h = COMPRESSOR_HANDLE::default();
        CreateCompressor(COMPRESS_ALGORITHM_XPRESS_HUFF, None, &mut h).ok()?;
        let mut n = 0;
        // A primeira chamada só responde o tamanho.
        let _ = Compress(h, Some(d.as_ptr() as _), d.len(), None, 0, &mut n);
        let mut o = vec![0u8; n];
        let r = Compress(h, Some(d.as_ptr() as _), d.len(), Some(o.as_mut_ptr() as _), o.len(), &mut n);
        let _ = CloseCompressor(h);
        o.truncate(n);
        r.ok().map(|_| o)
    }
}
pub fn descomprimir(d: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let mut h = DECOMPRESSOR_HANDLE::default();
        CreateDecompressor(COMPRESS_ALGORITHM_XPRESS_HUFF, None, &mut h).ok()?;
        let mut n = 0;
        let _ = Decompress(h, Some(d.as_ptr() as _), d.len(), None, 0, Some(&mut n));
        let mut o = vec![0u8; n];
        let r = Decompress(h, Some(d.as_ptr() as _), d.len(), Some(o.as_mut_ptr() as _), o.len(), Some(&mut n));
        let _ = CloseDecompressor(h);
        o.truncate(n);
        r.ok().map(|_| o)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn somas_conhecidas() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // Em todo tamanho, o mesmo que um byte de cada vez.
        let d: Vec<u8> = (0..100u32).map(|i| (i * 37 + 11) as u8).collect();
        for n in 0..d.len() {
            let devagar = !d[..n].iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }));
            assert_eq!(crc32(&d[..n]), devagar, "{n}");
        }
        assert_eq!(sha256(b"abc")[..4], [0xba, 0x78, 0x16, 0xbf]);
    }
    /// Caso 14 de McGrew e Viega: confirma que é mesmo AES-256-GCM.
    #[test]
    fn vetor_oficial_do_gcm() {
        let mut c = vec![0xce, 0xa7, 0x40, 0x3d, 0x4d, 0x60, 0x6b, 0x6e, 0x07, 0x4e, 0xc5, 0xd3, 0xba, 0xf3, 0x9d, 0x18];
        c.extend([0xd0, 0xd1, 0xc8, 0xa7, 0x99, 0x99, 0x6b, 0xf0, 0x26, 0x5b, 0x98, 0xb5, 0xd4, 0x8a, 0xb9, 0x19]);
        assert_eq!(Chave::de([0; 32]).decifrar(&[0; 12], &c, &[]), Some(vec![0; 16]));
    }
    #[test]
    fn codigo_vai_e_volta() {
        let k = Chave::nova();
        let c = k.codigo();
        assert_eq!(Chave::de_codigo(&c.to_lowercase()).unwrap().crua, k.crua);
        let mut t = c.into_bytes();
        t[7] = if t[7] == b'A' { b'B' } else { b'A' };
        assert!(Chave::de_codigo(std::str::from_utf8(&t).unwrap()).is_none());
    }
    #[test]
    fn compressao() {
        let d: Vec<u8> = (0..500_000u32).map(|i| (i / 900) as u8).collect();
        let c = comprimir(&d).unwrap();
        assert!(c.len() < d.len() / 10);
        assert_eq!(descomprimir(&c).unwrap(), d);
    }
}
