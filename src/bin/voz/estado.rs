//! O que a faixa mostra. Só lógica: quem fala com o microfone, o motor e o Windows é `central`.
use std::time::Instant;

/// Menos que isto foi um toque nas teclas, não um ditado.
pub const TOQUE: f64 = 0.35;
/// Ninguém segura as teclas tanto tempo: a barra perdeu a subida delas.
const LIMITE: f64 = 300.0;
/// Sem segurar nada dá para falar bem mais. O som fica na memória até o fim: 4 MB por minuto.
const LIMITE_SOLTO: f64 = 900.0;
/// Sem segurar nada, um minuto sem nenhuma palavra nova: você esqueceu o microfone aberto.
const CALADO: f64 = 60.0;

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
    /// O microfone já abriu. Antes disso, o que você diz se perde.
    pub ouve: bool,
    /// De 0 a 1: o quanto ele está ouvindo.
    pub nivel: f32,
    /// Começou com um toque: nada está sendo segurado, e estas são as teclas que acabam.
    pub solto: Option<String>,
    /// Quando ouviu a última palavra nova.
    pub mudou: f64,
    pub desde: f64,
    pub agora: f64,
    pub fechando: bool,
    pub nasceu: Instant,
}
impl Default for Estado {
    fn default() -> Self {
        Estado { fase: Fase::Parado, texto: String::new(), lingua: None, ouve: false, nivel: 0.0, solto: None, mudou: 0.0, desde: 0.0, agora: 0.0, fechando: false, nasceu: Instant::now() }
    }
}
impl Estado {
    pub fn passou(&self) -> f64 {
        self.nasceu.elapsed().as_secs_f64()
    }
    pub fn aberto(&self) -> bool {
        self.fase != Fase::Parado
    }
    /// A fase para quem decide o que fazer: a faixa que está sumindo ainda mostra a dela, mas já acabou.
    pub fn vale(&self) -> Fase {
        if self.fechando {
            Fase::Parado
        } else {
            self.fase.clone()
        }
    }
    fn entrar(&mut self, f: Fase) {
        (self.fase, self.desde, self.fechando, self.nivel) = (f, self.agora, false, 0.0);
    }
    pub fn comecar(&mut self, solto: Option<String>) {
        self.entrar(Fase::Ouvindo);
        (self.solto, self.mudou, self.ouve) = (solto, self.agora, false);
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
    /// O microfone sumiu: o que já se ouviu vai virar texto.
    pub fn cortar(&mut self) {
        self.entrar(Fase::Escrevendo);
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
            if texto != self.texto {
                self.mudou = self.agora;
            }
            (self.lingua, self.texto) = (lingua, texto);
        }
    }
    /// O microfone está aberto sem ninguém segurando nada.
    pub fn maos_livres(&self) -> bool {
        self.vale() == Fase::Ouvindo && self.solto.is_some()
    }
    /// Passou da conta: as teclas ficaram presas, ou você esqueceu o microfone aberto.
    pub fn esquecido(&self) -> bool {
        let desde = self.agora - self.desde;
        match self.solto {
            Some(_) => self.agora - self.mudou > CALADO || desde > LIMITE_SOLTO,
            None => desde > LIMITE,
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
/// Abrir o modelo e, na primeira vez, compilar o programa da placa de vídeo.
const ABRIR: u32 = 60_000;
/// Em milissegundos, quanto esperar por uma resposta antes de dar o motor por travado. `segundos`: o som ainda sem texto. `de_novo`: é a
/// segunda tentativa, só com o processador e com o som inteiro pela frente.
pub fn prazo(aberto: bool, segundos: f64, de_novo: bool) -> u32 {
    if !aberto {
        return ABRIR;
    }
    let ms = 15_000.0 + segundos * 250.0;
    (if de_novo { ms * 2.0 } else { ms }) as u32
}
/// O que fazer com um texto pronto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Destino {
    Esperar,
    Escrever,
    Copiar,
}
/// `falta`: você ainda fala, ou outro texto está a caminho. `livre`: nenhuma tecla de atalho está apertada.
pub fn destino(falta: bool, livre: bool, tem_onde: bool, tentativas: u32) -> Destino {
    match (livre, tem_onde) {
        (true, true) => Destino::Escrever,
        // O aviso tomaria o lugar da faixa que ouve, e uma cópia levaria a outra embora: espera tudo acabar.
        _ if falta => Destino::Esperar,
        (false, _) if tentativas > 0 => Destino::Esperar,
        _ => Destino::Copiar,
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
    fn microfone_esquecido() {
        let mut e = Estado::default();
        e.comecar(Some("Alt direito".into()));
        assert!(e.maos_livres());
        // Quem continua falando não é interrompido.
        for i in 0..10 {
            e.agora += 50.0;
            assert!(!e.esquecido(), "{i}");
            e.ouvir(None, format!("palavra {i}"));
        }
        // A mesma prévia de novo não é uma palavra nova.
        e.agora += 40.0;
        e.ouvir(None, "palavra 9".into());
        e.agora += 21.0;
        assert!(e.esquecido());
        // Jogado fora: enquanto a faixa some, um toque já é o começo de outro.
        e.fechar();
        assert!(e.aberto() && !e.maos_livres() && e.vale() == Fase::Parado);
        e.comecar(Some(String::new()));
        assert!(e.maos_livres());
        e.agora += 1.0;
        e.terminar();
        assert!(!e.maos_livres());
        // Segurando, o silêncio não conta.
        e.comecar(None);
        e.agora += 120.0;
        assert!(!e.esquecido() && !e.maos_livres());
        e.agora += 200.0;
        assert!(e.esquecido());
    }
    #[test]
    fn um_toque_nao_e_um_ditado() {
        let mut e = Estado::default();
        e.comecar(None);
        e.agora += 0.1;
        assert!(!e.terminar() && e.fase == Fase::Ouvindo);
        e.agora += 1.0;
        assert!(e.terminar() && e.fase == Fase::Escrevendo);
    }
    #[test]
    fn previa_atrasada() {
        let mut e = Estado::default();
        e.comecar(None);
        e.ouvir(Some("pt".into()), "Olá".into());
        // Uma prévia vazia não apaga o que já se leu.
        e.ouvir(Some("pt".into()), String::new());
        assert_eq!(e.texto, "Olá");
        e.agora = 9.0;
        e.terminar();
        e.ouvir(Some("en".into()), "Hello".into());
        assert_eq!((e.texto.as_str(), e.lingua.as_deref()), ("Olá", Some("pt")));
        e.comecar(None);
        assert!(e.texto.is_empty() && e.lingua.is_none());
    }
    #[test]
    fn prazos() {
        // Enquanto ele abre, o tamanho da fala não importa.
        assert_eq!((prazo(false, 0.0, false), prazo(false, 900.0, true)), (ABRIR, ABRIR));
        // O que sempre valeu para uma frase; um texto longo ganha mais.
        assert!((15_000..18_000).contains(&prazo(true, 10.0, false)));
        assert_eq!(prazo(true, 60.0, false), 30_000);
        // Um PC que só consegue o dobro da velocidade da fala dá conta do limite de quinze minutos na segunda tentativa.
        assert!(prazo(true, 900.0, true) >= 450_000);
    }
    #[test]
    fn onde_o_texto_vai_parar() {
        use Destino::*;
        for falta in [false, true] {
            for n in [0, 1, 500] {
                assert_eq!(destino(falta, true, true, n), Escrever);
            }
        }
        // Enquanto falta algo nada desiste, por mais que demore.
        for (livre, onde) in [(false, false), (false, true), (true, false)] {
            assert_eq!(destino(true, livre, onde, 0), Esperar, "{livre} {onde}");
        }
        // Depois, uma tecla presa tem um limite; e sem onde escrever não há o que esperar.
        assert_eq!((destino(false, false, true, 1), destino(false, false, true, 0)), (Esperar, Copiar));
        assert_eq!(destino(false, true, false, 500), Copiar);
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
