//! Mostruário da base visual: todas as peças em uma janela. `cargo run --example pecas`.
use winshell::ui::{self, *};

#[derive(Default)]
struct Mostruario { busca: Campo, chave: bool, som: f32, aba: usize, menu: Option<Menu<&'static str>>, dialogo: bool, aviso: Option<&'static str>, marcada: usize, parado: bool }

impl App for Mostruario {
    fn quadro(&mut self, q: &mut Quadro) {
        let t = q.t; let mut r = q.area; let mut topo = r.topo(52.0); q.titulo(topo); let j = topo.dir(120.0); q.botoes_janela(j, t.texto); topo.esq(12.0);
        for (i, (d, n)) in [(ic::VOLTAR, "Voltar"), (ic::AVANCAR, "Avançar"), (ic::SUBIR, "Subir")].into_iter().enumerate() { let b = topo.esq(40.0).centro(36.0, 36.0); q.botao_icone(id(("nav", i)), b, d, n, false); }
        topo.esq(12.0); let c = topo.centro(topo.l, 36.0); if q.campo(id("busca"), c, &mut self.busca, &OpcoesCampo { dica: "Buscar aqui", ..Default::default() }).enter { self.aviso = Some("Busca enviada"); }
        let mut lado = r.esq(240.0).recuar(12.0); let n = 40; let rola = q.rolar(id("lista"), lado, n as f32 * 40.0); q.recortar(lado); let total = lado; lado.y -= rola; lado.a = n as f32 * 40.0;
        for i in 0..n { let l = lado.topo(40.0); let nome = format!("Item {}", i + 1); let s = q.tocar(id(("item", i)), l, Papel::Item, &nome); let cor = q.fundo_linha(&s, self.marcada == i); q.d.icone(ic::TODOS[i].1, ui::ret(l.x + 10.0, l.y, 20.0, l.a), 18.0, cor); q.d.texto(ui::ret(l.x + 42.0, l.y, l.l - 50.0, l.a), &nome, &Estilo::novo(14.0), cor); if s.clicou { self.marcada = i; } if s.direito { if let Some(p) = q.rato() { self.menu = Some(Menu::em(itens(), p)); } } }
        q.soltar(); q.barra_rolagem(id("lista"), total);
        let mut r = r.recuar(20.0); let l = r.topo(48.0); q.d.texto(l, "Mostruário de peças", &Estilo::novo(32.0).negrito(), t.texto); r.topo(12.0);
        let mut l = r.topo(38.0); for (i, (n, tipo)) in [("Principal", Botao::Principal), ("Comum", Botao::Comum), ("Leve", Botao::Leve), ("Excluir", Botao::Perigo)].into_iter().enumerate() { let b = l.esq(110.0); l.esq(10.0); if q.botao(id(("b", i)), b, n, tipo) { if i == 3 { self.dialogo = true; } else if i == 1 { self.menu = Some(Menu::de_botao(itens(), b)); } else { self.aviso = Some("Feito"); } } }
        r.topo(20.0); let l = r.topo(40.0); if q.chave(id("chave"), ui::ret(l.x, l.y, 60.0, l.a), "Vidro", self.chave) { self.chave = !self.chave; } if let Some(v) = q.deslizador(id("som"), ui::ret(l.x + 90.0, l.y, 260.0, l.a), "Som", self.som) { self.som = v; }
        q.d.texto(ui::ret(l.x + 360.0, l.y, 80.0, l.a), &format!("{:.0}%", self.som * 100.0), &Estilo::novo(16.0).mono(), t.fraco);
        r.topo(20.0); let l = r.topo(40.0); if let Some(i) = q.segmentos(id("seg"), ui::ret(l.x, l.y, 330.0, l.a), &["Automático", "Lista", "Grade"], self.aba) { self.aba = i; }
        r.topo(20.0); let l = r.topo(10.0); q.progresso(ui::ret(l.x, l.y, 330.0, l.a), if self.parado { 1.0 } else { 0.62 }); r.topo(24.0);
        let l = r.topo(120.0); let mut x = l.x; for (i, (_, c)) in PALETA.into_iter().enumerate() { let v = q.entrada(id(("cor", i)), i as f32 * 0.05); let b = ui::ret(x, l.y, 70.0, 70.0); q.d.caixa(b.escalar(v.max(0.01)), 6.0 + 29.0 * (i as f32 / 5.0), c); q.d.icone_em(ic::MUSICA, b, 34.0, c.tinta(), 2.0, v); x += 82.0; }
        let g = l.y + 90.0; q.d.arco((l.x + 24.0, g + 24.0), 20.0, 0.0, 0.7, t.destaque, 6.0); q.d.pontos(&[(l.x + 60.0, g + 40.0), (l.x + 100.0, g), (l.x + 140.0, g + 30.0), (l.x + 180.0, g + 6.0)], CORAL, 4.0);
        r.topo(40.0); q.d.texto(r, "Um texto maior, que quebra em várias linhas quando não cabe na largura da janela. Emoji 🎵 e acentos: ação, coração, 日本語.", &Estilo::novo(15.0).linhas(), t.fraco);
        if q.aviso(id("aviso"), self.aviso.map(|a| (a, Some("Desfazer")))) { self.aviso = None; }
        if let Some(a) = q.menu(&mut self.menu) { self.aviso = Some(a); }
        if self.dialogo { if let Some(i) = q.dialogo(id("dlg"), "Excluir 3 itens?", "Eles vão para a Lixeira e podem voltar depois.", &[("Excluir", Botao::Perigo), ("Cancelar", Botao::Comum)]) { self.dialogo = false; if i == 0 { self.aviso = Some("3 itens foram para a Lixeira"); } } }
    }
}
fn itens() -> Vec<ItemMenu<&'static str>> { vec![ItemMenu::novo("Abrir", "abrir").icone(ic::PASTA).atalho("Enter"), ItemMenu::novo("Copiar", "copiar").icone(ic::COPIAR).atalho("Ctrl+C"), ItemMenu::separador(), ItemMenu::com_sub("Ordenar por", vec![ItemMenu::novo("Nome", "nome").marcado(true), ItemMenu::novo("Data", "data")]), ItemMenu::novo("Colar", "colar").icone(ic::COLAR).apagado(true), ItemMenu::novo("Excluir", "excluir").icone(ic::LIXEIRA).atalho("Del").cor(CORAL)] }

fn main() -> windows::core::Result<()> { winshell::tela::iniciar()?; rodar(Opcoes { classe: "WinshellPecas", titulo: "Peças", l: 900.0, a: 640.0, marca: Some((ic::PINCEL, VIOLETA)), ..Default::default() }, Mostruario { som: 0.4, parado: std::env::args().any(|a| a == "--parado"), ..Default::default() }) }
