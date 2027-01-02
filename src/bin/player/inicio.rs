//! Antes de escolher: continuar de onde parou ou abrir algo novo. Sem `unsafe`.
use crate::{
    acoes::Acao,
    fila,
    lembranca::Item,
    tela::{horas, Chega, Player},
};
use winshell::ui::*;

const VAO: f32 = 16.0;
impl Player {
    /// Confere quais ainda existem e busca as miniaturas. Em outra linha: um disco de rede lento não trava a janela.
    fn reler(&mut self, q: &Quadro) {
        self.recentes = Some(vec![]);
        let (tx, av, v) = (self.tx.clone(), q.punho.avisador(), self.lembra.0.clone());
        std::thread::spawn(move || {
            let v: Vec<Item> = v.into_iter().filter(|i| i.caminho.is_file()).take(12).collect();
            if tx.send(Chega::Recentes(v.clone())).is_err() {
                return;
            }
            av.avisar();
            for i in v {
                // O Windows não faz miniatura de todos os formatos que toca.
                let m = imagem::capa(&i.caminho, 480).ok().or_else(|| crate::previa::cena(&i.caminho, i.pos.max(i.dura * 0.1)));
                if tx.send(Chega::Mini(i.caminho, m)).is_err() {
                    return;
                }
                av.avisar();
            }
        });
    }
    pub fn inicial(&mut self, q: &mut Quadro) {
        if self.recentes.is_none() {
            self.reler(q);
        }
        let t = q.t;
        q.titulo(ret(0.0, 0.0, q.area.l, 58.0));
        if !self.cheia {
            q.botoes_janela(ret(0.0, 11.0, q.area.l - 16.0, 36.0), t.texto);
        }
        let recentes = self.recentes.clone().unwrap_or_default();
        if recentes.is_empty() {
            return self.boas_vindas(q);
        }
        let margem = if q.area.l < 700.0 { 24.0 } else { 48.0 };
        let mut d = q.area.recuar_xy(margem, 0.0);
        d.topo(66.0);
        let mut linha = d.topo(44.0);
        if q.botao(id("abrir"), linha.dir(108.0).centro(108.0, 40.0), t!("Open"), Botao::Principal) {
            self.fazer(q, Acao::Abrir);
        }
        linha.dir(8.0);
        if d.l > 480.0 && q.botao(id("abrir pasta"), linha.dir(124.0).centro(124.0, 40.0), t!("Open folder"), Botao::Comum) {
            self.fazer(q, Acao::AbrirPasta);
        }
        q.d.texto(linha, t!("Last played"), &Estilo::novo(28.0).negrito(), t.texto);
        d.topo(20.0);
        let k = id("recentes");
        let colunas = ((d.l + VAO) / (250.0 + VAO)).floor().max(1.0) as usize;
        let l = (d.l - VAO * (colunas - 1) as f32) / colunas as f32;
        let ai = (l * 9.0 / 16.0).round();
        let a = ai + 58.0;
        let v = d.recuar_xy(-6.0, 0.0);
        let alto = recentes.len().div_ceil(colunas) as f32 * (a + 8.0) + 60.0;
        let rola = q.rolar(k, v, alto);
        q.recortar(v);
        let mut abre = None;
        for (i, item) in recentes.iter().enumerate() {
            let r = ret(d.x + (i % colunas) as f32 * (l + VAO), d.y + 4.0 + (i / colunas) as f32 * (a + 8.0) - rola, l, a);
            if r.base() < v.y || r.y > v.base() {
                continue;
            }
            if self.cartao(q, r, ai, i, item) {
                abre = Some(item.caminho.clone());
            }
        }
        let nome = t!("Clear this list");
        let l = q.d.largura(nome, &Estilo::novo(14.0).forte()) + 28.0;
        // O texto, e não a beira invisível do botão, fica na linha dos cartões.
        let b = ret(d.x - 14.0, d.y + alto - rola - 52.0, l, 36.0);
        if q.botao(id("esquecer"), b, nome, Botao::Leve) {
            self.fazer(q, Acao::Esquecer);
        }
        q.soltar();
        q.barra_rolagem(k, v);
        if let Some(c) = abre {
            self.fazer(q, Acao::AbrirEstes(vec![c]));
        }
    }
    fn cartao(&self, q: &mut Quadro, r: Ret, ai: f32, i: usize, item: &Item) -> bool {
        let t = q.t;
        let nome = fila::nome(&item.caminho);
        let s = q.tocar(id(("recente", i)), r, Papel::Item, &nome);
        let g = q.liga(id((s.id, "g")), s.sobre, SALTO);
        let entra = q.entrada(id((s.id, "entra")), i as f32 * 0.03);
        let mut d = r.mover(0.0, 14.0 * (1.0 - entra));
        let foto = d.topo(ai).escalar(1.0 + 0.012 * g);
        let raio = t.raio(12.0);
        let som = fila::tipo(&item.caminho) == Some(fila::Tipo::Som);
        match self.minis.get(&item.caminho) {
            Some(Some(m)) => {
                q.d.caixa(foto, raio, t.campo);
                q.d.imagem(m, foto, Ajuste::Cobrir, raio, 1.0);
            }
            _ => {
                let cor = PALETA[(id(&nome) >> 8) as usize % PALETA.len()].1;
                q.d.caixa(foto, raio, cor);
                q.d.icone(if som { ic::MUSICA } else { ic::VIDEO }, foto, 44.0, cor.tinta());
            }
        }
        if g > 0.01 {
            let c = foto.centro(52.0, 52.0).escalar(0.7 + 0.3 * g);
            q.d.caixa(c, 26.0, t.destaque.alfa(g.min(1.0)));
            crate::controles::sinal(q.d, c.meio(), 10.0, 0.0, t.no_destaque.alfa(g.min(1.0)));
        }
        if item.pos > 0.0 && item.dura > 0.0 {
            let b = ret(foto.x + 10.0, foto.base() - 14.0, foto.l - 20.0, 5.0);
            q.d.caixa(b.recuar(-2.0), 4.5, TINTA.fixa());
            q.d.caixa(b, 2.5, BRANCO.fixa().alfa(0.35));
            q.d.caixa(ret(b.x, b.y, b.l * (item.pos / item.dura).clamp(0.02, 1.0) as f32, 5.0), 2.5, t.destaque);
        }
        d.topo(8.0);
        q.d.texto(d.topo(22.0), &nome, &Estilo::novo(14.0).forte(), t.texto);
        let resta = match item.dura {
            // Gravações interrompidas não dizem quanto duram.
            d if d <= 0.0 => String::new(),
            d if item.pos > 0.0 => tf!("{tempo} left", tempo = horas(d - item.pos)),
            d => horas(d),
        };
        q.d.texto(d.topo(20.0), &resta, &Estilo::novo(13.0), t.fraco);
        q.marca_foco(&s, raio);
        s.clicou
    }
    fn boas_vindas(&mut self, q: &mut Quadro) {
        let t = q.t;
        let mut c = q.area.centro(420.0f32.min(q.area.l - 40.0), 290.0);
        let v = q.mola_de(id("boas-vindas"), 0.0, 1.0, SALTO);
        let i = c.topo(112.0).centro(112.0, 112.0).escalar(0.8 + 0.2 * v);
        q.d.caixa(i, 34.0, MARINHO.fixa());
        crate::controles::sinal(q.d, i.meio(), 26.0 * i.l / 112.0, 0.0, AMARELO.fixa());
        c.topo(24.0);
        q.d.texto(c.topo(38.0), t!("What are we playing?"), &Estilo::novo(28.0).negrito().centro(), t.texto);
        q.d.texto(c.topo(30.0), t!("Drop a video or a song here, or pick one."), &Estilo::novo(15.0).centro(), t.fraco);
        c.topo(22.0);
        let mut b = c.topo(44.0).centro(304.0, 44.0);
        if q.botao(id("abrir"), b.esq(148.0), t!("Open"), Botao::Principal) {
            self.fazer(q, Acao::Abrir);
        }
        b.esq(8.0);
        if q.botao(id("abrir pasta"), b, t!("Open folder"), Botao::Comum) {
            self.fazer(q, Acao::AbrirPasta);
        }
    }
}
