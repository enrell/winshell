//! Testes de tela sem tela: o programa roda na memória, seguindo um roteiro, e tira fotos. Não abre janela, não usa o
//! mouse, o teclado nem a área de transferência de ninguém. Só existe em compilações de teste (sem `--release`).
//!
//! `programa --roteiro "tamanho 1280 800; assenta; foto a.png; clique_em Downloads; assenta; foto b.png"`, ou o caminho de um arquivo com um comando por linha.
//!
//! Os testes automáticos usam o mesmo `Palco` por dentro: mandam comandos, leem o que está à vista e soltam o `macaco`.
use super::{aparencia::Aparencia, base::*, desenho::ESCRITOS, janela::*, quadro::*, Pixels};
use crate::transferencia::ensaio;
use std::time::{Duration, Instant};
use windows::{core::Result, Win32::Graphics::Direct2D::*};

/// O roteiro passado na linha de comando.
pub fn pedido() -> Option<String> {
    let mut a = std::env::args().skip_while(|a| a != "--roteiro");
    a.next()?;
    let r = a.next()?;
    Some(std::fs::read_to_string(&r).unwrap_or(r))
}

/// Onde o programa roda: uma tela de mentira, com o relógio na mão do teste.
/// Em um teste, crie o palco antes do programa: a placa de vídeo tem de ser a última a sair.
pub struct Palco {
    n: Nucleo,
    pub ap: Aparencia,
    tam: (f32, f32),
    dpi: f32,
    mems: Option<(ID2D1Bitmap1, ID2D1Bitmap1)>,
    agora: f64,
    normal: bool,
    executar: bool,
    quadros: u32,
    gasto: Duration,
    /// O que o programa pediu para fazer fora do quadro, na ordem. Nada disso acontece.
    pub pedidos: Vec<&'static str>,
    /// O que o último quadro escreveu, e se saiu cortado.
    escritos: Vec<(String, bool)>,
    /// Textos que são da pessoa, como o nome de uma pasta: podem estar em qualquer idioma.
    pub da_pessoa: Vec<String>,
    /// Comandos que não deram certo.
    falhas: Vec<String>,
    /// Conta na saída o que acontece: o roteiro da linha de comando.
    fala: bool,
}
impl Drop for Palco {
    fn drop(&mut self) {
        self.mems = None;
        encerrar();
    }
}
impl Palco {
    /// Para um teste: tamanho e tipo da janela do programa, movimento ligado, preferências e área de transferência só deste processo.
    pub fn novo(op: Opcoes) -> Palco {
        crate::tela::preferencias_de_teste();
        let _ = crate::tela::iniciar();
        Palco::montar(op)
    }
    fn montar(op: Opcoes) -> Palco {
        ensaio::com(None);
        Palco {
            n: Nucleo::default(),
            ap: Aparencia::default(),
            tam: (op.l, op.a),
            dpi: 96.0,
            mems: None,
            agora: 0.0,
            normal: op.tipo == Tipo::Normal,
            executar: false,
            quadros: 0,
            gasto: Duration::ZERO,
            pedidos: vec![],
            escritos: vec![],
            da_pessoa: vec![],
            falhas: vec![],
            fala: false,
        }
    }
    fn passar(&mut self, app: &mut dyn App, ev: Option<Evento>) -> Result<()> {
        let e = self.dpi / 96.0;
        if self.mems.is_none() {
            self.mems = Some(memoria((self.tam.0 * e) as u32, (self.tam.1 * e) as u32, self.dpi)?);
        }
        let Some(alvo) = self.mems.as_ref().map(|m| m.0.clone()) else { return Ok(()) };
        let (d, t, area) = (desenhista()?, Instant::now(), ret(0.0, 0.0, self.tam.0, self.tam.1));
        self.n.ativa = true;
        if ev.is_none() {
            ESCRITOS.set(Some(std::mem::take(&mut self.escritos)).map(|mut v| {
                v.clear();
                v
            }));
        }
        let r = passagem(app, &mut self.n, &d, &alvo, self.dpi, area, self.ap, self.agora, Punho { h: Default::default() }, self.normal, ev);
        if let Some(v) = ESCRITOS.take() {
            self.escritos = v;
        }
        r?;
        if ev.is_none() {
            self.quadros += 1;
            self.gasto += t.elapsed();
        }
        for (nome, f) in std::mem::take(&mut self.n.tarefas) {
            self.pedidos.push(nome);
            if self.fala {
                println!("depois: {nome}{}", if self.executar { "" } else { " (não executado)" });
            }
            if self.executar {
                f(Punho { h: Default::default() });
            }
        }
        Ok(())
    }
    /// Um quadro de 1/60 s no relógio do teste.
    fn quadro(&mut self, app: &mut dyn App) -> Result<()> {
        self.agora += 1.0 / 60.0;
        self.passar(app, None)
    }
    fn assentar(&mut self, app: &mut dyn App) -> Result<()> {
        self.quadro(app)?;
        self.quadro(app)?;
        for _ in 0..240 {
            if !self.n.animando {
                break;
            }
            self.quadro(app)?;
        }
        Ok(())
    }
    fn evento(&mut self, app: &mut dyn App, e: Evento) -> Result<()> {
        self.passar(app, Some(e))?;
        if self.fala && !self.n.consumiu && matches!(e, Evento::Tecla { .. }) {
            println!("tecla sem uso: {e:?}");
        }
        self.quadro(app)
    }
    fn mover(&mut self, app: &mut dyn App, p: Option<(f32, f32)>) -> Result<()> {
        self.n.rato = p;
        self.quadro(app)
    }
    fn clicar(&mut self, app: &mut dyn App, p: (f32, f32), botao: u8, vezes: u8) -> Result<()> {
        self.clicar_se(app, p, botao, vezes, &|_| true)
    }
    /// O mesmo, se `pode` aceitar quem está por cima na hora de cada clique: a peça escolhida pode ter andado, e outra ter entrado no lugar.
    fn clicar_se(&mut self, app: &mut dyn App, p: (f32, f32), botao: u8, vezes: u8, pode: &dyn Fn(&str) -> bool) -> Result<()> {
        self.mover(app, Some(p))?;
        for i in 0..vezes {
            if !self.achar_em(p).is_none_or(pode) {
                break;
            }
            self.evento(app, Evento::Aperta { botao, duplo: i == 1 })?;
            self.evento(app, Evento::Solta { botao })?;
        }
        Ok(())
    }
    fn arrastar(&mut self, app: &mut dyn App, a: (f32, f32), b: (f32, f32)) -> Result<()> {
        self.arrastar_se(app, a, b, &|_| true)
    }
    fn arrastar_se(&mut self, app: &mut dyn App, a: (f32, f32), b: (f32, f32), pode: &dyn Fn(&str) -> bool) -> Result<()> {
        self.mover(app, Some(a))?;
        if !self.achar_em(a).is_none_or(pode) {
            return Ok(());
        }
        self.evento(app, Evento::Aperta { botao: 0, duplo: false })?;
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            self.mover(app, Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)))?;
        }
        self.evento(app, Evento::Solta { botao: 0 })
    }
    fn teclar(&mut self, app: &mut dyn App, t: Tecla, m: Mods, repete: bool) -> Result<()> {
        let antes = std::mem::replace(&mut self.n.mods, m);
        self.evento(app, Evento::Tecla { tecla: t, repete })?;
        self.n.mods = antes;
        self.quadro(app)
    }
    /// A peça com este nome, sem diferenciar maiúsculas; não havendo, uma que o contenha. Ganha a que está por cima.
    fn achar(&self, nome: &str) -> Option<&Zona> {
        let l = nome.to_lowercase();
        let z = &self.n.zonas;
        z.iter().rev().find(|z| z.nome.to_lowercase() == l).or_else(|| z.iter().rev().find(|z| z.nome.to_lowercase().contains(&l)))
    }
    fn falhou(&mut self, t: String) {
        if self.fala {
            println!("{t}");
        }
        self.falhas.push(t);
    }
    /// A foto deste instante, como ela sairia na tela, com um fundo colorido atrás do vidro.
    pub fn pixels(&mut self, app: &mut dyn App) -> Result<Pixels> {
        self.quadro(app)?;
        let Some((alvo, copia)) = &self.mems else { return Ok(Pixels { l: 0, a: 0, dados: vec![] }) };
        let mut px = super::imagem::ler_de_volta(alvo, copia)?;
        let (largura, altura) = (px.l, px.a);
        // Atrás do vidro, uma faixa de cores fortes: o pior caso para a leitura.
        for (i, p) in px.dados.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as u32 % largura, i as u32 / largura);
            let k = (x as f32 / largura as f32 + y as f32 / altura as f32) * 1.99;
            let c = [MARINHO, CORAL, VERDE, VIOLETA, AZUL];
            let c = c[k as usize].misturar(c[k as usize + 1], k.fract());
            let r = 255 - p[3] as u32;
            for (v, f) in p.iter_mut().zip([c.b, c.g, c.r]) {
                *v = (*v as u32 + (f * r as f32) as u32).min(255) as u8;
            }
            p[3] = 255;
        }
        Ok(px)
    }

    /// Um comando do roteiro.
    fn comando(&mut self, app: &mut dyn App, linha: &str) -> Result<()> {
        let (c, resto) = linha.split_once(' ').unwrap_or((linha, ""));
        let resto = resto.trim();
        let n: Vec<f32> = resto.split_whitespace().map_while(|v| v.parse().ok()).collect();
        let num = |i: usize| n.get(i).copied();
        let ponto = (num(0).unwrap_or(0.0), num(1).unwrap_or(0.0));
        match c {
            "tamanho" => {
                (self.tam, self.mems) = (ponto, None);
                self.quadro(app)?;
            }
            "escala" => {
                let e = num(0).unwrap_or(1.0);
                ESCALA_DE_TESTE.with(|t| t.set(e));
                (self.dpi, self.mems) = (96.0 * e, None);
                self.quadro(app)?;
            }
            "vidro" => self.ap.vidro = resto == "1",
            "movimento" => self.ap.movimento = resto == "1",
            "cor" => self.ap.destaque = Cor::hex(u32::from_str_radix(resto, 16).unwrap_or(0xffd21f)),
            "cantos" => self.ap.cantos = ponto.0,
            "parede" => match super::parede::de_arquivo(std::path::Path::new(resto)) {
                Some(c) => {
                    println!("{c:06x?}");
                    super::temas::por_parede(c);
                    self.ap.tema = super::temas::PAREDE;
                    self.ap.destaque = super::AMARELO;
                }
                None => self.falhou(format!("NAO ABRI: {resto}")),
            },
            "tema" => {
                self.ap.tema = (ponto.0 as usize).min(super::temas::TEMAS.len() - 1);
                self.ap.destaque = super::temas::TEMAS[self.ap.tema].destaque();
            }
            "maximizada" => self.n.maximizada = resto == "1",
            // Libera o que o programa pede para fazer fora do quadro (diálogos do Windows, abrir arquivos). Use com cuidado.
            "executar" => self.executar = resto == "1",
            "rato" => self.mover(app, Some(ponto))?,
            "sai" => self.mover(app, None)?,
            "clique" => self.clicar(app, ponto, 0, 1)?,
            "duplo" => self.clicar(app, ponto, 0, 2)?,
            "direito" => self.clicar(app, ponto, 1, 1)?,
            "meio" => self.clicar(app, ponto, 2, 1)?,
            "clique_em" | "duplo_em" | "direito_em" | "meio_em" | "rato_em" => match self.achar(resto).map(|z| z.ret.meio()) {
                Some(p) => match c {
                    "clique_em" => self.clicar(app, p, 0, 1)?,
                    "duplo_em" => self.clicar(app, p, 0, 2)?,
                    "direito_em" => self.clicar(app, p, 1, 1)?,
                    "meio_em" => self.clicar(app, p, 2, 1)?,
                    _ => self.mover(app, Some(p))?,
                },
                None => self.falhou(format!("NAO ACHEI: {resto}")),
            },
            // Com um 2 no fim é o segundo aperto de um duplo: entre um e outro, a tela pode ter mudado.
            "aperta" => {
                self.mover(app, Some(ponto))?;
                self.evento(app, Evento::Aperta { botao: 0, duplo: num(2) == Some(2.0) })?;
            }
            "solta" => {
                self.mover(app, Some(ponto))?;
                self.evento(app, Evento::Solta { botao: 0 })?;
            }
            "arrasta" => self.arrastar(app, ponto, (num(2).unwrap_or(0.0), num(3).unwrap_or(0.0)))?,
            "roda" => {
                self.mover(app, Some(ponto))?;
                self.evento(app, Evento::Roda(num(2).unwrap_or(-1.0)))?;
            }
            "mods" => self.n.mods = Mods { ctrl: resto.contains("ctrl"), shift: resto.contains("shift"), alt: resto.contains("alt") },
            // `repete` é a tecla que continua apertada.
            "tecla" | "repete" => match atalho(resto) {
                Some((t, m)) => self.teclar(app, t, m, c == "repete")?,
                None => self.falhou(format!("TECLA DESCONHECIDA: {resto}")),
            },
            "texto" => {
                for l in resto.chars() {
                    self.evento(app, Evento::Letra(l))?;
                }
            }
            // Como no teclado: a letra vem logo depois da tecla, e só se ninguém a usou.
            "digita" => {
                for l in resto.chars() {
                    self.n.mods = Mods { shift: l.is_uppercase(), ..Mods::NADA };
                    // O número da tecla dos sinais muda de um teclado para outro: deles vem só a letra.
                    let com_tecla = l == ' ' || l.is_ascii_alphanumeric();
                    if com_tecla {
                        self.passar(app, Some(Evento::Tecla { tecla: Tecla::de(l), repete: false }))?;
                    }
                    if !(com_tecla && self.n.consumiu) {
                        self.passar(app, Some(Evento::Letra(l)))?;
                    }
                    self.n.mods = Mods::NADA;
                    self.quadro(app)?;
                }
            }
            // Espera de verdade, para o que acontece em outras linhas de execução.
            "espera" => {
                let fim = Instant::now() + Duration::from_millis(ponto.0 as u64);
                while Instant::now() < fim {
                    self.quadro(app)?;
                    std::thread::sleep(Duration::from_millis(16));
                }
            }
            // Passa o tempo só no relógio do teste: avisos que somem, menus que abrem sozinhos.
            "passa" => {
                let fim = self.agora + ponto.0 as f64 / 1000.0;
                while self.agora < fim {
                    self.quadro(app)?;
                }
            }
            "assenta" => self.assentar(app)?,
            "foto" => {
                self.pixels(app)?.gravar_png(std::path::Path::new(resto))?;
                println!("foto {resto}");
            }
            "zonas" => {
                for z in &self.n.zonas {
                    println!("{:?} \"{}\" {:.0} {:.0} {:.0} {:.0}", z.papel, z.nome, z.ret.x, z.ret.y, z.ret.l, z.ret.a);
                }
            }
            "tempo" => {
                println!("{} quadros, {:.2} ms cada", self.quadros, self.gasto.as_secs_f64() * 1000.0 / self.quadros.max(1) as f64);
                (self.quadros, self.gasto) = (0, Duration::ZERO);
            }
            _ => self.falhou(format!("COMANDO DESCONHECIDO: {c}")),
        }
        Ok(())
    }

    // Para os testes automáticos -----------------------------------------------------------------------------------------------
    /// Corre comandos separados por `;` ou linha. Um nome que não está à vista derruba o teste.
    #[track_caller]
    pub fn mandar(&mut self, app: &mut dyn App, roteiro: &str) {
        if self.quadros == 0 {
            self.quadro(app).unwrap_or_else(|e| panic!("{e}"));
        }
        for l in linhas(roteiro) {
            self.comando(app, l).unwrap_or_else(|e| panic!("{l}: {e}"));
            if let Some(f) = self.falhas.pop() {
                panic!("{f}\nÀ vista: {:?}", self.nomes());
            }
        }
    }
    /// O nome de tudo que dá para tocar agora, de baixo para cima.
    pub fn nomes(&self) -> Vec<&str> {
        self.n.zonas.iter().map(|z| &*z.nome).filter(|n| !n.is_empty()).collect()
    }
    /// Nome, lugar e papel de tudo o que dá para tocar agora, de baixo para cima.
    pub fn pecas(&self) -> impl DoubleEndedIterator<Item = (&str, Ret, Papel)> {
        self.n.zonas.iter().map(|z| (&*z.nome, z.ret, z.papel))
    }
    /// Tudo o que está escrito na tela.
    pub fn textos(&self) -> Vec<&str> {
        self.escritos.iter().map(|t| &*t.0).collect()
    }
    /// O que não coube e saiu com reticências.
    pub fn cortados(&self) -> Vec<&str> {
        // O que é da pessoa, como o nome de um disco, pode não caber; o que é do programa, não.
        self.escritos.iter().filter(|t| t.1 && !self.da_pessoa.iter().any(|d| *d == *t.0)).map(|t| &*t.0).collect()
    }
    /// Há uma peça com exatamente este nome?
    pub fn tem(&self, nome: &str) -> bool {
        self.n.zonas.iter().any(|z| &*z.nome == nome)
    }
    /// Onde está e em que estado, pela mesma busca de `clique_em`.
    pub fn peca(&self, nome: &str) -> Option<(Ret, Estado)> {
        self.achar(nome).map(|z| (z.ret, z.estado.clone()))
    }
    /// O nome da peça que o teclado aciona.
    pub fn foco(&self) -> Option<&str> {
        self.n.zonas.iter().find(|z| z.id == self.n.foco).map(|z| &*z.nome)
    }
    pub fn cursor(&self) -> Cursor {
        self.n.cursor
    }
    pub fn animando(&self) -> bool {
        self.n.animando
    }
    /// O que não pode acontecer em tela nenhuma: peça que o teclado ou um leitor de tela alcança sem nome, com medida inválida, duas
    /// peças com a mesma identidade, em que o clique em uma vai para a outra, ou um texto do programa que ficou em inglês.
    pub fn defeitos(&self) -> Vec<String> {
        let mut v = vec![];
        let nomes = self.n.zonas.iter().map(|z| &*z.nome);
        // Uma frase montada com " · " ou ": " pode trazer só um pedaço sem tradução, ou um pedaço que é da pessoa.
        let da_pessoa = |x: &str| self.da_pessoa.iter().any(|d| d == x.trim());
        for t in self.textos().into_iter().chain(nomes).filter(|t| !da_pessoa(t)) {
            for p in t.split(" · ").flat_map(|p| p.split(": ")).chain([t]).filter(|p| !da_pessoa(p)) {
                if let Some(certo) = crate::idioma::sem_traduzir(p.trim()) {
                    v.push(format!("sem tradução: \"{p}\" em \"{t}\" devia ser \"{certo}\""));
                }
            }
        }
        let mut vistos = std::collections::HashMap::new();
        for z in &self.n.zonas {
            let r = z.ret;
            if ![r.x, r.y, r.l, r.a].iter().all(|x| x.is_finite()) || r.l < 0.0 || r.a < 0.0 {
                v.push(format!("medida inválida: {:?} \"{}\" {r:?}", z.papel, z.nome));
            }
            if matches!(z.papel, Papel::Area | Papel::Titulo) {
                continue;
            }
            if z.nome.trim().is_empty() {
                v.push(format!("sem nome: {:?} em {r:?}", z.papel));
            }
            if let Some(outra) = vistos.insert(z.id, z) {
                v.push(format!("mesma identidade: \"{}\" em {:?} e \"{}\" em {r:?}", outra.nome, outra.ret, z.nome));
            }
        }
        v
    }
    /// Mexe em tudo ao acaso, mas sempre igual para a mesma semente: cliques, arrastes, teclas, letras, rodas e tamanhos de janela.
    /// Um pânico do programa conta os últimos gestos; um defeito de tela derruba o teste na hora.
    /// `MACACO=20` no ambiente faz vinte vezes mais gestos: uma busca demorada, para rodar à mão.
    #[track_caller]
    pub fn macaco(&mut self, app: &mut dyn App, semente: u32, gestos: u32) {
        self.macaco_em(app, semente, gestos, |_| true);
    }
    /// O mesmo, sem tocar nas peças que `pode` recusar pelo nome.
    #[track_caller]
    pub fn macaco_em(&mut self, app: &mut dyn App, semente: u32, gestos: u32, pode: impl Fn(&str) -> bool) {
        struct Diario(Vec<String>);
        impl Drop for Diario {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    let n = self.0.len().saturating_sub(12);
                    eprintln!("os últimos gestos do macaco: {:#?}", &self.0[n..]);
                }
            }
        }
        let (mut diario, mut s) = (Diario(vec![]), semente.wrapping_mul(0x9E37_79B9) | 1);
        let original = self.tam;
        let vezes = std::env::var("MACACO").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        for i in 0..gestos * vezes {
            let mut sorte = |n: u32| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                (s >> 3) % n.max(1)
            };
            let zonas: Vec<(String, (f32, f32))> = self.n.zonas.iter().filter(|z| z.papel != Papel::Titulo && pode(&z.nome)).map(|z| (z.nome.to_string(), z.ret.meio())).collect();
            let solto = (sorte(self.tam.0 as u32) as f32, sorte(self.tam.1 as u32) as f32);
            let (nome, alvo) = match zonas.len() {
                0 => (String::new(), solto),
                n => zonas[sorte(n as u32) as usize].clone(),
            };
            let livre = self.achar_em(solto).is_none_or(&pode);
            let gesto = sorte(100);
            diario.0.push(format!("{i}: {gesto} em \"{nome}\" {alvo:?}, solto {solto:?}"));
            let r = match gesto {
                0..=44 => self.clicar_se(app, alvo, 0, 1, &pode),
                45..=49 => self.clicar_se(app, alvo, 0, 2, &pode),
                50..=55 => self.clicar_se(app, alvo, 1, 1, &pode),
                56..=57 => self.clicar_se(app, alvo, 2, 1, &pode),
                58..=61 if livre => self.clicar_se(app, solto, 0, 1, &pode),
                62..=66 if livre => self.arrastar_se(app, alvo, solto, &pode),
                67..=72 => self.mover(app, Some(alvo)).and_then(|_| self.evento(app, Evento::Roda([-3.0, -1.0, 1.0, 3.0][sorte(4) as usize]))),
                73..=89 => {
                    const T: [&str; 27] = [
                        "tab", "tab", "shift+tab", "enter", "espaco", "esc", "esc", "esq", "dir", "cima", "baixo", "baixo", "inicio", "fim", "pgup", "pgdn", "apaga", "ctrl+a",
                        "ctrl+c", "ctrl+v", "ctrl+x", "ctrl+z", "ctrl+f", "shift+dir", "f2", "f5", "menu",
                    ];
                    let t = T[sorte(T.len() as u32) as usize];
                    // Enter e Espaço acionam quem está com o foco.
                    let foco = self.n.zonas.iter().find(|z| z.id == self.n.foco).is_none_or(|z| pode(&z.nome));
                    diario.0.push(format!("{i}: tecla {t}"));
                    match atalho(t) {
                        Some((t, m)) if foco => self.teclar(app, t, m, sorte(4) == 0),
                        _ => Ok(()),
                    }
                }
                90..=94 => {
                    let l = ['a', 'e', 'o', 'ç', '1', '0', '.', ' ', '🎵', '"', '\\', 'w'][sorte(12) as usize];
                    self.evento(app, Evento::Letra(l))
                }
                95 => {
                    let k = [0.6, 0.8, 1.0, 1.0, 1.4][sorte(5) as usize];
                    (self.tam, self.mems) = (((original.0 * k).round(), (original.1 * k).round()), None);
                    self.quadro(app)
                }
                96..=97 => self.mover(app, None),
                _ => self.assentar(app),
            };
            r.unwrap_or_else(|e| panic!("{e}"));
            let d = self.defeitos();
            assert!(d.is_empty(), "{d:#?}");
        }
        (self.tam, self.mems) = (original, None);
        let _ = self.quadro(app);
    }
    /// O nome da peça sob o ponto.
    fn achar_em(&self, p: (f32, f32)) -> Option<&str> {
        self.n.zonas.iter().rev().find(|z| z.ret.contem(p)).map(|z| &*z.nome)
    }
}
fn linhas(r: &str) -> impl Iterator<Item = &str> {
    r.split(['\n', ';']).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Corre o roteiro da linha de comando. Comandos separados por `;` ou linha.
pub fn correr(op: Opcoes, app: &mut dyn App, roteiro: &str) -> Result<()> {
    let mut p = Palco::montar(op);
    p.fala = true;
    p.quadro(app)?;
    for l in linhas(roteiro) {
        p.comando(app, l)?;
    }
    Ok(())
}
/// `ctrl+shift+a`, `f5`, `enter`.
fn atalho(t: &str) -> Option<(Tecla, Mods)> {
    let (mut m, mut r) = (Mods::NADA, None);
    for x in t.split('+') {
        match x.to_lowercase().as_str() {
            "ctrl" => m.ctrl = true,
            "shift" => m.shift = true,
            "alt" => m.alt = true,
            x => r = tecla(x),
        }
    }
    Some((r?, m))
}
fn tecla(x: &str) -> Option<Tecla> {
    Some(match x {
        "enter" => Tecla::ENTER,
        "esc" => Tecla::ESC,
        "espaco" => Tecla::ESPACO,
        "tab" => Tecla::TAB,
        "apaga" => Tecla::APAGA,
        "delete" | "del" => Tecla::DELETE,
        "insert" => Tecla::INSERT,
        "esq" => Tecla::ESQ,
        "dir" => Tecla::DIR,
        "cima" => Tecla::CIMA,
        "baixo" => Tecla::BAIXO,
        "inicio" => Tecla::INICIO,
        "fim" => Tecla::FIM,
        "pgup" => Tecla::PGUP,
        "pgdn" => Tecla::PGDN,
        "menu" => Tecla::MENU,
        "mais" => Tecla::MAIS,
        "menos" => Tecla::MENOS,
        _ => match x.strip_prefix('f').and_then(|n| n.parse().ok()) {
            Some(n) => Tecla::f(n),
            None => {
                let mut c = x.chars();
                Tecla::de(c.next().filter(|_| c.next().is_none())?)
            }
        },
    })
}

#[cfg(test)]
mod testes {
    use super::{super::*, *};

    /// Um programa com um pouco de tudo: botão, campo, chave, pergunta e uma peça que some com o ponteiro.
    #[derive(Default)]
    struct Prova {
        cliques: u32,
        campo: Campo,
        ligada: bool,
        pergunta: bool,
        resposta: Option<usize>,
        esconde: bool,
    }
    impl App for Prova {
        fn quadro(&mut self, q: &mut Quadro) {
            if q.botao(id("somar"), ret(20.0, 60.0, 120.0, 36.0), "Somar", Botao::Comum) {
                self.cliques += 1;
                q.depois("contar", |_| panic!("no palco nada acontece de verdade"));
            }
            q.campo(id("nome"), ret(20.0, 110.0, 200.0, 36.0), &mut self.campo, &OpcoesCampo { dica: "Nome", ..Default::default() });
            if q.chave(id("chave"), ret(20.0, 160.0, 200.0, 36.0), "Chave", self.ligada) {
                self.ligada = !self.ligada;
            }
            if q.tocar(id("vazio"), ret(300.0, 60.0, 80.0, 80.0), Papel::Area, "").sobre {
                q.cursor(if self.esconde { Cursor::Nenhum } else { Cursor::Mira });
            }
            if self.pergunta {
                if let Some(r) = q.dialogo(id("d"), "Apagar?", "Não tem volta.", &[("Apagar", Botao::Perigo), ("Guardar", Botao::Comum), ("Cancelar", Botao::Leve)]) {
                    (self.pergunta, self.resposta) = (false, Some(r));
                }
            }
        }
    }
    fn palco() -> Palco {
        Palco::novo(Opcoes { l: 480.0, a: 320.0, ..Default::default() })
    }
    #[test]
    fn o_palco_clica_digita_e_ve() {
        let mut p = palco();
        let mut a = Prova::default();
        p.mandar(&mut a, "clique_em somar; clique_em Somar; clique_em Chave; clique_em Nome; texto olá; rato 340 100");
        assert_eq!((a.cliques, a.ligada, a.campo.texto()), (2, true, "olá"));
        assert_eq!((p.pedidos.as_slice(), p.cursor()), (["contar", "contar"].as_slice(), Cursor::Mira));
        assert_eq!(p.peca("Chave").unwrap().1, Estado::Ligado(true));
        assert!(p.tem("Somar") && !p.tem("somar") && p.defeitos().is_empty());
        let px = p.pixels(&mut a).unwrap();
        assert_eq!((px.l, px.a), (480, 320));
        p.mandar(&mut a, "escala 1.5; tamanho 400 300");
        assert_eq!((p.pixels(&mut a).unwrap().l, p.pixels(&mut a).unwrap().a), (600, 450));
        p.mandar(&mut a, "escala 1");
    }
    #[test]
    #[should_panic(expected = "NAO ACHEI: Sair")]
    fn nome_errado_derruba_o_teste() {
        let mut p = palco();
        p.mandar(&mut Prova::default(), "assenta; clique_em Sair");
    }
    /// Enter vale pelo primeiro botão, a não ser que o teclado esteja em outro; Esc e clicar fora valem pelo último.
    #[test]
    fn a_pergunta_obedece_ao_botao_escolhido() {
        for (gesto, r) in [("tecla enter", 0), ("tecla esc", 2), ("clique 4 300", 2), ("clique_em Guardar", 1), ("tecla tab; tecla enter", 0), ("tecla tab; tecla tab; tecla enter", 1), ("tecla tab; tecla tab; tecla espaco", 1), ("tecla shift+tab; tecla enter", 2)] {
            let mut p = palco();
            let mut a = Prova { pergunta: true, ..Default::default() };
            p.mandar(&mut a, &format!("assenta; {gesto}"));
            assert_eq!(a.resposta, Some(r), "{gesto}");
            assert_eq!(a.cliques, 0, "{gesto}: o que está atrás não recebe nada");
        }
    }
    /// Quem segura o Enter em "Apagar" não pode confirmar a pergunta que ele mesmo abriu.
    #[test]
    fn a_tecla_que_abriu_a_pergunta_nao_responde() {
        for t in ["repete enter", "repete esc", "repete espaco", "tecla tab; repete enter; repete espaco"] {
            let mut p = palco();
            let mut a = Prova { pergunta: true, ..Default::default() };
            p.mandar(&mut a, &format!("assenta; {t}; repete enter"));
            assert!(a.pergunta && a.resposta.is_none(), "{t}");
            p.mandar(&mut a, "tecla enter");
            assert_eq!(a.resposta, Some(0), "{t}");
        }
    }
    #[test]
    fn recortar_nao_perde_nada() {
        let mut p = palco();
        let mut a = Prova::default();
        // Sem seleção, recortar não mexe no texto nem no que já estava copiado.
        p.mandar(&mut a, "clique_em Nome; texto abc");
        ensaio::com(Some("de antes"));
        for t in ["shift+delete", "ctrl+x", "ctrl+c"] {
            p.mandar(&mut a, &format!("tecla {t}"));
            assert_eq!((a.campo.texto(), janela::colar().as_deref()), ("abc", Some("de antes")), "{t}");
        }
        // Com a área de transferência presa por outro programa, o texto fica onde está.
        ensaio::presa();
        for t in ["shift+delete", "ctrl+x"] {
            p.mandar(&mut a, &format!("tecla ctrl+a; tecla {t}"));
            assert_eq!(a.campo.texto(), "abc", "{t}");
        }
        // Livre, recorta, cola e desfaz.
        ensaio::com(None);
        p.mandar(&mut a, "tecla ctrl+a; tecla ctrl+x");
        assert_eq!((a.campo.texto(), janela::colar().as_deref()), ("", Some("abc")));
        p.mandar(&mut a, "tecla ctrl+v; tecla shift+insert");
        assert_eq!(a.campo.texto(), "abcabc");
        p.mandar(&mut a, "tecla ctrl+a; tecla shift+delete; tecla ctrl+z");
        assert_eq!((a.campo.texto(), janela::colar().as_deref()), ("abcabc", Some("abcabc")));
    }
    #[test]
    fn com_a_pergunta_aberta_o_tab_nao_sai_dela() {
        let mut p = palco();
        let mut a = Prova { pergunta: true, ..Default::default() };
        p.mandar(&mut a, "assenta");
        for esperado in ["Apagar", "Guardar", "Cancelar", "Apagar"] {
            p.mandar(&mut a, "tecla tab");
            assert_eq!(p.foco(), Some(esperado));
        }
        // Fechada, o resto da janela volta a ser alcançado.
        p.mandar(&mut a, "tecla esc; tecla tab");
        assert_eq!(p.foco(), Some("Somar"));
    }
    #[test]
    fn o_macaco_nao_derruba_as_pecas_comuns() {
        for s in 1..4 {
            let mut p = palco();
            let mut a = Prova { pergunta: s == 2, esconde: s == 3, ..Default::default() };
            p.macaco(&mut a, s, 400);
        }
    }
}
