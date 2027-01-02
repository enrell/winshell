//! Peças que só os Ajustes usam: a linha com título e explicação, o botão que abre uma lista, o desenho do palco.
use std::hash::Hash;
use winshell::ui::*;

pub const LINHA: f32 = 66.0;
const TITULO: Estilo = Estilo::novo(15.0).forte();
const SUB: Estilo = Estilo::novo(14.0).linhas();

/// O que a página lembra das linhas entre um quadro e outro, para as setas do teclado e a busca.
#[derive(Default)]
pub struct Memoria {
    /// Quando a busca pela linha `ir` começou.
    pub desde: f64,
    pub linhas: Vec<Vista>,
    /// Linha para onde ir assim que ela aparecer no desenho.
    pub ir: Option<Id>,
    /// Linha destacada e desde quando.
    pub realce: Option<(Id, f64)>,
    /// Peça que vai ganhar o teclado quando a rolagem a mostrar.
    pub focar: Option<Id>,
    pub visita: u32,
}
/// Uma linha já posta: `y` em relação ao topo do conteúdo.
#[derive(Clone, Copy, Debug)]
pub struct Vista {
    pub id: Id,
    pub y: f32,
    pub a: f32,
    pub na_tela: bool,
    /// Peça que recebe o teclado; 0 se a linha só mostra.
    pub foca: Id,
    /// Quantas opções lado a lado; a peça de cada uma é `id((id, i))`.
    pub partes: usize,
    /// A peça usa as setas dos lados.
    pub lados: bool,
    /// Um segundo botão na mesma linha.
    pub outra: Id,
}
impl Vista {
    pub fn parte(&self, f: Id) -> usize {
        (0..self.partes).find(|i| id((self.id, *i)) == f).unwrap_or(0)
    }
    pub fn dono(&self, f: Id) -> bool {
        f != 0 && (self.foca == f || self.outra == f || self.id == f || (0..self.partes).any(|i| id((self.id, i)) == f))
    }
}

/// Meio e largura de um desenho de até `l` no palco, sem passar por baixo dos botões da janela.
pub fn livre(r: Ret, l: f32) -> (f32, f32) {
    const BOTOES: f32 = 142.0;
    let l = l.min(r.l - BOTOES - 24.0);
    (r.meio().0.min(r.direita() - BOTOES - l / 2.0), l)
}
/// Recado no meio do palco enquanto os dados não chegam.
pub fn em_espera(q: &mut Quadro, r: Ret, t: &str, c: Cor) {
    q.d.texto(r, t, &Estilo::novo(17.0).forte().centro(), c);
}

/// O que uma linha mostra.
#[derive(Clone, Copy, Default)]
pub struct Ficha<'a> {
    pub titulo: &'a str,
    pub sub: &'a str,
    /// Largura do controle à direita.
    pub controle: f32,
    /// Espaço à esquerda para um ícone.
    pub recuo: f32,
    /// A explicação é um problema: aparece na cor de erro.
    pub erro: bool,
}

/// Onde a linha ficou. `id` é da peça principal; `ctl`, o lugar dela.
#[derive(Clone, Copy, Debug)]
pub struct Linha {
    pub id: Id,
    pub ctl: Ret,
    pub toda: Ret,
    pub figura: Ret,
    pub na_tela: bool,
}

/// Põe as linhas da página, uma embaixo da outra.
pub struct Linhas {
    pub r: Ret,
    pub y: f32,
    topo: f32,
    pub janela: Ret,
    n: usize,
    pub mem: Memoria,
    /// Contorna a linha com o teclado.
    pub contorno: bool,
    focou: Option<Id>,
}
impl Linhas {
    /// `r` é a coluna de conteúdo; `topo`, onde o conteúdo inteiro começa (já com a rolagem); `janela`, a parte visível.
    pub fn novo(r: Ret, topo: f32, janela: Ret, mut mem: Memoria) -> Linhas {
        mem.linhas.clear();
        Linhas { r, y: r.y, topo, janela, n: 0, mem, contorno: false, focou: None }
    }
    pub fn vao(&mut self, a: f32) {
        self.y += a;
    }
    /// Título de um grupo de linhas.
    pub fn grupo(&mut self, q: &mut Quadro, nome: &str, conta: &str) {
        self.y += 26.0;
        let r = ret(self.r.x, self.y, self.r.l, 32.0);
        let e = Estilo::novo(20.0).negrito();
        q.d.texto(r, nome, &e, q.t.texto);
        if !conta.is_empty() {
            let (l, ec) = (q.d.largura(nome, &e) + 12.0, Estilo::novo(14.0));
            if q.d.largura(conta, &ec) + 1.0 <= r.l - l {
                q.d.texto(ret(r.x + l, r.y + 2.0, r.l - l, r.a), conta, &ec, q.t.fraco);
            } else {
                // Não cabe ao lado do título: vai embaixo, inteiro.
                let ec = ec.linhas();
                let a = q.d.altura(conta, &ec, r.l);
                q.d.texto(ret(r.x, r.base() + 2.0, r.l, a), conta, &ec, q.t.fraco);
                self.y += a + 6.0;
            }
        }
        self.y += 36.0;
    }
    /// Um parágrafo solto, como o aviso de que não há nada para listar.
    pub fn recado(&mut self, q: &mut Quadro, t: &str) {
        let e = Estilo::novo(14.0).linhas();
        let a = q.d.altura(t, &e, self.r.l);
        q.d.texto(ret(self.r.x, self.y + 10.0, self.r.l, a), t, &e, q.t.fraco);
        self.y += a + 24.0;
    }

    pub fn linha(&mut self, q: &mut Quadro, chave: impl Hash, titulo: &str, sub: &str, controle: f32) -> Linha {
        self.por(q, chave, Ficha { titulo, sub, controle, ..Default::default() })
    }
    pub fn por(&mut self, q: &mut Quadro, chave: impl Hash, f: Ficha) -> Linha {
        let k = id(("linha", chave));
        let t = q.t;
        let livre = self.r.l - f.recuo;
        let junto = f.controle <= 0.0 || livre - f.controle - 24.0 >= 230.0;
        let lt = if junto { livre - if f.controle > 0.0 { f.controle + 24.0 } else { 0.0 } } else { livre };
        let hs = if f.sub.is_empty() { 0.0 } else { q.d.altura(f.sub, &SUB, lt) };
        let texto = 21.0 + hs;
        let a = (texto + 26.0).max(LINHA) + if junto { 0.0 } else { 50.0 };
        let toda = ret(self.r.x, self.y, self.r.l, a);
        let na_tela = toda.cruza(&self.janela).is_some();
        let miolo = if junto { a } else { a - 50.0 };
        let ctl = if junto {
            ret(toda.direita() - f.controle, toda.y, f.controle, a - 1.0)
        } else {
            ret(toda.x + f.recuo, toda.base() - 54.0, livre.min(f.controle), 44.0)
        };
        self.mem.linhas.push(Vista {
            id: k,
            y: self.y - self.topo,
            a,
            na_tela: ctl.cruza(&self.janela).is_some() || f.controle <= 0.0 && na_tela,
            foca: if f.controle > 0.0 { k } else { 0 },
            partes: 0,
            lados: false,
            outra: 0,
        });
        if self.mem.ir == Some(k) {
            self.mem.ir = None;
            self.mem.realce = Some((k, q.agora));
            q.mostrar_na_rolagem(id("pagina"), self.y - self.topo - 120.0, a + 200.0);
        }
        if self.mem.focar == Some(k) && ctl.cruza(&self.janela).is_some_and(|c| c.a > 20.0) {
            self.mem.focar = None;
            self.focou = Some(k);
            q.focar(k);
        }
        self.y += a;
        self.n += 1;
        let l = Linha { id: k, ctl, toda, figura: ret(toda.x, toda.y, f.recuo, miolo - 1.0), na_tela };
        if !na_tela {
            return l;
        }
        if self.contorno {
            let f = q.foco();
            if f == k || f == id((k, "outra")) || (0..20usize).any(|i| id((k, i)) == f) {
                q.d.caixa(toda.recuar_xy(-12.0, 3.0), t.raio(10.0), t.sobre.alfa(t.sobre.a * 0.7));
            }
        }
        self.realcar(q, k, toda.recuar_xy(-12.0, 3.0), t.raio(10.0));
        let v = self.entrada(q, (k, "entra"));
        let some = v < 0.995;
        if some {
            q.d.camada(toda.recuar(-20.0), 0.0, v.clamp(0.0, 1.0));
            q.d.transformar(toda.meio(), 0.96 + 0.04 * v, 0.0, (0.0, 0.0));
        }
        let y = toda.y + (miolo - 1.0 - texto) / 2.0;
        let x = toda.x + f.recuo;
        q.d.texto(ret(x, y, lt, 21.0), f.titulo, &TITULO, t.texto);
        if hs > 0.0 {
            q.d.texto(ret(x, y + 21.0, lt, hs), f.sub, &SUB, if f.erro { t.erro } else { t.fraco });
        }
        q.d.ret(ret(toda.x, toda.base() - 1.0, toda.l, 1.0), t.divisa);
        if some {
            q.d.fim_transformar();
            q.d.fim_camada();
        }
        l
    }
    /// Um pedaço da largura toda, com o desenho por conta de quem pede.
    pub fn bloco(&mut self, q: &mut Quadro, chave: impl Hash, a: f32) -> Linha {
        let k = id(("linha", chave));
        let toda = ret(self.r.x, self.y, self.r.l, a);
        let na_tela = toda.cruza(&self.janela).is_some();
        self.mem.linhas.push(Vista { id: k, y: self.y - self.topo, a, na_tela, foca: k, partes: 0, lados: false, outra: 0 });
        if self.mem.ir == Some(k) {
            self.mem.ir = None;
            self.mem.realce = Some((k, q.agora));
            q.mostrar_na_rolagem(id("pagina"), self.y - self.topo - 120.0, a + 200.0);
        }
        if self.mem.focar == Some(k) && na_tela {
            self.mem.focar = None;
            self.focou = Some(k);
            q.focar(k);
        }
        self.realcar(q, k, toda.recuar(-8.0), q.t.raio(12.0));
        self.y += a;
        Linha { id: k, ctl: toda, toda, figura: Ret::default(), na_tela }
    }
    // Controles. Cada um cuida do teclado da própria linha.
    pub fn vista(&mut self) -> Option<&mut Vista> {
        self.mem.linhas.last_mut()
    }
    pub fn chave(&mut self, q: &mut Quadro, l: &Linha, nome: &str, ligada: bool) -> bool {
        q.chave(l.id, l.ctl, nome, ligada)
    }
    pub fn segmentos(&mut self, q: &mut Quadro, l: &Linha, o: &[&str], atual: usize) -> Option<usize> {
        self.partes(q, l, o.len(), atual);
        let a = l.ctl.centro(l.ctl.l, 42.0);
        q.segmentos(l.id, a, o, atual)
    }
    /// Avisa que a linha tem `n` peças lado a lado; a do teclado é `atual`.
    pub fn partes(&mut self, q: &mut Quadro, l: &Linha, n: usize, atual: usize) {
        let f = id((l.id, atual.min(n.saturating_sub(1))));
        if let Some(v) = self.vista() {
            v.foca = f;
            v.partes = n;
        }
        if self.focou == Some(l.id) {
            q.focar(f);
        }
    }
    pub fn faixa(&mut self, q: &mut Quadro, l: &Linha, nome: &str, texto: &str, valor: f32) -> Option<f32> {
        if let Some(v) = self.vista() {
            v.lados = true;
        }
        q.faixa(l.id, l.ctl, nome, texto, valor)
    }
    pub fn botao(&mut self, q: &mut Quadro, l: &Linha, texto: &str) -> bool {
        q.botao_linha(l.id, l.ctl, texto)
    }
    pub fn seletor(&mut self, q: &mut Quadro, l: &Linha, nome: &str, valor: &str) -> bool {
        q.seletor(l.id, l.ctl, nome, valor)
    }
    /// Só texto à direita: a linha não recebe o teclado.
    pub fn valor(&mut self, q: &mut Quadro, l: &Linha, t: &str) {
        if let Some(v) = self.vista() {
            v.foca = 0;
        }
        q.valor(l.ctl, t);
    }
    /// A linha inteira se toca, como a que abre detalhes.
    pub fn toda(&mut self, q: &mut Quadro, l: &Linha, nome: &str) -> Resposta {
        if let Some(v) = self.vista() {
            v.foca = l.id;
        }
        if self.focou == Some(l.id) {
            q.focar(l.id);
        }
        q.tocar(l.id, l.toda, Papel::Item, nome)
    }

    /// De 0 a 1, em cascata, quando a página abre.
    fn entrada(&self, q: &mut Quadro, chave: impl Hash) -> f32 {
        let k = id((chave, self.mem.visita));
        let atraso = if q.t.ap.movimento { self.n.min(10) as f32 * 0.03 } else { 0.0 };
        let v = q.entrada(k, atraso);
        if v <= 0.0 {
            q.animar();
        }
        v
    }
    /// Contorno e fundo na linha achada pela busca; some sozinho.
    pub fn realcar(&mut self, q: &mut Quadro, k: Id, r: Ret, raio: f32) {
        let Some((_, desde)) = self.mem.realce.filter(|r| r.0 == k) else { return };
        let passou = q.agora - desde;
        if passou > 2.6 {
            self.mem.realce = None;
            return;
        }
        let v = q.mola_de(id((k, "realce", desde.to_bits())), 0.0, if passou < 2.0 { 1.0 } else { 0.0 }, FIRME);
        q.d.caixa(r, raio, q.t.destaque.alfa(0.16 * v));
        q.d.contorno(r, raio, q.t.destaque.alfa(v), 2.0);
        q.acordar_em(if passou < 2.0 { 2.01 - passou } else { 2.61 - passou });
    }
}

/// Um pedaço da ponta, sem mudar o original.
pub trait Pedaco {
    fn dir_de(&self, l: f32) -> Ret;
    fn esq_de(&self, l: f32) -> Ret;
}
impl Pedaco for Ret {
    fn dir_de(&self, l: f32) -> Ret {
        ret(self.direita() - l, self.y, l, self.a)
    }
    fn esq_de(&self, l: f32) -> Ret {
        ret(self.x, self.y, l, self.a)
    }
}

/// Peças para a direita de uma linha.
pub trait Pecas {
    /// Botão que abre uma lista: mostra a escolha atual. Devolve se foi tocado.
    fn seletor(&mut self, k: Id, r: Ret, nome: &str, valor: &str) -> bool;
    fn largura_seletor(&self, valor: &str) -> f32;
    fn largura_segmentos(&self, o: &[&str]) -> f32;
    fn largura_botao(&self, t: &str) -> f32;
    /// Botão comum de 40 de altura, encostado à direita de `r`.
    fn botao_linha(&mut self, k: Id, r: Ret, texto: &str) -> bool;
    /// Valor escrito e deslizador, como em "12 px ———o———".
    fn faixa(&mut self, k: Id, r: Ret, nome: &str, texto: &str, valor: f32) -> Option<f32>;
    /// Texto simples à direita, para o que só se lê.
    fn valor(&mut self, r: Ret, t: &str);
}
pub const FAIXA: f32 = 308.0;
impl Pecas for Quadro<'_> {
    fn largura_seletor(&self, v: &str) -> f32 {
        (self.d.largura(v, &Estilo::novo(14.0).forte()) + 54.0).clamp(96.0, 330.0)
    }
    fn seletor(&mut self, k: Id, r: Ret, nome: &str, valor: &str) -> bool {
        let b = r.centro(r.l, 40.0);
        let s = self.tocar(k, b, Papel::Botao, &format!("{nome}: {valor}"));
        let g = self.liga(id((k, "g")), s.sobre, FIRME);
        let e = self.mola(id((k, "e")), if s.segura { 0.97 } else { 1.0 }, SALTO);
        let t = self.t;
        let v = b.escalar(e);
        self.d.caixa(v, t.raio(8.0), t.campo.misturar(t.ativo, g));
        self.d.texto(ret(v.x + 16.0, v.y, v.l - 46.0, v.a), valor, &Estilo::novo(14.0).forte(), t.texto);
        self.d.icone(ic::ABAIXO, ret(v.direita() - 34.0, v.y, 24.0, v.a), 14.0, t.fraco);
        self.marca_foco(&s, t.raio(8.0));
        s.clicou
    }
    fn largura_segmentos(&self, o: &[&str]) -> f32 {
        o.iter().map(|o| self.d.largura(o, &Estilo::novo(14.0).forte()) + 32.0).fold(0.0, f32::max) * o.len() as f32 + 6.0
    }
    fn largura_botao(&self, t: &str) -> f32 {
        (self.d.largura(t, &Estilo::novo(14.0).forte()) + 34.0).max(72.0)
    }
    fn botao_linha(&mut self, k: Id, r: Ret, texto: &str) -> bool {
        let l = self.largura_botao(texto).min(r.l);
        let b = ret(r.direita() - l, r.meio().1 - 20.0, l, 40.0);
        self.botao(k, b, texto, Botao::Comum)
    }
    fn faixa(&mut self, k: Id, r: Ret, nome: &str, texto: &str, valor: f32) -> Option<f32> {
        let mut r = r;
        let d = r.dir((r.l - 60.0).min(240.0));
        self.d.texto(ret(r.x, r.y, r.l - 16.0, r.a), texto, &Estilo::novo(14.0).forte().direita(), self.t.texto);
        self.deslizador(k, d.centro(d.l, 44.0), nome, valor)
    }
    fn valor(&mut self, r: Ret, t: &str) {
        self.d.texto(r, t, &Estilo::novo(14.0).forte().direita(), self.t.texto);
    }
}

/// 1234.5 vira "1.234,5".
pub fn numero(v: f64, casas: usize) -> String {
    let t = format!("{:.*}", casas, v.abs());
    let (i, f) = t.split_once('.').unwrap_or((&t, ""));
    let mut s = String::new();
    for (k, c) in i.chars().enumerate() {
        if k > 0 && (i.len() - k) % 3 == 0 {
            s.push(winshell::idioma::separadores().0);
        }
        s.push(c);
    }
    if v < 0.0 && t.chars().any(|c| ('1'..='9').contains(&c)) {
        s.insert(0, '-');
    }
    if f.is_empty() {
        s
    } else {
        format!("{s}{}{f}", winshell::idioma::separadores().1)
    }
}
/// Bytes em GB, MB ou KB, com uma casa só quando ajuda.
pub fn tamanho(b: f64) -> String {
    let (v, u) = if b >= 1099511627776.0 {
        (b / 1099511627776.0, "TB")
    } else if b >= 1073741824.0 {
        (b / 1073741824.0, "GB")
    } else if b >= 1048576.0 {
        (b / 1048576.0, "MB")
    } else {
        (b / 1024.0, "KB")
    };
    format!("{} {u}", numero(v, if v < 10.0 && u != "KB" { 1 } else { 0 }))
}
pub fn plural(n: usize, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn numeros() {
        assert_eq!(numero(1234567.0, 0), "1.234.567");
        assert_eq!(numero(0.05, 1), "0,1");
        assert_eq!(numero(-0.04, 1), "0,0");
        assert_eq!(numero(-1234.5, 1), "-1.234,5");
        assert_eq!(numero(999.0, 0), "999");
    }
    #[test]
    fn tamanhos() {
        assert_eq!(tamanho(0.0), "0 KB");
        assert_eq!(tamanho(1536.0), "2 KB");
        assert_eq!(tamanho(1.5 * 1048576.0), "1,5 MB");
        assert_eq!(tamanho(498.0 * 1073741824.0), "498 GB");
        assert_eq!(tamanho(2.0 * 1099511627776.0), "2,0 TB");
    }
    #[test]
    fn plurais() {
        assert_eq!(plural(1, "programa", "programas"), "1 programa");
        assert_eq!(plural(0, "programa", "programas"), "0 programas");
    }
}
