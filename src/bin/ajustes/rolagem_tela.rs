//! Página Janelas: o jeito de usar as janelas (roláveis, lado a lado, macOS ou soltas), o que cada um permite mudar e as teclas.
//! No palco, uma tela em miniatura arrumada do jeito escolhido: trocar de jeito faz as janelas andarem até o lugar novo.
use crate::{atalhos_tela::Qual, pecas::*, *};
use winshell::{
    atalhos::Fixo,
    rolagem::{self, Modo as Jeito, Rolagem, LADOS, LARGURAS, VAOS},
    ui::*,
};

pub struct Mesa {
    pub cfg: Rolagem,
    /// A janela em uso na miniatura.
    foco: usize,
    rolo: f32,
}
impl Default for Mesa {
    fn default() -> Self {
        Mesa { cfg: Rolagem::ler(), foco: 1, rolo: 0.0 }
    }
}
/// As da miniatura: cor e largura; `None` segue a escolhida para as novas.
const MINI: [(Cor, Option<f32>); 5] = [(CORAL, None), (AMARELO, None), (VIOLETA, Some(1.0 / 3.0)), (LARANJA, None), (VERDE, Some(0.5))];
/// O tamanho em que a miniatura é pensada; o palco só a amplia.
const TELA: (f32, f32) = (352.0, 198.0);
const BARRA: f32 = 14.0;

/// Quanto a faixa rola para a coluna caber inteira, mexendo o mínimo.
fn rolar(rolo: f32, x: f32, l: f32, vao: f32, vista: f32) -> f32 {
    if l + 2.0 * vao >= vista { x - vao } else { rolo.clamp(x + l + vao - vista, x - vao) }
}
/// Cada nova divide ao meio a metade que sobrou, sempre pelo lado mais comprido.
fn dividir(n: usize, mut r: Ret, vao: f32) -> Vec<Ret> {
    let mut v = vec![];
    for i in 0..n {
        if i + 1 == n {
            v.push(r);
        } else if r.l >= r.a {
            v.push(r.esq((r.l - vao) / 2.0));
            r.esq(vao);
        } else {
            v.push(r.topo((r.a - vao) / 2.0));
            r.topo(vao);
        }
    }
    v
}
/// Onde cada janela da miniatura fica, contando do canto da tela dela.
fn casas(cfg: &Rolagem, foco: usize, rolo: &mut f32) -> Vec<Ret> {
    let vista = ret(0.0, BARRA, TELA.0, TELA.1 - BARRA);
    let vao = (cfg.vao as f32 * 0.42).max(1.0);
    match cfg.modo {
        Jeito::Rolar => {
            let mut x = vao;
            let v: Vec<Ret> = MINI
                .iter()
                .map(|(_, l)| {
                    let l = (vista.l - vao) * l.unwrap_or(LARGURAS[cfg.largura].1) - vao;
                    let r = ret(x, vista.y + vao, l, vista.a - 2.0 * vao);
                    x += l + vao;
                    r
                })
                .collect();
            *rolo = rolar(*rolo, v[foco].x, v[foco].l, vao, vista.l);
            v.iter().map(|r| r.mover(-*rolo, 0.0)).collect()
        }
        Jeito::Lado => dividir(MINI.len(), vista.recuar(vao), vao),
        // Soltas, umas por cima das outras. No macOS o Dock fica livre embaixo.
        j => {
            let (dx, dy, a) = if j == Jeito::Mac { (34.0, 9.0, 88.0) } else { (38.0, 15.0, 96.0) };
            (0..MINI.len()).map(|i| i as f32).map(|k| ret(24.0 + dx * k, BARRA + 10.0 + dy * k, 150.0, a)).collect()
        }
    }
}
fn descrever(j: Jeito) -> &'static str {
    match j {
        Jeito::Rolar => t!("Columns on a strip that scrolls. Opening a window never shrinks the others"),
        Jeito::Lado => t!("The whole screen, split between the open windows. Nothing overlaps"),
        Jeito::Mac => t!("Loose windows, a Dock at the bottom and a menu bar at the top"),
        Jeito::Soltas => t!("Loose windows. Win and the arrows snap them to a side"),
    }
}
/// O desenho do cartão: três janelas arrumadas daquele jeito.
fn desenho(q: &mut Quadro, j: Jeito, r: Ret, h: f32) {
    let e = r.l / 120.0;
    let em = |x: f32, y: f32, l: f32, a: f32| ret(r.x + x * e, r.y + y * e, l * e, a * e);
    let raio = q.t.raio(4.0);
    q.d.camada(r, q.t.raio(8.0), 1.0);
    q.d.ret(r, MARINHO);
    let p: [(Ret, Cor); 3] = match j {
        Jeito::Rolar => [(em(5.0 - 9.0 * h, 6.0, 50.0, 48.0), CORAL), (em(60.0 - 9.0 * h, 6.0, 50.0, 48.0), AMARELO), (em(115.0 - 9.0 * h, 6.0, 50.0, 48.0), VIOLETA)],
        Jeito::Lado => {
            let m = 60.0 + 9.0 * h;
            [(em(5.0, 6.0, m - 7.5, 48.0), CORAL), (em(m + 2.5, 6.0, 112.5 - m, 21.5), AMARELO), (em(m + 2.5, 32.5, 112.5 - m, 21.5), VIOLETA)]
        }
        Jeito::Mac => [(em(14.0, 7.0, 46.0, 30.0), CORAL), (em(58.0, 6.0 - 1.5 * h, 48.0, 32.0), AMARELO), (em(34.0, 13.0 - 3.0 * h, 46.0, 28.0), VIOLETA)],
        Jeito::Soltas => [(em(10.0, 7.0, 54.0, 34.0), CORAL), (em(54.0 + 2.0 * h, 10.0, 54.0, 34.0), AMARELO), (em(32.0, 20.0 - 2.0 * h, 54.0, 34.0), VIOLETA)],
    };
    for (c, cor) in p {
        q.d.caixa(c.recuar(-1.0), raio + 1.0, MARINHO);
        q.d.caixa(c, raio, cor);
    }
    if j == Jeito::Mac {
        q.d.ret(em(0.0, 0.0, 120.0, 4.5), TINTA);
        let d = em(32.0, 48.0, 56.0, 10.0);
        q.d.caixa(d, raio, TINTA);
        for (i, c) in [BRANCO, AMARELO, CORAL, VERDE, AZUL].into_iter().enumerate() {
            let l = if i == 2 { 7.0 + 3.0 * h } else { 7.0 };
            q.d.caixa(em(34.5 + 11.0 * i as f32 - (l - 7.0) / 2.0, 56.5 - l, l, l), 1.8 * e, c);
        }
    }
    q.d.fim_camada();
}

impl Ajustes {
    pub fn resumo_rolagem(&self) -> String {
        self.rolagem.cfg.modo.nome().into()
    }
    /// O atalho e o menu da barra também trocam: lê de novo ao olhar a página e quando avisam.
    pub fn ler_rolagem(&mut self) {
        if self.modo == Modo::Real {
            self.rolagem.cfg = Rolagem::ler();
            self.barra.cfg = winshell::barra::Barra::ler();
        }
    }
    fn gravar_rolagem(&mut self, q: &mut Quadro) {
        let c = self.rolagem.cfg;
        // Cada jeito tem a montagem dele da barra.
        self.barra.cfg = if self.modo == Modo::Real { winshell::barra::Barra::do_jeito(c.modo == Jeito::Mac) } else { std::mem::take(&mut self.barra.cfg) };
        if self.modo == Modo::Real {
            q.depois("gravar janelas", move |_| {
                if escrita::permitido().is_ok() {
                    c.gravar();
                    rolagem::avisar();
                }
            });
        }
    }

    // Palco ----------------------------------------------------------------------------------------------------------
    pub fn palco_rolagem(&mut self, q: &mut Quadro, r: Ret) {
        let e = (r.a / 318.0).min(r.l / 760.0);
        let cfg = self.rolagem.cfg;
        let (largo, alto) = (TELA.0 * e, TELA.1 * e);
        let tela = ret(r.meio().0 - largo / 2.0, r.meio().1 - alto / 2.0 + 14.0 * e, largo, alto);
        let em = |c: Ret| ret(tela.x + c.x * e, tela.y + c.y * e, c.l * e, c.a * e);
        let raio = q.t.raio(12.0) * e;
        q.d.caixa(tela.recuar(-6.0 * e), raio + 6.0 * e, TINTA);
        q.d.caixa(tela, raio, MARINHO);
        let barra = BARRA * e;
        q.recortar(ret(tela.x, tela.y, tela.l, barra));
        q.d.caixa(ret(tela.x, tela.y, tela.l, barra * 2.0), raio, Cor::hex(0x131318));
        q.soltar();
        // Na barrinha, as áreas; no macOS, o menu e o nome do programa.
        let mac = q.liga(id("mini mac"), cfg.modo == Jeito::Mac, FIRME).clamp(0.0, 1.0);
        for i in 0..3 {
            let l = if i == 0 { 14.0 - 8.0 * mac } else { 6.0 + if i == 1 { 24.0 * mac } else { 0.0 } } * e;
            let c = if i == 0 { AMARELO } else { BRANCO.alfa(if i == 1 { 0.4 + 0.5 * mac } else { 0.4 * (1.0 - mac) }) };
            q.d.caixa(ret(tela.x + (10.0 + if i == 0 { 0.0 } else { 8.0 + 10.0 * i as f32 - 6.0 * mac }) * e, tela.y + 5.0 * e, l, 4.0 * e), 2.0 * e, c);
        }
        let foco = self.rolagem.foco;
        let v = casas(&cfg, foco, &mut self.rolagem.rolo);
        let vista = em(ret(0.0, BARRA, TELA.0, TELA.1 - BARRA));
        q.recortar(r);
        // Soltas, a em uso fica por cima.
        let sobrepoe = !cfg.modo.arruma();
        let ordem = (0..MINI.len()).filter(|i| !(sobrepoe && *i == foco)).chain(sobrepoe.then_some(foco));
        for i in ordem {
            let cor = MINI[i].0;
            let mut anda = |k: u8, v: f32| q.mola(id(("mini", i, k)), v, FIRME);
            let c = em(ret(anda(0, v[i].x), anda(1, v[i].y), anda(2, v[i].l), anda(3, v[i].a)));
            let s = q.tocar(id(("mini", i)), c, Papel::Botao, &tf!("Window {} of the miniature"; i + 1));
            let fora = c.x < vista.x - 1.0 || c.direita() > vista.direita() + 1.0;
            let g = q.liga(id((s.id, "g")), s.sobre, SALTO).clamp(0.0, 1.0);
            // Fora da tela só resta o vulto dela.
            let v = q.mola(id((s.id, "v")), if fora && cfg.modo == Jeito::Rolar { 0.32 } else { 1.0 }, FIRME).clamp(0.0, 1.0);
            let rj = q.t.raio(7.0) * e;
            q.d.caixa(c, rj, cor.misturar(BRANCO, 0.18 * g).alfa((v + 0.25 * g).min(1.0)));
            let titulo = (c.l * 0.4).min(46.0 * e);
            q.d.caixa(ret(c.x + 8.0 * e, c.y + 8.0 * e, titulo, 5.0 * e), 2.5 * e, TINTA.alfa(0.7 * v));
            for n in 0..3 {
                let l = (c.l - 16.0 * e) * [1.0, 0.82, 0.6][n];
                let y = c.y + (24.0 + 11.0 * n as f32) * e;
                if y + 4.0 * e < c.base() - 6.0 * e {
                    q.d.caixa(ret(c.x + 8.0 * e, y, l, 4.0 * e), 2.0 * e, TINTA.alfa(0.22 * v));
                }
            }
            let uso = q.liga(id((s.id, "uso")), i == foco && cfg.contorno && cfg.modo.arruma(), FIRME).clamp(0.0, 1.0);
            if uso > 0.01 {
                q.d.contorno(c.recuar(-1.5 * e), rj + 1.5 * e, BRANCO.alfa(uso), 2.5 * e);
            }
            q.marca_foco(&s, rj);
            if s.clicou {
                self.rolagem.foco = i;
            }
        }
        q.soltar();
        if mac > 0.01 {
            self.mini_dock(q, tela, e, mac);
        }
    }
    /// O Dock da miniatura tem o tamanho escolhido, cresce com o ponteiro e se esconde como o de verdade.
    fn mini_dock(&mut self, q: &mut Quadro, tela: Ret, e: f32, v: f32) {
        let c = self.rolagem.cfg.dock;
        let lado = q.mola(id("mini dock lado"), c.lado as f32 * 0.36, SALTO) * e;
        let some = q.liga(id("mini dock some"), c.esconde && !q.rato().is_some_and(|p| tela.contem(p) && p.1 > tela.base() - 40.0 * e), FIRME).clamp(0.0, 1.0);
        let cores = [BRANCO, AMARELO, CORAL, VERDE, VIOLETA, AZUL];
        let (vao, borda) = (4.0 * e, 4.0 * e);
        let l = cores.len() as f32 * (lado + vao) - vao + 2.0 * borda;
        let sai = (1.0 - v * (1.0 - some)) * (lado + 2.0 * borda + 6.0 * e);
        let d = ret(tela.meio().0 - l / 2.0, tela.base() - lado - 2.0 * borda - 4.0 * e + sai, l, lado + 2.0 * borda);
        q.recortar(tela);
        q.d.caixa(d, q.t.raio(8.0) * e, Cor::hex(0x131318));
        q.d.contorno(d, q.t.raio(8.0) * e, BRANCO.alfa(0.25), 1.0);
        for (i, cor) in cores.into_iter().enumerate() {
            let r = ret(d.x + borda + i as f32 * (lado + vao), d.y + borda, lado, lado);
            let perto = q.rato().filter(|p| c.amplia && d.recuar(-6.0 * e).contem(*p)).map_or(0.0, |p| (1.0 - (p.0 - r.meio().0).abs() / (lado * 2.2)).max(0.0));
            let g = q.mola(id(("mini dock", i)), perto, SALTO);
            let k = lado * (1.0 + 0.5 * g);
            q.d.caixa(ret(r.meio().0 - k / 2.0, r.base() - k, k, k), q.t.raio(4.0) * e, cor);
        }
        q.soltar();
    }

    // Linhas ---------------------------------------------------------------------------------------------------------
    fn escolher_jeito(&mut self, q: &mut Quadro, l: &mut Linhas) {
        const VAO: f32 = 12.0;
        let atual = self.rolagem.cfg.modo;
        let col = if l.r.l >= 700.0 { 4 } else { 2 };
        let lc = (l.r.l - VAO * (col - 1) as f32) / col as f32;
        let dica = Estilo::novo(13.0).linhas();
        let at = Jeito::TODOS.iter().map(|j| q.d.altura(descrever(*j), &dica, lc - 28.0)).fold(0.0, f32::max);
        let des = (lc - 20.0) * 0.5;
        let alto = 10.0 + des + 12.0 + 22.0 + 4.0 + at + 14.0;
        let filas = Jeito::TODOS.len().div_ceil(col) as f32;
        let li = l.bloco(q, "modo", filas * (alto + VAO) + 6.0);
        let marcado = Jeito::TODOS.iter().position(|j| *j == atual).unwrap_or(0);
        l.partes(q, &li, Jeito::TODOS.len(), marcado);
        if !li.na_tela {
            return;
        }
        for (i, j) in Jeito::TODOS.into_iter().enumerate() {
            let c = ret(li.toda.x + (i % col) as f32 * (lc + VAO), li.toda.y + 4.0 + (i / col) as f32 * (alto + VAO), lc, alto);
            let s = q.tocar(id((li.id, i)), c, Papel::Aba, j.nome());
            let sel = j == atual;
            q.estado(s.id, Estado::Escolhido(sel));
            let g = q.liga(id((s.id, "sel")), sel, SALTO).clamp(0.0, 1.0);
            let h = q.liga(id((s.id, "h")), s.sobre, SALTO);
            let raio = q.t.raio(12.0);
            q.d.transformar(c.meio(), if s.segura { 0.97 } else { 1.0 + 0.015 * h }, 0.0, (0.0, 0.0));
            q.d.caixa(c, raio, q.t.campo);
            let mut d = c.recuar(10.0);
            let r = d.topo(des);
            desenho(q, j, r, h);
            d.topo(12.0);
            let mut d = d.recuar_xy(4.0, 0.0);
            let n = d.topo(22.0);
            q.d.texto(n, j.nome(), &Estilo::novo(16.0).negrito(), q.t.texto);
            d.topo(4.0);
            q.d.texto(ret(d.x, d.y, d.l, at + 2.0), descrever(j), &dica, q.t.fraco);
            if g > 0.01 {
                q.d.contorno(c.recuar(-1.0), raio + 1.0, q.t.destaque.alfa(g), 3.0);
                let m = (n.direita() - 9.0, n.meio().1);
                q.d.circulo(m, 10.0 * g, q.t.destaque);
                q.d.icone_em(ic::CERTO, ret(m.0 - 6.0, m.1 - 6.0, 12.0, 12.0), 12.0, q.t.no_destaque, 3.0, g);
            }
            q.d.fim_transformar();
            q.marca_foco(&s, raio);
            if s.clicou && !sel {
                let antes = self.rolagem.cfg.modo;
                self.rolagem.cfg.escolher(j);
                self.gravar_rolagem(q);
                // Cada jeito tem a barra dele: um "Desfazer" de antes montaria a de um no outro.
                self.sem_desfazer();
                if j.arruma() && !antes.arruma() {
                    self.avisar_repetida(q.agora);
                }
            }
        }
    }
    pub fn linhas_rolagem(&mut self, q: &mut Quadro, l: &mut Linhas) {
        self.escolher_jeito(q, l);
        let c = self.rolagem.cfg;
        self.linha_atalho(q, l, Qual::Fixo(Fixo::Rolaveis), if c.modo == Jeito::Soltas { t!("Goes back to the last one you used") } else { t!("Each window goes back to where it was") });
        self.linha_atalho(q, l, Qual::Fixo(Fixo::Todas), t!("Every window side by side. Click one to go to it"));
        let t = t!("Win + left click");
        let w = q.d.largura(t, &Estilo::novo(14.0).forte()) + 4.0;
        let li = l.linha(q, "mover-win", t!("Move a window"), t!("Hold Win and drag from anywhere inside it"), w);
        l.valor(q, &li, t);
        if c.modo == Jeito::Mac {
            self.linhas_do_dock(q, l);
        }
        if !c.modo.arruma() {
            return;
        }
        let lado = c.modo == Jeito::Lado;
        if !lado {
            let o = LARGURAS.map(|x| t!(x.0));
            let w = q.largura_segmentos(&o);
            let li = l.linha(q, "largura", t!("Width of new windows"), t!("With Half, the next window takes exactly the space left beside this one"), w);
            if let Some(i) = l.segmentos(q, &li, &o, c.largura) {
                self.rolagem.cfg.largura = i;
                self.gravar_rolagem(q);
            }
        }
        let o = VAOS.map(|x| t!(x.0));
        let w = q.largura_segmentos(&o);
        let li = l.linha(q, "vao", t!("Space between them"), "", w);
        let atual = VAOS.iter().position(|v| v.1 >= c.vao).unwrap_or(VAOS.len() - 1);
        if let Some(i) = l.segmentos(q, &li, &o, atual) {
            self.rolagem.cfg.vao = VAOS[i].1;
            self.gravar_rolagem(q);
        }
        let li = l.linha(q, "contorno", t!("Outline on the window in use"), t!("In your accent color"), 54.0);
        if l.chave(q, &li, t!("Outline on the window in use"), c.contorno) {
            self.rolagem.cfg.contorno = !c.contorno;
            self.gravar_rolagem(q);
        }
        let li = l.linha(q, "foco-mouse", t!("Focus follows the mouse"), t!("Moving the pointer onto a window is enough to use it, no click needed"), 54.0);
        if l.chave(q, &li, t!("Focus follows the mouse"), c.foco_mouse) {
            self.rolagem.cfg.foco_mouse = !c.foco_mouse;
            self.gravar_rolagem(q);
        }
        for (nome, de, ate) in [(t!("Move around"), Fixo::Esquerda, Fixo::Abaixo), (t!("Carry the window"), Fixo::LevarEsquerda, Fixo::LevarAbaixo), (t!("Workspaces|short"), Fixo::AreaAcima, Fixo::LevarAreaAbaixo), (t!("Size"), Fixo::MaisEstreita, Fixo::Encher), (t!("Position"), Fixo::Centro, Fixo::Flutuar)] {
            l.grupo(q, nome, if de == Fixo::Esquerda { t!("Win goes; add Shift to carry the window along; add Ctrl to change the size") } else { "" });
            for f in Fixo::TODOS.into_iter().filter(|f| (de as usize..=ate as usize).contains(&(*f as usize))) {
                let sub = match f {
                    Fixo::LevarEsquerda | Fixo::LevarDireita | Fixo::LevarAcima | Fixo::LevarAbaixo if lado => t!("Trades places with the window on that side"),
                    Fixo::Acima | Fixo::Abaixo if lado => t!("With no window on that side, goes to the next workspace"),
                    Fixo::MaisBaixa | Fixo::MaisAlta if lado => t!("Hold to keep going"),
                    Fixo::Centro if lado => t!("While tiling, makes every split even"),
                    Fixo::Juntar if lado => t!("While tiling, turns the split: side by side or one above the other"),
                    Fixo::Acima | Fixo::Abaixo => t!("At the end of the stack, goes to the next workspace"),
                    Fixo::LevarAcima | Fixo::LevarAbaixo => t!("Changes the order in the stack or, at its end, takes the column to the next workspace"),
                    Fixo::AreaAbaixo => t!("Opens the next workspace on demand"),
                    Fixo::MaisEstreita | Fixo::MaisLarga => t!("Hold to keep going"),
                    Fixo::MaisBaixa | Fixo::MaisAlta => t!("In a stack. Hold to keep going"),
                    Fixo::Largura => t!("One third, half, two thirds"),
                    Fixo::Encher => t!("Same as the maximize button"),
                    Fixo::Flutuar => t!("Once lifted, it returns to its old size and stays where you put it"),
                    _ => "",
                };
                self.linha_atalho(q, l, Qual::Fixo(f), sub);
            }
            if de == Fixo::AreaAcima {
                for (k, n, t) in [("areas-numeros", t!("Go straight to a workspace"), t!("Win + 1 to 9")), ("areas-levar", if lado { t!("Take the window straight there") } else { t!("Take the column straight there") }, t!("Win + Shift + 1 to 9"))] {
                    let w = q.d.largura(t, &Estilo::novo(14.0).forte()) + 4.0;
                    let li = l.linha(q, k, n, "", w);
                    l.valor(q, &li, t);
                }
            }
        }
        l.recado(q, t!("Always floating: dialogs, windows with a fixed size or always on top, and programs opened as administrator."));
    }
    fn linhas_do_dock(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let c = self.rolagem.cfg.dock;
        l.grupo(q, "Dock", t!("Drag an icon to change the order. Right-click for its options"));
        let o = LADOS.map(|x| t!(x.0));
        let w = q.largura_segmentos(&o);
        let li = l.linha(q, "dock-lado", t!("Icon size"), t!("They shrink on their own when they don't fit"), w);
        let atual = LADOS.iter().position(|v| v.1 >= c.lado).unwrap_or(LADOS.len() - 1);
        if let Some(i) = l.segmentos(q, &li, &o, atual) {
            self.rolagem.cfg.dock.lado = LADOS[i].1;
            self.gravar_rolagem(q);
        }
        let li = l.linha(q, "dock-amplia", t!("Magnify"), t!("Icons grow under the pointer"), 54.0);
        if l.chave(q, &li, t!("Magnify"), c.amplia) {
            self.rolagem.cfg.dock.amplia = !c.amplia;
            self.gravar_rolagem(q);
        }
        let li = l.linha(q, "dock-esconde", t!("Auto-hide the Dock"), t!("It comes back when the pointer touches the bottom of the screen"), 54.0);
        if l.chave(q, &li, t!("Auto-hide the Dock"), c.esconde) {
            self.rolagem.cfg.dock.esconde = !c.esconde;
            self.gravar_rolagem(q);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn rola_o_minimo() {
        assert_eq!(rolar(0.0, 100.0, 50.0, 8.0, 400.0), 0.0);
        assert_eq!(rolar(0.0, 500.0, 50.0, 8.0, 400.0), 158.0);
        assert_eq!(rolar(300.0, 8.0, 50.0, 8.0, 400.0), 0.0);
        assert_eq!(rolar(0.0, 408.0, 392.0, 8.0, 400.0), 400.0);
    }
    #[test]
    fn dividida_sem_cobrir_nem_sobrar() {
        let v = dividir(5, ret(0.0, 0.0, 330.0, 170.0), 4.0);
        for (i, a) in v.iter().enumerate() {
            assert!(a.l > 20.0 && a.a > 20.0);
            assert!(v[i + 1..].iter().all(|b| a.cruza(b).is_none()));
        }
        assert_eq!((v[0].l, v[0].a), (163.0, 170.0));
    }
}
