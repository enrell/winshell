//! Peças prontas: botões, chaves, deslizadores, avisos e diálogos, já com movimento, teclado e as cores do tema.
use super::{base::*, desenho::Estilo, icones as ic, mola::*, quadro::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Botao { /// Cor de destaque: no máximo um por tela.
    Principal, Comum, /// Sem fundo até passar o mouse.
    Leve, /// Ação que apaga ou encerra.
    Perigo }

impl Quadro<'_> {
    /// Botão com texto. Altura sugerida: 36 a 40.
    pub fn botao(&mut self, chave: Id, r: Ret, texto: &str, tipo: Botao) -> bool {
        let s = self.tocar(chave, r, Papel::Botao, texto); let g = self.liga(id((chave, "g")), s.sobre, FIRME); let e = self.mola(id((chave, "e")), if s.segura { 0.95 } else { 1.0 }, SALTO); let raio = self.t.raio(8.0); let t = self.t;
        let (fundo, tinta) = match tipo { Botao::Principal => (t.destaque.misturar(BRANCO, 0.18 * g), t.no_destaque), Botao::Comum => (t.campo.misturar(t.ativo, g), t.texto), Botao::Leve => (t.sobre.alfa(t.sobre.a * g), t.texto), Botao::Perigo => (CORAL.misturar(BRANCO, 0.15 * g), TINTA) };
        let v = r.escalar(e); self.d.caixa(v, raio, fundo); self.d.texto(v.recuar_xy(8.0, 0.0), texto, &Estilo::novo(14.0).forte().centro(), tinta); self.marca_foco(&s, raio); s.clicou
    }
    /// Botão só com ícone, de 36 × 36 ou mais. `ligado` deixa o fundo marcado. O nome vira a dica.
    pub fn botao_icone(&mut self, chave: Id, r: Ret, icone: &str, nome: &str, ligado: bool) -> Resposta { let c = self.t.texto; self.botao_icone_cor(chave, r, icone, nome, ligado, c) }
    pub fn botao_icone_cor(&mut self, chave: Id, r: Ret, icone: &str, nome: &str, ligado: bool, cor: Cor) -> Resposta {
        let s = self.tocar(chave, r, Papel::Botao, nome); let g = self.liga(id((chave, "g")), s.sobre, FIRME); let l = self.liga(id((chave, "l")), ligado, FIRME); let e = self.mola(id((chave, "e")), if s.segura { 0.84 } else if s.sobre { 1.14 } else { 1.0 }, SALTO); let giro = self.mola(id((chave, "r")), if s.sobre { -0.014 } else { 0.0 }, SALTO); let t = self.t; let raio = t.raio(8.0);
        self.d.caixa(r, raio, t.sobre.alfa(t.sobre.a * g)); self.d.caixa(r, raio, t.ativo.alfa(t.ativo.a * l)); self.d.transformar(r.meio(), e, giro, (0.0, 0.0)); self.d.icone(icone, r, 18.0, cor); self.d.fim_transformar(); self.marca_foco(&s, raio); self.dica(&s, nome); s
    }
    /// Botão da barra de ferramentas que não pode ser usado agora: mesmo lugar, apagado e sem toque.
    pub fn icone_apagado(&mut self, r: Ret, icone: &str) { self.d.icone(icone, r, 18.0, self.t.apagado.alfa(0.7)); }
    /// Chave liga e desliga, de 54 × 30, encostada à direita e no meio de `r`. A peça muda de quadrado para círculo.
    pub fn chave(&mut self, chave: Id, r: Ret, nome: &str, ligada: bool) -> bool {
        let v = ret(r.direita() - 54.0, r.meio().1 - 15.0, 54.0, 30.0); let s = self.tocar(chave, v.recuar_xy(-2.0, -7.0).cruza(&r).unwrap_or(v), Papel::Chave, nome); self.estado(chave, Estado::Ligado(ligada)); let x = self.liga(id((chave, "x")), ligada, SALTO); let c = self.liga(id((chave, "c")), ligada, FIRME); let larga = self.liga(id((chave, "s")), s.segura, FIRME); let t = self.t;
        self.d.caixa(v, 15.0, Cor::hex(0x55555f).misturar(t.destaque, c)); let lb = 22.0 + 4.0 * larga; self.d.caixa(ret(v.x + 4.0 + (46.0 - lb) * x, v.y + 4.0, lb, 22.0), 5.0 + 6.0 * c, BRANCO.misturar(t.no_destaque, c)); self.marca_foco(&Resposta { ret: v, ..s }, 15.0); s.clicou
    }
    /// Deslizador de 0 a 1. Devolve o valor novo enquanto é movido. Setas e roda também mudam.
    pub fn deslizador(&mut self, chave: Id, r: Ret, nome: &str, valor: f32) -> Option<f32> {
        let s = self.tocar(chave, r, Papel::Deslizador, nome); self.estado(chave, Estado::Valor(valor.clamp(0.0, 1.0))); let g = self.liga(id((chave, "g")), s.sobre || s.segura, SALTO); let meio = r.meio().1; let trilho = ret(r.x + 9.0, meio - 3.0, r.l - 18.0, 6.0); let mut novo = self.n.valor_pedido.take_if(|p| p.0 == chave).map(|p| p.1);
        if s.segura { if let Some(p) = self.rato() { novo = Some(((p.0 - trilho.x) / trilho.l.max(1.0)).clamp(0.0, 1.0)); } } if s.foco { for (t, d) in [(Tecla::ESQ, -0.05), (Tecla::BAIXO, -0.05), (Tecla::DIR, 0.05), (Tecla::CIMA, 0.05)] { if self.tecla(t, Mods::NADA) { novo = Some((valor + d).clamp(0.0, 1.0)); } } } if let Some(v) = self.roda(r) { novo = Some((valor + v * 0.02).clamp(0.0, 1.0)); }
        let x = trilho.x + trilho.l * novo.unwrap_or(valor).clamp(0.0, 1.0); let t = self.t; self.d.caixa(trilho, 3.0, Cor::hex(0x55555f)); self.d.caixa(ret(trilho.x, trilho.y, x - trilho.x, 6.0), 3.0, t.destaque); self.d.circulo((x, meio), 8.0 + 2.0 * g, t.destaque); self.marca_foco(&s, t.raio(6.0)); novo.filter(|n| *n != valor)
    }
    /// Escolha entre poucas opções, lado a lado. A marca desliza até a nova.
    pub fn segmentos(&mut self, chave: Id, r: Ret, opcoes: &[&str], atual: usize) -> Option<usize> {
        let t = self.t; let raio = t.raio(9.0); self.d.caixa(r, raio, t.campo); let d = r.recuar(3.0); let l = d.l / opcoes.len().max(1) as f32; let x = self.mola(id((chave, "x")), atual as f32, FIRME); if atual < opcoes.len() { self.d.caixa(ret(d.x + l * x, d.y, l, d.a), (raio - 2.0).max(0.0), t.destaque); } let mut novo = None;
        for (i, o) in opcoes.iter().enumerate() { let q = ret(d.x + l * i as f32, d.y, l, d.a); let s = self.tocar(id((chave, i)), q, Papel::Aba, o); self.estado(s.id, Estado::Escolhido(i == atual)); let perto = (1.0 - (x - i as f32).abs()).clamp(0.0, 1.0); let c = t.texto.misturar(t.no_destaque, perto); self.d.texto(q, o, &(if i == atual { Estilo::novo(14.0).forte() } else { Estilo::novo(14.0) }).centro(), c); self.marca_foco(&s, raio - 2.0); if s.clicou && i != atual { novo = Some(i); } } novo
    }
    /// Barra de progresso com listras que andam. `valor` fora de 0 a 1 significa "sem previsão".
    pub fn progresso(&mut self, r: Ret, valor: f32) {
        let t = self.t; self.d.caixa(r, r.a / 2.0, Cor::hex(0x3a3a46)); let sabe = (0.0..=1.0).contains(&valor); let c = ret(r.x, r.y, r.l * if sabe { valor } else { 1.0 }, r.a); if c.l < 1.0 { return; } self.d.camada(c, r.a / 2.0, 1.0); self.d.ret(c, t.destaque);
        let passo = 16.0; let anda = if t.ap.movimento { (self.agora as f32 * 16.0) % passo } else { 0.0 }; let mut x = c.x - passo * 2.0 + anda; let segunda = t.destaque.misturar(TINTA, 0.28); while x < c.direita() { self.d.poligono(&[(x, c.base()), (x + r.a, c.y), (x + r.a + 8.0, c.y), (x + 8.0, c.base())], segunda); x += passo; } self.d.fim_camada(); if t.ap.movimento && valor < 1.0 { self.animar(); }
    }
    /// No jeito macOS os botões da janela ficam à esquerda: quem desenha o topo abre espaço ali.
    pub fn botoes_a_esquerda(&self) -> bool { super::aparencia::semaforo() }
    /// O espaço que eles tomam no canto esquerdo da janela; zero no jeito do Windows.
    pub fn recuo_janela(&self) -> f32 { if self.botoes_a_esquerda() { 66.0 } else { 0.0 } }
    /// O mesmo, à direita.
    pub fn largo_botoes(&self) -> f32 { if self.botoes_a_esquerda() { 0.0 } else { 120.0 } }
    /// Fechar, minimizar e aumentar, em três luzes. Os sinais aparecem com o ponteiro perto.
    fn luzes(&mut self, r: Ret) {
        let z = self.maximizada(); let y = r.meio().1; let perto = self.rato().is_some_and(|p| ret(r.x, y - 16.0, 72.0, 32.0).contem(p)); let g = self.liga(id("luzes"), perto, FIRME).clamp(0.0, 1.0); let viva = self.janela_ativa() || perto; let apagada = self.t.ativo.misturar(self.t.texto, 0.18);
        for (i, (p, d, n, c)) in [(Papel::Fechar, ic::FECHAR, t!("Close"), CORAL), (Papel::Minimizar, ic::MENOS, t!("Minimize"), AMARELO), (Papel::Maximizar, if z { ic::MENOS } else { ic::MAIS }, if z { t!("Restore") } else { t!("Maximize") }, VERDE)].into_iter().enumerate() {
            let m = (r.x + 19.0 + 20.0 * i as f32, y); let k = id(("janela", p as u8)); let s = self.tocar(k, ret(m.0 - 10.0, m.1 - 14.0, 20.0, 28.0), p, n); let cresce = self.mola(id((k, "c")), if s.segura { 0.86 } else { 1.0 }, SALTO); let c = if viva { c } else { apagada };
            self.d.circulo(m, 6.5 * cresce, c); if g > 0.01 { self.d.icone_em(d, ret(m.0 - 5.0, m.1 - 5.0, 10.0, 10.0), 9.0, c.tinta().alfa(g), 3.4, 1.0); }
        }
    }
    /// Os três botões da janela, à direita de `r`. `cor` é a do traço.
    pub fn botoes_janela(&mut self, r: Ret, cor: Cor) {
        if self.botoes_a_esquerda() { return self.luzes(r); }
        let mut r = r; let z = self.maximizada(); for (p, d, n, perigo) in [(Papel::Fechar, ic::FECHAR, t!("Close"), true), (Papel::Maximizar, if z { ic::RESTAURAR } else { ic::MAXIMIZAR }, if z { t!("Restore") } else { t!("Maximize") }, false), (Papel::Minimizar, ic::MENOS, t!("Minimize"), false)] {
            let b = r.dir(40.0).centro(36.0, 36.0f32.min(r.a)); let i = id(("janela", n)); let s = self.tocar(i, b, p, n); let nc = self.n.barra_nc == Some(p); let g = self.liga(id((i, "g")), s.sobre || nc, FIRME); let (fundo, tinta) = if perigo { (CORAL, cor.misturar(TINTA, g)) } else { (cor.alfa(0.16), cor) }; self.d.caixa(b, self.t.raio(8.0), fundo.alfa(fundo.a * g)); self.d.icone_em(d, b, 16.0, tinta, 2.2, 1.0);
        }
    }
    /// Fundo de uma linha de lista: realce ao passar o mouse e cor cheia quando escolhida. Devolve a tinta para o texto.
    pub fn fundo_linha(&mut self, s: &Resposta, escolhida: bool) -> Cor { self.estado(s.id, Estado::Escolhido(escolhida)); let g = self.liga(id((s.id, "g")), s.sobre && !escolhida, FIRME); let t = self.t; let raio = t.raio(8.0); if escolhida { self.d.caixa(s.ret, raio, t.destaque); } else { self.d.caixa(s.ret, raio, t.sobre.alfa(t.sobre.a * g)); } self.marca_foco(s, raio); if escolhida { t.no_destaque } else { t.texto } }
    /// Aviso que sobe do rodapé: `(texto, ação opcional)`. Devolve se clicaram na ação. Chame sempre; com `None` ele desce.
    pub fn aviso(&mut self, chave: Id, conteudo: Option<(&str, Option<&str>)>) -> bool {
        let v = self.mola_de(id((chave, "sobe")), 0.0, conteudo.is_some() as u8 as f32, SALTO); let Some((t, acao)) = conteudo else { return false }; let e = Estilo::novo(14.0); let la = acao.map_or(0.0, |a| self.d.largura(a, &e.forte()) + 28.0); let l = (self.d.largura(t, &e) + 36.0 + la).min(self.area.l - 32.0); let r = ret(self.area.meio().0 - l / 2.0, self.area.base() - 66.0 + 80.0 * (1.0 - v), l, 48.0);
        self.tocar(id((chave, "fundo")), r, Papel::Area, ""); self.d.caixa(r, self.t.raio(12.0), BRANCO); let mut d = r.recuar_xy(6.0, 6.0); let mut clicou = false; if let Some(a) = acao { let b = d.dir(la - 4.0); let s = self.tocar(id((chave, "acao")), b, Papel::Botao, a); let g = self.liga(id((chave, "g")), s.sobre, FIRME); self.d.caixa(b, self.t.raio(8.0), TINTA.misturar(Cor::hex(0x3a3a46), g)); self.d.texto(b, a, &e.forte().centro(), BRANCO); self.marca_foco(&s, self.t.raio(8.0)); clicou = s.clicou; } self.d.texto(ret(d.x + 12.0, d.y, d.l - 16.0, d.a), t, &e, TINTA); clicou
    }
    /// Pergunta no meio da janela. Chame por último, enquanto estiver aberta. `Some(i)`: botão escolhido; Esc e clique fora escolhem o último.
    pub fn dialogo(&mut self, chave: Id, titulo: &str, texto: &str, botoes: &[(&str, Botao)]) -> Option<usize> {
        let fora = self.modal(chave); let v = self.mola_de(id((chave, "abre")), 0.0, 1.0, SALTO); let t = self.t; self.d.ret(self.area, Cor::hex(0x000000).alfa(0.5 * v.min(1.0))); let l = 420.0f32.min(self.area.l - 32.0); let e = Estilo::novo(14.0).linhas(); let at = self.d.altura(texto, &e, l - 48.0); let et = Estilo::novo(20.0).negrito().linhas(); let ah = self.d.altura(titulo, &et, l - 48.0);
        let r = self.area.centro(l, 24.0 + ah + 8.0 + at + 24.0 + 38.0 + 20.0); self.tocar(id((chave, "caixa")), r, Papel::Area, titulo); self.d.transformar(r.meio(), 0.9 + 0.1 * v, 0.0, (0.0, 0.0)); self.d.caixa(r, t.raio(16.0), t.solido); self.d.contorno(r, t.raio(16.0), t.borda, 1.0); let mut d = r.recuar_xy(24.0, 0.0); d.topo(24.0); let c = d.topo(ah); self.d.texto(c, titulo, &et, t.texto); d.topo(8.0); let c = d.topo(at); self.d.texto(c, texto, &e, t.fraco); d.baixo(20.0); let mut linha = d.baixo(38.0); let mut escolha = None;
        for (i, (n, tipo)) in botoes.iter().enumerate().rev() { let lb = (self.d.largura(n, &Estilo::novo(14.0).forte()) + 32.0).max(84.0); let b = linha.dir(lb); linha.dir(8.0); if self.botao(id((chave, "botao", i)), b, n, *tipo) { escolha = Some(i); } } self.d.fim_transformar();
        if self.tecla_crua(Tecla::ENTER, Mods::NADA) { escolha = Some(0); } if fora || self.tecla_crua(Tecla::ESC, Mods::NADA) { escolha = botoes.len().checked_sub(1); } escolha
    }
}
