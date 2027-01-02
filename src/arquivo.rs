//! O que se sabe de um arquivo: existe, quem assinou, se um programa comum pode trocá-lo.
use crate::comando::de_rede;
use std::{ffi::c_void, path::Path};
use windows::{core::*, Win32::{Foundation::*, Security::{*, Cryptography::{*, Catalog::*}, WinTrust::*}, Storage::FileSystem::*, System::{Environment::*, SystemServices::MAXIMUM_ALLOWED, Threading::*}}};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assinatura { Valida { nome: String, microsoft: bool }, Ausente, Invalida(u32), SemAcesso }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situacao { Existe, NaoExiste, SemAcesso, Rede }
#[derive(Debug, Clone)]
pub struct Arquivo {
    pub caminho: String, pub situacao: Situacao, pub assinatura: Assinatura,
    /// Um programa sem administrador consegue trocar o conteúdo. `None`: não deu para ler a permissão.
    pub trocavel: Option<bool>,
}

pub fn expandir(s: &str) -> String {
    let o = HSTRING::from(s);
    // SAFETY: a primeira chamada só mede; a segunda recebe um buffer desse tamanho.
    unsafe {
        let n = ExpandEnvironmentStringsW(&o, None); let mut b = vec![0u16; n as usize + 1]; let n = ExpandEnvironmentStringsW(&o, Some(&mut b)) as usize;
        if n == 0 || n > b.len() { return s.into(); } String::from_utf16_lossy(&b[..n - 1])
    }
}
pub fn existe(p: &str) -> bool { !de_rede(p) && Path::new(p).is_file() }

pub fn examinar(caminho: &str) -> Arquivo {
    let vazio = |situacao| Arquivo { caminho: caminho.into(), situacao, assinatura: Assinatura::SemAcesso, trocavel: None };
    if de_rede(caminho) { return vazio(Situacao::Rede); }
    match std::fs::metadata(caminho) {
        Ok(m) if m.is_file() => Arquivo { caminho: caminho.into(), situacao: Situacao::Existe, assinatura: assinatura(caminho), trocavel: trocavel(caminho) },
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => vazio(Situacao::SemAcesso),
        // Uma pasta fechada também responde "não encontrado" em alguns casos; quem sabe é a pasta.
        _ if Path::new(caminho).parent().is_some_and(|p| std::fs::read_dir(p).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)) => vazio(Situacao::SemAcesso),
        _ => vazio(Situacao::NaoExiste),
    }
}

/// SHA-256 em blocos, para não carregar arquivos grandes inteiros.
pub fn sha256(caminho: &str) -> Option<String> { sha256_enquanto(caminho, &|| true) }
/// O mesmo, e para no meio, sem resposta, quando `continua` diz que ninguém mais espera por ela.
pub fn sha256_enquanto(caminho: &str, continua: &dyn Fn() -> bool) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(caminho).ok()?; let mut h = BCRYPT_HASH_HANDLE::default(); let mut b = vec![0u8; 1 << 20]; let mut r = [0u8; 32];
    // SAFETY: `h` é criado aqui, usado só nesta função e destruído em todos os caminhos.
    unsafe {
        BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0).ok().ok()?;
        let ok = loop { if !continua() { break false; } match f.read(&mut b) { Ok(0) => break true, Ok(n) => if BCryptHashData(h, &b[..n], 0).is_err() { break false }, Err(_) => break false } } && BCryptFinishHash(h, &mut r, 0).is_ok();
        let _ = BCryptDestroyHash(h); ok.then(|| r.iter().map(|x| format!("{x:02x}")).collect())
    }
}

fn assinatura(caminho: &str) -> Assinatura {
    match verificar(caminho, None) { Assinatura::Ausente => catalogo(caminho).unwrap_or(Assinatura::Ausente), a => a }
}

/// Assinatura dentro do próprio arquivo ou, com `cat`, pelo catálogo do Windows. Não usa a rede.
fn verificar(caminho: &str, cat: Option<(&[u16], &mut [u8], HANDLE, isize)>) -> Assinatura {
    let c = HSTRING::from(caminho);
    // SAFETY: todas as estruturas e textos apontados vivem até o fechamento do estado, no fim da função.
    unsafe {
        let mut arq = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(c.as_ptr()), ..Default::default() };
        let mut info = WINTRUST_CATALOG_INFO { cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32, ..Default::default() };
        let mut d = WINTRUST_DATA { cbStruct: size_of::<WINTRUST_DATA>() as u32, dwUIChoice: WTD_UI_NONE, fdwRevocationChecks: WTD_REVOKE_NONE, dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_DISABLE_MD2_MD4, dwUnionChoice: WTD_CHOICE_FILE, Anonymous: WINTRUST_DATA_0 { pFile: &mut arq }, ..Default::default() };
        let etiqueta: Vec<u16>;
        if let Some((catalogo, hash, h, adm)) = cat {
            etiqueta = hash.iter().flat_map(|b| format!("{b:02X}").encode_utf16().collect::<Vec<_>>()).chain([0]).collect();
            info.pcwszCatalogFilePath = PCWSTR(catalogo.as_ptr()); info.pcwszMemberFilePath = PCWSTR(c.as_ptr()); info.pcwszMemberTag = PCWSTR(etiqueta.as_ptr());
            info.hMemberFile = h; info.hCatAdmin = adm; info.pbCalculatedFileHash = hash.as_mut_ptr(); info.cbCalculatedFileHash = hash.len() as u32;
            d.dwUnionChoice = WTD_CHOICE_CATALOG; d.Anonymous = WINTRUST_DATA_0 { pCatalog: &mut info };
        }
        let mut acao = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let r = WinVerifyTrust(HWND::default(), &mut acao, &mut d as *mut _ as *mut c_void);
        let saida = if r == 0 { signatario(d.hWVTStateData) } else {
            match HRESULT(r) { TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN => Assinatura::Ausente, CRYPT_E_FILE_ERROR => Assinatura::SemAcesso, e => Assinatura::Invalida(e.0 as u32) }
        };
        d.dwStateAction = WTD_STATEACTION_CLOSE; WinVerifyTrust(HWND::default(), &mut acao, &mut d as *mut _ as *mut c_void);
        saida
    }
}

/// # Safety
/// `estado` precisa vir de um `WinVerifyTrust` que deu certo e ainda não foi fechado.
unsafe fn signatario(estado: HANDLE) -> Assinatura {
    let p = WTHelperProvDataFromStateData(estado); if p.is_null() { return Assinatura::Invalida(0); }
    let s = WTHelperGetProvSignerFromChain(p, 0, false, 0); if s.is_null() || (*s).csCertChain == 0 || (*s).pasCertChain.is_null() { return Assinatura::Invalida(0); }
    let mut b = [0u16; 256]; let n = CertGetNameStringW((*(*s).pasCertChain).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut b)) as usize;
    let nome = String::from_utf16_lossy(&b[..n.saturating_sub(1)]);
    // O nome sozinho não basta: a cadeia precisa terminar em uma raiz da Microsoft.
    let mut st = CERT_CHAIN_POLICY_STATUS { cbSize: size_of::<CERT_CHAIN_POLICY_STATUS>() as u32, ..Default::default() };
    let par = CERT_CHAIN_POLICY_PARA { cbSize: size_of::<CERT_CHAIN_POLICY_PARA>() as u32, ..Default::default() };
    let raiz = !(*s).pChainContext.is_null() && CertVerifyCertificateChainPolicy(CERT_CHAIN_POLICY_MICROSOFT_ROOT, (*s).pChainContext, &par, &mut st).as_bool() && st.dwError == 0;
    // "Hardware Compatibility" é a Microsoft homologando driver de outra empresa.
    let microsoft = raiz && nome.starts_with("Microsoft") && !nome.contains("Hardware Compatibility"); Assinatura::Valida { nome, microsoft }
}

fn catalogo(caminho: &str) -> Option<Assinatura> {
    // SAFETY: contextos e handle são criados e liberados aqui; `hash` tem o tamanho informado pela própria API.
    unsafe {
        let h = CreateFileW(&HSTRING::from(caminho), FILE_GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None).ok()?;
        let mut saida = None;
        for alg in [w!("SHA256"), w!("SHA1")] {
            let mut adm = 0isize; if CryptCATAdminAcquireContext2(&mut adm, None, alg, None, None).is_err() { continue; }
            let mut n = 0u32; let _ = CryptCATAdminCalcHashFromFileHandle2(adm, h, &mut n, None, None); let mut hash = vec![0u8; n as usize];
            if n > 0 && CryptCATAdminCalcHashFromFileHandle2(adm, h, &mut n, Some(hash.as_mut_ptr()), None).is_ok() {
                let cat = CryptCATAdminEnumCatalogFromHash(adm, &hash, None, None);
                if cat != 0 {
                    let mut i = CATALOG_INFO { cbStruct: size_of::<CATALOG_INFO>() as u32, ..Default::default() };
                    if CryptCATCatalogInfoFromContext(cat, &mut i, 0).is_ok() { let nome = i.wszCatalogFile; saida = Some(verificar(caminho, Some((&nome, &mut hash, h, adm)))); }
                    let _ = CryptCATAdminReleaseCatalogContext(adm, cat, 0);
                }
            }
            let _ = CryptCATAdminReleaseContext(adm, 0);
            if saida.is_some() { break; }
        }
        let _ = CloseHandle(h); saida
    }
}

/// Token da sua conta sem administrador, mesmo quando este programa está elevado. Serve só para consultar permissões.
struct Comum(HANDLE);
// SAFETY: um handle de token pode ser usado por qualquer thread do processo.
unsafe impl Send for Comum {}
unsafe impl Sync for Comum {}
fn token_comum() -> Option<HANDLE> {
    static T: std::sync::OnceLock<Option<Comum>> = std::sync::OnceLock::new();
    // SAFETY: os buffers têm o tamanho dos tipos pedidos. O token fica aberto até o processo acabar.
    T.get_or_init(|| unsafe {
        let mut p = HANDLE::default(); OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut p).ok()?;
        let (mut tipo, mut n) = (TOKEN_ELEVATION_TYPE::default(), 0);
        GetTokenInformation(p, TokenElevationType, Some(&mut tipo as *mut _ as _), size_of_val(&tipo) as u32, &mut n).ok()?;
        if tipo == TokenElevationTypeFull { let mut l = TOKEN_LINKED_TOKEN::default(); GetTokenInformation(p, TokenLinkedToken, Some(&mut l as *mut _ as _), size_of_val(&l) as u32, &mut n).ok()?; return Some(Comum(l.LinkedToken)); }
        let mut d = HANDLE::default(); DuplicateToken(p, SecurityIdentification, &mut d).ok()?; Some(Comum(d))
    }).as_ref().map(|c| c.0)
}
pub fn elevado() -> bool {
    // SAFETY: consulta simples sobre o próprio processo.
    unsafe {
        let mut p = HANDLE::default(); if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut p).is_err() { return false; }
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0); let r = GetTokenInformation(p, TokenElevation, Some(&mut e as *mut _ as _), size_of_val(&e) as u32, &mut n);
        let _ = CloseHandle(p); r.is_ok() && e.TokenIsElevated != 0
    }
}

/// Direitos que a conta comum tem sobre um arquivo ou pasta, segundo o próprio Windows.
fn direitos(caminho: &str) -> Option<u32> {
    let t = token_comum()?; let c = HSTRING::from(caminho); let q = (OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION).0;
    // SAFETY: `sd` é alinhado a 8 bytes e tem o tamanho que a primeira chamada pediu.
    unsafe {
        let mut n = 0; let _ = GetFileSecurityW(&c, q, None, 0, &mut n); if n == 0 { return None; }
        let mut sd = vec![0u64; n as usize / 8 + 1]; let p = PSECURITY_DESCRIPTOR(sd.as_mut_ptr() as _);
        if !GetFileSecurityW(&c, q, Some(p), n, &mut n).as_bool() { return None; }
        let mapa = GENERIC_MAPPING { GenericRead: FILE_GENERIC_READ.0, GenericWrite: FILE_GENERIC_WRITE.0, GenericExecute: FILE_GENERIC_EXECUTE.0, GenericAll: FILE_ALL_ACCESS.0 };
        let mut privilegios = [0u64; 64]; let (mut tam, mut dados, mut ok) = (size_of_val(&privilegios) as u32, 0u32, BOOL(0));
        AccessCheck(p, t, MAXIMUM_ALLOWED, &mapa, Some(privilegios.as_mut_ptr() as _), &mut tam, &mut dados, &mut ok).ok()?;
        Some(if ok.as_bool() { dados } else { 0 })
    }
}
/// Um programa comum consegue pôr outro conteúdo neste caminho? Olha o arquivo e a pasta onde ele está.
pub fn trocavel(caminho: &str) -> Option<bool> {
    const ARQUIVO: u32 = FILE_WRITE_DATA.0 | DELETE.0 | WRITE_DAC.0 | WRITE_OWNER.0;
    const PASTA: u32 = FILE_DELETE_CHILD.0 | WRITE_DAC.0 | WRITE_OWNER.0;
    let a = direitos(caminho).map(|d| d & ARQUIVO != 0); if a == Some(true) { return a; }
    let p = Path::new(caminho).parent().and_then(|p| direitos(&p.to_string_lossy())).map(|d| d & PASTA != 0);
    if p == Some(true) { p } else { a.and(p) }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn pasta(n: &str) -> std::path::PathBuf { let p = std::env::temp_dir().join(format!("winshell-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); p }
    #[test] fn soma_conhecida() {
        let p = pasta("soma"); let a = p.join("a.bin"); let c = a.to_string_lossy().into_owned();
        std::fs::write(&a, b"abc").unwrap(); assert_eq!(sha256(&c).as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        std::fs::write(&a, b"").unwrap(); assert_eq!(sha256(&c).as_deref(), Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
        // Maior que um bloco, e interrompida no meio.
        std::fs::write(&a, vec![b'a'; (3 << 20) + 7]).unwrap(); let voltas = std::cell::Cell::new(0); let conta = |ate: i32| { voltas.set(0); let v = &voltas; move || { v.set(v.get() + 1); v.get() <= ate } };
        assert_eq!(sha256_enquanto(&c, &conta(2)), None); assert_eq!(voltas.get(), 3); assert_eq!(sha256_enquanto(&c, &conta(99)), sha256(&c)); assert_eq!(sha256(&p.join("nada").to_string_lossy()), None);
        let _ = std::fs::remove_dir_all(p);
    }
    #[test] fn o_que_se_sabe_de_um_arquivo() {
        let p = pasta("examinar"); let a = p.join("a.exe"); std::fs::write(&a, b"MZ").unwrap(); let c = a.to_string_lossy().into_owned();
        let x = examinar(&c); assert_eq!((x.situacao, &x.assinatura, x.trocavel), (Situacao::Existe, &Assinatura::Ausente, Some(true)), "nosso, sem assinatura e fácil de trocar");
        assert_eq!(examinar(&p.join("b.exe").to_string_lossy()).situacao, Situacao::NaoExiste); assert_eq!(examinar(&p.to_string_lossy()).situacao, Situacao::NaoExiste, "uma pasta não roda");
        // De outro computador: nem olha, para não mandar a credencial.
        for r in [r"\\servidor\pasta\a.exe", r"\\.\UNC\servidor\pasta\a.exe", r"\??\UNC\servidor\pasta\a.exe"] { assert_eq!(examinar(r).situacao, Situacao::Rede, "{r}"); assert!(!existe(r)); }
        let w = examinar(&expandir(r"%SystemRoot%\System32\notepad.exe")); assert!(matches!(w.assinatura, Assinatura::Valida { microsoft: true, .. }), "{w:?}"); assert_eq!(w.trocavel, Some(false));
        let _ = std::fs::remove_dir_all(p);
    }
}
