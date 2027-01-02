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
        Prefs::de(Preferencias::abrir("Player"))
    }
    /// Sem nada guardado, as de fábrica.
    pub fn de(k: Option<Preferencias>) -> Prefs {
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
        if let Some(k) = Preferencias::abrir("Player") {
            self.gravar_em(&k);
        }
    }
    fn gravar_em(&self, k: &Preferencias) {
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

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn valores_absurdos_e_o_que_volta_do_registro() {
        winshell::tela::preferencias_de_teste();
        // Outro nome: os testes do player inteiro rodam ao mesmo tempo.
        let k = Preferencias::abrir("PlayerPrefs").unwrap();
        let ler = || Prefs::de(Preferencias::abrir("PlayerPrefs"));
        for n in ["Volume", "Mudo", "Legendas", "Tamanho", "Seguir", "Repetir"] {
            k.gravar_numero(n, u32::MAX);
        }
        assert_eq!(ler(), Prefs { volume: 1.0, mudo: false, legendas: false, tamanho: 2, seguir: false, repetir: Repetir::Nao });
        // De outro tipo ou de outro tamanho: como se não houvesse.
        k.gravar_texto("Volume", "alto");
        k.gravar("Tamanho", windows::Win32::System::Registry::REG_BINARY, &[1, 2]);
        assert_eq!((ler().volume, ler().tamanho), (1.0, 1));
        for repetir in [Repetir::Nao, Repetir::Tudo, Repetir::Um] {
            let p = Prefs { volume: 0.35, mudo: true, legendas: true, tamanho: 0, seguir: true, repetir };
            p.gravar_em(&k);
            assert_eq!(ler(), p);
        }
        let p = |volume| Prefs { volume, ..ler() }.ganho();
        assert_eq!((p(0.0), p(0.5), p(1.0)), (0.0, 0.25, 1.0));
    }
}
