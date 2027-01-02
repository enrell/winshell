//! O motor: guarda o modelo na memória, recebe o som e devolve o texto. Roda em um processo só dele, que nasce no primeiro ditado e sai
//! sozinho depois de um tempo parado: a memória volta inteira para o Windows, e um driver de vídeo que trave não leva o resto junto.
//! Sem `unsafe`.
use crate::canal::{Pedido, Resposta};
use std::{
    io::{self, BufReader, Write},
    path::Path,
    sync::mpsc::{channel, Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};
use tinyasr::{gpu::cl, lid, Models, Transcription, Word, DEFAULT_BEAM};
use winshell::voz::{self, Onde, Situacao, Voz};

const HZ: usize = 16_000;
/// A Intel, na numeração de fabricantes de vídeo.
const INTEL: u32 = 0x8086;
/// Entre uma prévia e outra: o texto anda sem ocupar o PC à toa.
const PREVIA: Duration = Duration::from_millis(350);
/// Segundos de fala, sem contar os silêncios, em que a língua é conferida de novo.
const CONFERE: [f32; 3] = [1.5, 3.0, 6.0];

// O modelo --------------------------------------------------------------------------------------------------------------------
pub struct Motor {
    m: Models,
    lid: Option<lid::Model>,
    /// As línguas possíveis; a primeira vale na dúvida.
    linguas: Vec<&'static str>,
    pub placa: Option<String>,
}
impl Motor {
    pub fn abrir(v: &Voz, onde: Onde) -> Result<Motor, String> {
        let (pasta, (p, _)) = (voz::pasta(), v.pacote());
        if !p.pronto(&pasta) {
            return Err(t!("The voice model isn't on this PC yet. Get it in Settings, Voice typing.").into());
        }
        let ruim = |e: &str| tf!("The voice model couldn't be opened: {e}. Remove it in Settings, Voice typing, and download it again.", e);
        let vad = std::fs::read(pasta.join("silero_vad.onnx")).map_err(|e| ruim(&e.to_string()))?;
        let mut m = Models::load_file(p.caminho(&pasta), pasta.join("silero_vad.onnx")).map_err(ruim)?;
        let linguas = v.linguas();
        let mut s = Situacao::ler();
        let placa = if onde == Onde::Processador || !p.na_placa { None } else { na_placa(&mut m, &pasta, onde, &s) };
        // Com o encoder na placa sobra pouco para dividir; sem ela, quatro linhas dão quase tudo o que mais daria.
        let fios = if placa.is_some() { 1 } else { std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4) };
        m.set_threads(fios);
        let lid = if linguas.len() > 1 {
            let mut l = lid::Model::from_file(pasta.join("tinylid.bin")).map_err(ruim)?;
            l.set_vad(&vad).map_err(ruim)?;
            l.set_threads(fios.max(2));
            Some(l)
        } else {
            None
        };
        let (nome, driver) = placa.unzip();
        if s.placa != nome || driver.is_some() && s.driver != driver {
            s.placa = nome.clone();
            s.driver = driver.or(s.driver);
            s.gravar();
        }
        Ok(Motor { m, lid, linguas, placa: nome })
    }
}
/// O nome da placa e o driver dela, se ficou com o trabalho.
fn na_placa(m: &mut Models, pasta: &Path, onde: Onde, s: &Situacao) -> Option<(String, String)> {
    let placas = cl::placas();
    let p = placas.iter().find(|p| p.fabricante == INTEL)?;
    // Travou com este driver: só insiste se você pediu a placa.
    if onde == Onde::Automatico && s.falhou.as_ref() == Some(&p.driver) {
        return None;
    }
    m.usar_placa(p, Some(pasta), true).ok()?;
    Some((p.nome.clone(), p.driver.clone()))
}
// Um ditado -------------------------------------------------------------------------------------------------------------------
fn juntar(t: &mut String, l: &[Word]) {
    for w in l {
        if !t.is_empty() && !w.join {
            t.push(' ');
        }
        t.push_str(&w.text);
    }
}
/// Troca de língua? Sair da principal pede mais certeza, e ainda mais com pouca fala: uma palavra solta engana.
fn troca(atual: &str, principal: &str, nova: &str, certeza: f32, segundos: f32) -> bool {
    let pede = if nova == principal {
        0.5
    } else if segundos < 3.0 {
        0.8
    } else {
        0.6
    };
    nova != atual && certeza >= pede
}
/// Um modelo aberto e os ditados dele, como o servidor os vê. Nos testes, um de mentira.
trait Modelo {
    type Fala<'m>: Fala
    where
        Self: 'm;
    fn ditado(&self) -> Self::Fala<'_>;
    /// A placa deixou de responder: o que saiu depois disso não vale.
    fn placa_parou(&self) -> bool;
}
trait Fala {
    fn por(&mut self, som: &[f32]);
    /// O texto até agora, enquanto você ainda fala.
    fn previa(&mut self) -> String;
    fn terminar(&mut self) -> String;
    fn lingua(&self) -> &'static str;
    /// Tudo o que chegou, para recomeçar em outro lugar.
    fn devolver(&mut self) -> Vec<f32>;
}
impl Modelo for Motor {
    type Fala<'m> = Ditado<'m>;
    fn ditado(&self) -> Ditado<'_> {
        Ditado::novo(self)
    }
    fn placa_parou(&self) -> bool {
        self.m.falha_da_placa().is_some()
    }
}
pub struct Ditado<'m> {
    mo: &'m Motor,
    /// Tudo o que chegou: trocar de língua recomeça daqui.
    som: Vec<f32>,
    lingua: &'static str,
    /// Quantas das conferências de `CONFERE` já passaram, e com quanta fala foi a última.
    conferencias: usize,
    conferido: f32,
    t: Transcription<'m>,
    /// As frases já fechadas.
    prontas: String,
}
impl<'m> Ditado<'m> {
    fn novo(mo: &'m Motor) -> Ditado<'m> {
        let lingua = mo.linguas[0];
        Ditado { mo, som: vec![], lingua, conferencias: 0, conferido: 0.0, t: transcrever(mo, lingua), prontas: String::new() }
    }
    fn segundos(&self) -> f32 {
        self.som.len() as f32 / HZ as f32
    }
    /// Segundos de fala até agora. Quem demora a começar não dá pista nenhuma da língua.
    fn fala(&self) -> f32 {
        self.mo.lid.as_ref().and_then(|l| l.speech(&self.som)).map_or(0.0, |v| v.len() as f32 / HZ as f32)
    }
    fn ouvir(&mut self) -> Option<(&'static str, f32)> {
        let (l, p) = self.mo.lid.as_ref()?.detect(&self.som, &self.mo.linguas)?;
        Some((self.mo.linguas.iter().copied().find(|x| *x == l)?, p))
    }
    fn mudar(&mut self, l: &'static str) {
        self.lingua = l;
        self.t = transcrever(self.mo, l);
        self.t.push(&self.som);
        self.prontas.clear();
    }
    fn conferir(&mut self, fala: f32) {
        self.conferido = fala;
        if let Some((l, p)) = self.ouvir() {
            if troca(self.lingua, self.mo.linguas[0], l, p, fala) {
                self.mudar(l);
            }
        }
    }
    fn colher(&mut self) {
        for w in self.t.by_ref() {
            juntar(&mut self.prontas, &w);
        }
    }
}
impl Fala for Ditado<'_> {
    fn lingua(&self) -> &'static str {
        self.lingua
    }
    fn devolver(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.som)
    }
    fn por(&mut self, som: &[f32]) {
        self.som.extend_from_slice(som);
        self.t.push(som);
    }
    fn previa(&mut self) -> String {
        if self.mo.lid.is_some() && self.conferencias < CONFERE.len() {
            let fala = self.fala();
            let n = CONFERE.iter().filter(|s| fala >= **s).count();
            if n > self.conferencias {
                self.conferencias = n;
                self.conferir(fala);
            }
        }
        self.colher();
        let mut t = self.prontas.clone();
        juntar(&mut t, &self.t.previa());
        limpar(&t)
    }
    fn terminar(&mut self) -> String {
        // Com mais fala desde a última conferência a resposta pode ser outra; depois de seis segundos, não muda mais.
        if self.mo.lid.is_some() && self.conferido < CONFERE[CONFERE.len() - 1] {
            let fala = self.fala();
            if fala > self.conferido * 1.25 {
                self.conferir(fala);
            }
        }
        self.t.finish();
        self.colher();
        // Nada na língua escolhida: talvez fosse a outra, mesmo sem muita certeza.
        if self.prontas.is_empty() {
            if let Some((l, _)) = self.ouvir().filter(|x| x.0 != self.lingua) {
                self.mudar(l);
                self.t.finish();
                self.colher();
            }
        }
        limpar(&self.prontas)
    }
}
fn transcrever<'m>(mo: &'m Motor, l: &str) -> Transcription<'m> {
    // A língua saiu da lista do próprio pacote: uma que o arquivo não tenha só acontece com o arquivo errado, e aí vale a primeira dele.
    let mut t = Transcription::new(&mo.m, l, DEFAULT_BEAM).or_else(|_| Transcription::new(&mo.m, mo.m.langs()[0], DEFAULT_BEAM)).expect("o modelo tem ao menos uma língua");
    t.fim_da_pessoa = true;
    t
}
/// O modelo escreve reticências quando a frase parece cortada. Quem dita soltou a tecla porque quis.
fn limpar(t: &str) -> String {
    let t = t.trim();
    t.strip_suffix("...").or(t.strip_suffix('…')).unwrap_or(t).trim_end().to_string()
}

// O servidor ------------------------------------------------------------------------------------------------------------------
#[derive(Debug, PartialEq)]
enum Fim {
    Sair,
    /// A placa parou no meio: o som de cada ditado sem resposta, e se o último ainda está sendo falado.
    Trocar(Vec<f32>, bool),
}
fn atender<M: Modelo>(mo: &M, rx: &Receiver<Pedido>, w: &mut impl Write, espera: Option<Duration>, resto: Option<(Vec<f32>, bool)>) -> io::Result<Fim> {
    let mut d: Option<M::Fala<'_>> = None;
    let mut terminar = false;
    if let Some((som, falando)) = resto {
        let mut x = mo.ditado();
        x.por(&som);
        d = Some(x);
        terminar = !falando;
    }
    let mut proxima = Instant::now();
    loop {
        if std::mem::take(&mut terminar) {
            if let Some(mut x) = d.take() {
                let t = x.terminar();
                if mo.placa_parou() {
                    return Ok(Fim::Trocar(x.devolver(), false));
                }
                Resposta::Texto(x.lingua().into(), t).escrever(w)?;
            }
            continue;
        }
        // Falando: espera só até a próxima prévia. Parado: até a hora de sair.
        let p = match (&d, espera) {
            (Some(_), _) => rx.recv_timeout(proxima.saturating_duration_since(Instant::now())),
            (None, Some(e)) => rx.recv_timeout(e),
            (None, None) => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match p {
            Ok(Pedido::Comecar) => {
                d = Some(mo.ditado());
                proxima = Instant::now() + PREVIA;
            }
            Ok(Pedido::Audio(a)) => {
                if let Some(d) = &mut d {
                    d.por(&a);
                }
            }
            Ok(Pedido::Terminar) => terminar = true,
            Ok(Pedido::Desistir) => d = None,
            Err(RecvTimeoutError::Disconnected) => return Ok(Fim::Sair),
            Err(RecvTimeoutError::Timeout) => {
                let Some(x) = &mut d else { return Ok(Fim::Sair) };
                let t0 = Instant::now();
                let t = x.previa();
                if mo.placa_parou() {
                    return Ok(Fim::Trocar(x.devolver(), true));
                }
                if !t.is_empty() {
                    Resposta::Previa(x.lingua().into(), t).escrever(w)?;
                }
                // Num PC lento, no máximo um quinto do tempo vai para as prévias.
                proxima = Instant::now() + PREVIA.max(t0.elapsed() * 4);
            }
        }
    }
}
/// `--motor`: atende quem o abriu até ele fechar ou o tempo parado acabar. `so_processador`: a placa acabou de travar.
pub fn servir(so_processador: bool) {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut r = BufReader::new(io::stdin().lock());
        while let Ok(Some(p)) = Pedido::ler(&mut r) {
            if tx.send(p).is_err() {
                break;
            }
        }
    });
    let mut w = io::stdout().lock();
    let v = Voz::ler();
    let espera = (v.espera > 0).then(|| Duration::from_secs(v.espera as u64 * 60));
    let (mut onde, mut resto) = (if so_processador { Onde::Processador } else { v.onde }, None);
    loop {
        let mo = match Motor::abrir(&v, onde) {
            Ok(m) => m,
            Err(e) => {
                let _ = Resposta::Falhou(e).escrever(&mut w);
                return;
            }
        };
        if Resposta::Pronto.escrever(&mut w).is_err() {
            return;
        }
        match atender(&mo, &rx, &mut w, espera, resto.take()) {
            Ok(Fim::Trocar(som, falando)) => {
                Situacao::marcar_falha();
                (onde, resto) = (Onde::Processador, Some((som, falando)));
            }
            Ok(Fim::Sair) => {
                let _ = Resposta::Saindo.escrever(&mut w);
                return;
            }
            Err(_) => return,
        }
    }
}
// Um arquivo ------------------------------------------------------------------------------------------------------------------
/// `--transcrever ARQUIVO.wav`: escreve o texto na saída padrão. Só WAV comum, de 16 bits ou ponto flutuante.
pub fn arquivo(p: &Path) -> Result<String, String> {
    let som = de_wav(&std::fs::read(p).map_err(|e| e.to_string())?).ok_or(t!("Only plain WAV files, please: 16-bit or floating point."))?;
    let v = Voz::ler();
    let mo = Motor::abrir(&v, v.onde)?;
    let t0 = Instant::now();
    let mut d = Ditado::novo(&mo);
    d.por(&som);
    let t = d.terminar();
    if let Some(e) = mo.m.falha_da_placa() {
        return Err(e);
    }
    eprintln!("[{}] {:.1} s, {} ms, {}", d.lingua, d.segundos(), t0.elapsed().as_millis(), mo.placa.as_deref().unwrap_or("CPU"));
    Ok(t)
}
fn de_wav(b: &[u8]) -> Option<Vec<f32>> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let u16le = |i: usize| Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]));
    let u32le = |i: usize| Some(u32::from_le_bytes([*b.get(i)?, *b.get(i + 1)?, *b.get(i + 2)?, *b.get(i + 3)?]));
    let (mut i, mut forma) = (12, None);
    loop {
        let (nome, n) = (b.get(i..i + 4)?, u32le(i + 4)? as usize);
        let de = i + 8;
        if nome == b"fmt " {
            // Tipo, canais, taxa e bits; no formato estendido, o tipo de verdade vem no fim.
            let tipo = if u16le(de)? == 0xFFFE { u16le(de + 24)? } else { u16le(de)? };
            forma = Some((tipo, u16le(de + 2)? as usize, u32le(de + 4)?, u16le(de + 14)?));
        } else if nome == b"data" {
            let (tipo, canais, hz, bits) = forma?;
            let d = b.get(de..(de + n).min(b.len()))?;
            let v: Vec<f32> = match (tipo, bits) {
                (1, 16) => d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(),
                (3, 32) => d.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
                _ => return None,
            };
            if !(1..=8).contains(&canais) || !lid::RATES.contains(&hz) {
                return None;
            }
            let um: Vec<f32> = v.chunks_exact(canais).map(|c| c.iter().sum::<f32>() / canais as f32).collect();
            return Some(lid::resample(&um, hz, HZ as u32));
        }
        i = de.checked_add(n)?.checked_add(n & 1)?;
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::{cell::Cell, sync::mpsc::Sender};

    /// Escreve cada número que ouve. Depois de tantas contas, a placa dele para.
    struct Falso {
        contas: Cell<u32>,
        /// Na primeira prévia, estes pedidos chegam.
        depois: Cell<Vec<Pedido>>,
        tx: Cell<Option<Sender<Pedido>>>,
    }
    struct Dito<'m>(&'m Falso, Vec<f32>);
    impl Dito<'_> {
        fn texto(&self) -> String {
            self.0.contas.set(self.0.contas.get().saturating_sub(1));
            if self.0.placa_parou() { String::new() } else { self.1.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ") }
        }
    }
    impl Modelo for Falso {
        type Fala<'m> = Dito<'m>;
        fn ditado(&self) -> Dito<'_> {
            Dito(self, vec![])
        }
        fn placa_parou(&self) -> bool {
            self.contas.get() == 0
        }
    }
    impl Fala for Dito<'_> {
        fn por(&mut self, som: &[f32]) {
            self.1.extend_from_slice(som);
        }
        fn previa(&mut self) -> String {
            // Os pedidos da vez, e quem pedia se foi.
            if let Some(tx) = self.0.tx.take() {
                for p in self.0.depois.take() {
                    tx.send(p).unwrap();
                }
            }
            self.texto()
        }
        fn terminar(&mut self) -> String {
            self.texto()
        }
        fn lingua(&self) -> &'static str {
            "pt"
        }
        fn devolver(&mut self) -> Vec<f32> {
            std::mem::take(&mut self.1)
        }
    }
    fn som(n: u32) -> Pedido {
        Pedido::Audio(vec![n as f32])
    }
    /// Atende `antes`, e `depois` a partir da primeira prévia, até quem pedia ir embora. O que respondeu e como acabou.
    fn responde(contas: u32, antes: Vec<Pedido>, depois: Vec<Pedido>, resto: Option<(Vec<f32>, bool)>) -> (Vec<Resposta>, Fim, Receiver<Pedido>) {
        let (tx, rx) = channel();
        for p in antes {
            tx.send(p).unwrap();
        }
        let espera_previa = !depois.is_empty();
        let m = Falso { contas: Cell::new(contas), depois: Cell::new(depois), tx: Cell::new(espera_previa.then_some(tx)) };
        let mut saiu = vec![];
        let fim = atender(&m, &rx, &mut saiu, None, resto).unwrap();
        let (mut r, mut v) = (&saiu[..], vec![]);
        while let Some(x) = Resposta::ler(&mut r).unwrap() {
            v.push(x);
        }
        (v, fim, rx)
    }
    fn texto(t: &str) -> Resposta {
        Resposta::Texto("pt".into(), t.into())
    }
    #[test]
    fn atende_na_ordem() {
        use Pedido::*;
        // Um jogado fora não deixa nada para o seguinte; terminar sem nada aberto, e som fora de um ditado, não são nada.
        let v = vec![Terminar, som(9), Comecar, som(1), som(2), Terminar, Terminar, Comecar, som(3), Desistir, som(4), Terminar, Comecar, som(5), Comecar, som(6), Terminar];
        let (r, fim, _) = responde(99, v, vec![], None);
        assert_eq!((r, fim), (vec![texto("1 2"), texto("6")], Fim::Sair));
    }
    #[test]
    fn a_previa_vem_sozinha() {
        let (r, fim, _) = responde(99, vec![Pedido::Comecar, som(1)], vec![som(2), Pedido::Terminar], None);
        assert_eq!((r, fim), (vec![Resposta::Previa("pt".into(), "1".into()), texto("1 2")], Fim::Sair));
    }
    /// A placa para no meio da fala ou no fim: nenhum texto vazio sai, o som volta inteiro, e quem assume continua de onde parou.
    #[test]
    fn a_placa_para() {
        let (r, fim, rx) = responde(1, vec![Pedido::Comecar, som(1)], vec![som(2), Pedido::Terminar, Pedido::Comecar, som(3), Pedido::Terminar], None);
        assert_eq!((&r[..], &fim), (&[][..], &Fim::Trocar(vec![1.0], true)));
        let (m, mut saiu) = (Falso { contas: Cell::new(99), depois: Default::default(), tx: Default::default() }, vec![]);
        assert_eq!(atender(&m, &rx, &mut saiu, None, Some((vec![1.0], true))).unwrap(), Fim::Sair);
        let mut r = &saiu[..];
        assert_eq!([(); 3].map(|_| Resposta::ler(&mut r).unwrap()), [Some(texto("1 2")), Some(texto("3")), None]);
        // No fim: o texto sai logo, sem ninguém pedir de novo.
        let (r, fim, _) = responde(1, vec![Pedido::Comecar, som(7), Pedido::Terminar], vec![], None);
        assert_eq!((&r[..], &fim), (&[][..], &Fim::Trocar(vec![7.0], false)));
        let (r, _, _) = responde(99, vec![], vec![], Some((vec![7.0], false)));
        assert_eq!(r, [texto("7")]);
    }
    #[test]
    fn sai_depois_de_um_tempo_parado() {
        let (tx, rx) = channel();
        tx.send(Pedido::Comecar).unwrap();
        tx.send(som(1)).unwrap();
        tx.send(Pedido::Terminar).unwrap();
        let (m, mut saiu) = (Falso { contas: Cell::new(99), depois: Default::default(), tx: Default::default() }, vec![]);
        assert_eq!(atender(&m, &rx, &mut saiu, Some(Duration::from_millis(5)), None).unwrap(), Fim::Sair);
        assert_eq!(Resposta::ler(&mut &saiu[..]).unwrap(), Some(texto("1")));
    }
    #[test]
    fn juntar_as_palavras() {
        let w = |t: &str, join| Word { text: t.into(), start: 0.0, end: 0.0, join };
        let mut t = String::new();
        juntar(&mut t, &[]);
        assert_eq!(t, "");
        // Línguas sem espaço grudam uma na outra; o que vem de outro trecho continua a frase.
        juntar(&mut t, &[w("Olá,", false), w("mundo", false), w(".", true)]);
        juntar(&mut t, &[w("Tudo", false), w("bem?", false)]);
        assert_eq!(t, "Olá, mundo. Tudo bem?");
        let mut t = String::new();
        juntar(&mut t, &[w("你", true), w("好", true)]);
        assert_eq!(t, "你好");
    }
    #[test]
    fn quando_trocar_de_lingua() {
        // "Testando", solto, já foi ouvido como inglês: com pouca fala, só com muita certeza.
        assert!(!troca("pt", "pt", "en", 0.7, 1.5));
        assert!(troca("pt", "pt", "en", 0.85, 1.5));
        assert!(troca("pt", "pt", "en", 0.65, 4.0));
        assert!(!troca("pt", "pt", "en", 0.35, 8.0));
        // Voltar para a sua é mais fácil.
        assert!(troca("en", "pt", "pt", 0.55, 2.0));
        assert!(!troca("pt", "pt", "pt", 0.99, 9.0));
    }
    #[test]
    fn sem_reticencias() {
        assert_eq!(limpar(" Então ele foi... "), "Então ele foi");
        assert_eq!(limpar("Então ele foi…"), "Então ele foi");
        assert_eq!(limpar("Pronto."), "Pronto.");
        assert_eq!(limpar("..."), "");
    }
    #[test]
    fn wav() {
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
        b.extend(16000u32.to_le_bytes());
        b.extend(64000u32.to_le_bytes());
        b.extend([4, 0, 16, 0]);
        b.extend(b"LIST\x03\0\0\0abc\0data\x08\0\0\0");
        for v in [16384i16, 0, -32768, -32768] {
            b.extend(v.to_le_bytes());
        }
        assert_eq!(de_wav(&b), Some(vec![0.25, -1.0]));
        for i in 0..b.len() {
            let _ = de_wav(&b[..i]);
        }
        assert_eq!(de_wav(b"RIFFxxxxWAVE"), None);
    }
}
