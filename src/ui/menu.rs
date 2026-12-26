//! Menu do botão direito e listas que abrem de um botão, com submenus e setas do teclado.
use super::{base::*, desenho::Estilo, icones as ic, mola::*, quadro::*};

/// Uma linha do menu. `acao` é o que volta quando ela é escolhida.
#[derive(Clone, Debug)]
pub struct ItemMenu<T> { pub nome: String, pub atalho: &'static str, pub icone: Option<&'static str>, pub cor: Option<Cor>, pub acao: Option<T>, pub marcado: bool, pub apagado: bool, pub sub: Vec<ItemMenu<T>>, separador: bool }
impl<T> ItemMenu<T> {
    pub fn novo(nome: impl Into<String>, acao: T) -> Self { ItemMenu { nome: nome.into(), atalho: "", icone: None, cor: None, acao: Some(acao), marcado: false, apagado: false, sub: vec![], separador: false } }
    pub fn separador() -> Self { ItemMenu { nome: String::new(), atalho: "", icone: None, cor: None, acao: None, marcado: false, apagado: true, sub: vec![], separador: true } }
    pub fn com_sub(nome: impl Into<String>, sub: Vec<ItemMenu<T>>) -> Self { ItemMenu { nome: nome.into(), atalho: "", icone: None, cor: None, acao: None, marcado: false, apagado: sub.is_empty(), sub, separador: false } }
    pub fn atalho(self, a: &'static str) -> Self { ItemMenu { atalho: a, ..self } }
    pub fn icone(self, i: &'static str) -> Self { ItemMenu { icone: Some(i), ..self } }
    pub fn cor(self, c: Cor) -> Self { ItemMenu { cor: Some(c), ..self } }
    pub fn marcado(self, sim: bool) -> Self { ItemMenu { marcado: sim, ..self } }
    pub fn apagado(self, sim: bool) -> Self { ItemMenu { apagado: sim, ..self } }
}

/// Menu aberto. Guarde `Option<Menu<T>>` no programa e chame `q.menu` no fim do quadro.
pub struct Menu<T> { itens: Vec<ItemMenu<T>>, em: (f32, f32), acima: Option<f32>, largura: f32, /// Item escolhido em cada nível aberto.
    caminho: Vec<Option<usize>>, chave: Id, abre_sub: Option<(usize, usize, f64)> }
impl<T> Menu<T> {
    /// Abre com o canto no ponto do mouse.
    pub fn em(itens: Vec<ItemMenu<T>>, p: (f32, f32)) -> Self { static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1); Menu { itens, em: p, acima: None, largura: 0.0, caminho: vec![None], chave: id(("menu", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed))), abre_sub: None } }
    /// Abre logo abaixo de um botão, ou acima se faltar espaço.
    pub fn de_botao(itens: Vec<ItemMenu<T>>, b: Ret) -> Self { Menu { acima: Some(b.y), largura: b.l, ..Menu::em(itens, (b.x, b.base() + 4.0)) } }
}

const LINHA: f32 = 34.0; const VAO: f32 = 9.0;
fn altura<T>(i: &[ItemMenu<T>]) -> f32 { 12.0 + i.iter().map(|i| if i.separador { VAO } else { LINHA }).sum::<f32>() }
fn vizinho<T>(i: &[ItemMenu<T>], de: Option<usize>, desce: bool) -> Option<usize> { let n = i.len(); if n == 0 { return None; } let mut k = match (de, desce) { (Some(k), _) => k, (None, true) => n - 1, (None, false) => 0 }; for _ in 0..n { k = if desce { (k + 1) % n } else { (k + n - 1) % n }; if !i[k].apagado { return Some(k); } } None }

impl Quadro<'_> {
    /// Desenha o menu, se houver. Ao escolher ou fechar, ele vira `None`; ao escolher, a ação volta.
    pub fn menu<T: Clone>(&mut self, m: &mut Option<Menu<T>>) -> Option<T> {
        let a = m.as_mut()?; let fora = self.modal(a.chave); let mut escolha = None; let mut fecha = fora;
        // Teclado: age sempre no nível aberto por último.
        let nivel = a.caminho.len() - 1; let antes = a.caminho.clone(); let itens = nivel_de(&a.itens, &a.caminho[..nivel]); let atual = a.caminho[nivel];
        if self.tecla_crua(Tecla::BAIXO, Mods::NADA) { a.caminho[nivel] = vizinho(itens, atual, true); } else if self.tecla_crua(Tecla::CIMA, Mods::NADA) { a.caminho[nivel] = vizinho(itens, atual, false); }
        else if self.tecla_crua(Tecla::DIR, Mods::NADA) { if let Some(i) = atual { if !itens[i].sub.is_empty() { let p = vizinho(&itens[i].sub, None, true); a.caminho.push(p); } } }
        else if self.tecla_crua(Tecla::ESQ, Mods::NADA) { if nivel > 0 { a.caminho.pop(); } } else if self.tecla_crua(Tecla::ESC, Mods::NADA) { if nivel > 0 { a.caminho.pop(); } else { fecha = true; } }
        else if self.tecla_crua(Tecla::ENTER, Mods::NADA) || self.tecla_crua(Tecla::ESPACO, Mods::NADA) { if let Some(i) = atual { if itens[i].sub.is_empty() { escolha = itens[i].acao.clone(); } else { let p = vizinho(&itens[i].sub, None, true); a.caminho.push(p); } } }
        else if let Some(Evento::Letra(l)) = self.evento() { let l = l.to_lowercase().next(); let n = itens.len(); let de = atual.map_or(0, |i| i + 1); if let Some(i) = (0..n).map(|k| (de + k) % n).find(|i| !itens[*i].apagado && itens[*i].nome.chars().next().and_then(|c| c.to_lowercase().next()) == l) { a.caminho[nivel] = Some(i); } self.consumir(); }
        let teclou = a.caminho != antes;
        let (mut x, mut y, mut acima) = (a.em.0, a.em.1, a.acima); let mut n = 0; let mut novo: Option<(usize, usize)> = None; let mut espera = None;
        while n < a.caminho.len() {
            let itens = nivel_de(&a.itens, &a.caminho[..n]); let k = id((a.chave, n)); let e = Estilo::novo(14.0); let tem_icone = itens.iter().any(|i| i.icone.is_some() || i.marcado);
            let l = itens.iter().map(|i| self.d.largura(&i.nome, &e) + if i.atalho.is_empty() { 0.0 } else { self.d.largura(i.atalho, &Estilo::novo(12.0)) + 28.0 } + if i.sub.is_empty() { 0.0 } else { 24.0 }).fold(150.0, f32::max) + 32.0 + if tem_icone { 28.0 } else { 0.0 }; let l = l.max(if n == 0 { a.largura } else { 0.0 }).min(self.area.l - 16.0); let at = altura(itens); let cabe = self.area.recuar(8.0); let ar = at.min(cabe.a);
            if y + ar > cabe.base() { if let Some(b) = acima { if b - 4.0 - ar >= cabe.y { y = b - 4.0 - ar; } } } let r = ret(x, y, l, ar).prender(&cabe); let v = self.mola_de(id((k, "abre")), 0.0, 1.0, SALTO); self.tocar(id((k, "fundo")), r, Papel::Area, "Menu");
            self.d.camada(r.recuar(-12.0), 0.0, (v * 1.6).min(1.0)); self.d.transformar((r.x, if acima.is_some_and(|b| r.y < b) { r.base() } else { r.y }), 0.94 + 0.06 * v, 0.0, (0.0, 0.0)); self.d.caixa(r, self.t.raio(12.0), self.t.solido); self.d.contorno(r, self.t.raio(12.0), self.t.borda, 1.0);
            if let (true, Some(i)) = (teclou, a.caminho[n]) { let y = altura(&itens[..i]) - 12.0; self.mostrar_na_rolagem(id((k, "rola")), y, LINHA + 12.0); }
            let rola = self.rolar(id((k, "rola")), r, at); let mut d = r.recuar(6.0).mover(0.0, -rola); d.a = at; let mut sub_em = None; self.recortar(r);
            for (i, it) in itens.iter().enumerate() {
                if it.separador { let s = d.topo(VAO); self.d.ret(ret(s.x + 10.0, s.meio().1 - 0.5, s.l - 20.0, 1.0), self.t.divisa.misturar(self.t.borda, 0.5)); continue; } let li = d.topo(LINHA); let s = self.tocar(id((k, i)), li, Papel::Item, &it.nome); if s.sobre && !it.apagado { if a.caminho[n] != Some(i) { novo = Some((n, i)); } if !it.sub.is_empty() && a.caminho.len() == n + 1 { espera = Some((n, i)); } }
                let aceso = a.caminho[n] == Some(i) && !it.apagado; if aceso { self.d.caixa(li, self.t.raio(7.0), Cor::hex(0x3a3a46)); } let c = if it.apagado { self.t.apagado } else { it.cor.unwrap_or(self.t.texto) }; let mut t = li.recuar_xy(10.0, 0.0); if tem_icone { let q = t.esq(18.0); if it.marcado { self.d.icone(ic::CERTO, q, 16.0, self.t.destaque); } else if let Some(d) = it.icone { self.d.icone(d, q, 17.0, c); } t.esq(10.0); }
                if !it.sub.is_empty() { let q = t.dir(16.0); self.d.icone(ic::AVANCAR, q, 14.0, c); if aceso { sub_em = Some(li); } } if !it.atalho.is_empty() { self.d.texto(t, it.atalho, &Estilo::novo(12.0).direita(), self.t.fraco); } self.d.texto(t, &it.nome, &e, c); if s.clicou && !it.apagado { if it.sub.is_empty() { escolha = it.acao.clone(); } else { espera = None; novo = None; a.caminho.truncate(n); a.caminho.push(Some(i)); a.caminho.push(None); } }
            }
            self.soltar(); self.barra_rolagem(id((k, "rola")), r); self.d.fim_transformar(); self.d.fim_camada(); n += 1; let Some(li) = sub_em else { continue }; x = r.direita() - 4.0; y = li.y - 6.0; acima = None; if x + 180.0 > self.area.direita() { x = r.x - 180.0; }
        }
        // O submenu espera um instante, para não piscar quando o mouse só atravessa a linha.
        if let Some((n, i)) = novo { a.caminho.truncate(n + 1); a.caminho[n] = Some(i); self.animar(); }
        match (espera, a.abre_sub) { (Some((n, i)), Some((pn, pi, t))) if (n, i) == (pn, pi) => { if self.agora - t > 0.16 { a.caminho.push(None); a.abre_sub = None; self.animar(); } else { self.acordar_em(0.17 - (self.agora - t)); } } (Some((n, i)), _) => { a.abre_sub = Some((n, i, self.agora)); self.acordar_em(0.17); } _ => a.abre_sub = None }
        if escolha.is_some() || fecha { *m = None; } escolha
    }
}
fn nivel_de<'a, T>(i: &'a [ItemMenu<T>], c: &[Option<usize>]) -> &'a [ItemMenu<T>] { c.iter().fold(i, |i, k| k.and_then(|k| i.get(k)).map_or(&[], |i| &i.sub)) }

#[cfg(test)]
mod testes {
    use super::*;
    #[test] fn setas_pulam_separador_e_apagado() { let i = vec![ItemMenu::novo("a", 1), ItemMenu::separador(), ItemMenu::novo("b", 2).apagado(true), ItemMenu::novo("c", 3)]; assert_eq!(vizinho(&i, None, true), Some(0)); assert_eq!(vizinho(&i, Some(0), true), Some(3)); assert_eq!(vizinho(&i, Some(3), true), Some(0)); assert_eq!(vizinho(&i, Some(0), false), Some(3)); assert_eq!(vizinho(&i, None, false), Some(3)); assert_eq!(vizinho::<i32>(&[], None, true), None); }
    #[test] fn niveis() { let i = vec![ItemMenu::com_sub("a", vec![ItemMenu::novo("b", 1)])]; assert_eq!(nivel_de(&i, &[Some(0)])[0].nome, "b"); assert!(nivel_de(&i, &[Some(5)]).is_empty()); assert!(nivel_de(&i, &[None]).is_empty()); }
}
