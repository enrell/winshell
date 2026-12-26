//! Amostras inofensivas em um registro particular (`RegLoadAppKeyW`): um arquivo temporário que o Windows nunca lê ao iniciar.
use windows::{core::*, Win32::System::Registry::*};
use winshell::{arquivo::*, inventario::*, registro::*};

struct Amostra { pasta: std::path::PathBuf, raiz: HKEY }
#[link(name = "ntdll")] extern "system" { fn NtSetValueKey(k: HKEY, nome: *const [usize; 2], i: u32, tipo: u32, d: *const u8, n: u32) -> i32; }
impl Amostra {
    fn nova(nome: &str) -> Amostra {
        let pasta = std::env::temp_dir().join(format!("winshell-teste-{}-{nome}", std::process::id())); std::fs::create_dir_all(&pasta).unwrap(); let mut raiz = HKEY::default();
        unsafe { RegLoadAppKeyW(&HSTRING::from(pasta.join("amostra.dat").as_path()), &mut raiz, KEY_ALL_ACCESS.0, REG_PROCESS_APPKEY, None).ok().unwrap(); }
        let a = Amostra { pasta, raiz }; a.chave("cu"); a.chave("lm"); a
    }
    fn chave(&self, p: &str) -> HKEY { let mut h = HKEY::default(); unsafe { RegCreateKeyW(self.raiz, &HSTRING::from(p), &mut h).ok().unwrap(); } h }
    fn cru(&self, p: &str, nome: &str, tipo: REG_VALUE_TYPE, d: &[u8]) { let k = self.chave(p); unsafe { RegSetValueExW(k, &HSTRING::from(nome), None, tipo, Some(d)).ok().unwrap(); let _ = RegCloseKey(k); } }
    fn texto(&self, p: &str, nome: &str, t: &str) { self.cru(p, nome, REG_SZ, &t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>()); }
    fn abrir(&self, p: &str) -> Chave { unsafe { Chave::de_handle(self.chave(p)) } }
    fn ler(&self) -> Inventario { ler(&Fontes { usuario: self.abrir("cu"), maquina: self.abrir("lm"), sistema: false }) }
}
impl Drop for Amostra { fn drop(&mut self) { unsafe { let _ = RegCloseKey(self.raiz); } let _ = std::fs::remove_dir_all(&self.pasta); } }
const CV: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion"; const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
fn achar<'a>(i: &'a Inventario, nome: &str) -> &'a Item { i.itens.iter().find(|i| i.nome == nome).unwrap_or_else(|| panic!("faltou {nome}: {:#?}", i.itens)) }

#[test] fn run_e_interruptor() {
    let a = Amostra::nova("run"); let run = format!(r"cu\{CV}\Run");
    a.texto(&run, "ligado", r#""C:\Windows\System32\notepad.exe" /x"#); a.texto(&run, "desligado", r"C:\Windows\System32\notepad.exe"); a.texto(&run, "sumido", r"C:\nao\existe.exe"); a.texto(&run, "rede", r"\\servidor.invalid\x\a.exe");
    a.cru(&format!(r"cu\{CV}\Explorer\StartupApproved\Run"), "DESLIGADO", REG_BINARY, &[3, 0, 0, 0]);
    let i = a.ler(); assert_eq!(i.itens.len(), 4); assert!(achar(&i, "ligado").ativo && !achar(&i, "desligado").ativo); assert!(!achar(&i, "ligado").comum);
    assert!(achar(&i, "sumido").atencao[0].contains("não existe")); assert_eq!(achar(&i, "rede").arquivos[0].situacao, Situacao::Rede);
}
#[test] fn valores_estragados() {
    let a = Amostra::nova("estragado"); let run = format!(r"cu\{CV}\Run"); let u = |t: &str| t.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    a.cru(&run, "sem zero", REG_SZ, &u(r"C:\a.exe")); let mut impar = u(r"C:\b.exe"); impar.push(7); a.cru(&run, "impar", REG_SZ, &impar);
    a.cru(&run, "vazio", REG_SZ, &[]); a.cru(&run, "binario", REG_BINARY, &[1, 2, 3]); a.cru(&run, "numero", REG_DWORD, &[1]); a.texto(&run, "enorme", &format!(r"C:\c.exe {}", "x".repeat(200_000)));
    a.cru(&run, "metade", REG_SZ, &[0x00, 0xD8, 0x41, 0x00]);
    let i = a.ler(); assert_eq!(achar(&i, "sem zero").comando, r"C:\a.exe"); assert_eq!(achar(&i, "impar").comando, r"C:\b.exe"); assert!(achar(&i, "enorme").comando.len() > 200_000); achar(&i, "metade");
    assert_eq!(i.itens.len(), 4);
}
#[test] fn nome_escondido() {
    let a = Amostra::nova("oculto"); let k = a.chave(&format!(r"cu\{CV}\Run")); let nome: Vec<u16> = "\0oculto".encode_utf16().collect(); let d: Vec<u8> = "C:\\a.exe\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let us = [nome.len() * 2 | (nome.len() * 2) << 16, nome.as_ptr() as usize]; // UNICODE_STRING
    assert_eq!(unsafe { NtSetValueKey(k, &us, 0, REG_SZ.0, d.as_ptr(), d.len() as u32) }, 0); unsafe { let _ = RegCloseKey(k); }
    let i = a.ler(); assert!(achar(&i, "␀oculto").atencao.iter().any(|x| x.contains("Editor do Registro")));
}
#[test] fn pontos_da_maquina() {
    let a = Amostra::nova("maquina"); let note = r"C:\Windows\System32\notepad.exe";
    a.texto(&format!(r"lm\{NT}\Winlogon"), "Shell", "explorer.exe, C:\\x.exe"); a.texto(&format!(r"lm\{NT}\Winlogon"), "Userinit", r"C:\Windows\system32\userinit.exe,");
    a.texto(&format!(r"lm\{NT}\Image File Execution Options\sethc.exe"), "Debugger", "cmd.exe"); a.texto(&format!(r"lm\{NT}\Image File Execution Options\a.exe\0"), "Debugger", note); a.texto(&format!(r"lm\{NT}\SilentProcessExit\b.exe"), "MonitorProcess", note);
    a.texto(&format!(r"lm\{NT}\Windows"), "AppInit_DLLs", r"C:\x.dll"); a.cru(&format!(r"lm\{NT}\Windows"), "LoadAppInit_DLLs", REG_DWORD, &1u32.to_le_bytes()); a.texto(r"lm\SYSTEM\CurrentControlSet\Control\Session Manager\AppCertDlls", "c", r"C:\y.dll");
    a.texto(r"cu\Software\Classes\CLSID\{00000000-0000-0000-0000-000000000001}\InprocServer32", "", note); a.chave(r"lm\SOFTWARE\Classes\CLSID\{00000000-0000-0000-0000-000000000001}"); a.texto(r"cu\Environment", "UserInitMprLogonScript", r"C:\z.bat");
    let i = a.ler(); let com_aviso = |n: &str| assert!(!achar(&i, n).atencao.is_empty() && !achar(&i, n).comum, "{n}");
    for n in ["Shell", "sethc.exe", "a.exe", "b.exe", "AppInit_DLLs", "c", "{00000000-0000-0000-0000-000000000001}", "UserInitMprLogonScript"] { com_aviso(n); } assert!(achar(&i, "Userinit").comum);
}
/// O caso real encontrado neste PC: roda como administrador, mas o arquivo é da conta comum.
#[test] fn servico_com_arquivo_trocavel() {
    let a = Amostra::nova("servico"); let exe = a.pasta.join("s.exe"); std::fs::write(&exe, b"x").unwrap(); let p = r"lm\SYSTEM\CurrentControlSet\Services\amostra";
    a.texto(p, "ImagePath", &format!("\"{}\" -x", exe.display())); a.cru(p, "Start", REG_DWORD, &2u32.to_le_bytes()); a.cru(p, "Type", REG_DWORD, &16u32.to_le_bytes());
    let i = a.ler(); let s = achar(&i, "amostra"); assert!(s.privilegiado && s.atencao[0].contains("qualquer programa da sua conta"), "{s:?}");
}
#[test] fn arquivos() {
    let a = Amostra::nova("arquivos"); let k = examinar(r"C:\Windows\System32\kernel32.dll"); assert!(matches!(k.assinatura, Assinatura::Valida { microsoft: true, .. })); assert_eq!(k.trocavel, Some(false));
    let c = examinar(r"C:\Windows\System32\cmd.exe"); assert!(matches!(c.assinatura, Assinatura::Valida { microsoft: true, .. }), "assinado por catálogo: {c:?}");
    let mut b = std::fs::read(r"C:\Windows\explorer.exe").unwrap(); let m = b.len() / 2; b[m] ^= 1; let f = a.pasta.join("alterado.exe"); std::fs::write(&f, &b).unwrap();
    let f = examinar(&f.to_string_lossy()); assert!(matches!(f.assinatura, Assinatura::Invalida(_)), "{f:?}"); assert_eq!(f.trocavel, Some(true));
    let v = a.pasta.join("v"); std::fs::write(&v, b"abc").unwrap(); assert_eq!(sha256(&v.to_string_lossy()).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(examinar(r"C:\nao\existe").situacao, Situacao::NaoExiste); assert_eq!(sha256(r"C:\nao\existe"), None);
}
/// Sem permissão precisa ser diferente de "não existe".
#[test] fn sem_acesso_e_declarado() { if !elevado() { assert_eq!(Chave::maquina().abrir(r"SECURITY\Policy").err(), Some(Falha::SemAcesso)); } assert_eq!(Chave::maquina().abrir("nao existe").err(), Some(Falha::NaoExiste)); }
#[test] fn registro_vazio() { let i = Amostra::nova("vazio").ler(); assert!(i.itens.is_empty() && i.lacunas.is_empty()); }
