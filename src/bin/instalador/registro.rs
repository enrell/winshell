//! Escrita no registro. A raiz é um parâmetro: nos testes ela é um arquivo temporário que o Windows não lê.
//! `unsafe` aqui: chamadas do registro com textos que vivem durante a chamada.
use windows::{
    core::*,
    Win32::{Foundation::*, System::Registry::*},
};

#[derive(Clone, Copy)]
pub struct Raiz(pub HKEY);
struct Chave(HKEY);
impl Drop for Chave {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
fn certo(e: WIN32_ERROR) -> Result<()> {
    if matches!(e, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(());
    }
    e.ok()
}
impl Raiz {
    fn abrir(&self, chave: &str) -> Result<Chave> {
        let mut h = HKEY::default();
        unsafe { RegOpenKeyExW(self.0, &HSTRING::from(chave), None, KEY_READ | KEY_WRITE, &mut h) }.ok()?;
        Ok(Chave(h))
    }
    fn criar(&self, chave: &str) -> Result<Chave> {
        let mut h = HKEY::default();
        unsafe { RegCreateKeyExW(self.0, &HSTRING::from(chave), None, None, REG_OPTION_NON_VOLATILE, KEY_READ | KEY_WRITE, None, &mut h, None) }.ok()?;
        Ok(Chave(h))
    }
    /// Só para ler: funciona sem administrador. Nome vazio é o valor padrão da chave.
    pub fn texto(&self, chave: &str, nome: &str) -> Option<String> {
        let (c, n) = (HSTRING::from(chave), HSTRING::from(nome));
        let mut t = 0;
        unsafe {
            RegGetValueW(self.0, &c, &n, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, None, None, Some(&mut t)).ok().ok()?;
            let mut b = vec![0u16; t as usize / 2 + 1];
            t = size_of_val(&b[..]) as u32;
            RegGetValueW(self.0, &c, &n, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, None, Some(b.as_mut_ptr() as _), Some(&mut t)).ok().ok()?;
            Some(String::from_utf16_lossy(&b[..(t as usize / 2).saturating_sub(1)]))
        }
    }
    pub fn numero(&self, chave: &str, nome: &str) -> Option<u32> {
        let (mut v, mut t) = (0u32, 4);
        unsafe { RegGetValueW(self.0, &HSTRING::from(chave), &HSTRING::from(nome), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as _), Some(&mut t)) }.ok().ok()?;
        Some(v)
    }
    pub fn existe(&self, chave: &str) -> bool {
        let mut h = HKEY::default();
        let r = unsafe { RegOpenKeyExW(self.0, &HSTRING::from(chave), None, KEY_READ, &mut h) };
        r.is_ok() && {
            drop(Chave(h));
            true
        }
    }
    pub fn por(&self, chave: &str, nome: &str, valor: &str) -> Result<()> {
        let b: Vec<u8> = valor.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        unsafe { RegSetValueExW(self.criar(chave)?.0, &HSTRING::from(nome), None, REG_SZ, Some(&b)) }.ok()
    }
    pub fn por_numero(&self, chave: &str, nome: &str, v: u32) -> Result<()> {
        unsafe { RegSetValueExW(self.criar(chave)?.0, &HSTRING::from(nome), None, REG_DWORD, Some(&v.to_le_bytes())) }.ok()
    }
    /// O que não existe já está apagado.
    pub fn apagar(&self, chave: &str, nome: &str) -> Result<()> {
        if !self.existe(chave) {
            return Ok(());
        }
        certo(unsafe { RegDeleteValueW(self.abrir(chave)?.0, &HSTRING::from(nome)) })
    }
    /// A chave com tudo dentro. Só é chamada para chaves que são nossas.
    pub fn apagar_chave(&self, chave: &str) -> Result<()> {
        certo(unsafe { RegDeleteTreeW(self.0, &HSTRING::from(chave)) })
    }
    pub fn apagar_se_vazia(&self, chave: &str) -> Result<()> {
        let (mut sub, mut val) = (0, 0);
        {
            let Ok(k) = self.abrir(chave) else { return Ok(()) };
            unsafe { RegQueryInfoKeyW(k.0, None, None, None, Some(&mut sub), None, None, Some(&mut val), None, None, None, None) }.ok()?;
        }
        if sub == 0 && val == 0 {
            return certo(unsafe { RegDeleteKeyW(self.0, &HSTRING::from(chave)) });
        }
        Ok(())
    }
}
