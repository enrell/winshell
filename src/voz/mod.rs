//! Digitar falando: as escolhas, os modelos e os recados. Quem ouve e escreve é o `winshell-voz`; quem escuta as teclas é a barra. A fala
//! é reconhecida neste PC: nada do que você diz é gravado em disco nem sai dele.
//! `unsafe` aqui: uma consulta ao Windows sobre o nome de cada língua.
pub mod pacotes;
pub mod recado;

use crate::tela::Preferencias;
use pacotes::Pacote;
use std::path::PathBuf;
use windows::{core::HSTRING, Win32::Globalization::*};

/// Quem faz as contas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Onde {
    /// A placa integrada da Intel, se houver uma que sirva; senão, o processador.
    #[default]
    Automatico,
    Placa,
    Processador,
}
/// Minutos até soltar a memória depois do último ditado. 0: nunca.
pub const ESPERAS: [u32; 3] = [1, 10, 0];

/// As escolhas, em `HKCU\Software\winshell\Voz`.
#[derive(Clone, Debug, PartialEq)]
pub struct Voz {
    pub ligado: bool,
    /// O pacote escolhido à mão. `None`: o do idioma do Windows.
    pub pacote: Option<String>,
    /// A língua fixa. `None`: descobre sozinho.
    pub lingua: Option<String>,
    pub onde: Onde,
    /// O aparelho de entrada. `None`: o do Windows.
    pub microfone: Option<String>,
    pub espera: u32,
}
impl Default for Voz {
    fn default() -> Self {
        Voz { ligado: false, pacote: None, lingua: None, onde: Onde::Automatico, microfone: None, espera: 10 }
    }
}
/// O que o motor contou da última vez que abriu, para os Ajustes mostrarem.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Situacao {
    /// O nome da placa em uso. `None`: o processador.
    pub placa: Option<String>,
    /// O driver dela.
    pub driver: Option<String>,
    /// A placa parou de responder: o driver em que isso aconteceu. Ela só volta com um driver novo ou quando você a escolher.
    pub falhou: Option<String>,
}
fn preferencias() -> Option<Preferencias> {
    Preferencias::abrir("Voz")
}
impl Voz {
    pub fn ler() -> Voz {
        let mut v = Voz::default();
        let Some(p) = preferencias() else { return v };
        let texto = |n: &str| p.texto(n).filter(|t| !t.is_empty());
        v.ligado = p.numero("Ligado") == Some(1);
        v.pacote = texto("Pacote").filter(|n| pacotes::achar(n).is_some());
        v.lingua = texto("Lingua");
        v.onde = match p.numero("Onde") {
            Some(1) => Onde::Placa,
            Some(2) => Onde::Processador,
            _ => Onde::Automatico,
        };
        v.microfone = texto("Microfone");
        v.espera = p.numero("Espera").filter(|n| ESPERAS.contains(n)).unwrap_or(v.espera);
        v
    }
    pub fn gravar(&self) {
        let Some(p) = preferencias() else { return };
        let texto = |n: &str, v: &Option<String>| match v {
            Some(t) => p.gravar_texto(n, t),
            None => p.apagar(n),
        };
        p.gravar_numero("Ligado", self.ligado as u32);
        texto("Pacote", &self.pacote);
        texto("Lingua", &self.lingua);
        p.gravar_numero("Onde", self.onde as u32);
        texto("Microfone", &self.microfone);
        p.gravar_numero("Espera", self.espera);
    }
    /// O pacote em uso e a língua do seu Windows nele (ou a primeira, se ele não a tiver).
    pub fn pacote(&self) -> (&'static Pacote, &'static str) {
        let (p, l) = pacotes::do_windows();
        match self.pacote.as_deref().and_then(pacotes::achar) {
            Some(x) => (x, x.linguas.iter().copied().find(|y| *y == l).unwrap_or(x.linguas[0])),
            None => (p, l),
        }
    }
    /// Entre quais línguas escolher; uma só, se você fixou. A primeira é a que vale na dúvida.
    pub fn linguas(&self) -> Vec<&'static str> {
        let (p, l) = self.pacote();
        match self.lingua.as_deref().and_then(|x| p.linguas.iter().copied().find(|y| *y == x)) {
            Some(x) => vec![x],
            None => p.automaticas(l),
        }
    }
    /// Ligado e com o modelo no PC: as teclas podem ser nossas.
    pub fn pronto(&self) -> bool {
        self.ligado && self.pacote().0.pronto(&pasta())
    }
}
impl Situacao {
    pub fn ler() -> Situacao {
        let p = preferencias();
        let texto = |n: &str| p.as_ref().and_then(|p| p.texto(n)).filter(|t| !t.is_empty());
        Situacao { placa: texto("EmUso"), driver: texto("Driver"), falhou: texto("PlacaFalhou") }
    }
    pub fn gravar(&self) {
        let Some(p) = preferencias() else { return };
        for (n, v) in [("EmUso", &self.placa), ("Driver", &self.driver), ("PlacaFalhou", &self.falhou)] {
            match v {
                Some(t) => p.gravar_texto(n, t),
                None => p.apagar(n),
            }
        }
    }
}
impl Situacao {
    /// A placa deixou de responder com o driver de agora: o automático não a usa mais.
    pub fn marcar_falha() {
        let s = Situacao::ler();
        Situacao { placa: None, falhou: s.driver.clone().or(s.falhou), driver: s.driver }.gravar();
    }
}
/// Onde os modelos ficam. Dá para baixar de novo: por isso não vão junto com os seus arquivos.
pub fn pasta() -> PathBuf {
    // As compilações de teste usam os mesmos modelos: são só leitura.
    PathBuf::from(crate::arquivo::expandir(r"%LOCALAPPDATA%\winshell\voz"))
}
/// Quanto a pasta ocupa, e tirá-la.
pub fn ocupa() -> u64 {
    std::fs::read_dir(pasta()).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}
pub fn apagar() -> std::io::Result<()> {
    match std::fs::remove_dir_all(pasta()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
/// O nome da língua nela mesma, como "Português": quem procura a sua não sabe ler o das outras.
pub fn nome_da_lingua(l: &str) -> String {
    let etiqueta = match l {
        // Os que o Windows não sabe dizer, ou diz do mesmo jeito para dois.
        "yue" => return "粵語".into(),
        "ku-Kurmanji" => return "Kurdî (Kurmancî)".into(),
        "ku-Sorani" => return "کوردیی ناوەندی".into(),
        "ar-Levantine" => return "العربية (الشامية)".into(),
        "ar-Gulf" => return "العربية (الخليجية)".into(),
        "uz-Latin-Russian" => return "O‘zbek + русский".into(),
        "hi-Deva" => return "हिन्दी (देवनागरी)".into(),
        "mr-Deva" => return "मराठी (देवनागरी)".into(),
        "ja-Hira" => return "日本語 (ひらがな)".into(),
        "ja-Kana" => return "日本語 (カタカナ)".into(),
        "sr_latn" => "sr-Latn",
        "no-Bokmål" => "nb",
        "no-Nynorsk" => "nn",
        _ => l,
    };
    // Uma variante precisa do nome inteiro, com o país ou a escrita.
    let qual = if etiqueta.contains('-') { LOCALE_SNATIVEDISPLAYNAME } else { LOCALE_SNATIVELANGUAGENAME };
    let mut b = [0u16; 128];
    let n = unsafe { GetLocaleInfoEx(&HSTRING::from(etiqueta), qual, Some(&mut b)) };
    let t = String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    let mut c = t.chars();
    match c.next() {
        // Para um nome que não conhece, o Windows devolve algo como "Unknown language (xx)".
        Some(p) if !t.starts_with("Unknown") => format!("{}{}", p.to_uppercase(), c.as_str()),
        _ => l.into(),
    }
}
/// "Português, English e Español", com a sua primeiro.
pub fn nomes(l: &[&str]) -> String {
    let v: Vec<String> = l.iter().map(|l| nome_da_lingua(l)).collect();
    match v.split_last() {
        Some((u, resto)) if !resto.is_empty() => tf!("{} and {u}", u; resto.join(", ")),
        _ => v.concat(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn linguas_da_escolha() {
        let mut v = Voz { pacote: Some("en-es-it-pt".into()), ..Default::default() };
        v.lingua = Some("it".into());
        assert_eq!(v.linguas(), ["it"]);
        // Uma língua que ficou de outro pacote não vale neste.
        v.lingua = Some("de".into());
        assert!(v.linguas().len() > 1 || v.linguas() == ["en"]);
    }
    #[test]
    fn nomes_das_linguas() {
        assert_eq!(nome_da_lingua("pt"), "Português");
        assert_eq!(nomes(&["pt", "en"]), "Português e English");
        assert_eq!(nomes(&["pt"]), "Português");
        for p in pacotes::TODOS {
            for l in p.linguas {
                // A etiqueta crua não é nome para ninguém.
                assert!(!nome_da_lingua(l).is_empty() && nome_da_lingua(l) != *l, "{l}");
            }
            // Na lista para escolher, dois iguais não ajudam.
            let mut v: Vec<_> = p.linguas.iter().map(|l| nome_da_lingua(l)).collect();
            v.sort();
            v.dedup();
            assert_eq!(v.len(), p.linguas.len(), "{}: {v:?}", p.nome);
        }
    }
    #[test]
    fn vai_e_volta() {
        crate::tela::preferencias_de_teste();
        let antes = Voz::ler();
        let v = Voz { ligado: true, pacote: Some("fr-de".into()), lingua: Some("fr".into()), onde: Onde::Placa, microfone: Some("m".into()), espera: 0 };
        v.gravar();
        assert_eq!(Voz::ler(), v);
        antes.gravar();
        assert_eq!(Voz::ler(), antes);
    }
}
