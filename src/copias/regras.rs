//! As decisões do porteiro: o que ler de uma cópia, quem pode recebê-la, o que oferecer e por quanto tempo. O Windows fica do outro lado de
//! `Area`: nos testes a área de transferência, os programas e o relógio são de mentira.
use super::{
    item::{Copia, IMAGEM, TEXTO},
    permissoes::{nome, Permissoes, Regra},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub enum Evento {
    Copiado {
        copia: Copia,
        origem: String,
    },
    /// Um programa copiou, e não deu para guardar.
    Perdida(Perda),
    /// `None`: o programa leu sem se identificar.
    Barrado(Option<String>),
    /// O que você escolheu já está na área de transferência.
    Pronto,
    /// O que você escolheu não entrou: outro programa não larga a área de transferência.
    NaoEntrou,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Perda {
    /// Outro programa não larga a área de transferência.
    Ocupada,
    Grande,
}

// Os relógios do porteiro.
pub(super) const CAPTURAR: usize = 1;
pub(super) const REARMAR: usize = 2;
pub(super) const EXPIRAR: usize = 3;
pub(super) const FORMATAR: usize = 4;
pub(super) const POR: usize = 5;

/// O que fica entre um aviso de cópia privada (senhas) e ela sumir.
const EXPIRA_MS: u32 = 30_000;
/// Sossego exigido depois de uma cópia antes de tomá-la. Muitos programas copiam em etapas.
const ESPERA_COPIA_MS: u32 = 250;
/// Quanto os dados ficam à mão depois de entregues; quem cola costuma ler várias vezes.
const RECOLHER_MS: u32 = 1500;
/// Quanto dura a oferta só do texto, depois de um Ctrl+Shift+V.
const SO_TEXTO_MS: u32 = 1500;
/// Por quanto tempo um Ctrl+V ou clique autoriza a leitura que vem depois dele.
const GESTO_MS: u64 = 1500;
/// Logo depois de você colar, o porteiro não mexe em nada.
const COLANDO_MS: u64 = 700;
/// Um pedido de colar mais velho do que isto já não é o que você quer.
const PEDIDO_MS: u64 = 2000;
/// Por quanto tempo se insiste em pôr na área de transferência o que você escolheu.
const ENTRAR_MS: u64 = 3000;
const LEITURAS_MONITOR: u32 = 2;
/// O maior formato que se guarda: cabem três telas 4K lado a lado. Ler mais do que isto travaria o programa de origem e encheria o disco.
/// Nos testes é pouco, para não encher a memória.
const TETO_FORMATO: usize = if cfg!(test) { 1 << 12 } else { 128 << 20 };
const TETO_TOTAL: usize = 2 * TETO_FORMATO;

/// Interpretadores leem por comando, então estar em foco não basta: precisam de gesto ou permissão.
const SHELLS: [&str; 9] =
    ["powershell.exe", "pwsh.exe", "cmd.exe", "bash.exe", "sh.exe", "cat.exe", "wsl.exe", "cscript.exe", "wscript.exe"];
/// Conteúdo do Office que só cola direito com o programa de origem no comando.
const OFFICE: [&str; 4] = ["Embed Source", "Embedded Object", "Link Source", "Biff12"];
/// Desenho vetorial, no formato antigo e no novo: o que se promete são bytes, e estes dois não são.
const DESENHO: [u32; 2] = [3, 14];
/// Formatos OLE só funcionam enquanto o programa de origem é o dono.
const OLE: [&str; 11] = [
    "DataObject",
    "Ole Private Data",
    "Embed Source",
    "Embedded Object",
    "Link Source",
    "Object Descriptor",
    "Link Source Descriptor",
    "ObjectLink",
    "OwnerLink",
    "Native",
    "FileContents",
];
const ARQUIVOS: [&str; 4] = ["#15", "FileGroupDescriptorW", "FileGroupDescriptor", "Shell IDList Array"];
/// Retratos do que foi copiado. Junto de um texto, só fariam o histórico crescer.
const RETRATOS: [&str; 7] = [IMAGEM, "#17", "PNG", "image/png", "JFIF", "GIF", "image/bmp"];
const CF_TEXTO: u32 = 13;
const CF_IMAGEM: u32 = 8;

/// Formato e nome, na ordem em que o programa os pôs.
pub(super) type Formato = (u32, String);

/// O que se faz com uma cópia, só pelos formatos dela.
#[derive(Debug, PartialEq)]
struct Plano {
    ler: Vec<Formato>,
    /// Continua com quem copiou: no nosso lugar ela não colaria igual.
    fica: bool,
}
/// `None`: arquivos do Explorer e o que não é texto nem imagem seguem como antes.
fn plano(fmts: &[Formato], travado: bool) -> Option<Plano> {
    let tem = |n: &str| fmts.iter().any(|x| x.1 == n);
    let texto = tem(TEXTO);
    if !(texto || tem(IMAGEM)) || ARQUIVOS.iter().any(|a| tem(a)) {
        return None;
    }
    let fica = travado || OFFICE.iter().any(|f| tem(f)) || fmts.iter().any(|f| DESENHO.contains(&f.0));
    // Dos formatos de imagem equivalentes, o Windows lista primeiro os originais.
    let onde = |n: &str| fmts.iter().position(|x| x.1 == n);
    let v5 = onde("#17").is_some_and(|a| onde(IMAGEM).is_none_or(|b| a < b));
    let fora = |(f, n): &Formato| match *f {
        1 | 7 | 16 if texto => true,
        2 | 3 | 9 | 14 | 0x80..=0x8E | 0x200..=0x3FF => true,
        17 if !v5 => true,
        // Fazer o retrato de uma planilha grande demora, e ficando com ela ninguém vai pedi-lo a nós.
        _ => OLE.contains(&n.as_str()) || fica && texto && RETRATOS.contains(&n.as_str()),
    };
    Some(Plano { ler: fmts.iter().filter(|f| !fora(f)).cloned().collect(), fica })
}

/// O que o programa de origem pediu para a cópia.
#[derive(Debug, PartialEq)]
pub struct Marcas {
    /// Vai para o histórico.
    pub guarda: bool,
    /// É segredo: some da área de transferência em 30 segundos.
    pub some: bool,
}
/// Recebe o nome e os dados de cada formato. `CanIncludeInClipboardHistory` só quer dizer "fora do histórico": é o que as janelas anônimas dos
/// navegadores põem em tudo, e o que se copiou nelas ainda vai ser colado.
pub fn marcas<'a>(formatos: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Marcas {
    let mut m = Marcas { guarda: true, some: false };
    for (n, d) in formatos {
        match n {
            "ExcludeClipboardContentFromMonitorProcessing" | "Clipboard Viewer Ignore" => m = Marcas { guarda: false, some: true },
            "CanIncludeInClipboardHistory" if d.starts_with(&[0; 4]) => m.guarda = false,
            _ => {}
        }
    }
    m
}

/// Quem está com a área de transferência aberta, pedindo um formato.
#[derive(Clone, Debug, Default)]
pub(super) struct Leitor {
    pub pid: u32,
    /// O caminho do executável. `None`: abriu sem dizer quem é.
    pub exe: Option<String>,
    /// É este programa.
    pub eu: bool,
    /// É a janela de um console clássico, e você está nela: quem lê é a janela, para colar, e não o comando que roda lá dentro.
    pub console: bool,
}
/// `gesto`: você acabou de colar ou clicar. `vezes`: quantas leituras este programa já fez desta cópia, com esta.
fn pode_ler(l: &Leitor, regra: Option<Regra>, gesto: bool, vezes: u32, origem: &str, em_uso: impl Fn() -> bool) -> bool {
    if l.eu || l.console {
        return true;
    }
    match (regra, &l.exe) {
        (Some(Regra::Permitido), _) => true,
        (Some(Regra::Monitor), e) => vezes <= LEITURAS_MONITOR && e.as_ref().is_none_or(|e| !e.eq_ignore_ascii_case(origem)),
        // Barrado é não ler sozinho: colar nele continua valendo.
        (Some(Regra::Barrado), Some(_)) => gesto && em_uso(),
        (None, Some(e)) => gesto || !SHELLS.contains(&nome(e).to_lowercase().as_str()) && em_uso(),
        (_, None) => gesto,
    }
}
/// Quanto esperar antes de recolher o que foi entregue. Recolher gera um aviso de mudança, e um programa que lê a cada aviso faria isto girar
/// para sempre: sem gesto seu, a espera dobra a cada volta.
fn recolher_em(sozinhas: u32) -> u32 {
    RECOLHER_MS << sozinhas.min(5)
}
/// Daqui a quantos milissegundos tentar de novo, depois de `n` vezes com a área de transferência presa por outro programa. Insiste por um minuto.
fn de_novo(n: u32) -> Option<u32> {
    match n {
        0..200 => Some(10),
        200..320 => Some(500),
        _ => None,
    }
}
/// O pedido de colar espera na fila enquanto o porteiro trabalha. Se você já mudou de janela, ou faz tempo, colar agora seria um susto.
fn ainda_vale(quando: u64, janela: isize, agora: u64, frente: isize) -> bool {
    (janela == 0 || janela == frente) && (quando == 0 || agora.saturating_sub(quando) < PEDIDO_MS)
}

/// O que se leu de um formato.
pub(super) enum Lido {
    Nada,
    Tudo(Vec<u8>),
    /// Passa do teto.
    Grande,
}
/// O que o porteiro vê e faz no Windows.
pub(super) trait Area {
    /// Milissegundos desde que o PC ligou.
    fn agora(&self) -> u64;
    /// Quando você colou ou clicou pela última vez.
    fn gesto(&self) -> u64;
    /// A janela em que você está.
    fn frente(&self) -> isize;
    /// Toca de tempos em tempos até `parar`.
    fn relogio(&self, qual: usize, ms: u32);
    fn parar(&self, qual: usize);
    /// Uns poucos milissegundos, entre uma tentativa e outra.
    fn esperar(&self);

    fn abrir(&self) -> bool;
    fn fechar(&self);
    /// Os dados são nossos?
    fn minha(&self) -> bool;
    /// A janela de quem copiou, ou 0.
    fn dono(&self) -> isize;
    /// Muda a cada cópia. Entregar o que foi prometido não conta.
    fn numero(&self) -> u32;
    /// O executável dono de uma janela.
    fn programa(&self, janela: isize) -> Option<String>;
    fn responde(&self, janela: isize) -> bool;
    fn travado(&self, janela: isize) -> bool;

    // Com ela aberta
    fn formatos(&self) -> Vec<Formato>;
    fn ler(&self, formato: u32, teto: usize) -> Lido;
    fn esvaziar(&self);
    /// Anuncia um formato sem entregar os dados.
    fn prometer(&self, formato: u32);
    fn entregar(&self, formato: u32, d: &[u8]) -> bool;
    fn leitor(&self) -> Leitor;
    /// Você está neste programa?
    fn em_uso(&self, l: &Leitor) -> bool;

    fn formato(&self, nome: &str) -> u32;
    /// O teclado precisa saber: enquanto só o texto é oferecido, um Ctrl+V espera a formatação voltar.
    fn so_texto(&self, sim: bool);
    /// Manda de novo a tecla que se tomou de você.
    fn repetir(&self);
    /// Cola na janela da frente, com as teclas do programa dela.
    fn colar(&self);
}

/// Uma cópia na memória.
struct Atual {
    formatos: Vec<(u32, Vec<u8>)>,
    origem: String,
    lidos: HashMap<(String, u32), u32>,
}
impl Atual {
    fn nova(formatos: Vec<(u32, Vec<u8>)>, origem: String) -> Self {
        Atual { formatos, origem, lidos: HashMap::new() }
    }
    fn tem_texto(&self) -> bool {
        self.formatos.iter().any(|f| f.0 == CF_TEXTO)
    }
}
pub(super) struct Porteiro<A> {
    pub a: A,
    permissoes: Arc<Mutex<Permissoes>>,
    avisar: Box<dyn Fn(Evento)>,
    /// O que se oferece no lugar do programa de origem.
    atual: Option<Atual>,
    /// O que se leu de uma cópia que ficou com quem a fez: dela sai o texto para colar sem formatação.
    alheia: Option<Atual>,
    /// O número da última cópia lida: enquanto ele não muda, não há o que ler de novo.
    lida: u32,
    so_texto: bool,
    /// Há uma cópia de outro programa à espera de ser tomada.
    a_tomar: bool,
    /// Quantas vezes ela esperou por você ou pelo programa de origem.
    esperas: u32,
    /// Quantas vezes a área de transferência estava presa por outro.
    presa: u32,
    /// Quando os dados foram prometidos pela última vez.
    prometido: u64,
    /// Promessas seguidas que alguém leu sem nenhum gesto seu, e se a de agora já está nessa conta.
    sozinhas: u32,
    contada: bool,
    /// O que você escolheu e ainda não entrou, e desde quando.
    escolhida: Option<(Copia, u64)>,
}
impl<A: Area> Porteiro<A> {
    pub fn novo(a: A, permissoes: Arc<Mutex<Permissoes>>, avisar: Box<dyn Fn(Evento)>) -> Self {
        Porteiro {
            a,
            permissoes,
            avisar,
            atual: None,
            alheia: None,
            lida: 0,
            so_texto: false,
            a_tomar: false,
            esperas: 0,
            presa: 0,
            prometido: 0,
            sozinhas: 0,
            contada: false,
            escolhida: None,
        }
    }
    fn desde_gesto(&self) -> u64 {
        self.a.agora().saturating_sub(self.a.gesto())
    }
    /// Ler e esvaziar esperam por quem copiou: se ele está ocupado, não se abre, para não segurar a área de transferência à toa.
    fn dono_responde(&self) -> bool {
        let dono = self.a.dono();
        dono == 0 || self.a.minha() || self.a.responde(dono)
    }
    fn abrir(&self, vezes: u32) -> bool {
        (0..vezes).any(|i| {
            if i > 0 {
                self.a.esperar();
            }
            self.a.abrir()
        })
    }
    fn oferecer_so_texto(&mut self, sim: bool) {
        self.so_texto = sim;
        self.a.so_texto(sim);
    }
    pub fn tocou(&mut self, relogio: usize) {
        match relogio {
            CAPTURAR => self.capturar(),
            REARMAR => self.rearmar(),
            EXPIRAR => self.expirar(),
            FORMATAR => self.formatar(),
            POR => self.entrar(),
            _ => {}
        }
    }
    /// O conteúdo da área de transferência mudou.
    pub fn mudou(&mut self) {
        if self.a.minha() {
            return;
        }
        (self.a_tomar, self.esperas, self.presa) = (true, 0, 0);
        // Cada novo aviso recomeça a espera.
        self.a.relogio(CAPTURAR, ESPERA_COPIA_MS);
    }
    /// Toma a cópia que outro programa acabou de fazer.
    fn capturar(&mut self) {
        if self.a.minha() {
            self.a_tomar = false;
            return self.a.parar(CAPTURAR);
        }
        if self.desde_gesto() < COLANDO_MS && self.esperas < 20 {
            self.esperas += 1;
            return self.a.relogio(CAPTURAR, ESPERA_COPIA_MS);
        }
        if self.esperas < 20 && !self.dono_responde() {
            self.esperas += 1;
            return self.a.relogio(CAPTURAR, 500);
        }
        if !self.a.abrir() {
            self.presa += 1;
            if let Some(ms) = de_novo(self.presa) {
                return self.a.relogio(CAPTURAR, ms);
            }
            self.a_tomar = false;
            self.a.parar(CAPTURAR);
            return (self.avisar)(Evento::Perdida(Perda::Ocupada));
        }
        self.tomar();
        self.a.fechar();
    }
    /// Com a área de transferência aberta: lê a cópia e, se ela colar igual, fica no lugar de quem a fez.
    fn tomar(&mut self) {
        for r in [CAPTURAR, EXPIRAR, REARMAR, FORMATAR] {
            self.a.parar(r);
        }
        self.oferecer_so_texto(false);
        (self.atual, self.alheia, self.a_tomar, self.sozinhas) = (None, None, false, 0);
        if let Some((lida, fica, some)) = self.ler() {
            if fica {
                self.alheia = Some(lida).filter(|a| a.tem_texto() && !some);
            } else {
                self.atual = Some(lida);
                self.prometer();
                if some {
                    self.a.relogio(EXPIRAR, EXPIRA_MS);
                }
            }
        }
        self.lida = self.a.numero();
    }
    /// Lê a cópia e a conta ao histórico. Diz também se ela fica com quem a fez e se some depois.
    fn ler(&self) -> Option<(Atual, bool, bool)> {
        let dono = self.a.dono();
        let fmts = self.a.formatos();
        let p = plano(&fmts, dono != 0 && self.a.travado(dono))?;
        let origem = self.a.programa(dono).unwrap_or_default();
        let (mut lidos, mut resta, mut grande) = (vec![], TETO_TOTAL, false);
        for (f, n) in p.ler {
            match self.a.ler(f, resta.min(TETO_FORMATO)) {
                Lido::Tudo(d) => {
                    resta -= d.len();
                    lidos.push((f, n, d));
                }
                Lido::Grande => grande = true,
                Lido::Nada => {}
            }
        }
        let dados = |n: &str| lidos.iter().find(|x| x.1 == n).map_or(&[][..], |x| &x.2);
        let m = marcas(fmts.iter().map(|f| (f.1.as_str(), dados(&f.1))));
        if !lidos.iter().any(|x| [CF_TEXTO, CF_IMAGEM].contains(&x.0)) {
            if grande && m.guarda {
                (self.avisar)(Evento::Perdida(Perda::Grande));
            }
            return None;
        }
        if m.guarda {
            let texto = dados(TEXTO).iter().any(|b| *b != 0);
            let copia = lidos.iter().filter(|x| !(texto && RETRATOS.contains(&x.1.as_str()))).map(|x| (x.1.clone(), x.2.clone())).collect();
            (self.avisar)(Evento::Copiado { copia: Copia(copia), origem: origem.clone() });
        }
        // Com um formato grande demais, quem copiou é o único que pode entregá-lo.
        Some((Atual::nova(lidos.into_iter().map(|x| (x.0, x.2)).collect(), origem), p.fica || grande, m.some))
    }
    /// Com a área de transferência aberta: esvazia e anuncia os formatos sem entregar os dados.
    fn prometer(&mut self) {
        (self.prometido, self.contada) = (self.a.agora(), false);
        self.a.esvaziar();
        for (f, _) in self.atual.iter().flat_map(|a| &a.formatos).filter(|f| !self.so_texto || f.0 == CF_TEXTO) {
            self.a.prometer(*f);
        }
    }
    /// Ctrl+Shift+V (`sem_formato`), ou Ctrl+V logo depois dele: ajusta a oferta e então cola. `quando` e `janela` são de quando você apertou.
    pub fn colar(&mut self, sem_formato: bool, quando: u64, janela: isize) {
        if !ainda_vale(quando, janela, self.a.agora(), self.a.frente()) {
            return;
        }
        if !sem_formato {
            self.formatar();
            return self.a.repetir();
        }
        // Ocupada: melhor colar com formatação do que não colar.
        if !self.dono_responde() || !self.abrir(40) {
            return self.a.colar();
        }
        // O que se acabou de copiar ainda não foi lido. O que ficou com quem copiou, como no Word e no Excel, já foi.
        if !self.a.minha() && self.a.numero() != self.lida {
            self.tomar();
        }
        if let Some(a) = self.alheia.take() {
            (self.atual, self.sozinhas) = (Some(a), 0);
        }
        let texto = self.atual.as_ref().is_some_and(Atual::tem_texto);
        if texto {
            self.oferecer_so_texto(true);
            self.prometer();
            self.a.relogio(FORMATAR, SO_TEXTO_MS);
        }
        self.a.fechar();
        // Imagem ou arquivos: não há formatação a tirar; o programa recebe o atalho original.
        if texto {
            self.a.colar();
        } else {
            self.a.repetir();
        }
    }
    /// Volta a oferecer todos os formatos.
    fn formatar(&mut self) {
        if self.a.minha() && self.so_texto {
            if !self.abrir(40) {
                return self.a.relogio(FORMATAR, 200);
            }
            self.oferecer_so_texto(false);
            self.prometer();
            self.a.fechar();
        }
        self.oferecer_so_texto(false);
        self.a.parar(FORMATAR);
    }
    /// Alguém quer um formato que se prometeu. A área de transferência está aberta por ele.
    pub fn pedido(&mut self, formato: u32) {
        let quem = self.a.leitor();
        // O gesto só vale se veio depois da última promessa: assim, quem lê a cada aviso de mudança não aproveita o Ctrl+C ou o clique
        // que provocou a cópia.
        let gesto = self.desde_gesto() < GESTO_MS && self.a.gesto() >= self.prometido;
        let Some(a) = &mut self.atual else { return };
        let Some((_, dados)) = a.formatos.iter().find(|f| f.0 == formato) else { return };
        let exe = quem.exe.as_deref().unwrap_or("");
        let regra = self.permissoes.lock().ok().and_then(|p| p.regra(exe));
        let monitor = regra == Some(Regra::Monitor);
        let vezes = a.lidos.entry((exe.to_lowercase(), formato)).or_insert(0);
        *vezes += 1;
        if !pode_ler(&quem, regra, gesto, *vezes, &a.origem, || self.a.em_uso(&quem)) {
            return (self.avisar)(Evento::Barrado(quem.exe));
        }
        if !self.a.entregar(formato, dados) {
            return;
        }
        if gesto {
            self.sozinhas = 0;
        }
        self.a.relogio(REARMAR, if monitor { RECOLHER_MS } else { recolher_em(self.sozinhas) });
        if !monitor && !gesto && !self.contada {
            (self.sozinhas, self.contada) = (self.sozinhas + 1, true);
        }
    }
    /// Depois de entregar, recolhe os dados e volta à promessa.
    fn rearmar(&mut self) {
        if !self.a.minha() {
            return self.a.parar(REARMAR);
        }
        // Você ainda está colando.
        if self.desde_gesto() < COLANDO_MS || !self.a.abrir() {
            return self.a.relogio(REARMAR, 200);
        }
        self.a.parar(REARMAR);
        self.prometer();
        self.a.fechar();
    }
    fn expirar(&mut self) {
        if !self.a.minha() {
            return self.a.parar(EXPIRAR);
        }
        if !self.a.abrir() {
            return self.a.relogio(EXPIRAR, 20);
        }
        self.a.parar(EXPIRAR);
        self.atual = None;
        self.a.esvaziar();
        self.a.fechar();
    }
    /// Põe um item do histórico na área de transferência.
    pub fn por(&mut self, c: Copia) {
        self.escolhida = Some((c, self.a.agora()));
        self.entrar();
    }
    fn entrar(&mut self) {
        self.a.parar(POR);
        let Some((c, desde)) = self.escolhida.take() else { return };
        if !self.dono_responde() || !self.abrir(20) {
            if self.a.agora().saturating_sub(desde) >= ENTRAR_MS {
                return (self.avisar)(Evento::NaoEntrou);
            }
            self.escolhida = Some((c, desde));
            return self.a.relogio(POR, 50);
        }
        // O que se acabou de copiar entra no histórico antes de dar lugar.
        if self.a_tomar && !self.a.minha() {
            self.tomar();
        }
        for r in [EXPIRAR, REARMAR, CAPTURAR, FORMATAR] {
            self.a.parar(r);
        }
        self.oferecer_so_texto(false);
        let formatos = c.0.into_iter().map(|(n, d)| (self.a.formato(&n), d)).filter(|f| f.0 != 0).collect();
        (self.atual, self.alheia, self.a_tomar, self.sozinhas) = (Some(Atual::nova(formatos, String::new())), None, false, 0);
        self.prometer();
        self.a.fechar();
        (self.avisar)(Evento::Pronto);
    }
}

#[cfg(test)]
#[path = "regras_provas.rs"]
mod provas;
