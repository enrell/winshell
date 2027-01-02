//! O editor: a foto no meio, uma régua de ferramentas embaixo. Setas, texto, números, borrão e corte, tudo com volta.
use crate::{
    folha::{self, Forma, Historia, Marca},
    guardar,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
};
use winshell::{transferencia::ParaCopiar, ui::*};

pub const OPCOES: Opcoes = Opcoes {
    classe: "WinshellCapturaEditor",
    titulo: "winshell",
    l: 1120.0,
    a: 760.0,
    min: (900.0, 460.0),
    tipo: Tipo::Normal,
    lembrar: Some("Captura\\Editor"),
    encerra: true,
    oculta: false,
    marca: Some((ic::CAPTURA, BRANCO)),
};
const CORES: [(Cor, &str); 8] =
    [(CORAL, marca!("Red")), (LARANJA, marca!("Orange")), (AMARELO, marca!("Yellow")), (VERDE, marca!("Green")), (AZUL, marca!("Blue")), (VIOLETA, marca!("Violet")), (BRANCO, marca!("White")), (TINTA, marca!("Black"))];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ferramenta {
    Mover,
    Marca(Forma),
    Cortar,
}
use Ferramenta::*;
/// Ferramenta, desenho, nome e a letra que a escolhe.
const FERRAMENTAS: [(Ferramenta, &str, &str, char); 10] = [
    (Mover, ic::PONTEIRO, marca!("Select and move"), 'V'),
    (Marca(Forma::Seta), ic::SETA, marca!("Arrow"), 'A'),
    (Marca(Forma::Retangulo), ic::QUADRO, marca!("Rectangle"), 'R'),
    (Marca(Forma::Elipse), ic::ELIPSE, marca!("Ellipse"), 'E'),
    (Marca(Forma::Caneta), ic::EDITAR, marca!("Pen"), 'P'),
    (Marca(Forma::Marcador), ic::MARCADOR, marca!("Highlighter"), 'H'),
    (Marca(Forma::Texto), ic::LETRA, marca!("Text|mark"), 'T'),
    (Marca(Forma::Numero), ic::NUMERO, marca!("Number"), 'N'),
    (Marca(Forma::Borrao), ic::BORRAR, marca!("Hide"), 'B'),
    (Cortar, ic::CORTAR, marca!("Crop"), 'C'),
];

enum Recado {
    Blocos(Pixels),
    Copiar(Option<ParaCopiar>),
    /// O arquivo gravado, ou `None` se não deu.
    Salvou(Option<PathBuf>),
    /// Fecharam o diálogo de salvar.
    Desistiu,
}
#[derive(Clone, Copy, PartialEq)]
enum Gesto {
    Nenhum,
    Marca,
    /// Levando a marca escolhida; `true` depois que ela saiu do lugar.
    Leva(bool),
    Anda,
    Corte((f32, f32)),
}
/// Um texto sendo escrito. `qual` é a marca que ele troca.
struct Escrita {
    qual: Option<usize>,
    marca: Marca,
    campo: Campo,
}

pub struct Editor {
    px: Arc<Pixels>,
    blocos: Option<Arc<Pixels>>,
    imagem: Option<Imagem>,
    borrada: Option<Imagem>,
    h: Historia,
    ferramenta: usize,
    cor: u32,
    grossura: u8,
    escolhida: Option<usize>,
    gesto: Gesto,
    ultimo: (f32, f32),
    escrita: Option<Escrita>,
    zoom: f32,
    desvio: (f32, f32),
    /// Só é trocado sem perguntar o arquivo que nós mesmos criamos.
    arquivo: Option<PathBuf>,
    canal: (Sender<Recado>, Receiver<Recado>),
    ocupado: bool,
    aviso: Option<(&'static str, f64)>,
    perguntar: bool,
    sair: bool,
    pediu_blocos: bool,
    /// Pediram para copiar ou salvar antes de os blocos ficarem prontos: (copiar, perguntar onde).
    esperando: Option<(bool, bool)>,
}

pub fn abrir(px: Pixels, arquivo: Option<PathBuf>) -> windows::core::Result<()> {
    let p = winshell::ui::abrir(Opcoes { titulo: t!("Screenshot"), ..OPCOES }, Editor::novo(px, arquivo))?;
    winshell::lugares::por_na_frente(p.h);
    Ok(())
}
/// Uma imagem que já existia: salvar pergunta onde.
pub fn abrir_arquivo(c: &Path) -> windows::core::Result<()> {
    abrir(imagem::abrir_arquivo(c, None)?, None)
}

impl Editor {
    pub fn novo(px: Pixels, arquivo: Option<PathBuf>) -> Editor {
        let h = Historia::nova(px.l, px.a);
        Editor {
            px: Arc::new(px),
            blocos: None,
            imagem: None,
            borrada: None,
            h,
            ferramenta: (guardar::lembrado("Ferramenta", 1) as usize).min(FERRAMENTAS.len() - 1),
            cor: guardar::lembrado("Cor", 0).min(CORES.len() as u32 - 1),
            grossura: guardar::lembrado("Espessura", 1).min(2) as u8,
            escolhida: None,
            gesto: Gesto::Nenhum,
            ultimo: (0.0, 0.0),
            escrita: None,
            zoom: 1.0,
            desvio: (0.0, 0.0),
            arquivo,
            canal: channel(),
            ocupado: false,
            aviso: None,
            perguntar: false,
            sair: false,
            pediu_blocos: false,
            esperando: None,
        }
    }
    fn hex(&self) -> u32 {
        CORES[self.cor as usize].0.para_hex()
    }
    fn avisar(&mut self, q: &Quadro, t: &'static str) {
        self.aviso = Some((t, q.agora + 2.5));
    }
    fn receber(&mut self, q: &mut Quadro) {
        while let Ok(r) = self.canal.1.try_recv() {
            match r {
                Recado::Blocos(p) => {
                    self.blocos = Some(Arc::new(p));
                    if let Some((copiar, perguntar)) = self.esperando.take() {
                        self.levar(q, copiar, perguntar);
                    }
                }
                Recado::Copiar(c) => {
                    self.ocupado = false;
                    let ok = c.is_some_and(|c| winshell::transferencia::copiar_imagem(q.punho.h, &c));
                    if ok {
                        self.h.salvei();
                    }
                    self.avisar(q, if ok { t!("Copied") } else { t!("Couldn't copy") });
                    // Pediram para fechar enquanto copiava. Se ainda faltar salvar algo, a janela pergunta.
                    if std::mem::take(&mut self.sair) {
                        q.punho.fechar();
                    }
                }
                Recado::Salvou(Some(c)) => {
                    self.ocupado = false;
                    self.arquivo = Some(c);
                    self.h.salvei();
                    self.avisar(q, t!("Saved"));
                    if std::mem::take(&mut self.sair) {
                        q.punho.fechar();
                    }
                }
                Recado::Salvou(None) => {
                    (self.ocupado, self.sair) = (false, false);
                    self.avisar(q, t!("Couldn't save"));
                }
                Recado::Desistiu => (self.ocupado, self.sair) = (false, false),
            }
        }
    }
    /// Junta a foto com as marcas e entrega o resultado, fora do quadro.
    fn levar(&mut self, q: &mut Quadro, copiar: bool, perguntar: bool) {
        self.terminar_texto();
        // Sem os blocos, o que era para esconder sairia como um retângulo cinza: ainda escondido, mas espera ficar pronto.
        if self.ocupado {
            return;
        }
        let Some(blocos) = self.blocos.clone() else {
            self.esperando = Some((copiar, perguntar));
            return;
        };
        self.ocupado = true;
        self.h.gravar();
        let (px, f, manda, arquivo) = (self.px.clone(), self.h.folha.clone(), self.canal.0.clone(), self.arquivo.clone().filter(|_| !perguntar));
        q.depois(if copiar { "copiar" } else { "salvar" }, move |p| {
            let onde = if copiar { arquivo } else { arquivo.or_else(|| guardar::salvar_como(p.h)) };
            if !copiar && onde.is_none() {
                let _ = manda.send(Recado::Desistiu);
                return p.redesenhar();
            }
            let pronta = folha::compor(&px, &blocos, &f).ok();
            let avisa = p.avisador();
            std::thread::spawn(move || {
                // Quem copia também quer o arquivo da captura igual ao que copiou.
                let salvou = onde.filter(|c| pronta.as_ref().is_some_and(|v| guardar::trocar(v, c)));
                let _ = manda.send(if copiar { Recado::Copiar(pronta.as_ref().and_then(ParaCopiar::de)) } else { Recado::Salvou(salvou) });
                avisa.avisar();
            });
        });
    }
    fn terminar_texto(&mut self) {
        let Some(mut e) = self.escrita.take() else { return };
        e.marca.texto = e.campo.texto().trim_end().to_string();
        let igual = e.qual.is_some_and(|i| self.h.folha.marcas.get(i) == Some(&e.marca));
        if igual || e.marca.a_toa() && e.qual.is_none() {
            return;
        }
        self.h.guardar();
        let m = &mut self.h.folha.marcas;
        match e.qual.filter(|i| *i < m.len()) {
            Some(i) if e.marca.a_toa() => drop(m.remove(i)),
            Some(i) => m[i] = e.marca,
            None => m.push(e.marca),
        }
    }
    fn escrever(&mut self, q: &mut Quadro, qual: Option<usize>, marca: Marca) {
        let mut campo = Campo::novo(&marca.texto);
        campo.selecionar_tudo();
        self.escolhida = None;
        self.escrita = Some(Escrita { qual, marca, campo });
        q.focar(id("texto"));
    }
    fn escolher(&mut self, i: usize) {
        self.terminar_texto();
        (self.ferramenta, self.escolhida) = (i, None);
        guardar::lembrar("Ferramenta", i as u32);
    }
    /// Muda a cor ou a espessura daqui em diante, e também a da marca escolhida ou do texto em andamento.
    fn aplicar(&mut self) {
        let (cor, g) = (self.hex(), self.grossura);
        if let Some(e) = &mut self.escrita {
            (e.marca.cor, e.marca.grossura) = (cor, g);
        } else if let Some(i) = self.escolhida.filter(|i| *i < self.h.folha.marcas.len()) {
            self.h.guardar();
            let m = &mut self.h.folha.marcas[i];
            (m.cor, m.grossura) = (cor, g);
        }
    }
    fn apagar(&mut self) {
        if let Some(i) = self.escolhida.take().filter(|i| *i < self.h.folha.marcas.len()) {
            self.h.guardar();
            self.h.folha.marcas.remove(i);
        }
    }
    fn voltar(&mut self, refazer: bool) {
        self.terminar_texto();
        self.escolhida = None;
        self.gesto = Gesto::Nenhum;
        if refazer {
            self.h.refazer();
        } else {
            self.h.desfazer();
        }
    }

    fn tela(&mut self, q: &mut Quadro, r: Ret) {
        let c = self.h.folha.corte;
        // O corte se ajeita com uma mola: dá para ver o que saiu.
        let mut m = |n, x| q.mola(id(("corte", n)), x, LENTA);
        let c = ret(m("x", c.x), m("y", c.y), m("l", c.l).max(1.0), m("a", c.a).max(1.0));
        let dentro = r.recuar(24.0);
        let real = 1.0 / q.punho.escala();
        let cabe = (dentro.l / c.l).min(dentro.a / c.a);
        // Tamanho real quando cabe; um recorte minúsculo aparece em dobro.
        let base = if cabe >= real * 3.0 { real * 2.0 } else { cabe.min(real) };
        let zoom = q.mola(id("zoom"), self.zoom, FIRME);
        let e = base * zoom;
        let max = |total: f32, v: f32| ((total - v) / 2.0 + 24.0).max(0.0);
        let (mx, my) = if self.zoom > 1.0 { (max(c.l * e, r.l), max(c.a * e, r.a)) } else { (0.0, 0.0) };
        self.desvio = (self.desvio.0.clamp(-mx, mx), self.desvio.1.clamp(-my, my));
        let v = dentro.centro(c.l * e, c.a * e).mover(self.desvio.0, self.desvio.1);
        let v = if e == real { ret(v.x.round(), v.y.round(), v.l, v.a) } else { v };
        let (tx, ty) = (v.x - c.x * e, v.y - c.y * e);
        let na_foto = |p: (f32, f32)| ((p.0 - tx) / e, (p.1 - ty) / e);
        let medir = |t: &str, tam: f32| q.d.largura(t, &Estilo::novo(tam).negrito());

        let s = q.tocar(id("foto"), r, Papel::Area, t!("Picture"));
        let p = na_foto(q.rato().unwrap_or((v.x, v.y)));
        let atual = FERRAMENTAS[self.ferramenta].0;
        let folga = 5.0 / e;
        if s.sobre || s.segura {
            let em = matches!(atual, Mover).then(|| self.h.folha.em(p, folga, &medir)).flatten();
            q.cursor(match atual {
                Mover if em.is_some() => Cursor::Mover,
                Mover => Cursor::Seta,
                _ => Cursor::Mira,
            });
        }
        if s.apertou && self.escrita.is_some() {
            self.terminar_texto();
        } else if s.apertou {
            self.escolhida = None;
            match atual {
                Mover => {
                    self.escolhida = self.h.folha.em(p, folga, &medir);
                    self.gesto = if self.escolhida.is_some() { Gesto::Leva(false) } else { Gesto::Anda };
                }
                Marca(Forma::Texto) => {
                    let ja = self.h.folha.em(p, folga, &medir).filter(|i| self.h.folha.marcas[*i].forma == Forma::Texto);
                    let nova = Marca::nova(Forma::Texto, self.hex(), self.grossura, p);
                    let m = ja.map_or(folha::Marca { pontos: vec![(p.0, p.1 - nova.letra() * 0.7)], ..nova }, |i| self.h.folha.marcas[i].clone());
                    self.escrever(q, ja, m);
                }
                Marca(f) => {
                    self.h.guardar();
                    self.h.folha.marcas.push(Marca::nova(f, self.hex(), self.grossura, p));
                    self.gesto = Gesto::Marca;
                }
                Cortar => self.gesto = Gesto::Corte(p),
            }
            if let (true, Some(i)) = (s.duplo, self.escolhida) {
                if self.h.folha.marcas[i].forma == Forma::Texto {
                    self.gesto = Gesto::Nenhum;
                    let m = self.h.folha.marcas[i].clone();
                    self.escrever(q, Some(i), m);
                }
            }
        }
        if s.segura && q.rato().is_some() {
            let (dx, dy) = (p.0 - self.ultimo.0, p.1 - self.ultimo.1);
            match self.gesto {
                Gesto::Marca => {
                    if let Some(m) = self.h.folha.marcas.last_mut() {
                        if m.forma == Forma::Numero {
                            m.pontos[0] = p;
                        } else {
                            m.ate(p, q.mods().shift);
                        }
                    }
                }
                Gesto::Leva(andou) if s.arrasta.is_some() => {
                    if !andou {
                        self.h.guardar();
                        self.gesto = Gesto::Leva(true);
                    }
                    if let Some(m) = self.escolhida.and_then(|i| self.h.folha.marcas.get_mut(i)) {
                        m.mover(dx, dy);
                    }
                }
                Gesto::Anda if !s.apertou => {
                    self.desvio.0 += dx * e;
                    self.desvio.1 += dy * e;
                }
                _ => {}
            }
        }
        let corte = match self.gesto {
            Gesto::Corte(a) => {
                let (x, y) = (a.0.min(p.0), a.1.min(p.1));
                ret(x, y, (a.0 - p.0).abs(), (a.1 - p.1).abs()).cruza(&self.h.folha.corte)
            }
            _ => None,
        };
        // Ao andar com a foto, o ponto sob o ponteiro não muda; nos outros gestos, muda. Antes de a marca sair do lugar,
        // o que vale é onde o botão foi apertado: senão os primeiros pixels do arraste se perdem e ela fica atrás do ponteiro.
        if !matches!(self.gesto, Gesto::Anda | Gesto::Leva(false)) || s.apertou {
            self.ultimo = p;
        }
        if s.soltou {
            match std::mem::replace(&mut self.gesto, Gesto::Nenhum) {
                Gesto::Marca if self.h.folha.marcas.last().is_some_and(Marca::a_toa) => self.h.desistir(),
                Gesto::Corte(_) => {
                    if let Some(r) = corte.and_then(|r| self.h.folha.pode_cortar(r)) {
                        self.h.guardar();
                        self.h.folha.corte = r;
                        (self.zoom, self.desvio) = (1.0, (0.0, 0.0));
                    }
                }
                _ => {}
            }
        }
        if let Some(g) = q.roda(r) {
            let novo = (self.zoom * 1.2f32.powf(g)).clamp(1.0, 24.0);
            let novo = if novo < 1.02 { 1.0 } else { novo };
            // O ponto sob o ponteiro fica no lugar.
            if let Some(rato) = q.rato() {
                let k = novo / self.zoom;
                let meio = dentro.meio();
                self.desvio.0 = (rato.0 - meio.0) * (1.0 - k) + self.desvio.0 * k;
                self.desvio.1 = (rato.1 - meio.1) * (1.0 - k) + self.desvio.1 * k;
            }
            self.zoom = novo;
        }

        // Desenho.
        q.recortar(r);
        q.recortar(v);
        let tudo = ret(tx, ty, self.px.l as f32 * e, self.px.a as f32 * e);
        match &self.imagem {
            Some(i) => {
                q.d.imagem(i, tudo, Ajuste::Esticar, 0.0, 1.0);
            }
            None => self.imagem = self.px.para_tela().ok(),
        }
        if let (None, Some(b)) = (&self.borrada, &self.blocos) {
            self.borrada = b.para_tela().ok();
        }
        let mut marcas = std::borrow::Cow::Borrowed(&self.h.folha.marcas);
        if let Some(w) = &self.escrita {
            let m = Marca { texto: w.campo.texto().into(), ..w.marca.clone() };
            match w.qual {
                Some(i) => marcas.to_mut()[i] = m,
                None => marcas.to_mut().push(m),
            }
        }
        q.d.transformar((0.0, 0.0), e, 0.0, (tx, ty));
        folha::desenhar(q.d, &marcas, ret(0.0, 0.0, self.px.l as f32, self.px.a as f32), self.borrada.as_ref());
        q.d.fim_transformar();
        q.soltar();
        let na_tela = |r: Ret| ret(tx + r.x * e, ty + r.y * e, r.l * e, r.a * e);
        if let Some(m) = self.escolhida.and_then(|i| self.h.folha.marcas.get(i)) {
            let l = na_tela(m.limites(&medir)).recuar_xy(-6.0, -6.0);
            q.d.contorno(l, q.t.raio(6.0), q.t.destaque, 2.0);
        }
        if let Some(c) = corte {
            let c = na_tela(c);
            let escuro = Cor::hex(0x000000).fixa().alfa(0.55);
            for f in [ret(v.x, v.y, v.l, c.y - v.y), ret(v.x, c.base(), v.l, v.base() - c.base()), ret(v.x, c.y, c.x - v.x, c.a), ret(c.direita(), c.y, v.direita() - c.direita(), c.a)] {
                q.d.ret(f, escuro);
            }
            q.d.contorno(c.recuar(-2.0), 0.0, q.t.destaque, 2.0);
        }
        q.soltar();

        if let Some(w) = &mut self.escrita {
            let l = na_tela(ret(w.marca.pontos[0].0, w.marca.pontos[0].1, 1.0, w.marca.letra() * 1.4));
            let f = ret(l.x - 12.0, l.base() + 8.0, 300.0, 40.0).prender(&r.recuar(8.0));
            q.d.caixa(f.recuar(-4.0), q.t.raio(12.0), q.t.solido);
            q.d.contorno(f.recuar(-4.0), q.t.raio(12.0), q.t.borda, 1.0);
            let resp = q.campo(id("texto"), f, &mut w.campo, &OpcoesCampo { dica: t!("Write the text"), ..Default::default() });
            if resp.enter {
                self.terminar_texto();
            } else if resp.esc {
                self.escrita = None;
            }
        }
    }

    /// Ferramentas, cores e espessuras, em uma régua só.
    fn regua(&mut self, q: &mut Quadro, faixa: Ret) {
        let t = q.t;
        const B: f32 = 40.0;
        const C: f32 = 32.0;
        let l = 16.0 + B * FERRAMENTAS.len() as f32 + 17.0 + C * CORES.len() as f32 + 17.0 + 36.0 * 3.0;
        let r = faixa.centro(l, 56.0);
        q.tocar(id("regua"), r, Papel::Area, "");
        q.d.caixa(r, t.raio(14.0), t.solido);
        q.d.contorno(r, t.raio(14.0), t.borda, 1.0);
        let mut d = r.recuar(8.0);
        let x = q.mola(id("marca"), self.ferramenta as f32, SALTO);
        q.d.caixa(ret(d.x + B * x, d.y, B, B), t.raio(9.0), t.destaque);
        for (i, (_, icone, nome, letra)) in FERRAMENTAS.into_iter().enumerate() {
            let b = d.esq(B);
            let s = q.tocar(id(("ferramenta", i)), b, Papel::Aba, t!(nome));
            q.estado(s.id, Estado::Escolhido(i == self.ferramenta));
            let g = q.liga(id((s.id, "g")), s.sobre && i != self.ferramenta, FIRME);
            q.d.caixa(b, t.raio(9.0), t.sobre.alfa(t.sobre.a * g));
            let perto = (1.0 - (x - i as f32).abs()).clamp(0.0, 1.0);
            let z = q.mola(id((s.id, "e")), if s.segura { 0.86 } else { 1.0 }, SALTO);
            q.d.icone(icone, b, 20.0 * z, t.texto.misturar(t.no_destaque, perto));
            q.marca_foco(&s, t.raio(9.0));
            q.dica(&s, &format!("{} ({letra})", t!(nome)));
            if s.clicou {
                self.escolher(i);
            }
        }
        let risco = |q: &Quadro, d: &mut Ret| {
            let m = d.esq(17.0);
            q.d.ret(ret(m.x + 8.0, m.y + 8.0, 1.0, m.a - 16.0), t.divisa);
        };
        risco(q, &mut d);
        for (i, (cor, nome)) in CORES.into_iter().enumerate() {
            let b = d.esq(C);
            let s = q.tocar(id(("cor", i)), b, Papel::Aba, t!(nome));
            let esta = i as u32 == self.cor;
            q.estado(s.id, Estado::Escolhido(esta));
            let raio = q.mola(id((s.id, "r")), if esta { 11.0 } else if s.sobre { 10.0 } else { 8.0 }, SALTO);
            let anel = q.liga(id((s.id, "a")), esta, FIRME);
            q.d.circulo(b.meio(), raio + 3.0, t.texto.alfa(anel));
            q.d.circulo(b.meio(), raio + 1.0, t.solido.alfa(anel));
            q.d.circulo(b.meio(), raio, cor.fixa());
            q.d.contorno(b.centro(raio * 2.0, raio * 2.0), raio, t.borda, 1.0);
            q.marca_foco(&s, 16.0);
            q.dica(&s, t!(nome));
            if s.clicou {
                self.cor = i as u32;
                guardar::lembrar("Cor", self.cor);
                self.aplicar();
            }
        }
        risco(q, &mut d);
        for (i, nome) in [t!("Thin"), t!("Medium"), t!("Thick")].into_iter().enumerate() {
            let b = d.esq(36.0);
            let s = q.tocar(id(("grossura", i)), b, Papel::Aba, nome);
            let esta = i as u8 == self.grossura;
            q.estado(s.id, Estado::Escolhido(esta));
            let g = q.liga(id((s.id, "g")), esta || s.sobre, FIRME);
            q.d.caixa(b, t.raio(9.0), if esta { t.ativo } else { t.sobre }.alfa(if esta { t.ativo.a } else { t.sobre.a } * g));
            q.d.circulo(b.meio(), [2.5, 4.5, 7.0][i], t.texto);
            q.marca_foco(&s, t.raio(9.0));
            q.dica(&s, nome);
            if s.clicou {
                self.grossura = i as u8;
                guardar::lembrar("Espessura", i as u32);
                self.aplicar();
            }
        }
    }

    fn topo(&mut self, q: &mut Quadro, mut r: Ret) {
        let t = q.t;
        q.titulo(r);
        q.botoes_janela(r.dir(120.0), t.texto);
        r.esq(8.0);
        r.dir(8.0);
        let (volta, vai) = self.h.pode();
        for (pode, icone, nome, refaz) in [(volta, ic::DESFAZER, t!("Undo"), false), (vai, ic::REFAZER, t!("Redo"), true)] {
            let b = r.esq(40.0).centro(36.0, 36.0);
            if !pode {
                q.icone_apagado(b, icone);
            } else if q.botao_icone(id(nome), b, icone, nome, false).clicou {
                self.voltar(refaz);
            }
        }
        if self.escolhida.is_some() && q.botao_icone(id("apagar"), r.esq(40.0).centro(36.0, 36.0), ic::LIXEIRA, t!("Delete"), false).clicou {
            self.apagar();
        }
        let e = Estilo::novo(14.0).forte();
        for (nome, tipo, copiar) in [(t!("Copy"), Botao::Principal, true), (t!("Save"), Botao::Comum, false)] {
            let b = r.dir(q.d.largura(nome, &e) + 36.0);
            r.dir(8.0);
            if q.botao(id(nome), b.centro(b.l, 36.0), nome, tipo) {
                self.levar(q, copiar, false);
            }
        }
        let c = self.h.folha.corte;
        let mut medida = format!("{} × {}", c.l, c.a);
        if self.zoom > 1.0 {
            medida += &format!("   {:.0}%", self.zoom * 100.0);
        }
        q.d.texto(r.recuar_xy(8.0, 0.0), &medida, &Estilo::novo(13.0), t.fraco);
    }
    fn teclas(&mut self, q: &mut Quadro) {
        for (i, f) in FERRAMENTAS.into_iter().enumerate() {
            if q.tecla(Tecla::de(f.3), Mods::NADA) {
                self.escolher(i);
            }
        }
        // No meio de um gesto, desfazer tiraria a marca que ainda está sendo feita.
        if self.gesto == Gesto::Nenhum {
            if q.tecla(Tecla::de('Z'), Mods::CTRL) {
                self.voltar(false);
            }
            if q.tecla(Tecla::de('Y'), Mods::CTRL) || q.tecla(Tecla::de('Z'), Mods::CTRL_SHIFT) {
                self.voltar(true);
            }
            if q.tecla(Tecla::DELETE, Mods::NADA) || q.tecla(Tecla::APAGA, Mods::NADA) {
                self.apagar();
            }
            for (t, dx, dy) in [(Tecla::ESQ, -1.0, 0.0), (Tecla::DIR, 1.0, 0.0), (Tecla::CIMA, 0.0, -1.0), (Tecla::BAIXO, 0.0, 1.0)] {
                for (m, n) in [(Mods::NADA, 1.0), (Mods::SHIFT, 10.0)] {
                    if self.escolhida.is_some_and(|i| i < self.h.folha.marcas.len()) && q.tecla(t, m) {
                        self.h.guardar();
                        self.h.folha.marcas[self.escolhida.unwrap_or(0)].mover(dx * n, dy * n);
                    }
                }
            }
            if q.tecla(Tecla::ESC, Mods::NADA) {
                self.escolhida = None;
            }
        }
        if q.tecla(Tecla::de('C'), Mods::CTRL) && self.escrita.is_none() {
            self.levar(q, true, false);
        }
        if q.tecla(Tecla::de('S'), Mods::CTRL) {
            self.levar(q, false, false);
        }
        if q.tecla(Tecla::de('S'), Mods::CTRL_SHIFT) {
            self.levar(q, false, true);
        }
        if q.tecla(Tecla::de('0'), Mods::CTRL) {
            (self.zoom, self.desvio) = (1.0, (0.0, 0.0));
        }
    }
}

impl App for Editor {
    fn quadro(&mut self, q: &mut Quadro) {
        self.receber(q);
        if !std::mem::replace(&mut self.pediu_blocos, true) {
            let (px, m, avisa) = (self.px.clone(), self.canal.0.clone(), q.punho.avisador());
            std::thread::spawn(move || {
                // Blocos maiores que uma letra comum: menores deixariam adivinhar o texto.
                let _ = m.send(Recado::Blocos(px.em_blocos((px.l.min(px.a) / 40).clamp(18, 48))));
                avisa.avisar();
            });
        }
        let mut r = q.area;
        let topo = r.topo(52.0);
        let baixo = r.baixo(80.0);
        self.tela(q, r);
        self.topo(q, topo);
        self.regua(q, baixo);
        self.teclas(q);
        if self.aviso.is_some_and(|a| q.agora >= a.1) {
            self.aviso = None;
        }
        if let Some(a) = self.aviso {
            q.acordar_em(a.1 - q.agora);
        }
        q.aviso(id("aviso"), self.aviso.map(|a| (a.0, None)));
        if self.perguntar {
            match q.dialogo(id("sair"), t!("Save the changes?"), t!("Without saving, the marks you made are lost."), &[(t!("Save"), Botao::Principal), (t!("Don't save"), Botao::Comum), (t!("Cancel"), Botao::Leve)]) {
                Some(0) => {
                    (self.perguntar, self.sair) = (false, true);
                    self.levar(q, false, false);
                }
                Some(1) => {
                    self.perguntar = false;
                    self.h.esquecer();
                    q.punho.fechar();
                }
                Some(_) => self.perguntar = false,
                None => {}
            }
        }
    }
    fn fechar(&mut self, p: Punho) -> bool {
        self.terminar_texto();
        if self.ocupado {
            // Ainda gravando: fecha sozinho quando acabar.
            self.sair = true;
            return false;
        }
        if self.h.mudou() {
            self.perguntar = true;
            p.redesenhar();
            return false;
        }
        true
    }
    fn dispositivo_novo(&mut self) {
        (self.imagem, self.borrada) = (None, None);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use winshell::{
        transferencia::ensaio::{self, Copiado},
        ui::roteiro::Palco,
    };

    struct Cena {
        e: Editor,
        p: Palco,
    }
    impl Cena {
        /// Uma foto de 720 × 450 na janela de 1120 × 760: aparece em tamanho real, com o canto em (200, 141).
        fn nova() -> Cena {
            let p = Palco::novo(OPCOES);
            let foto = crate::tela::amostra().unwrap().recorte(ret(120.0, 90.0, 720.0, 450.0));
            let mut e = Editor::novo(foto, None);
            // O que a última vez deixou guardado não decide o teste.
            (e.ferramenta, e.cor, e.grossura) = (0, 0, 1);
            let mut c = Cena { e, p };
            c.mandar("assenta");
            // Os blocos do borrão são preparados em outra linha de execução: os testes começam com eles prontos.
            for _ in 0..500 {
                if c.e.blocos.is_some() {
                    break;
                }
                c.mandar("espera 10");
            }
            assert!(c.e.blocos.is_some(), "os blocos não ficaram prontos");
            c
        }
        #[track_caller]
        fn mandar(&mut self, r: &str) {
            self.p.mandar(&mut self.e, r);
        }
        fn pedidos(&self, nome: &str) -> usize {
            self.p.pedidos.iter().filter(|p| **p == nome).count()
        }
        fn marcas(&self) -> &[folha::Marca] {
            &self.e.h.folha.marcas
        }
        /// Um retângulo de (100, 59) a (300, 209) na foto.
        fn retangulo(&mut self) {
            self.mandar("tecla r; arrasta 300 200 500 350; assenta");
        }
    }
    fn janela() -> Punho {
        Punho { h: Default::default() }
    }

    #[test]
    fn a_janela_abre_inteira_tambem_na_menor_medida() {
        let mut c = Cena::nova();
        for (l, a) in [(1120, 760), (900, 460)] {
            c.mandar(&format!("tamanho {l} {a}; assenta"));
            assert!(c.p.defeitos().is_empty(), "{l}: {:#?}", c.p.defeitos());
            assert!(c.p.cortados().is_empty(), "{l}: {:?}", c.p.cortados());
            for nome in [t!("Copy"), t!("Save"), t!("Crop"), t!("Thick"), t!("Red")] {
                let (r, _) = c.p.peca(nome).unwrap_or_else(|| panic!("{l}: sem \"{nome}\""));
                assert!(r.x >= 0.0 && r.direita() <= l as f32 && r.base() <= a as f32, "{l}: {nome}: {r:?}");
            }
        }
    }
    #[test]
    fn desenha_desfaz_e_refaz() {
        let mut c = Cena::nova();
        c.retangulo();
        assert_eq!(c.marcas().len(), 1);
        assert_eq!((c.marcas()[0].forma, &c.marcas()[0].pontos), (Forma::Retangulo, &vec![(100.0, 59.0), (300.0, 209.0)]));
        c.mandar("tecla ctrl+z");
        assert!(c.marcas().is_empty());
        c.mandar("tecla ctrl+y");
        assert_eq!(c.marcas().len(), 1);
        c.mandar("tecla ctrl+z; tecla ctrl+shift+z");
        assert_eq!(c.marcas().len(), 1);
        // Um clique sem arrastar não deixa marca nem passo para desfazer.
        c.mandar("clique 600 400");
        assert_eq!(c.marcas().len(), 1);
        c.mandar(&format!("clique_em {}; assenta", t!("Undo")));
        assert!(c.marcas().is_empty());
        c.mandar(&format!("clique_em {}", t!("Redo")));
        assert_eq!(c.marcas().len(), 1);
    }
    #[test]
    fn leva_a_marca_ate_onde_o_ponteiro_foi() {
        let mut c = Cena::nova();
        c.retangulo();
        // Pelo canto, 40 para a direita e 30 para baixo.
        c.mandar("tecla v; arrasta 300 200 340 230; assenta");
        assert_eq!(c.marcas()[0].pontos, [(140.0, 89.0), (340.0, 239.0)]);
        c.mandar("tecla dir; tecla shift+baixo");
        assert_eq!(c.marcas()[0].pontos, [(141.0, 99.0), (341.0, 249.0)]);
        c.mandar("tecla delete");
        assert!(c.marcas().is_empty());
        c.mandar("tecla ctrl+z");
        assert_eq!(c.marcas().len(), 1);
    }
    #[test]
    fn escreve_um_texto_sem_os_atalhos_das_letras() {
        let mut c = Cena::nova();
        c.mandar("tecla t; clique 400 300");
        assert!(c.e.escrita.is_some());
        // As letras dos atalhos são texto enquanto se escreve.
        c.mandar("tecla r; tecla v; texto abc; tecla enter");
        assert_eq!(FERRAMENTAS[c.e.ferramenta].0, Marca(Forma::Texto));
        assert_eq!((c.marcas().len(), c.marcas()[0].texto.as_str()), (1, "abc"));
        c.mandar("clique 600 450; texto xy; tecla esc");
        assert_eq!(c.marcas().len(), 1, "Esc desiste do texto novo");
        // Dois cliques no texto o abrem de novo; apagar tudo o remove.
        let (r, _) = c.p.peca(t!("Picture")).unwrap();
        assert!(r.a > 400.0);
        c.mandar("tecla v; duplo 410 292; tecla ctrl+a; tecla apaga; tecla enter");
        assert!(c.marcas().is_empty());
    }
    #[test]
    fn cor_espessura_numero_e_borrao() {
        let mut c = Cena::nova();
        c.mandar(&format!("clique_em {}; clique_em {}; tecla n; clique 300 200; clique 400 200", t!("Blue"), t!("Thick")));
        assert_eq!(c.marcas().len(), 2, "o número vale mesmo sem arrastar");
        assert!(c.marcas().iter().all(|m| m.cor == AZUL.para_hex() && m.grossura == 2));
        // Com uma marca escolhida, a cor muda nela, e desfazer volta.
        c.mandar(&format!("tecla v; clique 300 200; clique_em {}", t!("Green")));
        assert_eq!((c.marcas()[0].cor, c.marcas()[1].cor), (VERDE.para_hex(), AZUL.para_hex()));
        c.mandar("tecla ctrl+z");
        assert_eq!(c.marcas()[0].cor, AZUL.para_hex());
        c.mandar("tecla b; arrasta 500 400 700 500");
        assert_eq!((c.marcas().len(), c.marcas()[2].forma), (3, Forma::Borrao));
    }
    #[test]
    fn corta_e_aproxima() {
        let mut c = Cena::nova();
        c.mandar("tecla c; arrasta 250 200 500 400; assenta");
        assert_eq!(c.e.h.folha.corte, ret(50.0, 59.0, 250.0, 200.0));
        assert!(c.p.textos().iter().any(|t| t.starts_with("250 × 200")), "{:?}", c.p.textos());
        c.mandar("tecla ctrl+z; assenta");
        assert_eq!(c.e.h.folha.corte, ret(0.0, 0.0, 720.0, 450.0));
        c.mandar("roda 500 300 2; assenta");
        assert!(c.e.zoom > 1.0 && c.p.textos().iter().any(|t| t.contains('%')));
        c.mandar("tecla ctrl+0; assenta");
        assert_eq!((c.e.zoom, c.e.desvio), (1.0, (0.0, 0.0)));
    }
    #[test]
    fn copiar_e_salvar_dizem_o_que_deu() {
        let mut c = Cena::nova();
        c.retangulo();
        c.mandar(&format!("clique_em {}", t!("Copy")));
        assert_eq!((c.pedidos("copiar"), c.e.ocupado), (1, true));
        // Gravando: outro pedido espera o primeiro acabar.
        c.mandar("tecla ctrl+s");
        assert_eq!(c.pedidos("salvar"), 0);
        let copia = ParaCopiar::de(&c.e.px);
        c.e.canal.0.send(Recado::Copiar(copia)).unwrap();
        c.mandar("passa 100");
        assert_eq!((c.e.ocupado, ensaio::tem(), c.e.h.mudou()), (false, Copiado::Imagem, false));
        assert!(c.p.textos().contains(&t!("Copied")));
        c.mandar("tecla ctrl+shift+s");
        assert_eq!(c.pedidos("salvar"), 1);
        c.e.canal.0.send(Recado::Salvou(None)).unwrap();
        c.mandar("passa 100");
        assert!(!c.e.ocupado && c.p.textos().contains(&t!("Couldn't save")));
        c.mandar(&format!("clique_em {}", t!("Save")));
        c.e.canal.0.send(Recado::Salvou(Some("C:\\x.png".into()))).unwrap();
        c.mandar("passa 100");
        assert_eq!((c.e.arquivo.clone(), c.e.ocupado), (Some(PathBuf::from("C:\\x.png")), false));
        c.mandar(&format!("clique_em {}", t!("Save")));
        c.e.canal.0.send(Recado::Desistiu).unwrap();
        c.mandar("passa 100");
        assert!(!c.e.ocupado);
    }
    #[test]
    fn copiar_antes_dos_blocos_espera_por_eles() {
        let mut c = Cena::nova();
        // Como se ainda não tivessem chegado: quem pede para copiar espera por eles.
        c.e.blocos = None;
        c.retangulo();
        c.mandar(&format!("clique_em {}", t!("Copy")));
        assert_eq!((c.pedidos("copiar"), c.e.esperando), (0, Some((true, false))), "sem os blocos, o borrão sairia aberto");
        let blocos = c.e.px.em_blocos(20);
        c.e.canal.0.send(Recado::Blocos(blocos)).unwrap();
        c.mandar("passa 100");
        assert_eq!((c.pedidos("copiar"), c.e.esperando), (1, None));
    }
    #[test]
    fn fechar_com_marcas_pergunta() {
        let mut c = Cena::nova();
        assert!(c.e.fechar(janela()), "sem nada feito, fecha direto");
        c.retangulo();
        assert!(!c.e.fechar(janela()) && c.e.perguntar);
        c.mandar(&format!("assenta; clique_em {}; assenta", t!("Cancel")));
        assert!(!c.e.perguntar && c.marcas().len() == 1);
        assert!(!c.e.fechar(janela()));
        c.mandar(&format!("assenta; clique_em {}; assenta", t!("Don't save")));
        assert!(c.e.fechar(janela()), "desistiu de guardar");
        // Enquanto grava, fechar espera a gravação acabar.
        c.retangulo();
        c.mandar(&format!("clique_em {}", t!("Save")));
        assert!(!c.e.fechar(janela()) && c.e.sair);
    }
    #[test]
    fn o_macaco_nao_derruba_o_editor() {
        let mut c = Cena::nova();
        c.p.macaco(&mut c.e, 7, 400);
    }
}
