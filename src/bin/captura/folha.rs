//! A foto com as marcas por cima: o que foi desenhado, onde e com que cor. Os pixels originais nunca mudam; só contas, sem `unsafe`.
use winshell::ui::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Forma {
    Caneta,
    Marcador,
    Seta,
    Retangulo,
    Elipse,
    Texto,
    Numero,
    Borrao,
}
/// Uma marca. Os pontos são pixels da foto original.
#[derive(Clone, Debug, PartialEq)]
pub struct Marca {
    pub forma: Forma,
    pub cor: u32,
    /// Espessura: 0 fina, 1 média, 2 grossa.
    pub grossura: u8,
    pub pontos: Vec<(f32, f32)>,
    pub texto: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Folha {
    pub corte: Ret,
    pub marcas: Vec<Marca>,
}

/// Desfazer e refazer guardam a folha inteira: são só números, bem menos que a foto.
pub struct Historia {
    pub folha: Folha,
    antes: Vec<Folha>,
    depois: Vec<Folha>,
    /// Quantos passos havia no último salvamento. `None` se ele se perdeu.
    salvo: Option<usize>,
    /// O mesmo para o que está sendo gravado agora: enquanto isso, dá para continuar desenhando.
    gravando: Option<usize>,
}
const PASSOS: usize = 200;
impl Historia {
    pub fn nova(l: u32, a: u32) -> Historia {
        Historia { folha: Folha { corte: ret(0.0, 0.0, l as f32, a as f32), marcas: vec![] }, antes: vec![], depois: vec![], salvo: Some(0), gravando: None }
    }
    /// Chame antes de mudar a folha.
    pub fn guardar(&mut self) {
        let n = self.antes.len();
        self.depois.clear();
        self.antes.push(self.folha.clone());
        let cheia = self.antes.len() > PASSOS;
        if cheia {
            self.antes.remove(0);
        }
        for s in [&mut self.salvo, &mut self.gravando] {
            // Refazer some: se o que foi salvo estava lá, não há mais como voltar a ele.
            *s = s.filter(|s| *s <= n).and_then(|s| if cheia { s.checked_sub(1) } else { Some(s) });
        }
    }
    pub fn desfazer(&mut self) -> bool {
        let Some(f) = self.antes.pop() else { return false };
        self.depois.push(std::mem::replace(&mut self.folha, f));
        true
    }
    pub fn refazer(&mut self) -> bool {
        let Some(f) = self.depois.pop() else { return false };
        self.antes.push(std::mem::replace(&mut self.folha, f));
        true
    }
    pub fn pode(&self) -> (bool, bool) {
        (!self.antes.is_empty(), !self.depois.is_empty())
    }
    pub fn mudou(&self) -> bool {
        self.salvo != Some(self.antes.len())
    }
    /// A folha deste momento foi para a gravação.
    pub fn gravar(&mut self) {
        self.gravando = Some(self.antes.len());
    }
    /// A gravação acabou bem. O que foi feito depois que ela começou continua por salvar.
    pub fn salvei(&mut self) {
        self.salvo = self.gravando.take();
    }
    /// As mudanças não interessam mais.
    pub fn esquecer(&mut self) {
        self.salvo = Some(self.antes.len());
    }
    /// Joga fora o último passo, que não mudou nada.
    pub fn desistir(&mut self) {
        if let Some(f) = self.antes.pop() {
            self.folha = f;
        }
    }
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
/// Distância de um ponto ao segmento `a`–`b`.
fn ao_segmento(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let q = dx * dx + dy * dy;
    let t = if q > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / q).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, (a.0 + dx * t, a.1 + dy * t))
}
/// O segundo ponto preso ao que a tecla Shift pede: lados iguais, ou linha em passos de 45°.
fn preso(forma: Forma, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if forma == Forma::Seta {
        let passo = std::f32::consts::FRAC_PI_4;
        let g = (dy.atan2(dx) / passo).round() * passo;
        let l = dx.hypot(dy);
        return (a.0 + l * g.cos(), a.1 + l * g.sin());
    }
    let l = dx.abs().max(dy.abs());
    (a.0 + l.copysign(dx), a.1 + l.copysign(dy))
}

impl Marca {
    pub fn nova(forma: Forma, cor: u32, grossura: u8, p: (f32, f32)) -> Marca {
        Marca { forma, cor, grossura, pontos: vec![p], texto: String::new() }
    }
    fn livre(&self) -> bool {
        matches!(self.forma, Forma::Caneta | Forma::Marcador)
    }
    /// O gesto continua até `p`.
    pub fn ate(&mut self, p: (f32, f32), shift: bool) {
        let a = self.pontos[0];
        if self.livre() && !shift {
            if self.pontos.last().is_none_or(|u| dist(*u, p) >= 1.5) {
                self.pontos.push(p);
            }
        } else {
            let p = if self.livre() { preso(Forma::Seta, a, p) } else if shift { preso(self.forma, a, p) } else { p };
            self.pontos = vec![a, p];
        }
    }
    /// Pequena demais para ter sido de propósito.
    pub fn a_toa(&self) -> bool {
        match self.forma {
            Forma::Texto => self.texto.trim().is_empty(),
            Forma::Numero => false,
            _ => self.pontos.iter().all(|p| dist(*p, self.pontos[0]) < 3.0),
        }
    }
    pub fn mover(&mut self, dx: f32, dy: f32) {
        for p in &mut self.pontos {
            *p = (p.0 + dx, p.1 + dy);
        }
    }
    pub fn traco(&self) -> f32 {
        let n = [3.0, 6.0, 11.0][self.grossura.min(2) as usize];
        if self.forma == Forma::Marcador {
            n * 3.0 + 8.0
        } else {
            n
        }
    }
    pub fn letra(&self) -> f32 {
        [18.0, 28.0, 44.0][self.grossura.min(2) as usize]
    }
    pub fn raio(&self) -> f32 {
        [13.0, 18.0, 26.0][self.grossura.min(2) as usize]
    }
    /// O retângulo das marcas feitas de canto a canto.
    fn caixa(&self) -> Ret {
        let (a, b) = (self.pontos[0], *self.pontos.last().unwrap_or(&self.pontos[0]));
        ret(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
    }
    /// O espaço que ela ocupa, com a espessura. `medir` dá a largura de um texto.
    pub fn limites(&self, medir: &dyn Fn(&str, f32) -> f32) -> Ret {
        let (x, y) = self.pontos[0];
        match self.forma {
            Forma::Texto => ret(x, y, medir(&self.texto, self.letra()).max(8.0), self.letra() * 1.4),
            Forma::Numero => ret(x, y, 0.0, 0.0).recuar_fora(self.raio()),
            Forma::Borrao => self.caixa(),
            _ => {
                let (mut a, mut b) = ((x, y), (x, y));
                for p in &self.pontos {
                    a = (a.0.min(p.0), a.1.min(p.1));
                    b = (b.0.max(p.0), b.1.max(p.1));
                }
                ret(a.0, a.1, b.0 - a.0, b.1 - a.1).recuar_fora(self.traco() / 2.0)
            }
        }
    }
    /// O ponto está em cima do desenho, com uma folga para acertar traços finos.
    fn tocada(&self, p: (f32, f32), folga: f32, medir: &dyn Fn(&str, f32) -> f32) -> bool {
        let perto = self.traco() / 2.0 + folga;
        match self.forma {
            Forma::Texto | Forma::Borrao => self.limites(medir).recuar_fora(folga).contem(p),
            Forma::Numero => dist(p, self.pontos[0]) <= self.raio() + folga,
            // Só o contorno: dentro de uma moldura costuma haver outras marcas.
            Forma::Retangulo => {
                let r = self.caixa();
                r.recuar_fora(perto).contem(p) && !(r.l > perto * 2.0 && r.a > perto * 2.0 && r.recuar(perto).contem(p))
            }
            Forma::Elipse => {
                let r = self.caixa();
                let ((mx, my), rx, ry) = (r.meio(), r.l / 2.0, r.a / 2.0);
                let d = |f: f32| ((p.0 - mx) / (rx + f).max(1.0)).hypot((p.1 - my) / (ry + f).max(1.0));
                d(perto) <= 1.0 && (rx <= perto || ry <= perto || d(-perto) >= 1.0)
            }
            _ => self.pontos.windows(2).any(|w| ao_segmento(p, w[0], w[1]) <= perto),
        }
    }
}
/// `Ret::recuar` para fora, que também vale para um ponto.
trait Fora {
    fn recuar_fora(&self, d: f32) -> Ret;
}
impl Fora for Ret {
    fn recuar_fora(&self, d: f32) -> Ret {
        ret(self.x - d, self.y - d, self.l + 2.0 * d, self.a + 2.0 * d)
    }
}

impl Folha {
    /// A marca de cima sob o ponto.
    pub fn em(&self, p: (f32, f32), folga: f32, medir: &dyn Fn(&str, f32) -> f32) -> Option<usize> {
        (0..self.marcas.len()).rev().find(|i| self.marcas[*i].tocada(p, folga, medir))
    }
    /// Fica só com o pedaço pedido, em pixels inteiros. `false` se for pequeno demais ou não mudar nada.
    pub fn pode_cortar(&self, r: Ret) -> Option<Ret> {
        let r = r.cruza(&self.corte)?;
        let (x, y) = (r.x.floor(), r.y.floor());
        let r = ret(x, y, r.direita().ceil() - x, r.base().ceil() - y);
        (r.l >= 8.0 && r.a >= 8.0 && r != self.corte).then_some(r)
    }
}

/// A ponta e o corpo de uma seta, em um contorno só.
fn seta(a: (f32, f32), b: (f32, f32), e: f32) -> Vec<(f32, f32)> {
    let l = dist(a, b).max(0.01);
    let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
    let cabeca = (e * 4.2).min(l);
    let (m, larga) = (e / 2.0, cabeca * 0.52);
    let p = |ao_longo: f32, lado: f32| (a.0 + ux * ao_longo - uy * lado, a.1 + uy * ao_longo + ux * lado);
    let c = l - cabeca;
    // O corpo começa mais fino e engrossa até a ponta.
    vec![p(0.0, m * 0.5), p(c, m), p(c, larga), p(l, 0.0), p(c, -larga), p(c, -m), p(0.0, -m * 0.5)]
}

/// Um traço à mão sem quinas: passa pelo meio de cada par de pontos.
fn curva(p: &[(f32, f32)]) -> Vec<svg::Cmd> {
    let mut v = vec![svg::Cmd::Mover(p[0].0, p[0].1)];
    for w in p.windows(2).skip(1) {
        v.push(svg::Cmd::Quadrada([w[0].0, w[0].1, (w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0]));
    }
    let u = p[p.len() - 1];
    v.push(svg::Cmd::Linha(u.0, u.1));
    v
}

/// Desenha as marcas em pixels da foto. Quem chama já ajustou a escala. `blocos` é a foto inteira já borrada.
pub fn desenhar(q: &Desenho, marcas: &[Marca], tudo: Ret, blocos: Option<&Imagem>) {
    let mut n = 0;
    for m in marcas {
        let cor = Cor::hex(m.cor).fixa();
        let (e, r) = (m.traco(), m.caixa());
        match m.forma {
            Forma::Caneta | Forma::Marcador => q.tracar(&curva(&m.pontos), if m.forma == Forma::Marcador { cor.alfa(0.45) } else { cor }, e),
            Forma::Seta if m.pontos.len() > 1 => q.poligono(&seta(m.pontos[0], m.pontos[1], e), cor),
            Forma::Seta => {}
            Forma::Retangulo => q.contorno(r.recuar_fora(e / 2.0), e, cor, e),
            Forma::Elipse => q.elipse(r, cor, e),
            Forma::Texto => {
                let (x, y) = m.pontos[0];
                q.texto(ret(x, y, 100_000.0, m.letra() * 1.4), &m.texto, &Estilo::novo(m.letra()).negrito(), cor);
            }
            Forma::Numero => {
                n += 1;
                let (c, raio) = (m.pontos[0], m.raio());
                q.circulo(c, raio, cor);
                q.texto(ret(c.0 - raio, c.1 - raio, raio * 2.0, raio * 2.0), &n.to_string(), &Estilo::novo(raio * 1.1).negrito().centro(), Cor::hex(if cor.contraste(&TINTA.fixa()) >= cor.contraste(&BRANCO.fixa()) { TINTA.para_hex() } else { 0xffffff }).fixa());
            }
            Forma::Borrao => {
                // Enquanto os blocos não ficam prontos, cobre tudo: nada aparece por engano.
                match blocos {
                    Some(b) if q.imagem_em(b, tudo, r) => {}
                    _ => q.ret(r, Cor::hex(0x55555f).fixa()),
                }
            }
        }
    }
}
/// A foto pronta, com as marcas dentro dela e só o pedaço que ficou.
pub fn compor(px: &Pixels, blocos: &Pixels, f: &Folha) -> windows::core::Result<Pixels> {
    let c = f.corte;
    let base = px.parte(c.x as u32, c.y as u32, c.l as u32, c.a as u32);
    if f.marcas.is_empty() {
        return Ok(base);
    }
    let blocos = f.marcas.iter().any(|m| m.forma == Forma::Borrao).then(|| blocos.para_tela()).transpose()?;
    let base = base.para_tela()?;
    imagem::pintar(c.l as u32, c.a as u32, |d| {
        d.imagem(&base, ret(0.0, 0.0, c.l, c.a), Ajuste::Esticar, 0.0, 1.0);
        d.transformar((0.0, 0.0), 1.0, 0.0, (-c.x, -c.y));
        desenhar(d, &f.marcas, ret(0.0, 0.0, px.l as f32, px.a as f32), blocos.as_ref());
        d.fim_transformar();
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    fn m(forma: Forma, a: (f32, f32), b: (f32, f32)) -> Marca {
        let mut m = Marca::nova(forma, 0xff0000, 0, a);
        m.ate(b, false);
        m
    }
    fn medir(t: &str, tam: f32) -> f32 {
        t.len() as f32 * tam / 2.0
    }
    #[test]
    fn desfaz_refaz_e_sabe_se_salvou() {
        let mut h = Historia::nova(100, 50);
        assert!(!h.mudou() && !h.desfazer());
        h.guardar();
        h.folha.marcas.push(m(Forma::Seta, (0.0, 0.0), (9.0, 9.0)));
        assert!(h.mudou());
        h.gravar();
        h.salvei();
        h.guardar();
        h.folha.corte = ret(0.0, 0.0, 20.0, 20.0);
        assert!(h.mudou() && h.desfazer() && !h.mudou());
        assert!(h.desfazer() && h.mudou() && h.folha.marcas.is_empty());
        assert!(h.refazer() && !h.mudou() && h.folha.marcas.len() == 1);
        // Voltou e seguiu por outro caminho: o que foi salvo não existe mais.
        h.desfazer();
        h.guardar();
        assert!(h.mudou() && !h.refazer());
        h.desistir();
        assert!(h.mudou());
        for _ in 0..PASSOS + 20 {
            h.guardar();
        }
        assert_eq!(h.antes.len(), PASSOS);
    }
    /// Gravar leva um instante, e dá para continuar desenhando: só o que já estava lá conta como salvo.
    #[test]
    fn o_que_vem_depois_de_gravar_nao_esta_salvo() {
        let risca = |h: &mut Historia| {
            h.guardar();
            h.folha.marcas.push(m(Forma::Seta, (0.0, 0.0), (9.0, 9.0)));
        };
        let mut h = Historia::nova(100, 50);
        risca(&mut h);
        h.gravar();
        risca(&mut h);
        h.salvei();
        assert!(h.mudou(), "a segunda seta não foi gravada");
        assert!(h.desfazer() && !h.mudou(), "a primeira foi");
        // Voltou atrás e seguiu por outro caminho enquanto gravava: o arquivo já não é nenhum dos passos.
        h.refazer();
        h.gravar();
        h.desfazer();
        risca(&mut h);
        h.salvei();
        assert!(h.mudou() && h.desfazer() && h.mudou());
        // Com a lista cheia, os passos antigos saem e a conta acompanha.
        for _ in 0..PASSOS {
            risca(&mut h);
        }
        h.gravar();
        risca(&mut h);
        h.salvei();
        assert!(h.mudou() && h.desfazer() && !h.mudou());
        h.guardar();
        h.esquecer();
        assert!(!h.mudou());
    }
    #[test]
    fn gestos() {
        let mut c = Marca::nova(Forma::Caneta, 0, 1, (0.0, 0.0));
        assert!(c.a_toa());
        c.ate((1.0, 0.0), false);
        assert_eq!(c.pontos.len(), 1);
        c.ate((10.0, 0.0), false);
        c.ate((10.0, 10.0), false);
        assert!(c.pontos.len() == 3 && !c.a_toa());
        // Com Shift, a caneta vira uma reta.
        c.ate((20.0, 1.0), true);
        assert_eq!(c.pontos.len(), 2);
        assert!(c.pontos[1].1.abs() < 0.01);
        assert_eq!(preso(Forma::Retangulo, (0.0, 0.0), (-5.0, 9.0)), (-9.0, 9.0));
        assert!(Marca::nova(Forma::Texto, 0, 0, (0.0, 0.0)).a_toa());
    }
    #[test]
    fn acerta_a_marca_de_cima() {
        let f = Folha { corte: ret(0.0, 0.0, 200.0, 200.0), marcas: vec![m(Forma::Retangulo, (10.0, 10.0), (110.0, 110.0)), m(Forma::Seta, (40.0, 10.0), (40.0, 100.0)), m(Forma::Elipse, (120.0, 120.0), (180.0, 180.0))] };
        let em = |x, y| f.em((x, y), 3.0, &medir);
        assert_eq!(em(40.0, 10.0), Some(1));
        assert_eq!(em(11.0, 60.0), Some(0));
        assert_eq!(em(80.0, 60.0), None);
        assert_eq!(em(150.0, 121.0), Some(2));
        assert_eq!(em(150.0, 150.0), None);
    }
    #[test]
    fn corte_em_pixels_inteiros() {
        let f = Folha { corte: ret(0.0, 0.0, 100.0, 100.0), marcas: vec![] };
        assert_eq!(f.pode_cortar(ret(10.4, 10.6, 20.0, 20.0)), Some(ret(10.0, 10.0, 21.0, 21.0)));
        assert_eq!(f.pode_cortar(ret(90.0, 90.0, 40.0, 40.0)), Some(ret(90.0, 90.0, 10.0, 10.0)));
        assert_eq!(f.pode_cortar(ret(0.0, 0.0, 300.0, 300.0)), None);
        assert_eq!(f.pode_cortar(ret(0.0, 0.0, 4.0, 90.0)), None);
    }
    #[test]
    fn compor_guarda_a_foto_e_esconde_o_borrado() {
        // Listras de um pixel, o pior caso para quem quer esconder algo.
        let px = Pixels { l: 64, a: 64, dados: (0..64 * 64).flat_map(|i| if i % 2 == 0 { [0, 0, 0, 255] } else { [255, 255, 255, 255] }).collect() };
        let blocos = px.em_blocos(16);
        let mut f = Folha { corte: ret(8.0, 8.0, 40.0, 40.0), marcas: vec![] };
        assert_eq!(compor(&px, &blocos, &f).unwrap().dados, px.parte(8, 8, 40, 40).dados);
        f.marcas.push(m(Forma::Borrao, (16.0, 16.0), (32.0, 32.0)));
        let v = compor(&px, &blocos, &f).unwrap();
        let cor = |x: usize, y: usize| v.dados[(y * 40 + x) * 4];
        // Fora do borrão nada muda; dentro, tudo fica da mesma cor.
        assert_eq!((cor(0, 0), cor(1, 0)), (0, 255));
        for (x, y) in [(8, 8), (9, 8), (23, 23), (15, 12)] {
            assert_eq!(cor(x, y), 127, "{x} {y}");
        }
        assert_eq!((cor(24, 24), cor(25, 24)), (0, 255));
    }
}
