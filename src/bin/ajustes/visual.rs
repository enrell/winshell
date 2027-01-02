//! Tema dos aplicativos do Windows e papel de parede. A aparência do winshell fica em `ui::Aparencia`.
//! `unsafe` aqui: o objeto de papel de parede do Windows e o aviso para as outras janelas.
use crate::{
    escrita::{explicar, permitido, Cofre, Raiz, Registro},
    nucleo::{servir, Acao, Canal, Novidade, Servico},
};
use std::sync::mpsc::Receiver;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::REG_DWORD},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

type Res<T> = std::result::Result<T, String>;
const TEMA: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
/// Na ordem do Windows: 0 centralizar, 1 lado a lado, 2 esticar, 3 caber, 4 preencher, 5 estender.
pub const ENCAIXES: [&str; 6] = [marca!("Center|fit"), marca!("Tile"), marca!("Stretch"), marca!("Fit|whole"), marca!("Fill"), marca!("Span the monitors")];
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Papel {
    /// Vazio: só uma cor.
    pub caminho: String,
    pub ajuste: usize,
    /// Cada monitor tem uma imagem.
    pub varios: bool,
    /// O Windows troca a imagem de tempos em tempos.
    pub rodizio: bool,
    /// 0xRRGGBB atrás da imagem.
    pub cor: u32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub claro: bool,
    pub papel: Papel,
    pub lido: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
    Claro(bool),
    Papel(String),
    Encaixe(usize),
}
pub trait Parede {
    fn ler(&mut self) -> Papel;
    fn por(&mut self, caminho: &str) -> Res<()>;
    fn encaixar(&mut self, a: usize) -> Res<()>;
}

pub struct Real;
fn mesa() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}
unsafe fn copiar(p: Result<PWSTR>) -> String {
    let Ok(p) = p else { return String::new() };
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    s
}
impl Parede for Real {
    fn ler(&mut self) -> Papel {
        let Ok(m) = mesa() else { return Papel::default() };
        unsafe {
            let mut v: Vec<String> = (0..m.GetMonitorDevicePathCount().unwrap_or(0).min(16))
                .filter_map(|i| {
                    let id = copiar(m.GetMonitorDevicePathAt(i));
                    (!id.is_empty() && m.GetMonitorRECT(&HSTRING::from(&id)).is_ok()).then(|| copiar(m.GetWallpaper(&HSTRING::from(&id))))
                })
                .collect();
            let varios = v.windows(2).any(|p| p[0] != p[1]);
            let c = m.GetBackgroundColor().map(|c| c.0).unwrap_or(0);
            let rodizio = m.GetStatus().is_ok_and(|s| s.0 & (DSS_ENABLED.0 | DSS_SLIDESHOW.0) == DSS_ENABLED.0 | DSS_SLIDESHOW.0);
            Papel {
                caminho: if v.is_empty() { String::new() } else { v.swap_remove(0) },
                ajuste: m.GetPosition().map(|p| p.0 as usize).unwrap_or(4).min(5),
                varios,
                rodizio,
                cor: (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff,
            }
        }
    }
    fn por(&mut self, c: &str) -> Res<()> {
        permitido()?;
        // Voltar a não ter imagem é outro pedido: o objeto do Windows só aceita arquivos.
        if c.is_empty() {
            let tirar = || unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(w!("").0 as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) };
            return tirar().map_err(|e| explicar(t!("Couldn't change the wallpaper"), &e));
        }
        mesa().and_then(|m| unsafe { m.SetWallpaper(None, &HSTRING::from(c)) }).map_err(|e| explicar(t!("Couldn't change the wallpaper"), &e))
    }
    fn encaixar(&mut self, a: usize) -> Res<()> {
        permitido()?;
        mesa().and_then(|m| unsafe { m.SetPosition(DESKTOP_WALLPAPER_POSITION(a.min(5) as i32)) }).map_err(|e| explicar(t!("Couldn't change the fit"), &e))
    }
}
/// Avisa as janelas abertas, como a tela de cores do Windows. Uma janela travada não segura as outras.
fn avisar_tema() {
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}

pub struct Visual<C: Cofre, P: Parede> {
    pub cofre: C,
    pub parede: P,
    pub avisar: fn(),
}
impl<C: Cofre, P: Parede> Visual<C, P> {
    fn claro(&self) -> bool {
        self.cofre.ler(Raiz::Conta, TEMA, "AppsUseLightTheme").and_then(|d| Some(u32::from_le_bytes(d.try_into().ok()?))) != Some(0)
    }
}
impl<C: Cofre, P: Parede> Servico for Visual<C, P> {
    type Pedido = Pedido;
    fn atender(&mut self, p: Pedido) -> Res<Option<(String, Option<Acao>)>> {
        let volta = |p| Some(Acao::Visual(p));
        match p {
            Pedido::Reler => Ok(None),
            Pedido::Claro(c) => {
                self.cofre.gravar(Raiz::Conta, TEMA, "AppsUseLightTheme", REG_DWORD, &(c as u32).to_le_bytes())?;
                (self.avisar)();
                if self.claro() != c {
                    return Err(t!("Windows didn't save the theme.").into());
                }
                Ok(None)
            }
            Pedido::Papel(c) => {
                let antes = self.parede.ler();
                self.parede.por(&c)?;
                Ok(Some((
                    t!("Wallpaper changed").into(),
                    if antes.rodizio || antes.varios || antes.caminho == c { None } else { volta(Pedido::Papel(antes.caminho)) },
                )))
            }
            Pedido::Encaixe(a) => {
                self.parede.encaixar(a)?;
                Ok(None)
            }
        }
    }
    fn estado(&mut self) -> Option<Novidade> {
        Some(Novidade::Visual(Estado { claro: self.claro(), papel: self.parede.ler(), lido: true }))
    }
}
pub fn iniciar(canal: &Canal, rx: Receiver<Pedido>) {
    canal.rodar(move |c| servir(&mut Visual { cofre: Registro, parede: Real, avisar: avisar_tema }, &rx, c));
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::escrita::testes::Mapa;
    #[derive(Default)]
    struct Falsa(Papel, bool);
    impl Parede for Falsa {
        fn ler(&mut self) -> Papel {
            self.0.clone()
        }
        fn por(&mut self, c: &str) -> Res<()> {
            if self.1 {
                return Err("não".into());
            }
            self.0.caminho = c.into();
            self.0.rodizio = false;
            Ok(())
        }
        fn encaixar(&mut self, a: usize) -> Res<()> {
            self.0.ajuste = a;
            Ok(())
        }
    }
    #[test]
    fn tema_e_papel_com_volta() {
        let mut v = Visual { cofre: Mapa::default(), parede: Falsa(Papel { caminho: "a.jpg".into(), ..Default::default() }, false), avisar: || {} };
        assert!(v.claro(), "sem valor gravado o Windows usa o claro");
        v.atender(Pedido::Claro(false)).unwrap();
        assert!(!v.claro());
        let (_, d) = v.atender(Pedido::Papel("b.jpg".into())).unwrap().unwrap();
        assert_eq!(v.parede.0.caminho, "b.jpg");
        assert_eq!(d, Some(Acao::Visual(Pedido::Papel("a.jpg".into()))));
        v.parede.0.rodizio = true;
        assert_eq!(v.atender(Pedido::Papel("c.jpg".into())).unwrap().unwrap().1, None, "o rodízio não volta sozinho");
        v.parede.1 = true;
        assert!(v.atender(Pedido::Papel("d.jpg".into())).is_err());
        assert_eq!(v.parede.0.caminho, "c.jpg");
        v.cofre.recusa = true;
        assert!(v.atender(Pedido::Claro(true)).is_err());
        assert!(!v.claro());
    }
}
