//! Edição sobre a foto: cortar e nivelar, luz e cor, tamanho. Tudo é prévia até salvar. Sem `unsafe`.
use winshell::ui::{quadro::{Cursor, Mods, Papel, Tecla}, *};

use crate::{comandos::Acao, edicao::{Corte, Edicao}, historico::Historico, painel::em_pixels, pecinhas::*, visor::{Modo, Visor, MARGEM}};

/// O maior ângulo do nivelar, para cada lado.
pub const NIVEL: f32 = 15.0;
/// Gesto das setas do teclado: apertos seguidos contam como um passo só no desfazer.
const TECLADO: u64 = u64::MAX;
const MAXIMO: u32 = 30_000;

/// Proporções do corte, sempre deitadas. `Livre` e `Original` são especiais.
const PROPORCOES: [(&str, f64); 6] = [(marca!("Free|crop"), 0.0), (marca!("Original"), -1.0), ("1:1", 1.0), ("4:3", 4.0 / 3.0), ("3:2", 1.5), ("16:9", 16.0 / 9.0)];

#[derive(Default)]
pub struct Mesa {
    /// Segurando "ver original".
    pub original: bool,
    /// Até onde vai a cápsula do nome quando as ferramentas estão no topo.
    pub limite_do_nome: f32,
    /// Como estava ao entrar no modo: é para onde o Cancelar volta.
    antes: Option<Historico>,
    /// Alça puxada (-1, 0 ou 1 em cada eixo; 0,0 move) e o corte no começo do arraste.
    pega: Option<(i8, i8, Corte)>,
    proporcao: usize,
    em_pe: bool,
    /// O nível está sendo mexido: a grade fica mais fina.
    nivelando: bool,
    largura: Campo,
    altura: Campo,
    solta: bool,
    /// O tamanho que os campos mostram, para saber quando reescrever.
    mostrado: (u32, u32),
}

impl Mesa {
    /// Altura da barra de baixo: uma linha, ou duas quando a janela é estreita.
    pub fn altura(&self, l: f32) -> f32 { if l >= 1120.0 { 72.0 } else { 124.0 } }
}

/// A conta do tamanho: mudou um lado, o outro acompanha a proporção.
fn acompanha(novo: u32, deste: u32, outro: u32) -> u32 { ((novo as f64 * outro as f64 / deste.max(1) as f64).round() as u32).clamp(1, MAXIMO) }

impl Visor {
    pub fn entrar_no_modo(&mut self, m: Modo) {
        if self.modo == m || matches!(m, Modo::Ver | Modo::Apresentar) { return; }
        // Trocar de uma ferramenta para outra continua a mesma edição.
        if self.modo == Modo::Ver || self.modo == Modo::Apresentar {
            self.sair_dos_modos();
            let h = self.chave().and_then(|k| self.historicos.get(&k).cloned()).unwrap_or_default();
            self.mesa.antes = Some(h);
            self.mesa.proporcao = 0;
            self.mesa.em_pe = false;
            self.mesa.solta = false;
        }
        self.mesa.mostrado = (0, 0);
        self.info = false;
        self.menu = None;
        if let Some(t) = &mut self.tocador { t.pausar(); }
        self.modo = m;
        self.vista.ajustar();
        self.vista.pular();
    }
    pub fn cancelar_mesa(&mut self) {
        if let (Some(k), Some(h)) = (self.chave(), self.mesa.antes.take()) { self.historicos.insert(k, h); }
        self.sair_dos_modos();
        self.vista.ajustar();
        self.vista.pular();
    }
    pub fn concluir_mesa(&mut self) { self.mesa.antes = None; self.sair_dos_modos(); self.vista.ajustar(); self.vista.pular(); }

    /// Atalhos que só valem durante a edição. Devolve se um deles foi usado.
    pub fn atalhos_da_mesa(&mut self, q: &mut Quadro) -> bool {
        const N: Mods = Mods::NADA;
        if q.tecla(Tecla::ENTER, N) { self.concluir_mesa(); q.animar(); return true; }
        if self.modo != Modo::Cortar { return false; }
        for (t, x, y) in [(Tecla::DIR, 1.0, 0.0), (Tecla::ESQ, -1.0, 0.0), (Tecla::BAIXO, 0.0, 1.0), (Tecla::CIMA, 0.0, -1.0)] {
            // Setas movem o corte; com Shift, puxam o canto de baixo à direita.
            let (mover, puxar) = (q.tecla(t, N), q.tecla(t, Mods::SHIFT));
            if !mover && !puxar { continue; }
            let mut e = self.edicao();
            let m = e.girada(self.medida());
            let passo = m.0.max(m.1) as f64 / 100.0;
            let c = e.corte_real(self.medida());
            let g = e.nivel as f64;
            e.corte = Some(if mover { c.mover(x * passo, y * passo, g, m) } else { c.puxar(1, 1, x * passo, y * passo, self.razao(), g, m) });
            self.editar(e, TECLADO);
            q.animar();
            return true;
        }
        false
    }
    /// Largura dividida pela altura que o corte tem de respeitar.
    fn razao(&self) -> Option<f64> {
        let v = PROPORCOES[self.mesa.proporcao].1;
        let m = self.edicao().girada(self.medida());
        let r = if v == 0.0 { return None; } else if v < 0.0 { let r = m.0 as f64 / m.1.max(1) as f64; r.max(1.0 / r) } else { v };
        // Começa deitada ou em pé como a foto; o botão de inverter troca.
        Some(if (m.0 >= m.1) != self.mesa.em_pe { r } else { 1.0 / r })
    }
    fn por_proporcao(&mut self) {
        let Some(r) = self.razao() else { return };
        let mut e = self.edicao();
        e.corte = Some(Corte::maior(r, e.nivel as f64, e.girada(self.medida())));
        self.editar(e, 0);
    }

    pub fn mesa_de_edicao(&mut self, q: &mut Quadro, livre: Ret, palco: Ret) {
        if self.modo == Modo::Cortar { self.moldura_do_corte(q, palco); }
        self.ferramentas(q, livre);
        self.topo(q, livre, 1.0);
        self.mesa.nivelando = false;
        let r = ret(
            livre.meio().0 - livre.l.min(1112.0) / 2.0 + 16.0, livre.base() - MARGEM - self.mesa.altura(livre.l), livre.l.min(1112.0) - 32.0,
            self.mesa.altura(livre.l)
        );
        let v = q.mola_de(id("mesa sobe"), 0.0, 1.0, SALTO);
        let r = r.mover(0.0, 90.0 * (1.0 - v));
        capsula_presa(q, "mesa", r, 18.0);
        let d = r.recuar_xy(12.0, 0.0);
        let linha = if r.a > 100.0 { ret(d.x, r.base() - 56.0, d.l, 44.0) } else { ret(d.x, d.y + 14.0, d.l, 44.0) };
        let mut corpo = if r.a > 100.0 { ret(d.x, r.y + 9.0, d.l, 56.0) } else { d };
        // À direita, sempre os mesmos três: guardar já em arquivo, só concluir, ou voltar atrás.
        let (ls, lo, lc) = (largura_do_botao(q, t!("Save a copy")), largura_do_botao(q, t!("Done|edit")), largura_do_botao(q, t!("Cancel")));
        let mut b = linha;
        if botao_texto(q, id("mesa salvar"), b.dir(ls), t!("Save a copy"), true) { self.fazer(q, Acao::SalvarCopia); }
        b.dir(4.0);
        if botao_texto(q, id("mesa concluir"), b.dir(lo), t!("Done|edit"), false) { self.concluir_mesa(); q.animar(); }
        if botao_texto(q, id("mesa cancelar"), b.dir(lc), t!("Cancel"), false) { self.cancelar_mesa(); q.animar(); }
        if r.a < 100.0 { corpo.l = b.direita() - 12.0 - corpo.x; }
        match self.modo {
            Modo::Cortar => self.barra_cortar(q, corpo, b),
            Modo::Cor => self.barra_cor(q, corpo),
            Modo::Tamanho => self.barra_tamanho(q, corpo, b),
            _ => {}
        }
    }

    /// No topo: qual ferramenta, girar, espelhar, desfazer e comparar com o original.
    fn ferramentas(&mut self, q: &mut Quadro, livre: Ret) {
        let e = self.edicao();
        let (pode_d, pode_r) = self.chave().and_then(|k| self.historicos.get(&k)).map_or((false, false), |h| (h.pode_desfazer(), h.pode_refazer()));
        let l = 288.0 + 8.0 + 38.0 * 7.0 + 6.0;
        let estreita = livre.l < 1000.0;
        let r = ret(livre.meio().0 - l / 2.0, MARGEM + if estreita { 50.0 } else { 0.0 }, l, 42.0);
        self.mesa.limite_do_nome = if estreita { f32::MAX } else { r.x - 12.0 };
        capsula_presa(q, "ferramentas", r, 12.0);
        let mut d = r.recuar(3.0);
        let modos = [Modo::Cortar, Modo::Cor, Modo::Tamanho];
        let atual = modos.iter().position(|m| *m == self.modo).unwrap_or(0);
        if let Some(i) = segmentos(q, id("ferramenta"), d.esq(288.0), &[t!("Crop"), t!("Light and color"), t!("Size")], atual) { self.entrar_no_modo(modos[i]); }
        d.esq(8.0);
        let p = Visual { tam: 18.0, ..Default::default() };
        for (icone, nome, a, pode) in [
            (GIRAR_ESQUERDA, t!("Rotate left"), Acao::GirarEsquerda, true), (ic::GIRAR, t!("Rotate right"), Acao::GirarDireita, true),
            (ESPELHAR, t!("Flip"), Acao::Espelhar, true), (ESPELHAR_VERTICAL, t!("Flip vertically"), Acao::EspelharVertical, true),
            (DESFAZER, t!("Undo"), Acao::Desfazer, pode_d), (REFAZER, t!("Redo"), Acao::Refazer, pode_r)
        ] {
            let b = d.esq(38.0).centro(36.0, 36.0);
            if !pode { botao_apagado(q, b, icone, p.tam); } else if botao(q, id(("ferramenta", nome)), b, icone, nome, p).clicou { self.fazer(q, a); }
        }
        let b = d.esq(38.0).centro(36.0, 36.0);
        if e.tem_cor() {
            let s = botao(q, id("ver original"), b, ic::OLHO, t!("Hold to see the original colors"), p);
            self.mesa.original = s.segura;
        } else {
            self.mesa.original = false;
            botao_apagado(q, b, ic::OLHO, p.tam);
        }
    }

    // Cortar -------------------------------------------------------------------------------------------------------------
    /// O retângulo do corte na tela. O nível gira a foto por baixo dele; ele fica sempre reto.
    pub fn corte_na_tela(&self, palco: Ret) -> Ret {
        let c = self.edicao().corte_real(self.medida());
        let z = self.vista.z;
        let (mx, my) = palco.meio();
        ret(mx + (self.vista.x + (c.cx - c.l / 2.0) * z) as f32, my + (self.vista.y + (c.cy - c.a / 2.0) * z) as f32, (c.l * z) as f32, (c.a * z) as f32)
    }
    fn moldura_do_corte(&mut self, q: &mut Quadro, palco: Ret) {
        let r = self.corte_na_tela(palco);
        let s = q.tocar(id("corte mover"), r, Papel::Area, t!("Crop area"));
        if s.sobre { q.cursor(Cursor::Mover); }
        let mut puxando = s.arrasta.map(|a| (0, 0, a, s));
        if s.apertou { self.mesa.pega = Some((0, 0, self.edicao().corte_real(self.medida()))); }
        q.d.contorno(r, 0.0, BRANCO, 2.0);
        let n = if self.mesa.nivelando { 9 } else { 3 };
        let g = q.liga(id("grade fina"), self.mesa.nivelando, FIRME);
        for i in 1..n {
            let (x, y) = (r.x + r.l * i as f32 / n as f32, r.y + r.a * i as f32 / n as f32);
            // Os terços ficam; as linhas finas só ajudam enquanto se nivela.
            let c = BRANCO.alfa(if n == 3 || i % 3 == 0 { 1.0 } else { 0.45 * g });
            q.d.ret(ret(x - 0.5, r.y, 1.0, r.a), c);
            q.d.ret(ret(r.x, y - 0.5, r.l, 1.0), c);
        }
        // Lados: uma barrinha branca; cantos: as alças amarelas da prévia.
        for (ax, ay) in [(-1i8, 0i8), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let p = (r.x + r.l * (ax as f32 + 1.0) / 2.0, r.y + r.a * (ay as f32 + 1.0) / 2.0);
            let canto = ax != 0 && ay != 0;
            let alvo = if canto {
                ret(p.0 - 22.0, p.1 - 22.0, 44.0, 44.0)
            } else if ax != 0 {
                ret(p.0 - 14.0, r.y + 22.0, 28.0, (r.a - 44.0).max(1.0))
            } else {
                ret(r.x + 22.0, p.1 - 14.0, (r.l - 44.0).max(1.0), 28.0)
            };
            let nome = match (ax, ay) {
                (-1, 0) => t!("Left side"),
                (1, 0) => t!("Right side"),
                (0, -1) => t!("Top side"),
                (0, 1) => t!("Bottom side"),
                (-1, -1) => t!("Top left corner"),
                (1, -1) => t!("Top right corner"),
                (-1, 1) => t!("Bottom left corner"),
                _ => t!("Bottom right corner")
            };
            let s = q.tocar(id(("alça", ax, ay)), alvo, Papel::Area, nome);
            let g = q.liga(id(("alça g", ax, ay)), s.sobre || s.segura, SALTO);
            if canto {
                let t = 26.0 + 5.0 * g;
                let c = ret(p.0 - t / 2.0, p.1 - t / 2.0, t, t);
                q.d.caixa(c, 10.0, TINTA);
                q.d.caixa(c.recuar(3.0), 7.5, AMARELO);
            }
            else if r.l.min(r.a) > 90.0 {
                let (l, a) = if ax != 0 { (6.0 + 2.0 * g, 30.0) } else { (30.0, 6.0 + 2.0 * g) };
                let c = ret(p.0 - l / 2.0, p.1 - a / 2.0, l, a);
                q.d.caixa(c.recuar(-2.0), 5.0, TINTA);
                q.d.caixa(c, 3.0, BRANCO);
            }
            if s.sobre || s.segura {
                q.cursor(match (ax, ay) {
                    (_, 0) => Cursor::Lados,
                    (0, _) => Cursor::Altura,
                    (a, b) if a == b => Cursor::Diagonal,
                    _ => Cursor::DiagonalInversa
                });
            }
            if s.apertou { self.mesa.pega = Some((ax, ay, self.edicao().corte_real(self.medida()))); }
            if let Some(a) = s.arrasta { puxando = Some((ax, ay, a, s)); }
        }
        if let (Some((ax, ay, (dx, dy), _)), Some((bx, by, c))) = (puxando, self.mesa.pega) { if (ax, ay) == (bx, by) {
            let mut e = self.edicao();
            let (m, g, z) = (e.girada(self.medida()), e.nivel as f64, self.vista.z.max(1e-9));
            let (dx, dy) = (dx as f64 / z, dy as f64 / z);
            e.corte = Some(if (ax, ay) == (0, 0) { c.mover(dx, dy, g, m) } else { c.puxar(ax, ay, dx, dy, self.razao(), g, m) });
            let gesto = self.gesto;
            self.editar(e, gesto);
        } }
        // Medida do resultado, no canto de dentro.
        let m = self.edicao().sem_tamanho(self.medida());
        let t = em_pixels(m);
        let e = Estilo::novo(12.0).forte().centro();
        let l = q.d.largura(&t, &e) + 16.0;
        if puxando.is_some() && r.l > l + 20.0 && r.a > 60.0 {
            let c = ret(r.meio().0 - l / 2.0, r.y + 12.0, l, 24.0);
            q.d.caixa(c, q.t.raio(7.0), TINTA);
            q.d.texto(c, &t, &e, BRANCO);
        }
    }
    fn barra_cortar(&mut self, q: &mut Quadro, corpo: Ret, resto: Ret) {
        let duas = corpo.y + corpo.a < resto.y + 10.0;
        let mut d = corpo.centro(corpo.l, 44.0);
        let e = Estilo::novo(14.0).forte();
        let em_pe = { let m = self.edicao().girada(self.medida()); (m.0 < m.1) != self.mesa.em_pe };
        // Sem espaço, o texto vale mais que o desenho.
        let com_desenho = d.l >= 640.0;
        for (i, (nome, v)) in PROPORCOES.iter().enumerate() {
            let (nome, livre) = (t!(*nome), *v <= 0.0);
            // Em pé, 4:3 vira 3:4.
            let nome = if em_pe && !livre { nome.split_once(':').map_or(nome.to_string(), |(a, b)| format!("{b}:{a}")) } else { nome.to_string() };
            let desenho = com_desenho && i != 1;
            let l = q.d.largura(&nome, &e) + if desenho { 46.0 } else { 20.0 };
            if d.l < l { break; }
            let c = d.esq(l);
            d.esq(2.0);
            let s = q.tocar(id(("proporção", i)), c, Papel::Botao, &tf!("Ratio {nome}", nome));
            let ligado = q.liga(id(("proporção l", i)), self.mesa.proporcao == i, FIRME);
            let g = q.liga(id(("proporção g", i)), s.sobre, FIRME);
            q.estado(s.id, quadro::Estado::Escolhido(self.mesa.proporcao == i));
            q.d.caixa(c, q.t.raio(10.0), Cor::hex(0x33333e).alfa(g));
            q.d.caixa(c, q.t.raio(10.0), BRANCO.alfa(ligado));
            let tinta = BRANCO.misturar(TINTA, ligado);
            let mut x = c.recuar_xy(10.0, 0.0);
            if desenho {
                let (w, h) = [(18.0, 14.0), (0.0, 0.0), (16.0, 16.0), (20.0, 15.0), (20.0, 13.4), (22.0, 13.0)][i];
                let (w, h) = if em_pe && !livre { (h, w) } else { (w, h) };
                let m = x.esq(20.0);
                q.d.contorno(ret(m.meio().0 - w / 2.0, m.meio().1 - h / 2.0, w, h), 3.0, tinta, 2.0);
                x.esq(6.0);
            }
            q.d.texto(x.recuar_xy(-4.0, 0.0), &nome, &e.centro(), tinta);
            q.marca_foco(&s, 10.0);
            if s.clicou { self.mesa.proporcao = i; self.por_proporcao(); q.animar(); }
        }
        if self.mesa.proporcao > 0 && PROPORCOES[self.mesa.proporcao].1 != 1.0 && d.l >= 44.0 {
            if botao(q, id("inverter proporção"), d.esq(44.0), INVERTER, t!("Switch between landscape and portrait"), Visual { tam: 18.0, ..Default::default() }).clicou {
                self.mesa.em_pe = !self.mesa.em_pe;
                self.por_proporcao();
                q.animar();
            }
        }
        else { d.esq(44.0f32.min(d.l)); }
        // O nível fica no que sobra da linha, ou embaixo, junto dos botões.
        let mut n = if duas { let mut r = resto; r.l = (r.l - 12.0).min(420.0); r } else { d.esq(10.0); d };
        if n.l < 90.0 { return; }
        let nivel = self.edicao().nivel;
        let ln = q.d.largura(t!("Straighten"), &e) + 6.0;
        if n.l > ln + 150.0 { q.d.texto(n.esq(ln), t!("Straighten"), &e, BRANCO); }
        let t = format!("{}°", crate::info::decimal(nivel as f64, 1));
        q.d.texto(n.dir(46.0), &t, &Estilo::novo(14.0).direita(), TINTA_FRACA);
        let r = n.centro(n.l, 44.0);
        if let Some(v) = regua(q, id("nivelar"), r, t!("Straighten"), nivel / (2.0 * NIVEL) + 0.5, true) {
            let mut e = self.edicao();
            // De décimo em décimo de grau; perto de zero, encaixa.
            e.nivel = (((v - 0.5) * 2.0 * NIVEL) * 10.0).round() / 10.0;
            let m = e.girada(self.medida());
            // O corte encolhe só o preciso para nunca mostrar canto vazio; sem corte, usa o maior que couber na mesma forma.
            let g = e.nivel as f64;
            let base = if self.mesa.proporcao == 0 { self.edicao().corte } else { None };
            e.corte = match (base, self.razao()) {
                (Some(c), _) if c.cabe(g, m) => Some(c),
                (Some(c), _) => Some(c.encaixar(g, m)),
                (None, Some(r)) => Some(Corte::maior(r, g, m)),
                (None, None) if g == 0.0 => None,
                (None, None) => Some(Corte::inteiro(m).encaixar(g, m))
            };
            let gesto = self.gesto;
            self.editar(e, gesto);
            q.animar();
        }
        if q.rato().is_some_and(|p| r.contem(p)) || q.foco() == id("nivelar") { self.mesa.nivelando = true; }
    }

    // Luz e cor ----------------------------------------------------------------------------------------------------------
    fn barra_cor(&mut self, q: &mut Quadro, corpo: Ret) {
        let e = self.edicao();
        let l = (corpo.l + 12.0) / 4.0;
        let et = Estilo::novo(14.0).forte();
        type Qual = fn(&mut Edicao) -> &mut f32;
        let quatro: [(&str, f32, Qual); 4] = [
            (t!("Light|photo"), e.luz, |e| &mut e.luz), (t!("Contrast"), e.contraste, |e| &mut e.contraste), (t!("Saturation"), e.saturacao, |e| &mut e.saturacao),
            (t!("Warmth"), e.calor, |e| &mut e.calor)
        ];
        for (i, (nome, valor, campo)) in quatro.into_iter().enumerate() {
            let c = ret(corpo.x + l * i as f32, corpo.y, l - 12.0, corpo.a).centro(l - 12.0, 52.0);
            q.d.texto(ret(c.x + 8.0, c.y, c.l - 16.0, 24.0), nome, &et, BRANCO);
            let n = (valor * 100.0).round();
            q.d.texto(
                ret(c.x + 8.0, c.y, c.l - 16.0, 24.0), &if n > 0.0 { format!("+{n}") } else if n < 0.0 { format!("−{}", -n) } else { "0".into() },
                &Estilo::novo(14.0).direita(), TINTA_FRACA
            );
            if let Some(v) = regua(q, id(("ajuste", i)), ret(c.x, c.y + 23.0, c.l, 30.0), nome, valor / 2.0 + 0.5, true) {
                let mut e = self.edicao();
                *campo(&mut e) = ((v - 0.5) * 200.0).round() / 100.0;
                let gesto = self.gesto;
                self.editar(e, gesto);
                q.animar();
            }
        }
    }

    // Tamanho ------------------------------------------------------------------------------------------------------------
    fn por_tamanho(&mut self, t: (u32, u32)) {
        let mut e = self.edicao();
        let cheio = e.sem_tamanho(self.medida());
        e.tamanho = (t != cheio).then_some(t);
        let gesto = self.gesto;
        self.editar(e, gesto);
    }
    fn barra_tamanho(&mut self, q: &mut Quadro, corpo: Ret, resto: Ret) {
        let e = self.edicao();
        let cheio = e.sem_tamanho(self.medida());
        let agora = e.tamanho.unwrap_or(cheio);
        if self.mesa.mostrado != agora {
            if q.foco() != id("largura") { self.mesa.largura.por(&agora.0.to_string()); }
            if q.foco() != id("altura") { self.mesa.altura.por(&agora.1.to_string()); }
            self.mesa.mostrado = agora;
        }
        let mut d = corpo.centro(corpo.l, 40.0);
        let es = Estilo::novo(14.0);
        let mut mudou = None;
        for (i, nome) in [t!("Width"), t!("Height")].into_iter().enumerate() {
            q.d.texto(d.esq(q.d.largura(nome, &es.forte()) + 10.0), nome, &es.forte(), BRANCO);
            let c = if i == 0 { &mut self.mesa.largura } else { &mut self.mesa.altura };
            let r = q.campo(id(if i == 0 { "largura" } else { "altura" }), d.esq(84.0), c, &OpcoesCampo { dica: nome, seleciona: true, ..Default::default() });
            if r.mudou {
                let v = c.texto().chars().filter(char::is_ascii_digit).collect::<String>().parse::<u32>().ok().filter(|v| (1..=MAXIMO).contains(v));
                if let Some(v) = v { mudou = Some((i, v)); }
            }
            if r.enter { self.concluir_mesa(); q.animar(); return; }
            if r.esc { q.focar(0); }
            if i == 0 {
                let presa = !self.mesa.solta;
                let b = d.esq(48.0).centro(40.0, 40.0);
                if botao(
                    q, id("prender proporção"), b, ic::CADEADO, if presa { t!("Ratio locked: unlock it") } else { t!("Lock the ratio") },
                    Visual { ligado: presa, tam: 17.0, ..Default::default() }
                ).clicou {
                    self.mesa.solta = presa;
                    if self.mesa.solta { } else { let a = acompanha(agora.0, cheio.0, cheio.1); self.por_tamanho((agora.0, a)); }
                    q.animar();
                }
            }
        }
        if let Some((i, v)) = mudou {
            let novo = match (i, self.mesa.solta) {
                (0, false) => (v, acompanha(v, cheio.0, cheio.1)),
                (0, true) => (v, agora.1),
                (_, false) => (acompanha(v, cheio.1, cheio.0), v),
                _ => (agora.0, v)
            };
            self.por_tamanho(novo);
            q.animar();
        }
        d.esq(18.0);
        for p in [25u32, 50, 75, 100, 200] {
            if d.l < 52.0 { break; }
            let c = d.esq(52.0);
            let t = ((cheio.0 as f64 * p as f64 / 100.0).round().max(1.0) as u32, (cheio.1 as f64 * p as f64 / 100.0).round().max(1.0) as u32);
            if t.0.max(t.1) > MAXIMO { break; }
            let nome = format!("{p}%");
            let s = q.tocar(id(("por cento", p)), c, Papel::Botao, &nome);
            let g = q.liga(id(("por cento g", p)), s.sobre, FIRME);
            let l = q.liga(id(("por cento l", p)), t == agora, FIRME);
            q.d.caixa(c.recuar_xy(1.0, 0.0), q.t.raio(10.0), Cor::hex(0x33333e).alfa(g));
            q.d.caixa(c.recuar_xy(1.0, 0.0), q.t.raio(10.0), BRANCO.alfa(l));
            q.d.texto(c, &nome, &es.forte().centro(), BRANCO.misturar(TINTA, l));
            q.marca_foco(&s, 10.0);
            if s.clicou { self.por_tamanho(t); q.focar(0); q.animar(); }
        }
        // De quanto para quanto.
        let duas = corpo.y + corpo.a < resto.y + 10.0;
        let t = tf!("Was {}"; em_pixels(cheio));
        let onde = if duas { resto } else { d };
        if agora != cheio && onde.l > q.d.largura(&t, &es) + 12.0 {
            q.d.texto(onde.recuar_xy(6.0, 0.0), &t, &if duas { es } else { es.direita() }, TINTA_FRACA);
        }
    }
}

/// Como `segmentos` da base, com a marca branca das cápsulas da foto.
fn segmentos(q: &mut Quadro, chave: Id, r: Ret, opcoes: &[&str], atual: usize) -> Option<usize> {
    let l = r.l / opcoes.len() as f32;
    let raio = q.t.raio(9.0);
    let x = q.mola(id((chave, "x")), atual as f32, FIRME);
    q.d.caixa(ret(r.x + l * x, r.y, l, r.a), raio, BRANCO);
    let mut novo = None;
    for (i, o) in opcoes.iter().enumerate() {
        let c = ret(r.x + l * i as f32, r.y, l, r.a);
        let s = q.tocar(id((chave, i)), c, Papel::Aba, o);
        q.estado(s.id, quadro::Estado::Escolhido(i == atual));
        let perto = (1.0 - (x - i as f32).abs()).clamp(0.0, 1.0);
        q.d.texto(c, o, &Estilo::novo(14.0).forte().centro(), BRANCO.misturar(TINTA, perto));
        q.marca_foco(&s, raio);
        if s.clicou && i != atual { novo = Some(i); }
    }
    novo
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn um_lado_acompanha_o_outro() {
        assert_eq!(acompanha(3000, 6000, 4000), 2000);
        assert_eq!(acompanha(1, 6000, 4000), 1);
        assert_eq!(acompanha(30_000, 10, 4000), MAXIMO);
        assert_eq!(acompanha(5, 0, 10), 50);
    }
}
