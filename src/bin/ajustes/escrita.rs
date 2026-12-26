//! Tudo que muda o Windows fora do som e da tela passa por aqui: registro, telas oficiais e o pedido de administrador.
//! `unsafe` aqui: funções do Windows com textos e blocos que vivem durante a chamada.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Registry::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

static SO_LEITURA: AtomicBool = AtomicBool::new(false);
/// Nos testes com roteiro nada do Windows pode mudar, nem que alguém clique.
pub fn so_leitura() {
    SO_LEITURA.store(true, Relaxed);
}
/// Toda função que muda algo do Windows começa por aqui.
pub fn permitido() -> std::result::Result<(), String> {
    if SO_LEITURA.load(Relaxed) {
        Err(t!("Test mode: nothing was changed.").into())
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Raiz {
    Conta,
    Pc,
}
impl Raiz {
    pub fn nome(self) -> &'static str {
        match self {
            Raiz::Conta => "HKCU",
            Raiz::Pc => "HKLM",
        }
    }
}

/// Onde os ajustes ficam. O de verdade é o registro do Windows; nos testes, um mapa na memória.
pub trait Cofre {
    fn ler(&self, r: Raiz, chave: &str, nome: &str) -> Option<Vec<u8>>;
    fn gravar(&mut self, r: Raiz, chave: &str, nome: &str, tipo: REG_VALUE_TYPE, dados: &[u8]) -> std::result::Result<(), String>;
}
pub struct Registro;
impl Cofre for Registro {
    fn ler(&self, r: Raiz, chave: &str, nome: &str) -> Option<Vec<u8>> {
        let k = match r {
            Raiz::Conta => winshell::registro::Chave::usuario(),
            Raiz::Pc => winshell::registro::Chave::maquina(),
        };
        Some(k.abrir(chave).ok()?.valor(nome)?.dados)
    }
    /// O que é do PC inteiro exige administrador: vai por `reg.exe`, com o UAC, só para este valor.
    fn gravar(&mut self, r: Raiz, chave: &str, nome: &str, tipo: REG_VALUE_TYPE, dados: &[u8]) -> std::result::Result<(), String> {
        permitido()?;
        if r == Raiz::Pc {
            return elevar("reg.exe", &comando_reg(chave, nome, dados).ok_or(t!("This item's name has characters that can't be passed along safely."))?);
        }
        unsafe {
            let mut k = HKEY::default();
            let e = RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(chave), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut k, None);
            if e.is_err() {
                return Err(frase(t!("Windows didn't allow saving"), e.0));
            }
            let e = RegSetValueExW(k, &HSTRING::from(nome), None, tipo, Some(dados));
            let _ = RegCloseKey(k);
            if e.is_err() {
                Err(frase(t!("Windows didn't allow saving"), e.0))
            } else {
                Ok(())
            }
        }
    }
}
/// Argumentos do `reg.exe` para um valor binário. `None` se o nome puder escapar das aspas: ele vem de qualquer programa e
/// o comando roda como administrador.
fn comando_reg(chave: &str, nome: &str, dados: &[u8]) -> Option<String> {
    if nome.is_empty() || nome.ends_with('\\') || nome.chars().any(|c| c == '"' || c.is_control()) || chave.contains('"') {
        return None;
    }
    Some(format!(r#"add "HKLM\{chave}" /v "{nome}" /t REG_BINARY /d {} /f"#, dados.iter().map(|b| format!("{b:02X}")).collect::<String>()))
}

/// Uma frase com o motivo que o próprio Windows dá, sem número solto.
pub fn frase(o_que: &str, codigo: u32) -> String {
    explicar(o_que, &Error::from_hresult(WIN32_ERROR(codigo).to_hresult()))
}
pub fn explicar(o_que: &str, e: &Error) -> String {
    let m = e.message();
    let m = m.trim().trim_end_matches('.');
    if m.is_empty() {
        format!("{o_que}.")
    } else {
        format!("{o_que}: {}.", minuscula(m))
    }
}
fn minuscula(t: &str) -> String {
    let mut c = t.chars();
    match c.next() {
        Some(p) if c.clone().next().is_some_and(char::is_lowercase) => p.to_lowercase().chain(c).collect(),
        _ => t.into(),
    }
}

/// Abre uma tela das Configurações, uma pasta ou outro endereço que o Windows conhece.
pub fn abrir(alvo: &str) -> std::result::Result<(), String> {
    permitido()?;
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(alvo), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(t!("Windows couldn't open that screen.").into())
    }
}
/// Abre a pasta com o arquivo já marcado. Se ele sumiu, abre a pasta.
pub fn mostrar_na_pasta(p: &str) -> std::result::Result<(), String> {
    permitido()?;
    unsafe {
        let l = ILCreateFromPathW(&HSTRING::from(p));
        if !l.is_null() {
            let r = SHOpenFolderAndSelectItems(l, None, 0);
            ILFree(Some(l));
            if r.is_ok() {
                return Ok(());
            }
        }
        match std::path::Path::new(p).parent().filter(|d| d.is_dir()) {
            Some(d) => abrir(&d.to_string_lossy()),
            None => Err(t!("That file no longer exists.").into()),
        }
    }
}

/// Roda um programa do System32 como administrador, com o aviso do Windows, e espera terminar. Chame fora da linha da janela.
pub fn elevar(programa: &str, argumentos: &str) -> std::result::Result<(), String> {
    permitido()?;
    unsafe {
        // Perguntado ao Windows, e não lido de uma variável que outro programa poderia trocar.
        let mut b = [0u16; 260];
        let n = windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) as usize;
        if n == 0 || n > b.len() {
            return Err(t!("Windows didn't say where the system folder is.").into());
        }
        let (p, a) = (HSTRING::from(format!(r"{}\{programa}", String::from_utf16_lossy(&b[..n]))), HSTRING::from(argumentos));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(p.as_ptr()),
            lpParameters: PCWSTR(a.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut i) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                t!("Without administrator permission, nothing changed.").into()
            } else {
                explicar(t!("Couldn't ask for administrator permission"), &e)
            });
        }
        if i.hProcess.is_invalid() {
            return Ok(());
        }
        let fim = WaitForSingleObject(i.hProcess, 30_000);
        let mut c = 1;
        let _ = GetExitCodeProcess(i.hProcess, &mut c);
        let _ = CloseHandle(i.hProcess);
        if fim == WAIT_OBJECT_0 && c == 0 {
            Ok(())
        } else {
            Err(t!("Windows refused the change.").into())
        }
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;
    use std::collections::HashMap;
    /// Registro de mentira. `recusa` faz toda gravação falhar.
    #[derive(Default)]
    pub struct Mapa {
        pub m: HashMap<(Raiz, String, String), Vec<u8>>,
        pub recusa: bool,
    }
    impl Cofre for Mapa {
        fn ler(&self, r: Raiz, c: &str, n: &str) -> Option<Vec<u8>> {
            self.m.get(&(r, c.into(), n.into())).cloned()
        }
        fn gravar(&mut self, r: Raiz, c: &str, n: &str, _: REG_VALUE_TYPE, d: &[u8]) -> std::result::Result<(), String> {
            if self.recusa {
                return Err("recusado".into());
            }
            self.m.insert((r, c.into(), n.into()), d.to_vec());
            Ok(())
        }
    }
    #[test]
    fn nome_perigoso_nao_vira_comando() {
        assert_eq!(comando_reg("A\\B", "Meu app", &[3, 0, 255]).unwrap(), r#"add "HKLM\A\B" /v "Meu app" /t REG_BINARY /d 0300FF /f"#);
        for ruim in ["", "a\" /f & x", "a\\", "a\nb"] {
            assert!(comando_reg("A", ruim, &[1]).is_none(), "{ruim:?}");
        }
    }
    #[test]
    fn frases() {
        assert!(frase("Não deu", 5).starts_with("Não deu: "));
        assert_eq!(minuscula("Acesso negado"), "acesso negado");
        assert_eq!(minuscula("API falhou"), "API falhou");
    }
}
