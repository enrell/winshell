//! Testes de tela sem tela: o programa roda na memória, seguindo um roteiro, e tira fotos. Não abre janela, não usa o
//! mouse nem o teclado de ninguém. Só existe em compilações de teste (sem `--release`).
//!
//! `programa --roteiro "tamanho 1280 800; assenta; foto a.png; clique_em Downloads; assenta; foto b.png"`, ou o caminho de um arquivo com um comando por linha.
use std::time::{Duration, Instant};
use windows::{core::Result, Win32::Graphics::Direct2D::*};
use super::{aparencia::Aparencia, base::*, janela::*, quadro::*};

/// O roteiro passado na linha de comando.
pub fn pedido() -> Option<String> { let mut a = std::env::args().skip_while(|a| a != "--roteiro"); a.next()?; let r = a.next()?; Some(std::fs::read_to_string(&r).unwrap_or(r)) }

struct Palco<'a> { app: &'a mut dyn App, n: Nucleo, ap: Aparencia, tam: (f32, f32), dpi: f32, mems: Option<(ID2D1Bitmap1, ID2D1Bitmap1)>, agora: f64, normal: bool, executar: bool, quadros: u32, gasto: Duration }
impl Palco<'_> {
    fn passar(&mut self, ev: Option<Evento>) -> Result<()> {
        let e = self.dpi / 96.0; if self.mems.is_none() { self.mems = Some(memoria((self.tam.0 * e) as u32, (self.tam.1 * e) as u32, self.dpi)?); } let Some(alvo) = self.mems.as_ref().map(|m| m.0.clone()) else { return Ok(()) }; let d = desenhista()?; let t = Instant::now(); self.n.ativa = true;
        passagem(self.app, &mut self.n, &d, &alvo, self.dpi, ret(0.0, 0.0, self.tam.0, self.tam.1), self.ap, self.agora, Punho { h: Default::default() }, self.normal, ev)?; if ev.is_none() { self.quadros += 1; self.gasto += t.elapsed(); }
        for (nome, f) in std::mem::take(&mut self.n.tarefas) { if self.executar { println!("depois: {nome}"); f(Punho { h: Default::default() }); } else { println!("depois: {nome} (não executado)"); } } Ok(())
    }
    /// Um quadro de 1/60 s no relógio do teste.
    fn quadro(&mut self) -> Result<()> { self.agora += 1.0 / 60.0; self.passar(None) }
    fn assentar(&mut self) -> Result<()> { self.quadro()?; self.quadro()?; for _ in 0..240 { if !self.n.animando { break; } self.quadro()?; } Ok(()) }
    fn evento(&mut self, e: Evento) -> Result<()> { self.passar(Some(e))?; if !self.n.consumiu && matches!(e, Evento::Tecla { .. }) { println!("tecla sem uso: {e:?}"); } self.quadro() }
    fn clicar(&mut self, p: (f32, f32), botao: u8, vezes: u8) -> Result<()> { self.n.rato = Some(p); self.quadro()?; for i in 0..vezes { self.evento(Evento::Aperta { botao, duplo: i == 1 })?; self.evento(Evento::Solta { botao })?; } Ok(()) }
    fn achar(&self, nome: &str) -> Option<(f32, f32)> { let l = nome.to_lowercase(); let z = &self.n.zonas; z.iter().rev().find(|z| z.nome.to_lowercase() == l).or_else(|| z.iter().rev().find(|z| z.nome.to_lowercase().contains(&l))).map(|z| z.ret.meio()) }
    fn foto(&mut self, nome: &str) -> Result<()> {
        self.quadro()?; let Some((alvo, copia)) = &self.mems else { return Ok(()) }; let mut px = super::imagem::ler_de_volta(alvo, copia)?; let largura = px.l; let altura = px.a;
        // Atrás do vidro, uma faixa de cores fortes: o pior caso para a leitura.
        for (i, p) in px.dados.chunks_exact_mut(4).enumerate() { let (x, y) = (i as u32 % largura, i as u32 / largura); let k = (x as f32 / largura as f32 + y as f32 / altura as f32) * 1.99; let c = [MARINHO, CORAL, VERDE, VIOLETA, AZUL]; let c = c[k as usize].misturar(c[k as usize + 1], k.fract()); let r = 255 - p[3] as u32; for (v, f) in p.iter_mut().zip([c.b, c.g, c.r]) { *v = (*v as u32 + (f * r as f32) as u32).min(255) as u8; } p[3] = 255; }
        px.gravar_png(std::path::Path::new(nome))?; println!("foto {nome}"); Ok(())
    }
}

/// Corre o roteiro. Comandos separados por `;` ou linha.
pub fn correr(op: Opcoes, app: &mut dyn App, roteiro: &str) -> Result<()> {
    let mut p = Palco { app, n: Nucleo::default(), ap: Aparencia::default(), tam: (op.l, op.a), dpi: 96.0, mems: None, agora: 0.0, normal: op.tipo == Tipo::Normal, executar: false, quadros: 0, gasto: Duration::ZERO }; p.quadro()?;
    for linha in roteiro.split(['\n', ';']).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (c, resto) = linha.split_once(' ').unwrap_or((linha, "")); let resto = resto.trim(); let n: Vec<f32> = resto.split_whitespace().map_while(|v| v.parse().ok()).collect(); let ponto = || (n.first().copied().unwrap_or(0.0), n.get(1).copied().unwrap_or(0.0));
        match c {
            "tamanho" => { p.tam = ponto(); p.mems = None; p.quadro()?; } "escala" => { let e = n.first().copied().unwrap_or(1.0); super::janela::ESCALA_DE_TESTE.with(|t| t.set(e)); p.dpi = 96.0 * e; p.mems = None; p.quadro()?; } "vidro" => p.ap.vidro = resto == "1", "movimento" => p.ap.movimento = resto == "1", "cor" => p.ap.destaque = Cor::hex(u32::from_str_radix(resto, 16).unwrap_or(0xffd21f)), "cantos" => p.ap.cantos = ponto().0, "parede" => { match super::parede::de_arquivo(std::path::Path::new(resto)) { Some(c) => { println!("{c:06x?}"); super::temas::por_parede(c); p.ap.tema = super::temas::PAREDE; p.ap.destaque = super::AMARELO; } None => println!("NAO ABRI: {resto}") } } "tema" => { p.ap.tema = (ponto().0 as usize).min(super::temas::TEMAS.len() - 1); p.ap.destaque = super::temas::TEMAS[p.ap.tema].destaque(); } "maximizada" => p.n.maximizada = resto == "1",
            // Libera o que o programa pede para fazer fora do quadro (diálogos do Windows, abrir arquivos). Use com cuidado.
            "executar" => p.executar = resto == "1",
            "rato" => { p.n.rato = Some(ponto()); p.quadro()?; } "sai" => { p.n.rato = None; p.quadro()?; } "clique" => p.clicar(ponto(), 0, 1)?, "duplo" => p.clicar(ponto(), 0, 2)?, "direito" => p.clicar(ponto(), 1, 1)?, "meio" => p.clicar(ponto(), 2, 1)?,
            "clique_em" | "duplo_em" | "direito_em" | "meio_em" | "rato_em" => match p.achar(resto) { Some(q) => match c { "clique_em" => p.clicar(q, 0, 1)?, "duplo_em" => p.clicar(q, 0, 2)?, "direito_em" => p.clicar(q, 1, 1)?, "meio_em" => p.clicar(q, 2, 1)?, _ => { p.n.rato = Some(q); p.quadro()?; } }, None => println!("NAO ACHEI: {resto}") },
            "aperta" => { p.n.rato = Some(ponto()); p.quadro()?; p.evento(Evento::Aperta { botao: 0, duplo: false })?; } "solta" => { p.n.rato = Some(ponto()); p.quadro()?; p.evento(Evento::Solta { botao: 0 })?; }
            "arrasta" => { let (a, b) = (ponto(), (n.get(2).copied().unwrap_or(0.0), n.get(3).copied().unwrap_or(0.0))); p.n.rato = Some(a); p.quadro()?; p.evento(Evento::Aperta { botao: 0, duplo: false })?; for i in 1..=8 { let t = i as f32 / 8.0; p.n.rato = Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)); p.quadro()?; } p.evento(Evento::Solta { botao: 0 })?; }
            "roda" => { p.n.rato = Some(ponto()); p.quadro()?; p.evento(Evento::Roda(n.get(2).copied().unwrap_or(-1.0)))?; } "mods" => p.n.mods = Mods { ctrl: resto.contains("ctrl"), shift: resto.contains("shift"), alt: resto.contains("alt") },
            "tecla" => { let mut m = Mods::NADA; let mut t = None; for x in resto.split('+') { match x.to_lowercase().as_str() { "ctrl" => m.ctrl = true, "shift" => m.shift = true, "alt" => m.alt = true, x => t = tecla(x) } } match t { Some(t) => { let antes = std::mem::replace(&mut p.n.mods, m); p.evento(Evento::Tecla { tecla: t, repete: false })?; p.n.mods = antes; p.quadro()?; } None => println!("TECLA DESCONHECIDA: {resto}") } }
            "texto" => for l in resto.chars() { p.evento(Evento::Letra(l))?; },
            // Espera de verdade, para o que acontece em outras linhas de execução.
            "espera" => { let fim = Instant::now() + Duration::from_millis(ponto().0 as u64); while Instant::now() < fim { p.quadro()?; std::thread::sleep(Duration::from_millis(16)); } } "assenta" => p.assentar()?, "foto" => p.foto(resto)?,
            "zonas" => for z in &p.n.zonas { println!("{:?} \"{}\" {:.0} {:.0} {:.0} {:.0}", z.papel, z.nome, z.ret.x, z.ret.y, z.ret.l, z.ret.a); },
            "tempo" => { println!("{} quadros, {:.2} ms cada", p.quadros, p.gasto.as_secs_f64() * 1000.0 / p.quadros.max(1) as f64); p.quadros = 0; p.gasto = Duration::ZERO; } _ => println!("COMANDO DESCONHECIDO: {c}"),
        }
    }
    Ok(())
}
fn tecla(x: &str) -> Option<Tecla> { Some(match x { "enter" => Tecla::ENTER, "esc" => Tecla::ESC, "espaco" => Tecla::ESPACO, "tab" => Tecla::TAB, "apaga" => Tecla::APAGA, "delete" | "del" => Tecla::DELETE, "insert" => Tecla::INSERT, "esq" => Tecla::ESQ, "dir" => Tecla::DIR, "cima" => Tecla::CIMA, "baixo" => Tecla::BAIXO, "inicio" => Tecla::INICIO, "fim" => Tecla::FIM, "pgup" => Tecla::PGUP, "pgdn" => Tecla::PGDN, "menu" => Tecla::MENU, "mais" => Tecla::MAIS, "menos" => Tecla::MENOS, _ => if let Some(n) = x.strip_prefix('f').and_then(|n| n.parse().ok()) { Tecla::f(n) } else { let mut c = x.chars(); let l = c.next().filter(|_| c.next().is_none())?; Tecla::de(l) } }) }
