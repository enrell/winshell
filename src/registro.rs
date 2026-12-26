//! Leitura do registro. Chaves só são abertas com `KEY_READ`.
use windows::{core::*, Win32::{Foundation::*, System::Registry::*}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falha { NaoExiste, SemAcesso, Outra(u32) }

fn conferir(e: WIN32_ERROR) -> std::result::Result<(), Falha> {
    match e { ERROR_SUCCESS => Ok(()), ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Err(Falha::NaoExiste), ERROR_ACCESS_DENIED => Err(Falha::SemAcesso), e => Err(Falha::Outra(e.0)) }
}

/// Chave aberta; `dona` diz se deve ser fechada (as raízes do Windows não são).
pub struct Chave { h: HKEY, dona: bool }
impl Drop for Chave { fn drop(&mut self) { if self.dona { unsafe { let _ = RegCloseKey(self.h); } } } }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Valor { pub nome: String, pub tipo: u32, pub dados: Vec<u8> }

impl Chave {
    pub fn usuario() -> Chave { Chave { h: HKEY_CURRENT_USER, dona: false } }
    pub fn maquina() -> Chave { Chave { h: HKEY_LOCAL_MACHINE, dona: false } }
    /// # Safety
    /// `h` precisa ser uma chave válida, que passa a pertencer a este objeto.
    pub unsafe fn de_handle(h: HKEY) -> Chave { Chave { h, dona: true } }

    pub fn abrir(&self, caminho: &str) -> std::result::Result<Chave, Falha> {
        let mut h = HKEY::default();
        // SAFETY: `h` é válido durante a chamada e só é usado se ela der certo.
        conferir(unsafe { RegOpenKeyExW(self.h, &HSTRING::from(caminho), None, KEY_READ, &mut h) })?;
        Ok(Chave { h, dona: true })
    }

    pub fn subchaves(&self) -> std::result::Result<Vec<String>, Falha> {
        let mut v = vec![];
        for i in 0.. {
            let mut nome = [0u16; 256]; let mut n = nome.len() as u32; // o limite do Windows é 255
            // SAFETY: `n` informa o tamanho real de `nome`.
            match unsafe { RegEnumKeyExW(self.h, i, Some(PWSTR(nome.as_mut_ptr())), &mut n, None, None, None, None) } {
                ERROR_NO_MORE_ITEMS => break,
                e => conferir(e)?,
            }
            v.push(String::from_utf16_lossy(&nome[..n as usize]));
        }
        Ok(v)
    }

    pub fn valores(&self) -> std::result::Result<Vec<Valor>, Falha> {
        let (mut v, mut nome, mut dados) = (vec![], vec![0u16; 16384], vec![0u8; 4096]);
        let mut i = 0;
        loop {
            let (mut n, mut t, mut d) = (nome.len() as u32, 0u32, dados.len() as u32);
            // SAFETY: `n` e `d` informam os tamanhos reais dos dois buffers.
            match unsafe { RegEnumValueW(self.h, i, Some(PWSTR(nome.as_mut_ptr())), &mut n, None, Some(&mut t), Some(dados.as_mut_ptr()), Some(&mut d)) } {
                ERROR_NO_MORE_ITEMS => return Ok(v),
                ERROR_MORE_DATA if dados.len() < 16 << 20 => { let novo = (d as usize).max(dados.len() * 2); dados.resize(novo, 0); continue }
                e => conferir(e)?,
            }
            v.push(Valor { nome: String::from_utf16_lossy(&nome[..n as usize]), tipo: t, dados: dados[..d as usize].to_vec() });
            i += 1;
        }
    }

    pub fn valor(&self, nome: &str) -> Option<Valor> { self.valores().ok()?.into_iter().find(|v| v.nome.eq_ignore_ascii_case(nome)) }
    pub fn texto(&self, nome: &str) -> Option<String> { self.valor(nome)?.texto().filter(|t| !t.trim().is_empty()) }
    pub fn numero(&self, nome: &str) -> Option<u32> { self.valor(nome)?.numero() }
}

impl Valor {
    /// Os dados vêm de qualquer programa: podem ter tamanho ímpar ou faltar o zero final.
    fn unidades(&self) -> Vec<u16> { self.dados.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect() }
    pub fn texto(&self) -> Option<String> {
        if self.tipo != REG_SZ.0 && self.tipo != REG_EXPAND_SZ.0 { return self.lista().map(|l| l.join(" ")); }
        let u = self.unidades(); Some(String::from_utf16_lossy(u.split(|c| *c == 0).next().unwrap_or(&[])))
    }
    pub fn lista(&self) -> Option<Vec<String>> {
        (self.tipo == REG_MULTI_SZ.0).then(|| self.unidades().split(|c| *c == 0).filter(|p| !p.is_empty()).map(String::from_utf16_lossy).collect())
    }
    pub fn numero(&self) -> Option<u32> { (self.tipo == REG_DWORD.0 && self.dados.len() == 4).then(|| u32::from_le_bytes(self.dados[..4].try_into().unwrap())) }
}
