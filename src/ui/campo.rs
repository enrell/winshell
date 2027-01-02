//! Campo de texto de uma linha: seleção, copiar e colar, desfazer, acentos e teclado de outros idiomas.
use super::{base::*, desenho::Estilo, janela, mola::FIRME, quadro::*};

/// O texto e o cursor. Guarde um por campo no seu programa.
#[derive(Clone, Debug, Default)]
pub struct Campo { texto: String, cursor: usize, ancora: usize, rola: f32, voltar: Vec<(String, usize)>, refazer: Vec<(String, usize)>, digitou: bool, desde: f64 }

#[derive(Clone, Copy, Debug)]
pub struct OpcoesCampo<'a> { /// Texto apagado que aparece com o campo vazio; também é o nome dele.
    pub dica: &'a str, pub estilo: Estilo, /// Sem fundo próprio: para campos dentro de uma cápsula já desenhada.
    pub nu: bool, pub cor: Option<Cor>, pub cor_dica: Option<Cor>, /// Ao receber o foco, seleciona tudo.
    pub seleciona: bool }
impl Default for OpcoesCampo<'_> { fn default() -> Self { OpcoesCampo { dica: "", estilo: Estilo::novo(14.0), nu: false, cor: None, cor_dica: None, seleciona: false } } }
#[derive(Clone, Copy, Debug, Default)]
pub struct RespostaCampo { pub mudou: bool, pub enter: bool, pub esc: bool, pub foco: bool }

/// Anda uma letra inteira, sem partir acentos nem emojis de dois códigos.
fn antes(t: &str, i: usize) -> usize { t[..i].char_indices().next_back().map_or(0, |c| c.0) }
fn depois(t: &str, i: usize) -> usize { t[i..].chars().next().map_or(i, |c| i + c.len_utf8()) }
fn palavra_antes(t: &str, i: usize) -> usize { let s = t[..i].trim_end_matches(|c: char| !c.is_alphanumeric()); s.trim_end_matches(char::is_alphanumeric).len() }
fn palavra_depois(t: &str, i: usize) -> usize { let r = &t[i..]; let s = r.trim_start_matches(char::is_alphanumeric); i + r.len() - s.trim_start_matches(|c: char| !c.is_alphanumeric()).len() }
fn para16(t: &str, i: usize) -> usize { t[..i].encode_utf16().count() }
fn de16(t: &str, n: usize) -> usize { let mut c = 0; for (i, l) in t.char_indices() { if c >= n { return i; } c += l.len_utf16(); } t.len() }

impl Campo {
    pub fn novo(t: &str) -> Campo { let mut c = Campo::default(); c.por(t); c }
    pub fn texto(&self) -> &str { &self.texto }
    /// Troca o texto e esquece o que dava para desfazer.
    pub fn por(&mut self, t: &str) { self.texto = t.chars().filter(|c| !c.is_control()).collect(); self.cursor = self.texto.len(); self.ancora = self.cursor; self.voltar.clear(); self.refazer.clear(); }
    pub fn selecionar_tudo(&mut self) { self.ancora = 0; self.cursor = self.texto.len(); }
    /// Seleciona os primeiros `n` bytes: ao renomear, o nome sem a extensão.
    pub fn selecionar_ate(&mut self, n: usize) { let n = (0..=n.min(self.texto.len())).rev().find(|i| self.texto.is_char_boundary(*i)).unwrap_or(0); self.ancora = 0; self.cursor = n; }
    pub fn selecao(&self) -> std::ops::Range<usize> { self.ancora.min(self.cursor)..self.ancora.max(self.cursor) }
    fn guardar(&mut self, digitando: bool) { if !(digitando && self.digitou) { self.voltar.push((self.texto.clone(), self.cursor)); if self.voltar.len() > 200 { self.voltar.remove(0); } } self.digitou = digitando; self.refazer.clear(); }
    /// Escreve no lugar da seleção. Quebras de linha viram espaço.
    pub fn inserir(&mut self, t: &str, digitando: bool) { let t: String = t.replace("\r\n", " ").chars().map(|c| if c == '\n' || c == '\t' { ' ' } else { c }).filter(|c| !c.is_control()).collect(); let s = self.selecao(); if t.is_empty() && s.is_empty() { return; } self.guardar(digitando && s.is_empty()); self.texto.replace_range(s.clone(), &t); self.cursor = s.start + t.len(); self.ancora = self.cursor; }
    fn tirar(&mut self, ate: usize) -> bool { if self.selecao().is_empty() { self.ancora = ate; } if self.selecao().is_empty() { return false; } self.inserir("", false); true }
    /// Copia a seleção e a tira do texto. Sem seleção nada muda, nem o que já estava copiado; e sem conseguir copiar o texto fica, para não se perder.
    fn recortar(&mut self) -> bool { let s = self.selecao(); !s.is_empty() && janela::copiar(&self.texto[s]) && self.tirar(self.cursor) }
    fn ir(&mut self, i: usize, seleciona: bool) { self.cursor = i; if !seleciona { self.ancora = i; } self.digitou = false; }
    fn desfazer(&mut self, refaz: bool) -> bool { let (de, para) = if refaz { (&mut self.refazer, &mut self.voltar) } else { (&mut self.voltar, &mut self.refazer) }; let Some((t, c)) = de.pop() else { return false }; para.push((std::mem::replace(&mut self.texto, t), self.cursor)); self.cursor = c; self.ancora = c; self.digitou = false; true }

    /// Trata uma tecla. Devolve (usou, mudou o texto).
    fn tecla(&mut self, t: Tecla, m: Mods) -> (bool, bool) {
        let (s, c) = (m.shift, m.ctrl); if m.alt { return (false, false); } let sel = self.selecao(); let mut mudou = false;
        match t {
            Tecla::ESQ => { let i = if !s && !sel.is_empty() && !c { sel.start } else if c { palavra_antes(&self.texto, self.cursor) } else { antes(&self.texto, self.cursor) }; self.ir(i, s); }
            Tecla::DIR => { let i = if !s && !sel.is_empty() && !c { sel.end } else if c { palavra_depois(&self.texto, self.cursor) } else { depois(&self.texto, self.cursor) }; self.ir(i, s); }
            Tecla::INICIO => self.ir(0, s), Tecla::FIM => self.ir(self.texto.len(), s),
            Tecla::APAGA => { let i = if c { palavra_antes(&self.texto, self.cursor) } else { antes(&self.texto, self.cursor) }; mudou = self.tirar(i); }
            Tecla::DELETE if s => mudou = self.recortar(),
            Tecla::DELETE => { let i = if c { palavra_depois(&self.texto, self.cursor) } else { depois(&self.texto, self.cursor) }; mudou = self.tirar(i); }
            _ if c && t == Tecla::de('A') => self.selecionar_tudo(),
            _ if c && (t == Tecla::de('C') || t == Tecla::INSERT) => if !sel.is_empty() { janela::copiar(&self.texto[sel]); },
            _ if c && t == Tecla::de('X') => mudou = self.recortar(),
            _ if (c && t == Tecla::de('V')) || (s && t == Tecla::INSERT) => if let Some(t) = janela::colar() { self.inserir(&t, false); mudou = true; },
            _ if c && t == Tecla::de('Z') => mudou = self.desfazer(s), _ if c && t == Tecla::de('Y') => mudou = self.desfazer(true), _ => return (false, false),
        }
        (true, mudou)
    }
}

impl Quadro<'_> {
    /// Campo de texto. `id` deve ser o mesmo usado em `focar`.
    pub fn campo(&mut self, chave: Id, r: Ret, c: &mut Campo, o: &OpcoesCampo) -> RespostaCampo {
        let s = self.tocar(chave, r, Papel::Campo, o.dica); let mut resp = RespostaCampo { foco: s.foco, ..Default::default() }; if let Some((_, t)) = self.n.texto_pedido.take_if(|p| p.0 == chave) { c.selecionar_tudo(); c.inserir(&t, false); resp.mudou = true; } self.estado(chave, Estado::Texto(c.texto.as_str().into())); let raio = self.t.raio(8.0);
        if !o.nu { let g = self.liga(id((chave, "foco")), s.foco, FIRME); self.d.caixa(r, raio, self.t.campo); self.d.contorno(r, raio, self.t.destaque.alfa(g), 2.0); } if s.sobre { self.cursor(Cursor::Texto); }
        let dentro = if o.nu { r } else { r.recuar_xy(12.0, 0.0) }; let e = Estilo { lado: 0, altura: 1, quebra: false, ..o.estilo };
        // Mesmo com o campo vazio o cursor precisa da altura de uma linha.
        let medir = |t: &str| self.d.bloco(t, &e, 100_000.0, dentro.a); let Some(b) = medir(if c.texto.is_empty() { " " } else { &c.texto }) else { return resp };
        if s.foco {
            if c.desde <= 0.0 { c.desde = self.agora.max(0.001); if o.seleciona && !s.segura { c.selecionar_tudo(); } }
            if let Some(p) = self.rato() { let i = de16(&c.texto, b.indice(p.0 - dentro.x + c.rola, dentro.a / 2.0)); if s.duplo { let ini = palavra_antes(&c.texto, depois(&c.texto, i)); c.ancora = ini; c.cursor = ini + c.texto[ini..].find(|l: char| !l.is_alphanumeric()).unwrap_or(c.texto.len() - ini); } else if s.apertou { let m = self.mods().shift; c.ir(i, m); } else if s.arrasta.is_some() { c.cursor = i; } }
            match self.evento() {
                Some(Evento::Tecla { tecla: Tecla::ENTER, .. }) => { resp.enter = true; self.consumir(); } Some(Evento::Tecla { tecla: Tecla::ESC, .. }) => { resp.esc = true; self.consumir(); }
                Some(Evento::Tecla { tecla, .. }) => { let (usou, mudou) = c.tecla(tecla, self.mods()); if usou { self.consumir(); c.desde = self.agora; } resp.mudou = mudou; }
                // Ctrl+Alt é o AltGr de alguns teclados: a letra que chega já é a certa.
                Some(Evento::Letra(l)) if !l.is_control() => { c.inserir(l.encode_utf8(&mut [0; 4]), true); resp.mudou = true; self.consumir(); c.desde = self.agora; } _ => {}
            }
        } else { c.desde = 0.0; }
        let Some(b) = self.d.bloco(if c.texto.is_empty() { " " } else { &c.texto }, &e, 100_000.0, dentro.a) else { return resp }; let x = |i: usize| if c.texto.is_empty() { 0.0 } else { b.posicao(para16(&c.texto, i)).0 }; let cx = x(c.cursor);
        let mut rola = c.rola; if s.foco { rola = rola.min(cx).max(cx - dentro.l + 2.0); } else { rola = 0.0; } rola = rola.clamp(0.0, (b.l - dentro.l + 2.0).max(0.0)); let sel = c.selecao(); let (sx, sf) = (x(sel.start), x(sel.end)); let (_, ly, la) = b.posicao(0); c.rola = rola;
        self.recortar(dentro.recuar_xy(-1.0, 0.0)); let texto = o.cor.unwrap_or(self.t.texto);
        if s.foco && !sel.is_empty() { self.d.caixa(ret(dentro.x + sx - rola, dentro.y + ly, sf - sx, la), 3.0, texto.alfa(0.32)); }
        if c.texto.is_empty() { self.d.texto(dentro, o.dica, &e, o.cor_dica.unwrap_or(self.t.fraco)); } else { self.d.por_bloco(&b, (dentro.x - rola, dentro.y), texto); }
        if s.foco { let cur = ret(dentro.x + cx - rola, dentro.y + ly, 2.0, la); let t = (self.agora - c.desde).max(0.0); if self.janela_ativa() && (t % 1.0) < 0.55 { self.d.ret(cur, texto); } self.acordar_em(if t % 1.0 < 0.55 { 0.56 - t % 1.0 } else { 1.01 - t % 1.0 }); self.campo_ativo(cur); }
        self.soltar(); if !o.nu { self.marca_foco(&Resposta { foco: false, ..s }, raio); } resp
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn t(c: &mut Campo, k: Tecla, m: Mods) { c.tecla(k, m); }
    #[test] fn edicao() {
        let mut c = Campo::novo("olá mundo"); assert_eq!(c.selecao(), 10..10); t(&mut c, Tecla::ESQ, Mods::CTRL); assert_eq!(c.cursor, 5); t(&mut c, Tecla::APAGA, Mods::NADA); t(&mut c, Tecla::APAGA, Mods::NADA); assert_eq!(c.texto(), "olmundo");
        t(&mut c, Tecla::de('Z'), Mods::CTRL); t(&mut c, Tecla::de('Z'), Mods::CTRL); assert_eq!(c.texto(), "olá mundo"); t(&mut c, Tecla::de('Y'), Mods::CTRL); assert_eq!(c.texto(), "olámundo"); t(&mut c, Tecla::de('Z'), Mods::CTRL);
        t(&mut c, Tecla::INICIO, Mods::NADA); t(&mut c, Tecla::DIR, Mods::CTRL_SHIFT); assert_eq!(&c.texto[c.selecao()], "olá "); c.inserir("é\r\no 🎵", false); assert_eq!(c.texto(), "é o 🎵mundo"); t(&mut c, Tecla::APAGA, Mods::NADA); assert_eq!(c.texto(), "é o mundo");
        c.selecionar_ate(1); assert_eq!(c.selecao(), 0..0); c.por("foto.jpg"); c.selecionar_ate(4); assert_eq!(&c.texto[c.selecao()], "foto"); t(&mut c, Tecla::DIR, Mods::NADA); assert_eq!(c.selecao(), 4..4);
    }
    #[test] fn digitar_seguido_desfaz_de_uma_vez() { let mut c = Campo::novo(""); for l in ["a", "b", "c"] { c.inserir(l, true); } t(&mut c, Tecla::de('Z'), Mods::CTRL); assert_eq!(c.texto(), ""); t(&mut c, Tecla::de('Z'), Mods::CTRL_SHIFT); assert_eq!(c.texto(), "abc"); }
    #[test] fn posicoes_utf16() { let s = "a🎵é"; assert_eq!(para16(s, 5), 3); assert_eq!(de16(s, 3), 5); assert_eq!(de16(s, 99), s.len()); }
}
