//! O que o player lembra entre uma vez e outra, em `HKCU\Software\winshell\Player`. Sem `unsafe`.
use winshell::tela::Preferencias;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repetir {
    #[default]
    Nao,
    Tudo,
    Um,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    /// De 0 a 1, como o ouvido sente.
    pub volume: f32,
    pub mudo: bool,
    pub legendas: bool,
    /// 0 pequena, 1 média, 2 grande.
    pub tamanho: u8,
    /// Vídeos também passam sozinhos para o próximo. Músicas sempre passam.
    pub seguir: bool,
    pub repetir: Repetir,
}
impl Prefs {
    pub fn ler() -> Prefs {
        let k = Preferencias::abrir("Player");
        let n = |c: &str, d: u32| k.as_ref().and_then(|k| k.numero(c)).unwrap_or(d);
        Prefs {
            volume: n("Volume", 100).min(100) as f32 / 100.0,
            mudo: n("Mudo", 0) == 1,
            legendas: n("Legendas", 1) == 1,
            tamanho: n("Tamanho", 1).min(2) as u8,
            seguir: n("Seguir", 0) == 1,
            repetir: match n("Repetir", 0) {
                1 => Repetir::Tudo,
                2 => Repetir::Um,
                _ => Repetir::Nao,
            },
        }
    }
    pub fn gravar(&self) {
        let Some(k) = Preferencias::abrir("Player") else { return };
        for (n, v) in [
            ("Volume", (self.volume * 100.0).round() as u32),
            ("Mudo", self.mudo as u32),
            ("Legendas", self.legendas as u32),
            ("Tamanho", self.tamanho as u32),
            ("Seguir", self.seguir as u32),
            ("Repetir", self.repetir as u32),
        ] {
            k.gravar_numero(n, v);
        }
    }
    /// O que o tocador recebe: a metade do controle soa como metade.
    pub fn ganho(&self) -> f32 {
        self.volume * self.volume
    }
}
