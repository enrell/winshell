//! O que fica por cima da imagem: título, linha do tempo, botões e avisos. Aparecem quando você mexe e saem sozinhos. Sem `unsafe`.
use crate::{
    acoes::{nome_velocidade, Acao},
    motor::Motivo,
    tela::{horas, Estado, Player},
};
use winshell::ui::{Estado as EstadoPeca, *};

const MARGEM: f32 = 16.0;
const PAINEL: f32 = 104.0;
/// Do rodapé da janela até o alto dos controles.
pub const ALTO: f32 = PAINEL + MARGEM;
/// Quanto tempo os controles ficam depois da última mexida.
const FICA: f64 = 2.2;

/// Tocar e pausar cheios. `c` vai de 0, o triângulo, a 1, as duas barras: ele se parte em dois e as metades se endireitam.
pub fn sinal(d: &Desenho, (x, y): (f32, f32), r: f32, c: f32, cor: Cor) {
    let c = c.clamp(0.0, 1.0);
    let m = |a: f32, b: f32| a + (b - a) * c;
    // O triângulo parece centrado um pouco à direita do meio da caixa dele.
    let p = |px: f32, py: f32| (x + px * r, y + py * r);
    let (e, w) = (m(-0.62, -0.72), m(0.22, -0.18));
    d.poligono(&[p(e, -0.95), p(w, m(-0.45, -0.95)), p(w, m(0.45, 0.95)), p(e, 0.95)], cor);
    let (e, w) = (m(0.21, 0.18), m(1.0, 0.72));
    d.poligono(&[p(e, m(-0.455, -0.95)), p(w, m(0.0, -0.95)), p(w, m(0.0, 0.95)), p(e, m(0.455, 0.95))], cor);
}

/// Dois botões do mesmo tamanho, lado a lado nesta largura, mostram os nomes inteiros?
fn cabem_dois(q: &Quadro, l: f32, a: &str, b: &str) -> bool {
    let e = Estilo::novo(14.0).forte();
    q.d.largura(a, &e).max(q.d.largura(b, &e)) + 28.0 <= (l - 12.0) / 2.0
}

impl Player {
    /// O vídeo inteiro é um botão: clique toca e pausa, dois cliques enchem a tela, arrastar move a janela. Devolve o quanto os controles estão à mostra.
    pub fn superficie(&mut self, q: &mut Quadro, r: Ret) -> f32 {
        let s = q.tocar(id("imagem"), r, Papel::Area, t!("Video"));
        if s.duplo {
            self.fazer(q, Acao::TelaCheia);
        }
        if s.clicou && self.video() && self.menu.is_none() {
            self.fazer(q, Acao::Tocar);
            // Com os controles à mostra, o próprio botão já conta.
            self.eco = None;
        }
        if s.direito {
            self.menu = q.rato().map(|p| Menu::em(self.menu_geral(), p));
        }
        if s.arrasta.is_some() && !self.cheia {
            if !std::mem::replace(&mut self.movendo, true) {
                q.depois("mover a janela", |p| p.arrastar());
            }
        } else if !s.segura {
            self.movendo = false;
        }
        if let Some(v) = q.roda(r) {
            self.fazer(q, Acao::Volume(self.prefs.volume + v * 0.05));
        }
        let parado = q.agora - self.mexeu;
        let fora = self.rato.is_none();
        let fica = !self.video() || self.estado != Estado::Pronto || !self.tocando() || self.arrasta.is_some() || self.menu.is_some() || self.sobre && !fora || self.ver_fila || q.foco_visivel();
        let mostra = fica || parado < if fora { 0.6 } else { FICA };
        if !mostra {
            // Escondidos, não há aonde o Tab ir: ele os traz de volta.
            q.quer_tab();
            // Com outro programa em uso, o ponteiro é dele: fica à vista mesmo parado sobre o vídeo.
            if s.sobre && q.janela_ativa() {
                q.cursor(Cursor::Nenhum);
            }
        } else if !fica {
            q.acordar_em(FICA - parado);
        }
        q.liga(id("controles à mostra"), mostra, LENTA).clamp(0.0, 1.0)
    }

    pub fn controles(&mut self, q: &mut Quadro, r: Ret, v: f32) {
        self.sobre = false;
        if v < 0.01 {
            return;
        }
        self.cabeca(q, r, v);
        let t = q.t;
        let l = (r.l - 2.0 * MARGEM).min(1000.0);
        let c = ret(r.x + (r.l - l) / 2.0, r.base() - MARGEM - PAINEL + (PAINEL + 2.0 * MARGEM) * (1.0 - v), l, PAINEL);
        q.tocar(id("fundo dos controles"), c, Papel::Area, "");
        self.sobre |= q.rato().is_some_and(|p| c.contem(p));
        q.d.caixa(c, t.raio(16.0), t.solido);
        q.d.contorno(c, t.raio(16.0), t.borda, 1.0);
        let mut d = c.recuar_xy(16.0, 0.0);
        d.topo(8.0);
        let linha = d.topo(36.0);
        self.tempo(q, linha, r);
        d.a = 48.0;
        self.botoes(q, d);
    }

    /// O nome à esquerda e os botões da janela à direita, cada um no seu cartão, para dar leitura sobre qualquer cena.
    fn cabeca(&mut self, q: &mut Quadro, r: Ret, v: f32) {
        let t = q.t;
        let sobe = -(48.0 + MARGEM) * (1.0 - v);
        let topo = ret(r.x + MARGEM, r.y + MARGEM + sobe, r.l - 2.0 * MARGEM, 44.0);
        let video = self.video();
        let raio = t.raio(12.0);
        let janela = !self.cheia;
        let (tinta, fraco) = if video { (t.texto, t.fraco) } else { (BRANCO.fixa(), BRANCO.fixa().alfa(0.72)) };
        if !video && janela {
            // Na música não há o que pegar pela imagem: o alto da janela é o título de sempre.
            q.titulo(ret(r.x, r.y, r.l, MARGEM + 44.0));
        }
        let mut b = topo;
        let largo = if janela { 128.0 } else { 0.0 };
        let mut botoes = b.dir(largo);
        if janela {
            if video {
                q.d.caixa(botoes, raio, t.solido);
                q.d.contorno(botoes, raio, t.borda, 1.0);
            }
            b.dir(8.0);
            botoes.dir(4.0);
            q.botoes_janela(botoes, tinta);
        }
        let nome = self.nome();
        let e = Estilo::novo(14.0).forte();
        // Espremido pela fila aberta, o nome vale mais do que a conta, que a própria fila já mostra.
        let conta = if self.fila.itens.len() > 1 && b.l > 160.0 { format!("{}/{}", self.fila.atual + 1, self.fila.itens.len()) } else { String::new() };
        let lc = if conta.is_empty() { 0.0 } else { q.d.largura(&conta, &Estilo::novo(13.0)) + 12.0 };
        if video {
            let c = b.esq((q.d.largura(&nome, &e) + 34.0 + lc).min(b.l));
            q.tocar(id("nome"), c, if janela { Papel::Titulo } else { Papel::Area }, &nome);
            self.sobre |= q.rato().is_some_and(|p| c.contem(p) || botoes.contem(p));
            q.d.caixa(c, raio, t.solido);
            q.d.contorno(c, raio, t.borda, 1.0);
            let mut d = c.recuar_xy(16.0, 0.0);
            if lc > 0.0 {
                q.d.texto(d.dir(lc), &conta, &Estilo::novo(13.0).direita(), fraco);
            }
            q.d.texto(d, &nome, &e, tinta);
        } else {
            let mut b = b.recuar_xy(8.0, 0.0);
            // O nome já está grande no meio, menos quando não deu para abrir.
            if matches!(self.estado, Estado::Falhou(_)) {
                q.d.texto(b.esq((q.d.largura(&nome, &e) + 12.0).min(b.l - lc)), &nome, &e, tinta);
            }
            q.d.texto(b, &conta, &Estilo::novo(13.0).meio(), fraco);
        }
    }

    fn tempo(&mut self, q: &mut Quadro, linha: Ret, tela: Ret) {
        let t = q.t;
        let (total, pos, preso) = (self.duracao(), self.posicao(), self.preso());
        let dura = total.unwrap_or(0.0);
        let e = Estilo::novo(13.0).meio();
        let largo = if dura.max(pos) >= 3600.0 { 62.0 } else { 46.0 };
        let mut r = linha;
        q.d.texto(r.esq(largo), &horas(pos), &e, t.texto);
        // O lado direito troca entre o total e o que falta.
        let d = r.dir(largo + 6.0);
        if total.is_some() {
            let s = q.tocar(id("total"), d, Papel::Botao, if self.resta { t!("Show total time") } else { t!("Show time left") });
            self.resta ^= s.clicou;
            q.d.texto(d, &if self.resta { format!("-{}", horas(dura - pos)) } else { horas(dura) }, &e.direita(), if s.sobre { t.texto } else { t.fraco });
            q.marca_foco(&s, t.raio(6.0));
        }
        let r = r.recuar_xy(6.0, 0.0);
        let k = id("linha do tempo");
        let frac = if dura > 0.0 { (pos / dura).clamp(0.0, 1.0) } else { 0.0 } as f32;
        // Sem poder pular, a linha só mostra onde está.
        let s = if preso { Resposta::default() } else { q.tocar(k, r, Papel::Deslizador, t!("Position|in the video")) };
        if !preso {
            q.estado(k, EstadoPeca::Valor(frac));
        }
        let g = q.liga(id((k, "g")), (s.sobre || s.segura) && dura > 0.0, SALTO);
        let onde = |x: f32| ((x - r.x) / r.l.max(1.0)).clamp(0.0, 1.0) as f64 * dura;
        if dura > 0.0 && matches!(self.estado, Estado::Pronto | Estado::Acabou) {
            if let (true, true, Some(p)) = (s.segura, self.soltou, q.rato()) {
                let x = onde(p.0);
                if self.arrasta != Some(x) {
                    self.arrasta = Some(x);
                    if let Some(m) = &mut self.motor {
                        m.ir(x, true);
                    }
                }
            }
            if s.soltou {
                if let Some(x) = self.arrasta.take() {
                    self.soltar(x);
                }
            }
            if let Some(v) = q.valor_pedido(k) {
                self.pular(v as f64 * dura);
            }
        }
        if !s.segura {
            // O arraste foi interrompido, por outra janela por exemplo: vale o lugar em que estava.
            if let Some(x) = self.arrasta.take() {
                self.soltar(x);
            }
            self.soltou = true;
        }
        q.marca_foco(&s, t.raio(6.0));
        let a = 4.0 + 5.0 * g;
        let trilho = ret(r.x, r.meio().1 - a / 2.0, r.l, a);
        q.d.caixa(trilho, a / 2.0, t.texto.alfa(0.28));
        let x = r.l * frac;
        q.d.caixa(ret(trilho.x, trilho.y, x.max(a.min(r.l)), a), a / 2.0, t.destaque);
        if !preso {
            q.d.circulo((r.x + x, r.meio().1), 5.0 + 4.0 * g, t.destaque);
        }
        if s.sobre || s.segura {
            if let Some(p) = q.rato().filter(|_| dura > 0.0) {
                self.sob_o_ponteiro(q, p.0.clamp(r.x, r.direita()), onde(p.0), linha.y, tela);
            }
        }
    }
    /// A cena e a hora no lugar em que o ponteiro está.
    fn sob_o_ponteiro(&mut self, q: &mut Quadro, x: f32, quando: f64, y: f32, tela: Ret) {
        let t = q.t;
        if let Some(p) = &mut self.previa {
            p.pedir(quando);
        }
        let v = q.mola_de(id("prévia"), 0.0, 1.0, FIRME).clamp(0.0, 1.0);
        let mini = self.mini.as_ref().filter(|_| self.previa.is_some() && tela.a > 320.0);
        let (l, a) = mini.map_or((64.0, 0.0), |m| {
            let e = (200.0 / m.l).min(150.0 / m.a);
            (m.l * e, m.a * e)
        });
        let c = ret(x - l / 2.0 - 4.0, y - 18.0 - a - 32.0, l + 8.0, a + 32.0).prender(&tela.recuar(8.0));
        q.d.camada(c.recuar(-4.0), 0.0, v);
        q.d.caixa(c, t.raio(10.0), t.solido);
        q.d.contorno(c, t.raio(10.0), t.borda, 1.0);
        let mut d = c.recuar(4.0);
        let hora = d.baixo(24.0);
        if let Some(m) = mini {
            q.d.imagem(m, d, Ajuste::Cobrir, t.raio(7.0), 1.0);
        }
        q.d.texto(hora, &horas(quando), &Estilo::novo(13.0).forte().centro(), t.texto);
        q.d.fim_camada();
    }

    fn botoes(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        let video = self.video();
        let b = |x: f32| ret(x, r.y + 5.0, 38.0, 38.0);
        let (mut mx, my) = r.meio();
        if r.l < 480.0 {
            // Estreita: o meio passa a ser o que sobra entre o som e os botões da direita.
            mx = (r.x + 30.0 + r.direita() - 112.0) / 2.0;
        }
        // Dos do meio aparecem os que couberem: com a fila aberta em uma janela pequena, sobra lugar só para tocar.
        let cabe = |meia: f32| mx - meia >= r.x + 30.0 && mx + meia <= r.direita() - 110.0;
        // No meio, o principal: um quadrado que vira círculo quando toca.
        let toca = self.tocando() || self.estado == Estado::Abrindo && self.quer_tocar;
        let p = ret(mx - 23.0, my - 23.0, 46.0, 46.0);
        let nome = if self.estado == Estado::Acabou { t!("Play again") } else if toca { t!("Pause") } else { t!("Play") };
        let s = q.tocar(id("tocar"), p, Papel::Botao, nome);
        let e = q.mola(id("tocar e"), if s.segura { 0.88 } else if s.sobre { 1.08 } else { 1.0 }, SALTO);
        let c = q.liga(id("tocar c"), toca, SALTO);
        let v = p.escalar(e);
        q.d.caixa(v, 13.0 + 10.0 * c, t.destaque);
        if self.estado == Estado::Acabou {
            q.d.icone_em(ic::ATUALIZAR, v, 22.0, t.no_destaque, 2.6, 1.0);
        } else {
            sinal(q.d, v.meio(), 9.0 * e, c, t.no_destaque);
        }
        q.marca_foco(&s, 16.0);
        q.dica(&s, nome);
        if s.clicou {
            self.fazer(q, Acao::Tocar);
            self.eco = None;
        }
        let preso = self.preso();
        for (x, icone, nome, d) in [(mx - 71.0, ic::VOLTAR_10, t!("Back 10 seconds"), -10.0), (mx + 33.0, ic::AVANCAR_10, t!("Forward 10 seconds"), 10.0)] {
            if !cabe(71.0) {
                break;
            }
            let c = b(x);
            if preso {
                q.icone_apagado(c, icone);
                continue;
            }
            let k = id(("dez", d < 0.0));
            let s = q.tocar(k, c, Papel::Botao, nome);
            let g = q.liga(id((k, "g")), s.sobre, FIRME);
            // A seta dá um tranco para o lado em que o tempo anda.
            let giro = q.mola(id((k, "giro")), if s.segura { d as f32 * 0.012 } else { 0.0 }, SALTO);
            q.d.caixa(c, t.raio(8.0), t.sobre.alfa(t.sobre.a * g));
            q.d.transformar(c.meio(), 1.0, giro, (0.0, 0.0));
            q.d.icone_em(icone, c, 27.0, t.texto, 1.9, 1.0);
            q.d.fim_transformar();
            q.d.texto(c.mover(0.0, 0.5), "10", &Estilo::novo(9.5).negrito().centro(), t.texto);
            q.marca_foco(&s, t.raio(8.0));
            q.dica(&s, nome);
            if s.clicou {
                self.fazer(q, Acao::Andar(d));
                self.eco = None;
            }
        }
        let (antes, depois) = (self.fila.vizinho(-1).is_some() || self.posicao() >= 4.0, self.proximo().is_some());
        for (x, icone, nome, a, pode) in [(mx - 113.0, ic::ANTERIOR, t!("Previous"), Acao::Anterior, antes), (mx + 75.0, ic::PROXIMA, t!("Next"), Acao::Proximo, depois)] {
            if !cabe(113.0) {
                break;
            }
            if !pode {
                q.icone_apagado(b(x), icone);
            } else if q.botao_icone(id(("vizinho", x < mx)), b(x), icone, nome, false).clicou {
                self.fazer(q, a);
            }
        }
        // À esquerda, o som.
        let mudo = self.prefs.mudo || self.prefs.volume == 0.0;
        if q.botao_icone(id("mudo"), b(r.x - 8.0), if mudo { ic::MUDO } else { ic::SOM }, if mudo { t!("Sound on") } else { t!("Mute") }, false).clicou {
            self.fazer(q, Acao::Mudo);
            self.eco = None;
        }
        let ate = mx - 113.0 - 12.0;
        let l = (ate - (r.x + 34.0)).min(130.0);
        if l > 70.0 {
            let v = if self.prefs.mudo { 0.0 } else { self.prefs.volume };
            if let Some(n) = q.deslizador(id("volume"), ret(r.x + 34.0, r.y + 6.0, l, 36.0), t!("Volume"), v) {
                self.fazer(q, Acao::Volume(n));
                self.eco = None;
            }
        }
        // À direita, do mais usado para o menos.
        let mut x = r.direita() + 8.0 - 38.0;
        let lugar = |x: &mut f32| {
            let r = b(*x);
            *x -= 40.0;
            r
        };
        let espaco = r.direita() - (mx + 113.0);
        if q.botao_icone(id("cheia"), lugar(&mut x), ic::TELA_CHEIA, if self.cheia { t!("Leave full screen") } else { t!("Full screen") }, self.cheia).clicou {
            self.fazer(q, Acao::TelaCheia);
        }
        if q.botao_icone(id("ver fila"), lugar(&mut x), ic::FILA, t!("Queue"), self.ver_fila).clicou {
            self.fazer(q, Acao::Fila);
        }
        let c = lugar(&mut x);
        if q.botao_icone(id("mais"), c, ic::TRES_PONTOS, t!("More options"), false).clicou {
            self.menu = Some(Menu::de_botao(self.menu_geral(), c));
        }
        if espaco > 200.0 {
            let c = lugar(&mut x);
            let rapido = (self.velocidade - 1.0).abs() > 0.01;
            let s = q.tocar(id("velocidade"), c, Papel::Botao, t!("Speed"));
            let g = q.liga(id("velocidade g"), s.sobre, FIRME);
            q.d.caixa(c, t.raio(8.0), if rapido { t.ativo } else { t.sobre.alfa(t.sobre.a * g) });
            q.d.texto(c, &nome_velocidade(self.velocidade), &Estilo::novo(if self.velocidade.fract() == 0.0 { 14.0 } else { 12.0 }).forte().centro(), t.texto);
            q.marca_foco(&s, t.raio(8.0));
            q.dica(&s, t!("Speed"));
            if s.clicou {
                self.menu = Some(Menu::de_botao(self.menu_velocidade(), c));
            }
        }
        if espaco > 160.0 && video {
            let c = lugar(&mut x);
            if q.botao_icone(id("legendas"), c, ic::LEGENDA, t!("Subtitles"), self.legenda.is_some()).clicou {
                self.menu = Some(Menu::de_botao(self.menu_legendas(), c));
            }
        }
    }

    /// O aviso curto do que se fez pelo teclado, e os recados com algo a fazer.
    pub fn ecos(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        let vivo = self.eco.as_ref().is_some_and(|e| q.agora - e.em < 0.9);
        let v = q.liga(id("eco"), vivo, FIRME);
        if v < 0.01 && !vivo {
            self.eco = None;
        }
        if let Some(e) = &self.eco {
            if vivo {
                q.acordar_em(0.9 - (q.agora - e.em));
            }
            let est = Estilo::novo(16.0).forte();
            let lt = q.d.largura(&e.texto, &est);
            let barra = if e.barra.is_some() { 120.0 } else { 0.0 };
            let l = (lt + 60.0 + barra).min(r.l - 32.0);
            let c = ret(r.x + (r.l - l) / 2.0, r.y + (r.a * 0.16).max(76.0), l, 48.0);
            q.d.camada(c.recuar(-6.0), 0.0, v.clamp(0.0, 1.0));
            q.d.transformar(c.meio(), 0.94 + 0.06 * v, 0.0, (0.0, 0.0));
            q.d.caixa(c, t.raio(14.0), t.solido);
            q.d.contorno(c, t.raio(14.0), t.borda, 1.0);
            let mut d = c.recuar_xy(14.0, 0.0);
            let i = d.esq(24.0);
            q.d.icone(e.icone, i, 20.0, t.texto);
            d.esq(8.0);
            if let Some(b) = e.barra {
                let w = d.dir(barra - 14.0).centro(barra - 14.0, 6.0);
                q.d.caixa(w, 3.0, t.ativo.sobre(t.solido));
                q.d.caixa(ret(w.x, w.y, w.l * b.clamp(0.0, 1.0), 6.0), 3.0, t.destaque);
            }
            q.d.texto(d, &e.texto, &est, t.texto);
            q.d.fim_transformar();
            q.d.fim_camada();
        }
        if self.recado.as_ref().is_some_and(|r| q.agora >= r.2) {
            self.recado = None;
        }
        let Some((texto, acao, ate)) = self.recado.clone() else { return };
        q.acordar_em(ate - q.agora);
        let e = Estilo::novo(14.0);
        let la = acao.as_ref().map_or(0.0, |a| q.d.largura(a.0, &e.forte()) + 28.0);
        let l = (q.d.largura(&texto, &e) + 36.0 + la).min(r.l - 32.0);
        let v = q.mola_de(id(("recado", &texto)), 0.0, 1.0, SALTO);
        // Logo acima dos controles.
        let base = if self.estado == Estado::Vazio { r.base() - 24.0 } else { r.base() - ALTO - 12.0 };
        let c = ret(r.x + (r.l - l) / 2.0, base - 48.0 * v, l, 48.0);
        q.tocar(id("recado"), c, Papel::Area, &texto);
        q.d.caixa(c, t.raio(12.0), t.solido);
        q.d.contorno(c, t.raio(12.0), t.borda, 1.0);
        let mut d = c.recuar_xy(6.0, 6.0);
        if let Some((n, a)) = acao {
            if q.botao(id("recado agir"), d.dir(la - 4.0), n, Botao::Comum) {
                self.recado = None;
                self.fazer(q, a);
            }
        }
        q.d.texto(d.recuar_xy(12.0, 0.0), &texto, &e, t.texto);
    }

    /// O vídeo acabou: de novo, ou o próximo.
    pub fn fim(&mut self, q: &mut Quadro, r: Ret) {
        let v = q.mola_de(id(("fim", self.fila.atual)), 0.0, 1.0, LENTA).clamp(0.0, 1.0);
        q.d.ret(r, crate::tela::PRETO.alfa(0.72 * v));
        let proximo = self.fila.vizinho(1).map(|i| crate::fila::nome(&self.fila.itens[i]));
        let l = 420.0f32.min(r.l - 48.0);
        let mut c = r.centro(l, if proximo.is_some() { 140.0 } else { 44.0 }).mover(0.0, -36.0 + 16.0 * (1.0 - v));
        let branco = BRANCO.fixa();
        if let Some(n) = &proximo {
            q.d.texto(c.topo(24.0), t!("Up next"), &Estilo::novo(14.0).centro(), branco.alfa(0.75));
            q.d.texto(c.topo(40.0), n, &Estilo::novo(24.0).negrito().centro(), branco);
            c.topo(24.0);
        }
        let mut b = c.topo(44.0);
        if proximo.is_some() {
            let dois = cabem_dois(q, b.l, t!("Play again"), t!("Play next"));
            let w = if dois { (b.l - 12.0) / 2.0 } else { b.l };
            if q.botao(id("fim próximo"), b.dir(w), t!("Play next"), Botao::Principal) {
                self.fazer(q, Acao::Proximo);
            }
            if !dois {
                // "Tocar de novo" continua nos controles.
                return;
            }
            b.dir(12.0);
        } else {
            b = b.centro(200.0, 44.0);
        }
        if q.botao(id("fim repetir"), b, t!("Play again"), if proximo.is_some() { Botao::Comum } else { Botao::Principal }) {
            self.fazer(q, Acao::Comeco);
        }
    }
    pub fn falha(&mut self, q: &mut Quadro, r: Ret, m: Motivo) {
        let (titulo, texto) = match m {
            Motivo::Formato => (t!("Windows can't play this file"), t!("It uses a format this PC doesn't have, or the file is damaged. Another player may be able to open it.")),
            Motivo::Leitura => (t!("Couldn't read this file"), t!("It may have been moved or deleted, its disk may have been removed, or you may not have permission to open it.")),
            Motivo::Placa | Motivo::Tocador => (t!("Windows couldn't start playing"), t!("Close some programs and try again. If it keeps happening, restart the PC.")),
            Motivo::SemMidia => (t!("This Windows came without media support"), t!("Install the Media Feature Pack in Settings, Optional features, then open the player again.")),
        };
        let branco = BRANCO.fixa();
        let l = 460.0f32.min(r.l - 48.0);
        // O que há entre o nome e os controles.
        let mut livre = r;
        livre.topo(MARGEM + 52.0);
        livre.baixo(ALTO + 8.0);
        let medir = |tt: f32, te: f32| {
            let (et, e) = (Estilo::novo(tt).negrito().linhas().centro(), Estilo::novo(te).linhas().centro());
            let (ah, at) = (q.d.altura(titulo, &et, l), q.d.altura(texto, &e, l));
            (et, e, ah, at, ah + at + 36.0 + 44.0)
        };
        // Em uma janela pequena, letras menores; e sem lugar nem assim, só o título e o que fazer.
        let mut medidas = medir(24.0, 15.0);
        if medidas.4 > livre.a {
            medidas = medir(18.0, 13.0);
        }
        let (et, e, ah, at, alto) = medidas;
        let explica = alto <= livre.a;
        let mut c = r.centro(l, if explica { alto } else { ah + 16.0 + 44.0 }).mover(0.0, -30.0).prender(&livre);
        q.d.texto(c.topo(ah), titulo, &et, branco);
        if explica {
            c.topo(12.0);
            q.d.texto(c.topo(at), texto, &e, branco.alfa(0.8));
            c.topo(24.0);
        } else {
            c.topo(16.0);
        }
        let mut b = c.topo(44.0);
        let primeiro = match m {
            Motivo::Formato => Some((t!("Open with another app"), Acao::AbrirCom)),
            Motivo::SemMidia => None,
            // O disco pode voltar, e a placa de vídeo também.
            Motivo::Leitura | Motivo::Placa | Motivo::Tocador => Some((t!("Try again"), Acao::DeNovo)),
        };
        let sozinho = primeiro.is_none();
        // Sem lugar para os dois, o próximo continua na fila e na tecla N.
        let segundo = self.fila.vizinho(1).is_some() && primeiro.as_ref().is_none_or(|p| cabem_dois(q, b.l, p.0, t!("Play next")));
        if let Some((nome, a)) = primeiro {
            let w = if segundo { (b.l - 12.0) / 2.0 } else { b.l.min(240.0) };
            let r = if segundo { b.esq(w) } else { b.centro(w, 44.0) };
            if q.botao(id("falha outro"), r, nome, Botao::Principal) {
                self.fazer(q, a);
            }
            b.esq(12.0);
        }
        if segundo {
            let r = if sozinho { b.centro(200.0, 44.0) } else { b };
            if q.botao(id("falha próximo"), r, t!("Play next"), Botao::Comum) {
                self.fazer(q, Acao::Proximo);
            }
        }
    }
}
