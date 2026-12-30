//! O que a faixa mostra. Só lógica: quem fala com o microfone, o motor e o Windows é `central`.
use std::time::Instant;

/// Menos que isto foi um toque nas teclas, não um ditado.
pub const TOQUE: f64 = 0.35;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Fase {
    #[default]
    Parado,
    Ouvindo,
    /// As teclas subiram e o texto final está a caminho.
    Escrevendo,
    /// Algo que você precisa saber; some sozinho.
    Recado(String),
}
pub struct Estado {
    pub fase: Fase,
    /// O que ouviu até agora.
    pub texto: String,
    /// A língua que ouviu, para mostrar quando ela é descoberta sozinha.
    pub lingua: Option<String>,
    /// De 0 a 1: o quanto o microfone está ouvindo.
    pub nivel: f32,
    pub desde: f64,
    pub agora: f64,
    pub fechando: bool,
    pub nasceu: Instant,
}
impl Default for Estado {
    fn default() -> Self {
        Estado { fase: Fase::Parado, texto: String::new(), lingua: None, nivel: 0.0, desde: 0.0, agora: 0.0, fechando: false, nasceu: Instant::now() }
    }
}
impl Estado {
    pub fn passou(&self) -> f64 {
        self.nasceu.elapsed().as_secs_f64()
    }
    pub fn aberto(&self) -> bool {
        self.fase != Fase::Parado
    }
    fn entrar(&mut self, f: Fase) {
        (self.fase, self.desde, self.fechando, self.nivel) = (f, self.agora, false, 0.0);
    }
    pub fn comecar(&mut self) {
        self.entrar(Fase::Ouvindo);
        self.texto.clear();
        self.lingua = None;
    }
    /// `false`: foi só um toque.
    pub fn terminar(&mut self) -> bool {
        let ok = self.agora - self.desde >= TOQUE;
        if ok {
            self.entrar(Fase::Escrevendo);
        }
        ok
    }
    pub fn recado(&mut self, t: impl Into<String>) {
        self.entrar(Fase::Recado(t.into()));
        self.texto.clear();
    }
    /// Começa a sumir; `soltar` acaba.
    pub fn fechar(&mut self) {
        self.fechando = self.aberto();
    }
    pub fn soltar(&mut self) {
        (self.fase, self.fechando) = (Fase::Parado, false);
    }
    /// A prévia atrasada de um ditado que já acabou não interessa.
    pub fn ouvir(&mut self, lingua: Option<String>, texto: String) {
        if self.fase == Fase::Ouvindo && !texto.is_empty() {
            (self.lingua, self.texto) = (lingua, texto);
        }
    }
    /// Quanto tempo um recado fica: o de ler.
    pub fn prazo(&self) -> f64 {
        match &self.fase {
            Fase::Recado(t) => (1.2 + t.chars().count() as f64 * 0.045).clamp(1.6, 7.0),
            _ => 0.0,
        }
    }
}
/// O volume de um pedaço de som, de 0 a 1, na escala do ouvido: -60 dB é nada, -12 dB é cheio.
pub fn volume(v: &[f32]) -> f32 {
    let m = v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32;
    ((10.0 * m.max(1e-9).log10() + 60.0) / 48.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn um_toque_nao_e_um_ditado() {
        let mut e = Estado::default();
        e.comecar();
        e.agora += 0.1;
        assert!(!e.terminar() && e.fase == Fase::Ouvindo);
        e.agora += 1.0;
        assert!(e.terminar() && e.fase == Fase::Escrevendo);
    }
    #[test]
    fn previa_atrasada() {
        let mut e = Estado::default();
        e.comecar();
        e.ouvir(Some("pt".into()), "Olá".into());
        // Uma prévia vazia não apaga o que já se leu.
        e.ouvir(Some("pt".into()), String::new());
        assert_eq!(e.texto, "Olá");
        e.agora = 9.0;
        e.terminar();
        e.ouvir(Some("en".into()), "Hello".into());
        assert_eq!((e.texto.as_str(), e.lingua.as_deref()), ("Olá", Some("pt")));
        e.comecar();
        assert!(e.texto.is_empty() && e.lingua.is_none());
    }
    #[test]
    fn volumes() {
        assert_eq!(volume(&[]), 0.0);
        assert_eq!(volume(&[0.0; 160]), 0.0);
        assert_eq!(volume(&[0.5; 160]), 1.0);
        let meio = volume(&[0.01; 160]);
        assert!(meio > 0.3 && meio < 0.6, "{meio}");
    }
}
