//! Página Barra: que módulos a barra mostra, de que lado e em que ordem, e os plugins. No palco, uma miniatura em que se arrasta.
use crate::{pecas::*, *};
use winshell::{
    barra::{self, Barra, ALTURAS, LADOS, MODULOS, PLUGIN},
    plugins::{self, Plugin},
    ui::*,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    /// Põe em um lado, no fim dele; `None` tira da barra.
    Por(String, Option<usize>),
    Andar(String, i32),
    /// A montagem inteira, para desfazer e voltar ao padrão.
    Montar(Box<Barra>),
    AbrirPasta,
}
pub struct Mesa {
    pub cfg: Barra,
    /// `None`: a pasta ainda não foi lida.
    plugins: Option<Vec<Plugin>>,
}
impl Default for Mesa {
    fn default() -> Self {
        Mesa { cfg: Barra::ler(), plugins: None }
    }
}
impl Mesa {
    pub fn exemplo() -> Mesa {
        let p = |c: &str, n: &str, k: &str| Plugin { chave: c.into(), nome: n.into(), comando: k.into(), intervalo: Some(60), ..Default::default() };
        let mut cfg = Barra::default();
        cfg.por("plugin:clima", Some(2));
        Mesa { cfg, plugins: Some(vec![p("clima", t!("Weather"), "clima.ps1"), p("tempo-ligado", t!("Uptime"), "powershell -NoProfile")]) }
    }
    pub fn chegaram(&mut self, v: Vec<Plugin>) {
        self.plugins = Some(v);
    }
    fn plugin(&self, m: &str) -> Option<&Plugin> {
        let c = m.strip_prefix(PLUGIN)?;
        self.plugins.iter().flatten().find(|p| p.chave == c)
    }
    fn nome(&self, m: &str) -> String {
        match m.strip_prefix(PLUGIN) {
            Some(c) => self.plugin(m).map_or(c.to_string(), |p| p.nome.clone()),
            None => MODULOS.iter().find(|x| x.0 == m).map_or(m, |x| t!(x.1)).to_string(),
        }
    }
    fn explica(&self, m: &str) -> String {
        match m.strip_prefix(PLUGIN) {
            Some(c) => match self.plugin(m) {
                Some(p) => tf!("Plugin {c}.ini. Runs {}: {}", c; p.intervalo.map_or(t!("all the time").into(), |s| tf!("every {s} s", s)), p.comando),
                None if self.plugins.is_none() => String::new(),
                None => tf!("The file {c}.ini is no longer in the folder", c),
            },
            None => MODULOS.iter().find(|x| x.0 == m).map_or("", |x| t!(x.2)).to_string(),
        }
    }
}
fn figura(m: &str) -> &'static str {
    match m {
        "menu" => ic::BUSCA,
        "areas" => ic::GRADE,
        "janela" => ic::JANELA,
        "aplicativo" => ic::LISTA,
        "programas" => ic::APPS,
        "relogio" => ic::RELOGIO,
        "uso" => ic::CHIP,
        "bandeja" => ic::ABAIXO,
        "estado" => ic::SOM,
        "copias" => ic::COPIAR,
        _ => ic::AUTO,
    }
}
fn cor(m: &str) -> Cor {
    match m {
        "menu" => AMARELO,
        "areas" => AZUL,
        "janela" => LARANJA,
        "aplicativo" => VERDE,
        "programas" => CORAL,
        "relogio" => BRANCO,
        "uso" => AZUL,
        "copias" => AZUL,
        "bandeja" | "estado" => Cor::hex(0xc9c9d6),
        _ => Cor::hex(0xff9ad5),
    }
}

/// Um comando inteiro em uma linha só: quebras e espaços em fila empurrariam o resto para fora da vista. O que não cabe é dito.
fn mostrar(c: &str) -> String {
    let c: Vec<char> = c.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let (ini, fim) = (200, 120);
    let parte = |v: &[char]| v.iter().collect::<String>();
    if c.len() <= ini + fim + 40 {
        return parte(&c);
    }
    tf!("{} [{} characters left out: open the file and read them first] {}"; parte(&c[..ini]), c.len() - ini - fim, parte(&c[c.len() - fim..]))
}
/// Tudo o que um plugin pode rodar: o comando dele e o de cada clique.
fn comandos(p: &Plugin) -> String {
    let cliques = [(t!("Click"), &p.clique), (t!("Right click"), &p.direito), (t!("Middle click"), &p.meio), (t!("Scroll up"), &p.sobe), (t!("Scroll down"), &p.desce)];
    std::iter::once(mostrar(&p.comando)).chain(cliques.into_iter().filter(|x| !x.1.trim().is_empty()).map(|(n, c)| format!("{n}: {}", mostrar(c)))).collect::<Vec<_>>().join("\n")
}

impl Ajustes {
    fn mac(&self) -> bool {
        self.rolagem.cfg.modo == winshell::rolagem::Modo::Mac
    }
    pub fn resumo_barra(&self) -> String {
        plural(self.barra.cfg.lados.iter().flatten().count(), t!("module"), t!("modules"))
    }
    /// A pasta é lida ao entrar na página e ao voltar para a janela, fora da linha que desenha.
    pub fn ler_plugins(&mut self) {
        if let (Modo::Real, Some(m)) = (self.modo, &self.motor) {
            m.canal.rodar(|c| {
                c.mandar(Novidade::Plugins(plugins::todos()));
            });
        }
    }
    fn gravar_barra(&self, q: &mut Quadro) {
        let c = self.barra.cfg.clone();
        if self.modo == Modo::Real {
            q.depois("gravar barra", move |_| {
                if escrita::permitido().is_ok() {
                    c.gravar();
                    barra::avisar();
                }
            });
        }
    }
    pub fn fazer_barra(&mut self, q: &mut Quadro, p: Pedido) {
        let antes = Acao::Barra(Pedido::Montar(Box::new(self.barra.cfg.clone())));
        match p {
            Pedido::Por(m, l) => {
                self.barra.cfg.por(&m, l);
                let onde = l.map_or(t!("off the bar").into(), |l| t!(LADOS[l]).to_lowercase());
                self.dizer(q.agora, format!("{}: {onde}", self.barra.nome(&m)), Some(antes));
            }
            Pedido::Andar(m, n) => {
                self.sem_desfazer();
                self.barra.cfg.andar(&m, n);
            }
            Pedido::Montar(b) => {
                self.barra.cfg = *b;
                self.recado = None;
            }
            Pedido::AbrirPasta => {
                let canal = self.motor.as_ref().map(|m| m.canal.clone());
                q.depois("pasta dos plugins", move |_| {
                    let r = escrita::permitido().and_then(|_| {
                        let p = plugins::preparar().map_err(|_| t!("Couldn't create the plugins folder.").to_string())?;
                        escrita::abrir(&p.to_string_lossy())
                    });
                    if let (Err(e), Some(c)) = (r, canal) {
                        c.falhou(e);
                    }
                });
                return;
            }
        }
        self.gravar_barra(q);
    }
    /// Pôr um plugin na barra é deixar um comando rodar: mostra qual antes.
    fn por_na_barra(&self, m: &str, l: usize) -> Acao {
        let a = Acao::Barra(Pedido::Por(m.into(), Some(l)));
        match self.barra.plugin(m) {
            Some(p) if !self.barra.cfg.tem(m) => Acao::Confirmar(Box::new((
                tf!("Turn on \"{}\"?"; p.nome),
                tf!("It runs this command in your account, with access to your files. Only turn it on if you trust who made it.\n\n{}"; comandos(p)),
                t!("Turn on"),
                a,
            ))),
            _ => a,
        }
    }

    // Palco ----------------------------------------------------------------------------------------------------------
    pub fn palco_barra(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        let e = (r.a / 318.0).min(r.l / 760.0);
        let margem = if r.l < 640.0 { 26.0 } else { 40.0 };
        let tela = ret(r.x + margem, r.y + 62.0 * e, r.l - 2.0 * margem, r.a - 62.0 * e);
        let raio = t.raio(12.0);
        // A tela continua para baixo do palco: só o topo interessa.
        q.recortar(ret(tela.x, tela.y, tela.l, tela.a));
        q.d.caixa(ret(tela.x, tela.y, tela.l, tela.a + 30.0), raio, TINTA);
        let dentro = ret(tela.x + 5.0, tela.y + 5.0, tela.l - 10.0, tela.a + 20.0);
        q.d.camada(dentro, t.raio(8.0), 1.0);
        q.d.ret(dentro, MARINHO);
        let (x, y) = (dentro.l / 1280.0, dentro.a / 800.0);
        q.d.circulo((dentro.x + 1010.0 * x, dentro.base() - 40.0 * e), 90.0 * e, CORAL);
        q.d.poligono(&[(0.0, 800.0), (0.0, 620.0), (300.0, 380.0), (640.0, 640.0), (900.0, 500.0), (1280.0, 700.0), (1280.0, 800.0)].map(|p| (dentro.x + p.0 * x, dentro.y + p.1 * y)), VERDE);
        let alto = q.mola(id("mini alto"), (self.barra.cfg.altura as f32 + 8.0) * e.max(0.75), FIRME);
        let b = ret(dentro.x, dentro.y, dentro.l, alto);
        q.d.ret(b, Cor::hex(0x131318));
        q.d.fim_camada();
        q.soltar();
        let lados = self.barra.cfg.lados.clone();
        let vao = 4.0 * e;
        let total: usize = lados.iter().map(Vec::len).sum();
        let lado = (alto - 10.0 * e).min((b.l - 40.0 * e) / total.max(1) as f32 - vao);
        let larg = |n: usize| n as f32 * (lado + vao);
        let inicio = [b.x + 6.0 * e, b.meio().0 - larg(lados[1].len()) / 2.0, b.direita() - 6.0 * e - larg(lados[2].len()) + vao];
        let mut faz = None;
        let mut ir = None;
        let mut na_mao = None;
        for (l, v) in lados.iter().enumerate() {
            for (i, m) in v.iter().enumerate() {
                let casa = ret(inicio[l] + larg(i), b.y, lado, b.a).centro(lado, lado);
                let nome = self.barra.nome(m);
                let s = q.tocar(id(("peca", m)), casa, Papel::Botao, &nome);
                let px = q.mola(id((s.id, "x")), casa.x - b.x, FIRME) + b.x;
                let mut c = ret(px, casa.y, lado, lado);
                if let (Some((dx, dy)), Some(p)) = (s.arrasta, q.rato()) {
                    c = casa.mover(dx, dy.clamp(-10.0, 60.0));
                    na_mao = Some((c, m.clone()));
                    q.cursor(Cursor::Mao);
                    if s.soltou {
                        // O lado cujo grupo está mais perto; dentro dele, depois das peças que ficaram para trás.
                        let perto = (0..3)
                            .min_by(|a, b| {
                                let d = |i: usize| {
                                    let f = inicio[i] + larg(lados[i].len());
                                    if p.0 < inicio[i] { inicio[i] - p.0 } else { (p.0 - f).max(0.0) }
                                };
                                d(*a).total_cmp(&d(*b))
                            })
                            .unwrap_or(l);
                        let casa = lados[perto].iter().enumerate().filter(|(j, x)| *x != m && inicio[perto] + larg(*j) + lado / 2.0 < p.0).count();
                        faz = Some((m.clone(), perto, casa));
                    }
                    continue;
                }
                let g = q.liga(id((s.id, "g")), s.sobre, SALTO);
                peca(q, m, c.escalar(1.0 + 0.1 * g));
                q.marca_foco(&s, 6.0);
                q.dica(&s, &tf!("{nome}. Drag to move it", nome));
                if s.clicou {
                    ir = Some(format!("modulo-{m}"));
                }
            }
        }
        if let Some((c, m)) = na_mao {
            peca(q, &m, c.escalar(1.15));
        }
        if let Some((m, l, i)) = faz {
            let antes = Acao::Barra(Pedido::Montar(Box::new(self.barra.cfg.clone())));
            self.barra.cfg.por(&m, Some(l));
            let v = &mut self.barra.cfg.lados[l];
            let i = i.min(v.len() - 1);
            let x = v.pop().unwrap_or_default();
            v.insert(i, x);
            self.dizer(q.agora, format!("{}: {}", self.barra.nome(&m), t!(LADOS[l]).to_lowercase()), Some(antes));
            self.gravar_barra(q);
        }
        if let Some(l) = ir {
            self.ir(Pagina::Barra, &l);
        }
    }

    // Linhas ---------------------------------------------------------------------------------------------------------
    pub fn linhas_barra(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let c = self.barra.cfg.clone();
        let o = ALTURAS.map(|a| t!(a.0));
        let w = q.largura_segmentos(&o);
        let li = l.linha(q, "altura", t!("Height"), "", w);
        let atual = ALTURAS.iter().position(|a| a.1 >= c.altura).unwrap_or(2);
        if let Some(i) = l.segmentos(q, &li, &o, atual) {
            self.sem_desfazer();
            self.barra.cfg.altura = ALTURAS[i].1;
            self.gravar_barra(q);
        }
        let some = self.ap.barra_esconde;
        let li = l.linha(q, "esconde", t!("Auto-hide the bar"), t!("Comes back when the mouse touches the top of the screen"), 54.0);
        if l.chave(q, &li, t!("Auto-hide the bar"), some) {
            self.mudar(|a| a.barra_esconde = !a.barra_esconde);
        }
        for (i, nome) in LADOS.iter().enumerate() {
            l.grupo(q, t!(*nome), "");
            if c.lados[i].is_empty() {
                l.recado(q, t!("Nothing on this side."));
            }
            for m in &c.lados[i] {
                self.linha_modulo(q, l, m);
            }
        }
        let fora: Vec<String> = MODULOS
            .iter()
            .map(|m| m.0.to_string())
            .chain(self.barra.plugins.iter().flatten().map(|p| format!("{PLUGIN}{}", p.chave)))
            .filter(|m| !c.tem(m))
            .collect();
        if !fora.is_empty() {
            l.grupo(q, t!("Off the bar"), "");
        }
        for m in &fora {
            self.linha_modulo(q, l, m);
        }
        l.grupo(q, t!("Plugins"), "");
        let w = q.largura_botao(t!("Open folder"));
        let li = l.linha(q, "plugins", t!("Plugins folder"), t!("Each .ini file is a plugin. There's a sample in it; a new file only runs after you turn it on here"), w);
        if l.botao(q, &li, t!("Open folder")) {
            self.pedir(Acao::Barra(Pedido::AbrirPasta));
        }
        let original = Barra::original(self.mac());
        if c != original {
            let w = q.largura_botao(t!("Restore"));
            let li = l.linha(q, "padrao", t!("Back to the original"), t!("The layout winshell came with"), w);
            if l.botao(q, &li, t!("Restore")) {
                let antes = Acao::Barra(Pedido::Montar(Box::new(c)));
                self.fazer_barra(q, Pedido::Montar(Box::new(original)));
                self.dizer(q.agora, t!("Bar back to the original"), Some(antes));
            }
        }
    }
    fn linha_modulo(&mut self, q: &mut Quadro, l: &mut Linhas, m: &str) {
        let (nome, sub) = (self.barra.nome(m), self.barra.explica(m));
        let onde = self.barra.cfg.onde(m);
        let valor = onde.map_or(t!("Off|bar"), |o| t!(LADOS[o.0]));
        let w = q.largura_seletor(valor);
        let li = l.por(q, format!("modulo-{m}"), Ficha { titulo: &nome, sub: &sub, controle: w, recuo: 46.0, ..Default::default() });
        if li.na_tela {
            peca(q, m, ret(li.figura.x, li.figura.meio().1 - 16.0, 32.0, 32.0));
        }
        if !l.seletor(q, &li, &nome, valor) {
            return;
        }
        let mut v: Vec<_> = (0..3).map(|i| ItemMenu::novo(t!(LADOS[i]), self.por_na_barra(m, i)).marcado(onde.map(|o| o.0) == Some(i))).collect();
        v.push(ItemMenu::novo(t!("Off the bar"), Acao::Barra(Pedido::Por(m.into(), None))).marcado(onde.is_none()));
        if let Some((lado, i)) = onde {
            let n = self.barra.cfg.lados[lado].len();
            v.push(ItemMenu::separador());
            v.push(ItemMenu::novo(t!("Further left"), Acao::Barra(Pedido::Andar(m.into(), -1))).apagado(i == 0));
            v.push(ItemMenu::novo(t!("Further right"), Acao::Barra(Pedido::Andar(m.into(), 1))).apagado(i + 1 == n));
        }
        self.menu = Some(Menu::de_botao(v, li.ctl.centro(li.ctl.l, 40.0)));
    }
}
fn peca(q: &mut Quadro, m: &str, r: Ret) {
    q.d.caixa(r, q.t.raio(r.l * 0.25), cor(m));
    q.d.icone_em(figura(m), r, r.l * 0.6, TINTA, 2.2, 1.0);
}

#[cfg(test)]
mod testes {
    use super::*;
    /// A pergunta "Ligar este plugin?" tem de mostrar o que vai rodar: nada escondido atrás de espaços, de quebras de linha, de letras que
    /// invertem a leitura ou do fim do texto.
    #[test]
    fn o_comando_aparece_inteiro_ou_diz_o_que_falta() {
        assert_eq!(mostrar("clima.ps1  -cidade   Recife"), "clima.ps1 -cidade Recife");
        assert_eq!(mostrar(&format!("clima.exe{}& ruim.exe", " ".repeat(5000))), "clima.exe & ruim.exe");
        assert_eq!(mostrar("a.exe\r\n\t\u{b}ruim.exe"), "a.exe ruim.exe");
        assert_eq!(mostrar("a\u{202e}exe.ps1\u{200b}\u{2066} b"), "aexe.ps1 b");
        let curto = "x".repeat(360);
        assert_eq!(mostrar(&curto), curto);
        let longo = format!("inicio.exe {} fim.exe", "é".repeat(2000));
        let t = mostrar(&longo);
        assert!(t.starts_with("inicio.exe é") && t.ends_with("é fim.exe") && t.chars().count() < 460, "{t}");
        assert!(t.contains(&(longo.chars().count() - 320).to_string()), "diz quantos ficaram de fora: {t}");
    }
    /// Os cliques também rodam comandos.
    #[test]
    fn os_cliques_entram_na_pergunta() {
        let p = Plugin { comando: "a.exe".into(), clique: "b.exe".into(), direito: "  ".into(), sobe: "c.exe".into(), ..Default::default() };
        assert_eq!(comandos(&p), "a.exe\nClique: b.exe\nRoda para cima: c.exe");
    }
}
