//! O que os programas usam para desenhar. Guarda textos medidos e formas prontas entre os quadros.
//! `unsafe` aqui: chamadas COM do Direct2D e do DirectWrite; nenhum ponteiro sobrevive à chamada.
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc};
use windows::{core::*, Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*}};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use super::{base::*, gpu::{self, Gpu}, imagem::Imagem, svg::{self, Cmd}};

/// Como o texto aparece. Comece por `Estilo::novo(14.0)` e encadeie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estilo { pub tam: f32, pub peso: u16, /// 0 esquerda, 1 centro, 2 direita.
    pub lado: u8, /// 0 topo, 1 meio, 2 base.
    pub altura: u8, pub quebra: bool, pub mono: bool }
impl Estilo {
    /// Peso normal, à esquerda, centrado na altura, uma linha com reticências.
    pub const fn novo(tam: f32) -> Estilo { Estilo { tam, peso: 400, lado: 0, altura: 1, quebra: false, mono: false } }
    pub const fn meio(self) -> Self { Estilo { peso: 500, ..self } }
    pub const fn forte(self) -> Self { Estilo { peso: 600, ..self } }
    pub const fn negrito(self) -> Self { Estilo { peso: 700, ..self } }
    pub const fn centro(self) -> Self { Estilo { lado: 1, ..self } }
    pub const fn direita(self) -> Self { Estilo { lado: 2, ..self } }
    pub const fn no_topo(self) -> Self { Estilo { altura: 0, ..self } }
    pub const fn na_base(self) -> Self { Estilo { altura: 2, ..self } }
    /// Quebra em várias linhas, a partir do topo.
    pub const fn linhas(self) -> Self { Estilo { quebra: true, altura: 0, ..self } }
    pub const fn mono(self) -> Self { Estilo { mono: true, ..self } }
}

/// Como a imagem ocupa o espaço.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ajuste { /// Enche o espaço e corta a sobra.
    Cobrir, /// Aparece inteira, sem cortar.
    Caber, Esticar }

/// Texto já medido e quebrado em linhas. Posições em UTF-16, como o Windows conta.
pub struct Bloco { b: IDWriteTextLayout, pub l: f32, pub a: f32, pub linhas: u32 }
#[cfg(debug_assertions)]
thread_local!(/// Nos testes de tela: tudo o que foi escrito no quadro, e se saiu cortado com reticências.
pub(super) static ESCRITOS: RefCell<Option<Vec<(String, bool)>>> = const { RefCell::new(None) });
impl Bloco {
    /// Não coube na largura: a linha termina em reticências.
    #[cfg(debug_assertions)]
    fn cortado(&self) -> bool { let (mut v, mut n) = (vec![DWRITE_LINE_METRICS::default(); self.linhas.max(1) as usize], 0); unsafe { self.b.GetLineMetrics(Some(&mut v), &mut n) }.is_ok() && v.iter().any(|l| l.isTrimmed.as_bool()) }
    /// Posição do cursor antes da letra `i`: x, y e altura da linha.
    pub fn posicao(&self, i: usize) -> (f32, f32, f32) { let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default()); unsafe { let _ = self.b.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m); } (x, y, m.height) }
    /// A letra mais próxima de um ponto.
    pub fn indice(&self, x: f32, y: f32) -> usize { let (mut depois, mut dentro, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default()); unsafe { let _ = self.b.HitTestPoint(x, y, &mut depois, &mut dentro, &mut m); } m.textPosition as usize + if depois.as_bool() { m.length as usize } else { 0 } }
}

struct Guardado<T> { v: T, visto: u32 }
type Guarda<T> = RefCell<HashMap<u64, Guardado<T>>>;

pub struct Desenho {
    pub(super) g: Rc<Gpu>, pincel: ID2D1SolidColorBrush, redondo: ID2D1StrokeStyle, formatos: RefCell<HashMap<(u32, u16, bool), IDWriteTextFormat>>,
    blocos: Guarda<Rc<Bloco>>, formas: Guarda<(ID2D1Geometry, f32)>, quadro: Cell<u32>, base: Cell<Matrix3x2>, pilha: RefCell<Vec<Matrix3x2>>,
    /// Passagem só de lógica: mede e responde, mas não desenha.
    pub(super) mudo: Cell<bool>, abertos: Cell<i32>,
}

pub(super) fn rf(r: Ret) -> D2D_RECT_F { D2D_RECT_F { left: r.x, top: r.y, right: r.direita(), bottom: r.base() } }
/// O único lugar em que uma cor vira pixel: aqui entra o tema.
fn cf(c: Cor) -> D2D1_COLOR_F { let c = c.do_tema(); D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a } }
const fn v2(x: f32, y: f32) -> Vector2 { Vector2 { x, y } }

impl Desenho {
    pub(super) fn novo(g: Rc<Gpu>) -> Result<Desenho> { unsafe {
        let pincel = g.ctx.CreateSolidColorBrush(&cf(BRANCO), None)?; let redondo = tracejado(&g, 0.0, 0.0)?;
        Ok(Desenho { g, pincel, redondo, formatos: Default::default(), blocos: Default::default(), formas: Default::default(), quadro: Cell::new(0), base: Cell::new(Matrix3x2::identity()), pilha: Default::default(), mudo: Cell::new(false), abertos: Cell::new(0) })
    } }
    pub(super) fn comecar(&self, alvo: &ID2D1Bitmap1, dpi: f32, mudo: bool) { unsafe {
        self.mudo.set(mudo); self.base.set(Matrix3x2::identity()); self.pilha.borrow_mut().clear(); self.abertos.set(0); if mudo { return; }
        let c = &self.g.ctx; c.SetTarget(alvo); c.SetDpi(dpi, dpi); c.BeginDraw(); c.SetTransform(&Matrix3x2::identity()); c.Clear(None); self.quadro.set(self.quadro.get().wrapping_add(1));
    } }
    pub(super) fn terminar(&self) -> Result<()> {
        debug_assert_eq!(self.abertos.get(), 0, "faltou fechar um recorte ou uma camada"); debug_assert!(self.pilha.borrow().is_empty(), "faltou desfazer uma transformação");
        if self.mudo.get() { return Ok(()); } let r = unsafe { let r = self.g.ctx.EndDraw(None, None); self.g.ctx.SetTarget(None::<&ID2D1Image>); r };
        let q = self.quadro.get(); if q % 240 == 0 { self.blocos.borrow_mut().retain(|_, g| q - g.visto < 240); self.formas.borrow_mut().retain(|_, g| q - g.visto < 240); } r
    }
    fn tinta(&self, c: Cor) -> &ID2D1SolidColorBrush { unsafe { self.pincel.SetColor(&cf(c)); } &self.pincel }
    /// Nada a desenhar: passagem de lógica ou cor invisível.
    fn nada(&self, c: Cor) -> bool { self.mudo.get() || c.a <= 0.001 }

    // Formas ---------------------------------------------------------------------------------------------------------
    pub fn ret(&self, r: Ret, c: Cor) { if self.nada(c) || r.vazio() { return; } unsafe { self.g.ctx.FillRectangle(&rf(r), self.tinta(c)); } }
    /// Retângulo de cantos redondos.
    pub fn caixa(&self, r: Ret, raio: f32, c: Cor) { if self.nada(c) || r.vazio() { return; } let raio = raio.min(r.l / 2.0).min(r.a / 2.0); if raio < 0.5 { return self.ret(r, c); } unsafe { self.g.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rf(r), radiusX: raio, radiusY: raio }, self.tinta(c)); } }
    /// Contorno por dentro do retângulo, sem borrar a borda.
    pub fn contorno(&self, r: Ret, raio: f32, c: Cor, esp: f32) { if self.nada(c) || r.vazio() || esp <= 0.0 { return; } let i = r.recuar(esp / 2.0); let raio = (raio - esp / 2.0).max(0.0).min(i.l / 2.0).min(i.a / 2.0); unsafe { self.g.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rf(i), radiusX: raio, radiusY: raio }, self.tinta(c), esp, None::<&ID2D1StrokeStyle>); } }
    pub fn circulo(&self, (x, y): (f32, f32), raio: f32, c: Cor) { if self.nada(c) || raio <= 0.0 { return; } unsafe { self.g.ctx.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: raio, radiusY: raio }, self.tinta(c)); } }
    /// Só a volta de uma elipse. A linha fica no meio da borda de `r`.
    pub fn elipse(&self, r: Ret, c: Cor, esp: f32) { if self.nada(c) || r.vazio() { return; } let (x, y) = r.meio(); unsafe { self.g.ctx.DrawEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: r.l / 2.0, radiusY: r.a / 2.0 }, self.tinta(c), esp, &self.redondo); } }
    pub fn linha(&self, a: (f32, f32), b: (f32, f32), c: Cor, esp: f32) { if self.nada(c) { return; } unsafe { self.g.ctx.DrawLine(v2(a.0, a.1), v2(b.0, b.1), self.tinta(c), esp, &self.redondo); } }
    /// Arco em volta de um centro. `de` e `ate` em voltas: 0 é o topo, 0.25 a direita.
    pub fn arco(&self, (x, y): (f32, f32), raio: f32, de: f32, ate: f32, c: Cor, esp: f32) {
        if self.nada(c) || raio <= 0.0 || ate <= de { return; } if ate - de >= 0.9999 { unsafe { self.g.ctx.DrawEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: raio, radiusY: raio }, self.tinta(c), esp, None::<&ID2D1StrokeStyle>); } return; }
        let p = |t: f32| { let a = (t - 0.25) * std::f32::consts::TAU; (x + raio * a.cos(), y + raio * a.sin()) }; let (i, f) = (p(de), p(ate));
        self.tracar(&[Cmd::Mover(i.0, i.1), Cmd::Arco { rx: raio, ry: raio, giro: 0.0, grande: ate - de > 0.5, horario: true, x: f.0, y: f.1 }], c, esp);
    }
    /// Polígono cheio.
    pub fn poligono(&self, p: &[(f32, f32)], c: Cor) { if self.nada(c) || p.len() < 3 { return; } let mut v: Vec<Cmd> = p.iter().map(|p| Cmd::Linha(p.0, p.1)).collect(); v[0] = Cmd::Mover(p[0].0, p[0].1); v.push(Cmd::Fechar); if let Ok(g) = geometria(&self.g, &v) { unsafe { self.g.ctx.FillGeometry(&g, self.tinta(c), None::<&ID2D1Brush>); } } }
    /// Linha que passa por vários pontos.
    pub fn pontos(&self, p: &[(f32, f32)], c: Cor, esp: f32) { if self.nada(c) || p.len() < 2 { return; } let mut v: Vec<Cmd> = p.iter().map(|p| Cmd::Linha(p.0, p.1)).collect(); v[0] = Cmd::Mover(p[0].0, p[0].1); self.tracar(&v, c, esp); }
    /// Gráfico: área cheia com a linha por cima; o mais novo encosta na direita. Valores de 0 a 1, `cabem` no máximo.
    pub fn grafico(&self, r: Ret, v: &[f32], cabem: usize, area: Cor, linha: Cor) {
        if v.len() < 2 || cabem < 2 { return; } let passo = r.l / (cabem - 1) as f32;
        let mut p: Vec<(f32, f32)> = v.iter().rev().take(cabem).enumerate().map(|(k, v)| (r.direita() - k as f32 * passo, r.base() - 1.0 - v.clamp(0.0, 1.0) * (r.a - 4.0))).collect();
        let fim = p.last().map_or(r.x, |x| x.0); let topo = p.clone(); p.push((fim, r.base())); p.push((r.direita(), r.base())); self.poligono(&p, area); self.pontos(&topo, linha, 2.0);
    }
    /// Traça um caminho que muda a cada quadro. Para ícones fixos use `icone`, que fica guardado.
    pub fn tracar(&self, v: &[Cmd], c: Cor, esp: f32) { if self.nada(c) { return; } if let Ok(g) = geometria(&self.g, v) { unsafe { self.g.ctx.DrawGeometry(&g, self.tinta(c), esp, &self.redondo); } } }

    fn forma_guardada(&self, d: &str) -> Option<(ID2D1Geometry, f32)> {
        let k = id(d); let q = self.quadro.get(); if let Some(g) = self.formas.borrow_mut().get_mut(&k) { g.visto = q; return Some(g.v.clone()); }
        let g = geometria(&self.g, &svg::ler(d)?).ok()?; let c = unsafe { g.ComputeLength(None, 0.1).unwrap_or(0.0) }; self.formas.borrow_mut().insert(k, Guardado { v: (g.clone(), c), visto: q }); Some((g, c))
    }
    /// Ícone de traço, desenhado em uma caixa de 24 × 24 e encaixado no meio de `r`. `tam` é o lado final.
    pub fn icone(&self, d: &str, r: Ret, tam: f32, c: Cor) { self.icone_em(d, r, tam, c, 2.2, 1.0); }
    /// O mesmo, escolhendo a espessura e quanto do traço já apareceu (0 a 1): serve para o ícone se desenhar sozinho.
    pub fn icone_em(&self, d: &str, r: Ret, tam: f32, c: Cor, esp: f32, traco: f32) {
        if self.nada(c) || traco <= 0.0 { return; } let Some((g, comp)) = self.forma_guardada(d) else { return }; let (mx, my) = r.meio(); self.empurrar(Matrix3x2::scale(tam / 24.0, tam / 24.0) * Matrix3x2::translation(mx - tam / 2.0, my - tam / 2.0));
        let parcial = (traco < 0.999).then(|| tracejado(&self.g, comp / esp, comp * (1.0 - traco) / esp).ok()).flatten(); unsafe { self.g.ctx.DrawGeometry(&g, self.tinta(c), esp, parcial.as_ref().unwrap_or(&self.redondo)); } self.puxar();
    }
    /// Forma cheia. `caixa` é o tamanho em que o caminho foi escrito; a forma é encaixada em `r` sem deformar.
    pub fn forma(&self, d: &str, caixa: (f32, f32), r: Ret, c: Cor) { if self.nada(c) { return; } let Some((g, _)) = self.forma_guardada(d) else { return }; let e = (r.l / caixa.0).min(r.a / caixa.1); let (mx, my) = r.meio(); self.empurrar(Matrix3x2::scale(e, e) * Matrix3x2::translation(mx - caixa.0 * e / 2.0, my - caixa.1 * e / 2.0)); unsafe { self.g.ctx.FillGeometry(&g, self.tinta(c), None::<&ID2D1Brush>); } self.puxar(); }

    // Texto ----------------------------------------------------------------------------------------------------------
    fn formato(&self, e: &Estilo) -> Result<IDWriteTextFormat> { unsafe {
        let k = (e.tam.to_bits(), e.peso, e.mono); if let Some(f) = self.formatos.borrow().get(&k) { return Ok(f.clone()); }
        let familia = if e.mono { w!("Cascadia Mono") } else if e.tam >= 20.0 { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
        let f = self.g.dwrite.CreateTextFormat(familia, None::<&IDWriteFontCollection>, DWRITE_FONT_WEIGHT(e.peso as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, e.tam, w!("pt-BR"))?; self.formatos.borrow_mut().insert(k, f.clone()); Ok(f)
    } }
    /// Mede e guarda um texto. Use quando precisar de posições; para só escrever, use `texto`.
    pub fn bloco(&self, t: &str, e: &Estilo, l: f32, a: f32) -> Option<Rc<Bloco>> {
        let k = id((t, e.tam.to_bits(), e.peso, e.lado, e.altura, e.quebra, e.mono, l.to_bits(), a.to_bits())); let q = self.quadro.get(); if let Some(g) = self.blocos.borrow_mut().get_mut(&k) { g.visto = q; return Some(g.v.clone()); }
        // Um nome de arquivo pode trazer quebra de linha ou caracteres invisíveis; em uma linha só, viram espaço.
        let u: Vec<u16> = if e.quebra { t.encode_utf16().collect() } else { t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().encode_utf16().collect() };
        let b = unsafe {
            let f = self.formato(e).ok()?; let b = self.g.dwrite.CreateTextLayout(&u, &f, l.max(0.0), a.max(0.0)).ok()?;
            let _ = b.SetTextAlignment([DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING][e.lado.min(2) as usize]); let _ = b.SetParagraphAlignment([DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_FAR][e.altura.min(2) as usize]);
            let _ = b.SetWordWrapping(if e.quebra { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            if let Ok(s) = self.g.dwrite.CreateEllipsisTrimmingSign(&f) { let _ = b.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &s); }
            let mut m = DWRITE_TEXT_METRICS::default(); b.GetMetrics(&mut m).ok()?; Rc::new(Bloco { b, l: m.widthIncludingTrailingWhitespace, a: m.height, linhas: m.lineCount })
        };
        self.blocos.borrow_mut().insert(k, Guardado { v: b.clone(), visto: q }); Some(b)
    }
    /// Escreve dentro de `r`. O que não couber ganha reticências.
    pub fn texto(&self, r: Ret, t: &str, e: &Estilo, c: Cor) {
        if self.nada(c) || t.is_empty() || r.l <= 0.0 { return; } let Some(b) = self.bloco(t, e, r.l, r.a) else { return };
        #[cfg(debug_assertions)] ESCRITOS.with_borrow_mut(|v| if let Some(v) = v { v.push((t.to_string(), b.cortado())); });
        self.por_bloco(&b, (r.x, r.y), c);
    }
    pub fn por_bloco(&self, b: &Bloco, (x, y): (f32, f32), c: Cor) { if self.nada(c) { return; } unsafe { self.g.ctx.DrawTextLayout(v2(x, y), &b.b, self.tinta(c), D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT); } }
    /// Largura de um texto em uma linha.
    pub fn largura(&self, t: &str, e: &Estilo) -> f32 { let e = Estilo { quebra: false, lado: 0, altura: 0, ..*e }; self.bloco(t, &e, 100_000.0, 1000.0).map_or(0.0, |b| b.l.ceil()) }
    /// Altura de um texto quebrado em várias linhas na largura dada.
    pub fn altura(&self, t: &str, e: &Estilo, l: f32) -> f32 { let e = Estilo { quebra: true, lado: 0, altura: 0, ..*e }; self.bloco(t, &e, l, 100_000.0).map_or(0.0, |b| b.a.ceil()) }

    // Imagens --------------------------------------------------------------------------------------------------------
    /// Desenha uma imagem. `false` se ela era da placa de vídeo anterior e precisa ser criada de novo.
    pub fn imagem(&self, i: &Imagem, r: Ret, ajuste: Ajuste, raio: f32, alfa: f32) -> bool {
        if i.geracao != self.g.geracao { return false; } if self.mudo.get() || r.vazio() || alfa <= 0.0 || i.l <= 0.0 || i.a <= 0.0 { return true; }
        let (ex, ey) = (r.l / i.l, r.a / i.a); let (sx, sy) = match ajuste { Ajuste::Esticar => (ex, ey), Ajuste::Cobrir => (ex.max(ey), ex.max(ey)), Ajuste::Caber => (ex.min(ey), ex.min(ey)) };
        let d = r.centro(i.l * sx, i.a * sy); let alvo = if ajuste == Ajuste::Caber { d } else { r }; let raio = raio.min(alvo.l / 2.0).min(alvo.a / 2.0); let c = &self.g.ctx;
        // Reduzir muito com interpolação simples serrilha; ampliar 4 vezes ou mais mostra os pixels, como se espera ao dar zoom.
        let modo = if sx < 0.9 { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC } else if sx >= 4.0 { D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_INTERPOLATION_MODE_LINEAR };
        unsafe {
            if raio < 0.5 && (ajuste != Ajuste::Cobrir) { c.DrawBitmap(&i.b, Some(&rf(d)), alfa, modo, None, None); return true; }
            let p = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: modo };
            if let Ok(b) = c.CreateBitmapBrush(&i.b, Some(&p), Some(&D2D1_BRUSH_PROPERTIES { opacity: alfa, transform: Matrix3x2::scale(sx, sy) * Matrix3x2::translation(d.x, d.y) })) { c.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rf(alvo), radiusX: raio, radiusY: raio }, &b); }
        }
        true
    }

    /// A imagem ocupando `r`, mas só o que cai em `so`. `false` como em `imagem`.
    pub fn imagem_em(&self, i: &Imagem, r: Ret, so: Ret) -> bool { let Some(c) = r.cruza(&so) else { return true }; self.recortar(c); let ok = self.imagem(i, r, Ajuste::Esticar, 0.0, 1.0); self.soltar_recorte(); ok }

    // Recorte, transparência em grupo e transformação -----------------------------------------------------------------
    pub(super) fn recortar(&self, r: Ret) { self.abertos.set(self.abertos.get() + 1); if !self.mudo.get() { unsafe { self.g.ctx.PushAxisAlignedClip(&rf(r), D2D1_ANTIALIAS_MODE_ALIASED); } } }
    pub(super) fn soltar_recorte(&self) { self.abertos.set(self.abertos.get() - 1); if !self.mudo.get() { unsafe { self.g.ctx.PopAxisAlignedClip(); } } }
    /// Tudo até `fim_camada` fica com esta transparência, como uma peça só, e recortado em cantos redondos se `raio` > 0.
    pub fn camada(&self, r: Ret, raio: f32, alfa: f32) {
        self.abertos.set(self.abertos.get() + 1); if self.mudo.get() { return; }
        unsafe {
            let forma: Option<ID2D1Geometry> = (raio > 0.0).then(|| self.g.fabrica.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: rf(r), radiusX: raio, radiusY: raio }).ok().and_then(|g| g.cast().ok())).flatten();
            let mut p = D2D1_LAYER_PARAMETERS1 { contentBounds: rf(r), geometricMask: std::mem::ManuallyDrop::new(forma), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: alfa.clamp(0.0, 1.0), opacityBrush: std::mem::ManuallyDrop::new(None), layerOptions: D2D1_LAYER_OPTIONS1_NONE };
            self.g.ctx.PushLayer(&p, None::<&ID2D1Layer>); std::mem::ManuallyDrop::drop(&mut p.geometricMask);
        }
    }
    pub fn fim_camada(&self) { self.abertos.set(self.abertos.get() - 1); if !self.mudo.get() { unsafe { self.g.ctx.PopLayer(); } } }
    /// Escala, giro (em voltas) e deslocamento em torno de `centro`, até `fim_transformar`. Vale só para o desenho: o mouse continua usando o retângulo original.
    pub fn transformar(&self, (cx, cy): (f32, f32), escala: f32, giro: f32, (dx, dy): (f32, f32)) { let c = v2(cx, cy); self.empurrar(Matrix3x2::scale_around(escala, escala, c) * Matrix3x2::rotation_around(giro * 360.0, c) * Matrix3x2::translation(dx, dy)); }
    pub fn fim_transformar(&self) { self.puxar(); }
    fn empurrar(&self, m: Matrix3x2) { let a = self.base.get(); self.pilha.borrow_mut().push(a); self.base.set(m * a); if !self.mudo.get() { unsafe { self.g.ctx.SetTransform(&self.base.get()); } } }
    fn puxar(&self) { if let Some(m) = self.pilha.borrow_mut().pop() { self.base.set(m); if !self.mudo.get() { unsafe { self.g.ctx.SetTransform(&m); } } } }
}

/// Traço de pontas redondas. Com `cheio` > 0, desenha só uma parte do caminho.
fn tracejado(g: &Gpu, cheio: f32, desloca: f32) -> Result<ID2D1StrokeStyle> { unsafe {
    let p = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 4.0, dashStyle: if cheio > 0.0 { D2D1_DASH_STYLE_CUSTOM } else { D2D1_DASH_STYLE_SOLID }, dashOffset: desloca };
    let f: ID2D1Factory = g.fabrica.cast()?; f.CreateStrokeStyle(&p, (cheio > 0.0).then_some(&[cheio, cheio]))
} }
fn geometria(g: &Gpu, v: &[Cmd]) -> Result<ID2D1Geometry> { unsafe {
    let f: ID2D1Factory = g.fabrica.cast()?; let p = f.CreatePathGeometry()?; let s = p.Open()?; s.SetFillMode(D2D1_FILL_MODE_ALTERNATE); let (mut aberta, mut ini) = (false, (0.0, 0.0));
    for c in v {
        if !matches!(c, Cmd::Mover(..) | Cmd::Fechar) && !aberta { s.BeginFigure(v2(ini.0, ini.1), D2D1_FIGURE_BEGIN_FILLED); aberta = true; }
        match *c {
            Cmd::Mover(x, y) => { if aberta { s.EndFigure(D2D1_FIGURE_END_OPEN); } s.BeginFigure(v2(x, y), D2D1_FIGURE_BEGIN_FILLED); aberta = true; ini = (x, y); }
            Cmd::Linha(x, y) => s.AddLine(v2(x, y)),
            Cmd::Cubica(p) => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(p[0], p[1]), point2: v2(p[2], p[3]), point3: v2(p[4], p[5]) }),
            Cmd::Quadrada(p) => s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v2(p[0], p[1]), point2: v2(p[2], p[3]) }),
            Cmd::Arco { rx, ry, giro, grande, horario, x, y } => s.AddArc(&D2D1_ARC_SEGMENT { point: v2(x, y), size: D2D_SIZE_F { width: rx, height: ry }, rotationAngle: giro, sweepDirection: if horario { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE }, arcSize: if grande { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } }),
            Cmd::Fechar => { if aberta { s.EndFigure(D2D1_FIGURE_END_CLOSED); aberta = false; } }
        }
    }
    if aberta { s.EndFigure(D2D1_FIGURE_END_OPEN); } s.Close()?; p.cast()
} }
/// Área de pixels em que se pode desenhar, criada para fotos e testes.
pub(super) fn alvo_de_memoria(l: u32, a: u32, dpi: f32, ler: bool) -> Result<ID2D1Bitmap1> { let g = gpu::atual()?; unsafe { g.ctx.CreateBitmap(D2D_SIZE_U { width: l, height: a }, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: gpu::FORMATO, dpiX: dpi, dpiY: dpi, bitmapOptions: if ler { D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW } else { D2D1_BITMAP_OPTIONS_TARGET }, colorContext: std::mem::ManuallyDrop::new(None) }) } }
