//! Versão nova: a barra olha uma vez por dia, no GitHub, qual é a última; o instalador pergunta, baixa e confere. Nada é baixado antes do
//! seu "Atualizar", e nada sobre você ou o PC vai no pedido. As escolhas ficam em `HKCU\Software\winshell\Atualizacao`.
//!
//! O número sai do endereço para onde `releases/latest` leva: um pedido só, sem conta e sem ler página nenhuma.
//!
//! `unsafe` aqui: a biblioteca de rede do Windows. Cada identificador é fechado por quem o abriu, e cada resposta tem tamanho máximo.
use crate::{arquivo, copias::cripto::sha256, pacote, tela::Preferencias};
use std::{
    ffi::c_void,
    fmt,
    path::{Path, PathBuf},
};
use windows::{
    core::*,
    Win32::{Foundation::*, Networking::WinHttp::*, UI::WindowsAndMessaging::*},
};

const SITIO: &str = "github.com";
const CASA: &str = "/enrell/winshell/releases";
pub const INSTALADOR: &str = "winshell-setup.exe";
/// Um dia, em segundos.
const INTERVALO: u64 = 24 * 3600;
/// O instalador tem 10 MB: mais que isto não é ele.
const MAXIMO: usize = 64 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Versao(pub u32, pub u32, pub u32);
impl Versao {
    /// Só três números: uma versão de teste, como "0.6.0-beta", não é oferecida.
    pub fn ler(t: &str) -> Option<Versao> {
        let mut p = t.split('.').map(|n| n.bytes().all(|b| b.is_ascii_digit()).then(|| n.parse().ok())?);
        let v = Versao(p.next()??, p.next()??, p.next()??);
        p.next().is_none().then_some(v)
    }
    /// A deste programa.
    pub fn atual() -> Versao {
        Versao::ler(env!("CARGO_PKG_VERSION")).unwrap_or(Versao(0, 0, 0))
    }
    fn instalador(self) -> String {
        format!("winshell-setup-{self}.exe")
    }
    /// A página que conta o que mudou.
    pub fn pagina(self) -> String {
        format!("https://{SITIO}{CASA}/tag/v{self}")
    }
}
impl fmt::Display for Versao {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

// O que você escolheu ---------------------------------------------------------------------------------------------------------
fn preferencias() -> Option<Preferencias> {
    Preferencias::abrir("Atualizacao")
}
fn agora() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn versao_guardada(nome: &str) -> Option<Versao> {
    Versao::ler(&preferencias()?.texto(nome)?)
}
/// Olhar sozinho, uma vez por dia.
pub fn avisa() -> bool {
    preferencias().is_none_or(|p| p.numero("Avisar") != Some(0))
}
pub fn por_avisa(sim: bool) {
    if let Some(p) = preferencias() {
        p.gravar_numero("Avisar", sim as u32);
    }
    avisar();
}
/// Esta não aparece mais na barra; a próxima, sim.
pub fn pular(v: Versao) {
    if let Some(p) = preferencias() {
        p.gravar_texto("Pulada", &v.to_string());
    }
    avisar();
}
/// O que a barra mostra: a última que se viu, se for mais nova que esta e você não a pulou.
fn oferta(avisa: bool, vista: Option<Versao>, pulada: Option<Versao>, atual: Versao) -> Option<Versao> {
    vista.filter(|v| avisa && *v > atual && Some(*v) != pulada)
}
pub fn oferecida() -> Option<Versao> {
    oferta(avisa(), versao_guardada("Vista"), versao_guardada("Pulada"), Versao::atual())
}
/// Um relógio que andou para trás não pode calar o aviso para sempre.
fn vencida(ultima: Option<u64>, agora: u64) -> bool {
    ultima.is_none_or(|u| agora < u || agora - u >= INTERVALO)
}
/// Já faz um dia e você deixou?
pub fn na_hora() -> bool {
    avisa() && vencida(preferencias().and_then(|p| p.texto("Quando")?.parse().ok()), agora())
}
/// A mensagem que avisa a barra de que a escolha ou a versão vista mudou.
pub fn aviso() -> u32 {
    thread_local!(static M: u32 = unsafe { RegisterWindowMessageW(w!("winshell.atualizacao")) });
    M.with(|m| *m)
}
fn avisar() {
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), aviso(), WPARAM(0), LPARAM(0));
    }
}
/// Abre a janela que pergunta. Ela é do instalador, que fica junto dos outros programas.
pub fn abrir_janela() -> bool {
    let Some(p) = std::env::current_exe().ok().map(|e| e.with_file_name(INSTALADOR)).filter(|p| p.is_file()) else { return false };
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    std::process::Command::new(p).arg("--update").spawn().is_ok()
}

// A rede ------------------------------------------------------------------------------------------------------------------------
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
struct Resposta {
    codigo: u32,
    /// Para onde ele manda ir.
    destino: String,
    corpo: Vec<u8>,
}
fn numero(h: &Punho, qual: u32) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { WinHttpQueryHeaders(h.0, qual | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut v as *mut _ as _), &mut n, std::ptr::null_mut()) }.ok().map(|_| v)
}
/// Um GET por HTTPS. `segue`: vai para onde a resposta mandar, sem nunca sair do HTTPS. `conta` recebe de 0 a 1.
fn pedir(caminho: &str, segue: bool, maximo: usize, conta: &dyn Fn(f32)) -> Option<Resposta> {
    unsafe {
        let s = Punho::novo(WinHttpOpen(w!("winshell"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 20_000).ok()?;
        let c = Punho::novo(WinHttpConnect(s.0, &HSTRING::from(SITIO), 443, 0))?;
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
fn do_endereco(t: &str) -> Option<Versao> {
    Versao::ler(t.strip_prefix("https://")?.strip_prefix(SITIO)?.strip_prefix(CASA)?.strip_prefix("/tag/v")?)
}
/// Pergunta ao GitHub e guarda o que viu. `None`: não deu para saber.
pub fn procurar() -> Option<Versao> {
    let r = pedir(&format!("{CASA}/latest"), false, 1 << 20, &|_| {})?;
    let v = do_endereco(&r.destino).filter(|_| r.codigo == 302)?;
    if let Some(p) = preferencias() {
        p.gravar_texto("Vista", &v.to_string());
        p.gravar_texto("Quando", &agora().to_string());
    }
    avisar();
    Some(v)
}

// O arquivo ---------------------------------------------------------------------------------------------------------------------
/// O arquivo ao lado diz "soma  nome".
fn soma_de(texto: &str, nome: &str) -> Option<String> {
    let mut p = texto.split_whitespace();
    let s = p.next().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    (p.next()?.trim_start_matches('*') == nome && p.next().is_none()).then(|| s.to_lowercase())
}
/// É mesmo o instalador inteiro que o GitHub montou?
fn confere(dados: &[u8], soma: &str) -> bool {
    sha256(dados).iter().map(|b| format!("{b:02x}")).collect::<String>() == soma && pacote::tem(dados)
}
fn pasta() -> PathBuf {
    PathBuf::from(arquivo::expandir(r"%LOCALAPPDATA%\winshell\atualizacao"))
}
/// Baixa, confere e só então grava. A de antes sai: fica no máximo um instalador guardado.
pub fn baixar(v: Versao, conta: &dyn Fn(f32)) -> std::result::Result<PathBuf, String> {
    let rede = || t!("Couldn't download it from GitHub. Check your connection and try again.").to_string();
    let nome = v.instalador();
    let caminho = format!("{CASA}/download/v{v}/{nome}");
    let bom = |r: Option<Resposta>| r.filter(|r| r.codigo == 200).map(|r| r.corpo).ok_or_else(rede);
    let soma = bom(pedir(&format!("{caminho}.sha256"), true, 4096, &|_| {}))?;
    let soma = soma_de(&String::from_utf8_lossy(&soma), &nome).ok_or_else(rede)?;
    let dados = bom(pedir(&caminho, true, MAXIMO, conta))?;
    if !confere(&dados, &soma) {
        return Err(t!("The file arrived damaged, so it wasn't opened. Try again.").into());
    }
    guardar(&pasta(), &nome, &dados).map_err(|e| e.to_string())
}
fn guardar(pasta: &Path, nome: &str, dados: &[u8]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(pasta)?;
    for e in std::fs::read_dir(pasta)?.flatten() {
        // Só o que é nosso; o que estiver aberto fica para a próxima vez.
        if e.file_name().to_string_lossy().starts_with("winshell-setup-") {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let p = pasta.join(nome);
    std::fs::write(&p, dados)?;
    Ok(p)
}

#[cfg(test)]
mod testes {
    use super::*;
    fn v(t: &str) -> Versao {
        Versao::ler(t).unwrap()
    }
    #[test]
    fn versoes() {
        assert!(v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.99") && v("0.5.1") == v("0.5.1"));
        assert_eq!(v("0.5.12").to_string(), "0.5.12");
        for ruim in ["", "1", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "1.2.3-beta", "+1.2.3", "1..3", " 1.2.3", "1.2.99999999999"] {
            assert_eq!(Versao::ler(ruim), None, "{ruim}");
        }
        assert_eq!(Versao::atual().to_string(), env!("CARGO_PKG_VERSION"));
    }
    #[test]
    fn so_o_nosso_endereco() {
        assert_eq!(do_endereco("https://github.com/enrell/winshell/releases/tag/v0.6.0"), Some(Versao(0, 6, 0)));
        for ruim in [
            "",
            "https://github.com/enrell/winshell/releases",
            "http://github.com/enrell/winshell/releases/tag/v0.6.0",
            "https://github.com.outro.net/enrell/winshell/releases/tag/v0.6.0",
            "https://github.com/outro/winshell/releases/tag/v0.6.0",
            "https://github.com/enrell/winshell/releases/tag/v0.6.0/../x",
        ] {
            assert_eq!(do_endereco(ruim), None, "{ruim}");
        }
    }
    #[test]
    fn quando_oferecer() {
        let (velha, nova) = (v("0.5.1"), v("0.6.0"));
        assert_eq!(oferta(true, Some(nova), None, velha), Some(nova));
        assert_eq!(oferta(true, Some(nova), Some(velha), velha), Some(nova));
        assert_eq!(oferta(false, Some(nova), None, velha), None);
        assert_eq!(oferta(true, Some(nova), Some(nova), velha), None);
        // Já instalada, ou uma mais antiga.
        assert_eq!((oferta(true, Some(nova), None, nova), oferta(true, Some(velha), None, nova), oferta(true, None, None, velha)), (None, None, None));
    }
    #[test]
    fn uma_vez_por_dia() {
        let t = 1_800_000_000;
        assert!(vencida(None, t) && vencida(Some(t - INTERVALO), t) && vencida(Some(t + 60), t));
        assert!(!vencida(Some(t), t) && !vencida(Some(t - INTERVALO + 1), t));
    }
    #[test]
    fn a_soma() {
        let s = "5971FB05677599e4cd0d6b98e9c9c1957c561e76f9b4c5b608e4c5917e9d0e31";
        assert_eq!(soma_de(&format!("{s}  a.exe\n"), "a.exe"), Some(s.to_lowercase()));
        assert_eq!(soma_de(&format!("{s} *a.exe\r\n"), "a.exe"), Some(s.to_lowercase()));
        for ruim in [String::new(), s.into(), format!("{s}  b.exe"), format!("{}  a.exe", &s[1..]), format!("{s}  a.exe mais"), "Not Found".into()] {
            assert_eq!(soma_de(&ruim, "a.exe"), None, "{ruim}");
        }
    }
    #[test]
    fn so_o_instalador_inteiro() {
        let p = pacote::juntar(b"MZ de mentira", &[pacote::Item { nome: "winshell.exe".into(), dados: vec![7; 5000] }]).unwrap();
        let soma = |d: &[u8]| sha256(d).iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert!(confere(&p, &soma(&p)));
        // Trocado, cortado, ou a soma certa de algo que não é um instalador.
        let mut outro = p.clone();
        outro[3] ^= 1;
        assert!(!confere(&outro, &soma(&p)) && !confere(&p[..p.len() - 1], &soma(&p)) && !confere(b"pagina", &soma(b"pagina")));
    }
    #[test]
    fn guarda_um_so() {
        let d = std::env::temp_dir().join(format!("winshell-atualizacao-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        guardar(&d, "winshell-setup-0.1.0.exe", b"a").unwrap();
        std::fs::write(d.join("meu.txt"), "x").unwrap();
        let p = guardar(&d, "winshell-setup-0.2.0.exe", b"b").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"b");
        assert!(!d.join("winshell-setup-0.1.0.exe").exists() && d.join("meu.txt").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    /// A rede de verdade: `cargo test --lib atualizacao -- --ignored`. Grava só nas preferências de teste.
    #[test]
    #[ignore = "usa a internet"]
    fn do_github() {
        let v = procurar().expect("sem resposta do GitHub");
        assert_eq!(versao_guardada("Vista"), Some(v));
        assert!(!na_hora());
        let ultimo = std::cell::Cell::new(0.0);
        let p = baixar(v, &|q| ultimo.set(q)).unwrap();
        assert_eq!(ultimo.get(), 1.0);
        assert!(pacote::separar(&std::fs::read(&p).unwrap()).is_some());
        std::fs::remove_file(p).unwrap();
        assert!(baixar(Versao(0, 0, 0), &|_| {}).is_err());
    }
}
