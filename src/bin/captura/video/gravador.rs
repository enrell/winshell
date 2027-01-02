//! A gravação em andamento: pega os quadros da fonte, o som dos aparelhos e entrega ao codificador no ritmo do relógio. A hora vem de
//! fora, então um teste grava segundos de vídeo num instante.
//! `unsafe` aqui: só o pedido para o PC não dormir enquanto grava.
use super::{
    codificador::{self, Codificador, SEGUNDO},
    cor::{self, Conversor},
    fonte::Fonte,
    medidas::{Medidas, QUADROS},
    mistura::{Faixa, Mistura, HZ},
    mp4,
    som::{Aparelho, Aviso},
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError},
};
use windows::{core::Result, Win32::System::Power::*};
use winshell::ui::Pixels;

/// Menos que isto de sobra no disco, além do que o arquivo já ocupa (passá-lo a limpo no fim precisa de outro tanto), e a gravação para.
const FOLGA_NO_DISCO: u64 = 300 << 20;
/// O som sai um pouco atrasado em relação à imagem, para os pacotes terem tempo de chegar.
const ATRASO_DO_SOM: i64 = SEGUNDO / 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comando {
    Pausar,
    Continuar,
    /// Acaba e guarda o vídeo.
    Parar,
    /// Acaba e joga fora.
    Descartar,
}

pub struct Pronto {
    pub arquivo: PathBuf,
    pub segundos: f64,
    pub bytes: u64,
    /// O primeiro quadro, pequeno.
    pub miniatura: Pixels,
    /// Por que parou sem você pedir.
    pub parou_sozinho: Option<&'static str>,
}

pub enum Recado {
    /// Uma vez por segundo.
    Andando { segundos: u64 },
    SemAparelho(Aparelho),
    Pronto(Box<Pronto>),
    Descartado,
    Falhou(&'static str),
}

/// Como acabou.
#[derive(Debug, PartialEq)]
pub enum Fim {
    Guardar(Option<&'static str>),
    Descartar,
}

pub struct Gravacao<F> {
    fonte: F,
    cod: Option<Codificador>,
    /// Outro codificador, para o caso de o primeiro não aceitar nem o primeiro quadro.
    reserva: Option<Box<dyn FnOnce() -> Result<Codificador> + Send>>,
    conv: Conversor,
    comandos: Receiver<Comando>,
    sons: Receiver<Aviso>,
    /// Onde o vídeo é escrito enquanto grava e onde fica no fim.
    provisorio: PathBuf,
    destino: PathBuf,
    criada: Option<i64>,
    /// A hora do primeiro quadro.
    inicio: Option<i64>,
    chegou: bool,
    pausas: Vec<(i64, i64)>,
    pausada_em: Option<i64>,
    /// Quadros escritos.
    n: u64,
    mistura: Mistura,
    faixas: [Faixa; 2],
    miniatura: Option<Pixels>,
    area: (usize, usize),
    ultimo_aviso: i64,
    ultimo_disco: i64,
}

/// O nome provisório ao lado do definitivo.
pub fn provisorio(destino: &Path) -> PathBuf {
    destino.with_extension("partial.mp4")
}

impl<F: Fonte> Gravacao<F> {
    /// `cod` escreve no nome provisório de `destino`.
    pub fn nova(fonte: F, m: Medidas, cod: Codificador, destino: PathBuf, comandos: Receiver<Comando>, sons: Receiver<Aviso>) -> Gravacao<F> {
        let provisorio = provisorio(&destino);
        Gravacao {
            fonte,
            cod: Some(cod),
            reserva: None,
            conv: Conversor::novo(m),
            comandos,
            sons,
            provisorio,
            destino,
            criada: None,
            inicio: None,
            chegou: false,
            pausas: vec![],
            pausada_em: None,
            n: 0,
            mistura: Mistura::default(),
            faixas: Default::default(),
            miniatura: None,
            area: (m.ol as usize, m.oa as usize),
            ultimo_aviso: 0,
            ultimo_disco: 0,
        }
    }
    pub fn reserva(&mut self, f: impl FnOnce() -> Result<Codificador> + Send + 'static) {
        self.reserva = Some(Box::new(f));
    }

    /// Quanto já foi gravado na hora `agora`: o relógio sem as pausas.
    fn tempo(&self, agora: i64) -> i64 {
        let Some(i) = self.inicio else { return 0 };
        let parado: i64 = self.pausas.iter().map(|p| p.1 - p.0).sum::<i64>() + self.pausada_em.map_or(0, |p| agora - p);
        (agora - i - parado).max(0)
    }
    /// Onde um pacote de som que começou em `quando` fica no vídeo. `None` se caiu numa pausa.
    fn no_video(&self, quando: i64) -> Option<i64> {
        if self.pausada_em.is_some_and(|p| quando >= p) {
            return None;
        }
        let mut antes = 0;
        for (p, r) in &self.pausas {
            if quando >= *r {
                antes += r - p;
            } else if quando >= *p {
                return None;
            }
        }
        Some(quando - self.inicio? - antes)
    }

    fn ouvir(&mut self, avisar: &mut dyn FnMut(Recado)) {
        while let Ok(a) = self.sons.try_recv() {
            match a {
                Aviso::SemAparelho(d) => avisar(Recado::SemAparelho(d)),
                Aviso::Som(p) => {
                    let Some(mut t) = self.no_video(p.quando) else { continue };
                    let mut s = &p.amostras[..];
                    if t < 0 {
                        // O começo do pacote é de antes do vídeo.
                        let pular = ((-t) as u64 * HZ as u64 / SEGUNDO as u64) as usize * 2;
                        s = s.get(pular..).unwrap_or(&[]);
                        t = 0;
                    }
                    if s.is_empty() {
                        continue;
                    }
                    let relogio = t as u64 * HZ as u64 / SEGUNDO as u64;
                    let em = self.faixas[(p.de == Aparelho::Microfone) as usize].lugar(relogio, s.len() as u64 / 2);
                    self.mistura.somar(em, s);
                }
            }
        }
    }

    /// Escreve o som até a amostra `ate`.
    fn soltar_som(&mut self, ate: u64) -> Result<()> {
        let de = self.mistura.entregue();
        let s = self.mistura.tirar(ate);
        self.cod.as_ref().map_or(Ok(()), |c| c.som(&s, de))
    }
    /// Escreve o quadro atual. Se o primeiro não entrar, troca para a reserva.
    fn escrever_quadro(&mut self) -> bool {
        loop {
            if self.cod.as_ref().is_some_and(|c| c.video(&self.conv.quadro, self.n).is_ok()) {
                return true;
            }
            let Some(r) = self.reserva.take().filter(|_| self.n == 0) else { return false };
            // O primeiro solta o arquivo antes de o outro criar o dele.
            self.cod = None;
            let _ = std::fs::remove_file(&self.provisorio);
            self.cod = r().ok();
        }
    }

    /// Um passo na hora `agora`. `Some` quando é para acabar.
    pub fn passo(&mut self, agora: i64, avisar: &mut dyn FnMut(Recado)) -> Option<Fim> {
        let criada = *self.criada.get_or_insert(agora);
        loop {
            match self.comandos.try_recv() {
                Ok(Comando::Pausar) => self.pausada_em = self.pausada_em.or(Some(agora)),
                Ok(Comando::Continuar) => {
                    if let Some(p) = self.pausada_em.take() {
                        self.pausas.push((p, agora));
                    }
                }
                Ok(Comando::Parar) => return Some(Fim::Guardar(None)),
                Ok(Comando::Descartar) => return Some(Fim::Descartar),
                // Quem mandava parar sumiu: guarda o que há.
                Err(TryRecvError::Disconnected) => return Some(Fim::Guardar(None)),
                Err(TryRecvError::Empty) => break,
            }
        }
        match self.fonte.atualizar() {
            Ok(true) => {
                self.chegou = true;
                let (px, passo) = self.fonte.imagem();
                self.conv.converter(px, passo);
                if self.miniatura.is_none() {
                    self.miniatura = Some(cor::miniatura(px, passo, self.area.0, self.area.1, 320, 180));
                }
            }
            Ok(false) => {}
            Err(_) => return Some(Fim::Guardar(Some(t!("The screen couldn't be read anymore")))),
        }
        // O primeiro quadro costuma vir em milésimos; sem ele, o vídeo começa preto depois de um segundo.
        if !self.chegou && agora - criada < SEGUNDO {
            return None;
        }
        let inicio = *self.inicio.get_or_insert(agora);
        self.ouvir(avisar);
        if self.pausada_em.is_some() {
            return None;
        }
        let tempo = self.tempo(agora);
        let mut devidos = tempo as u64 * QUADROS as u64 / SEGUNDO as u64 + 1;
        if devidos > self.n + 5 * QUADROS as u64 {
            // O PC dormiu ou travou: o buraco vira pausa, em vez de minutos do mesmo quadro.
            let sobra = (devidos - self.n - 1) as i64 * SEGUNDO / QUADROS as i64;
            self.pausas.push(((agora - sobra).max(inicio), agora));
            devidos = self.n + 1;
        }
        // Poucos por passo: os comandos continuam sendo atendidos se o codificador estiver atrasado.
        for _ in 0..8 {
            if self.n >= devidos {
                break;
            }
            if !self.escrever_quadro() {
                return Some(Fim::Guardar(Some(t!("The video file couldn't be written"))));
            }
            self.n += 1;
        }
        let ate = (self.tempo(agora) - ATRASO_DO_SOM).max(0) as u64 * HZ as u64 / SEGUNDO as u64;
        let ate = ate.min(self.n * HZ as u64 / QUADROS as u64);
        if ate >= self.mistura.entregue() + HZ as u64 / 100 && self.soltar_som(ate).is_err() {
            return Some(Fim::Guardar(Some(t!("The video file couldn't be written"))));
        }

        if agora - self.ultimo_aviso >= SEGUNDO {
            self.ultimo_aviso = agora;
            let bytes = std::fs::metadata(&self.provisorio).map_or(0, |m| m.len());
            avisar(Recado::Andando { segundos: self.n / QUADROS as u64 });
            if self.fonte.sumiu() {
                return Some(Fim::Guardar(Some(t!("The screen being recorded is gone"))));
            }
            if agora - self.ultimo_disco >= 2 * SEGUNDO {
                self.ultimo_disco = agora;
                let pasta = self.destino.parent().unwrap_or(Path::new("."));
                if codificador::livre_no_disco(pasta).is_some_and(|l| l < bytes + FOLGA_NO_DISCO) {
                    return Some(Fim::Guardar(Some(t!("The disk is almost full"))));
                }
            }
        }
        None
    }

    /// Fecha o arquivo e o passa a limpo, ou joga tudo fora.
    pub fn terminar(mut self, fim: Fim) -> Recado {
        let motivo = match fim {
            Fim::Descartar => {
                drop(self.cod);
                let _ = std::fs::remove_file(&self.provisorio);
                return Recado::Descartado;
            }
            Fim::Guardar(m) => m,
        };
        if self.n == 0 {
            drop(self.cod);
            let _ = std::fs::remove_file(&self.provisorio);
            return Recado::Falhou(motivo.unwrap_or(t!("Nothing was recorded")));
        }
        self.ouvir(&mut |_| {});
        // O som acaba junto com a imagem.
        let n = self.n;
        let _ = self.soltar_som(n * HZ as u64 / QUADROS as u64);
        let (provisorio, destino) = (self.provisorio, self.destino);
        if self.cod.take().is_none_or(|c| c.terminar().is_err()) {
            // Sem o índice o arquivo não toca: não adianta guardar.
            let _ = std::fs::remove_file(&provisorio);
            return Recado::Falhou(t!("Couldn't finish the video file"));
        }
        let arquivo = match mp4::indice_na_frente(&provisorio, &destino) {
            Ok(true) => {
                let _ = std::fs::remove_file(&provisorio);
                destino
            }
            // Não deu para passar a limpo (disco cheio, por exemplo): vale como está.
            _ => match std::fs::rename(&provisorio, &destino) {
                Ok(()) => destino,
                Err(_) => provisorio,
            },
        };
        let bytes = std::fs::metadata(&arquivo).map_or(0, |m| m.len());
        Recado::Pronto(Box::new(Pronto {
            segundos: n as f64 / QUADROS as f64,
            bytes,
            miniatura: self.miniatura.unwrap_or(Pixels { l: 1, a: 1, dados: vec![0, 0, 0, 255] }),
            arquivo,
            parou_sozinho: motivo,
        }))
    }
}

/// Enquanto existir, o PC não dorme nem apaga a tela.
struct Acordado;
impl Acordado {
    fn novo() -> Acordado {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
        Acordado
    }
}
impl Drop for Acordado {
    fn drop(&mut self) {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

/// Grava até mandarem parar, na linha de execução atual.
pub fn rodar<F: Fonte>(mut g: Gravacao<F>, avisar: &mut dyn FnMut(Recado)) {
    let _acordado = Acordado::novo();
    let fim = loop {
        if let Some(f) = g.passo(codificador::relogio(), avisar) {
            break f;
        }
        // Três olhadas por quadro: o atraso fica pequeno sem gastar processador à toa.
        std::thread::sleep(std::time::Duration::from_millis(1000 / QUADROS as u64 / 3));
    };
    let r = g.terminar(fim);
    avisar(r);
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::video::{medidas::medidas, som::Pacote};
    use std::sync::mpsc::{channel, Sender};

    /// Uma tela inventada: um quadrado que anda sobre um fundo.
    struct Falsa {
        l: usize,
        a: usize,
        dados: Vec<u8>,
        quantos: usize,
        para_de_mudar: usize,
        falha: bool,
        sumiu: bool,
    }
    impl Falsa {
        fn nova(l: usize, a: usize) -> Falsa {
            Falsa { l, a, dados: vec![40; l * a * 4], quantos: 0, para_de_mudar: usize::MAX, falha: false, sumiu: false }
        }
    }
    impl Fonte for Falsa {
        fn atualizar(&mut self) -> Result<bool> {
            if self.falha {
                return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
            }
            if self.quantos >= self.para_de_mudar {
                return Ok(false);
            }
            let x = (self.quantos * 7) % (self.l - 16);
            self.dados.fill(40);
            for y in 8..24.min(self.a) {
                self.dados[(y * self.l + x) * 4..(y * self.l + x + 16) * 4].fill(230);
            }
            self.quantos += 1;
            Ok(true)
        }
        fn imagem(&self) -> (&[u8], usize) {
            (&self.dados, self.l * 4)
        }
        fn sumiu(&mut self) -> bool {
            self.sumiu
        }
    }

    struct Cena {
        g: Option<Gravacao<Falsa>>,
        pasta: PathBuf,
        comandos: Sender<Comando>,
        sons: Sender<Aviso>,
        recados: Vec<Recado>,
        agora: i64,
        /// Quadros de relógio passados, e o salto quando o PC "dorme".
        passos: i64,
        pulo: i64,
        /// Até onde já mandamos som.
        som_ate: i64,
    }
    const BASE: i64 = 1_000_000 * SEGUNDO;
    impl Cena {
        fn nova(nome: &str, l: u32, a: u32) -> Option<Cena> {
            Cena::com(nome, l, a, false)
        }
        fn com(nome: &str, l: u32, a: u32, placa: bool) -> Option<Cena> {
            let pasta = std::env::temp_dir().join(format!("winshell-gravacao-{}-{nome}", std::process::id()));
            std::fs::create_dir_all(&pasta).unwrap();
            let (comandos, rc) = channel();
            let (sons, rs) = channel();
            let m = medidas(l, a);
            if !codificador::disponivel() {
                return pular("sem o codificador de vídeo neste Windows".into());
            }
            let destino = pasta.join("video.mp4");
            let g = match Codificador::criar(&provisorio(&destino), m, placa) {
                Ok(c) => Gravacao::nova(Falsa::nova(l as usize, a as usize), m, c, destino, rc, rs),
                Err(e) => return pular(format!("o codificador não abriu: {e}")),
            };
            Some(Cena { g: Some(g), pasta, comandos, sons, recados: vec![], agora: BASE, passos: 0, pulo: 0, som_ate: BASE })
        }
        /// Passa o tempo, um quadro por vez, com o som tocando junto.
        fn passar(&mut self, segundos: f64) -> Option<Fim> {
            for _ in 0..(segundos * QUADROS as f64).round() as usize {
                // Arredondado para cima: senão a conta dos quadros devidos perde um.
                self.agora = BASE + self.pulo + (self.passos * SEGUNDO + QUADROS as i64 - 1) / QUADROS as i64;
                self.passos += 1;
                while self.som_ate < self.agora {
                    let n = HZ as usize / 100;
                    let amostras = (0..n).flat_map(|i| [(i as f32 * 0.06).sin() * 0.3; 2]).collect();
                    for de in [Aparelho::Pc, Aparelho::Microfone] {
                        self.sons.send(Aviso::Som(Pacote { de, quando: self.som_ate, amostras: Vec::clone(&amostras) })).unwrap();
                    }
                    self.som_ate += SEGUNDO / 100;
                }
                let recados = &mut self.recados;
                if let Some(f) = self.g.as_mut().unwrap().passo(self.agora, &mut |r| recados.push(r)) {
                    return Some(f);
                }
            }
            None
        }
        fn terminar(&mut self, fim: Fim) -> Recado {
            self.g.take().unwrap().terminar(fim)
        }
        fn pronto(&mut self) -> Box<Pronto> {
            match self.terminar(Fim::Guardar(None)) {
                Recado::Pronto(p) => p,
                Recado::Falhou(m) => panic!("falhou: {m}"),
                _ => panic!("sem vídeo"),
            }
        }
    }
    /// Em um Windows sem o codificador (um servidor, uma edição N) não há o que provar. No CI ele existe, e passar calado
    /// seria dar por provado o que não rodou.
    fn pular(porque: String) -> Option<Cena> {
        assert!(std::env::var_os("CI").is_none(), "{porque}");
        println!("{porque}");
        None
    }
    impl Drop for Cena {
        fn drop(&mut self) {
            self.g = None;
            let _ = std::fs::remove_dir_all(&self.pasta);
        }
    }

    /// O que WhatsApp, Instagram, X e Telegram pedem, conferido no arquivo.
    #[track_caller]
    fn compartilhavel(p: &Pronto, quadros: u32, l: u16, a: u16) {
        let r = mp4::resumo(&p.arquivo).unwrap();
        assert!(r.indice_na_frente, "o índice ficou no fim");
        assert!(!r.edicoes, "há listas de edição");
        let v = r.video.clone().expect("sem imagem");
        assert_eq!((v.formato.as_str(), v.l, v.a), ("avc1", l, a), "{r:?}");
        assert!(matches!(v.perfil, 66 | 77), "perfil {}", v.perfil);
        assert!(!v.fora_de_ordem, "há quadros fora de ordem");
        assert_eq!(v.amostras, quadros, "{r:?}");
        assert!((v.segundos - quadros as f64 / 30.0).abs() < 0.05, "{r:?}");
        let s = r.som.clone().expect("sem som: o Telegram trataria como GIF");
        assert_eq!(s.formato, "mp4a", "{r:?}");
        assert!((s.segundos - v.segundos).abs() < 0.15, "som e imagem com tamanhos diferentes: {r:?}");
        assert!(p.bytes > 1000 && p.bytes == std::fs::metadata(&p.arquivo).unwrap().len());
    }

    #[test]
    fn grava_um_video_que_da_para_compartilhar() {
        let Some(mut c) = Cena::nova("comum", 642, 361) else { return };
        assert_eq!(c.passar(3.0), None);
        let p = c.pronto();
        // A altura ímpar perde um pixel; a largura par fica.
        compartilhavel(&p, 90, 642, 360);
        assert_eq!(p.segundos, 3.0);
        assert_eq!((p.miniatura.l <= 320, p.miniatura.a <= 180), (true, true));
        assert_eq!(p.arquivo, c.pasta.join("video.mp4"));
        assert_eq!(std::fs::read_dir(&c.pasta).unwrap().count(), 1, "sobrou o provisório");
        assert!(matches!(c.recados.as_slice(), [Recado::Andando { segundos: 0 }, Recado::Andando { segundos: 1 }, Recado::Andando { .. }, ..]));
    }
    /// Com o codificador da placa de vídeo, que muda de PC para PC. Deixa o arquivo onde `WINSHELL_AMOSTRA` mandar, para olhar à mão.
    #[test]
    #[ignore = "usa a placa de vídeo; rode à mão"]
    fn grava_pela_placa_de_video() {
        for (nome, l, a) in [("placa-1080", 1920, 1080), ("placa-recorte", 642, 361), ("placa-4k", 3840, 2160)] {
            let Some(mut c) = Cena::com(nome, l, a, true) else { return };
            let m = medidas(l, a);
            let antes = std::time::Instant::now();
            c.passar(4.0);
            let p = c.pronto();
            println!("{nome}: {:?} em {:?}, {} bytes", mp4::resumo(&p.arquivo).unwrap(), antes.elapsed(), p.bytes);
            if let Ok(pasta) = std::env::var("WINSHELL_AMOSTRA") {
                std::fs::copy(&p.arquivo, Path::new(&pasta).join(format!("{nome}.mp4"))).unwrap();
            }
            compartilhavel(&p, 120, m.l as u16, m.a as u16);
        }
    }
    #[test]
    fn se_a_placa_recusa_o_primeiro_quadro_a_reserva_assume() {
        let Some(mut c) = Cena::nova("reserva", 320, 240) else { return };
        let g = c.g.as_mut().unwrap();
        // Como se o primeiro codificador tivesse falhado.
        g.cod = None;
        let (pasta, m) = (c.pasta.clone(), medidas(320, 240));
        g.reserva(move || Codificador::criar(&provisorio(&pasta.join("video.mp4")), m, false));
        c.passar(1.0);
        compartilhavel(&c.pronto(), 30, 320, 240);
        // Sem reserva, a falha para a gravação e não deixa restos.
        let Some(mut c) = Cena::nova("sem-reserva", 320, 240) else { return };
        c.g.as_mut().unwrap().cod = None;
        assert!(matches!(c.passar(1.0), Some(Fim::Guardar(Some(_)))));
    }
    #[test]
    fn a_pausa_nao_entra_no_video() {
        let Some(mut c) = Cena::nova("pausa", 320, 240) else { return };
        c.passar(1.0);
        c.comandos.send(Comando::Pausar).unwrap();
        c.comandos.send(Comando::Pausar).unwrap();
        c.passar(5.0);
        c.comandos.send(Comando::Continuar).unwrap();
        c.passar(1.0);
        compartilhavel(&c.pronto(), 60, 320, 240);
    }
    #[test]
    fn o_pc_que_dormiu_nao_vira_horas_de_video_parado() {
        let Some(mut c) = Cena::nova("dormiu", 320, 240) else { return };
        c.passar(1.0);
        c.pulo = 3600 * SEGUNDO;
        c.som_ate = BASE + c.pulo + SEGUNDO;
        c.passar(1.0);
        let p = c.pronto();
        compartilhavel(&p, 60, 320, 240);
    }
    #[test]
    fn tela_parada_continua_valendo_o_tempo() {
        let Some(mut c) = Cena::nova("parada", 320, 240) else { return };
        c.g.as_mut().unwrap().fonte.para_de_mudar = 1;
        c.passar(2.0);
        compartilhavel(&c.pronto(), 60, 320, 240);
    }
    #[test]
    fn parar_descartar_e_os_problemas_no_meio() {
        let Some(mut c) = Cena::nova("descarta", 320, 240) else { return };
        c.passar(0.5);
        c.comandos.send(Comando::Descartar).unwrap();
        assert_eq!(c.passar(0.1), Some(Fim::Descartar));
        assert!(matches!(c.terminar(Fim::Descartar), Recado::Descartado));
        assert_eq!(std::fs::read_dir(&c.pasta).unwrap().count(), 0);

        let Some(mut c) = Cena::nova("nada", 320, 240) else { return };
        assert!(matches!(c.terminar(Fim::Guardar(None)), Recado::Falhou(_)), "sem nenhum quadro não há vídeo");
        assert_eq!(std::fs::read_dir(&c.pasta).unwrap().count(), 0);

        // O monitor sumiu e a tela parou de poder ser lida: o que foi gravado fica.
        let Some(mut c) = Cena::nova("sumiu", 320, 240) else { return };
        c.passar(1.0);
        c.g.as_mut().unwrap().fonte.sumiu = true;
        let Some(Fim::Guardar(Some(m))) = c.passar(2.0) else { panic!("não parou") };
        let Recado::Pronto(p) = c.terminar(Fim::Guardar(Some(m))) else { panic!("perdeu o vídeo") };
        assert_eq!(p.parou_sozinho, Some(m));
        assert!(mp4::resumo(&p.arquivo).unwrap().video.unwrap().amostras >= 30);

        let Some(mut c) = Cena::nova("falha", 320, 240) else { return };
        c.passar(1.0);
        c.g.as_mut().unwrap().fonte.falha = true;
        assert!(matches!(c.passar(0.1), Some(Fim::Guardar(Some(_)))));

        // Quem controlava sumiu: guarda.
        let Some(mut c) = Cena::nova("sozinho", 320, 240) else { return };
        c.passar(0.5);
        c.comandos = channel().0;
        assert_eq!(c.passar(0.1), Some(Fim::Guardar(None)));
    }
}
