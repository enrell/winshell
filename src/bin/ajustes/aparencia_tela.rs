//! Página Aparência: a mini área de trabalho muda ao vivo, e o próprio desenho se manipula.
//! `unsafe` aqui: só a janela de escolher arquivo do Windows.
use crate::{pecas::*, visual::Pedido, *};
use windows::{
    core::*,
    Win32::{
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    },
};
use winshell::{
    idioma::{self, Idioma},
    ui::*,
};

/// A janelinha de cor própria.
#[derive(Default)]
pub struct Escolha {
    pub aberta: bool,
    hexa: Campo,
    em: Ret,
}
const TONS: [f32; 12] = [0.0, 20.0, 38.0, 50.0, 78.0, 140.0, 165.0, 190.0, 215.0, 250.0, 285.0, 330.0];
/// (saturação, brilho): todas se leem sobre o fundo escuro.
const FORCAS: [(f32, f32); 4] = [(0.32, 1.0), (0.55, 1.0), (0.78, 1.0), (0.70, 0.90)];
fn tom(h: f32, s: f32, v: f32) -> Cor {
    let f = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Cor { r: f(5.0), g: f(3.0), b: f(1.0), a: 1.0 }
}
/// Aceita "#a97bff", "a97bff" e "#a7f".
fn ler_hexa(t: &str) -> Option<Cor> {
    let t = t.trim().trim_start_matches('#');
    if !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let t = match t.len() {
        6 => t.to_string(),
        3 => t.chars().flat_map(|c| [c, c]).collect(),
        _ => return None,
    };
    u32::from_str_radix(&t, 16).ok().map(Cor::hex)
}
/// Só o do papel de parede se traduz: os outros são nomes próprios.
fn nome_do_tema(t: &temas::Paleta) -> &'static str {
    if t.nome == marca!("Wallpaper") { t!("Wallpaper") } else { t.nome }
}
fn nome_da_cor(c: Cor) -> String {
    PALETA.iter().find(|(_, p)| p.para_hex() == c.para_hex()).map_or_else(|| t!("custom color").into(), |(n, _)| t!(*n).to_lowercase())
}

/// O canto mais redondo, em pixels.
const CANTOS: f32 = 24.0;
/// O canto para onde vai a faixa, em pixels inteiros. Arrastando, só o ponto sob o mouse conta; a roda anda menos de um pixel por vez, e
/// por isso vale um inteiro.
fn passo_dos_cantos(atual: f32, pedido: f32, girou: bool) -> f32 {
    let cru = pedido * CANTOS;
    let v = if girou && cru.round() == atual && cru != atual { atual + (cru - atual).signum() } else { cru.round() };
    v.clamp(0.0, CANTOS)
}

impl Ajustes {
    /// O registro não é lido a cada quadro: ao abrir a página, ao voltar para a janela e ao trocar aqui.
    pub fn ler_idioma(&mut self) {
        self.idiomas = (Idioma::do_windows(), idioma::escolhido());
    }
    pub fn resumo_aparencia(&self) -> String {
        if self.ap.tema > 0 {
            return nome_do_tema(&temas::paleta(self.ap.tema)).into();
        }
        format!("{} · {}", if self.ap.vidro { t!("Glass") } else { t!("Flat") }, nome_da_cor(self.ap.destaque))
    }
    pub fn mudar(&mut self, f: impl FnOnce(&mut Aparencia)) {
        let mut a = self.ap;
        f(&mut a);
        if a != self.ap {
            self.ap = a;
            self.pedir(Acao::Aparencia(a));
        }
    }

    pub fn palco_aparencia(&mut self, q: &mut Quadro, r: Ret) {
        let e = r.a / 318.0;
        let papel = self.d.visual.as_ref().map(|v| v.papel.clone()).unwrap_or_default();
        let prop = self
            .d
            .telas
            .as_ref()
            .and_then(|t| t.iter().find(|m| m.principal))
            .map_or(16.0 / 9.0, |m| m.atual.l as f32 / m.atual.a.max(1) as f32)
            .clamp(0.6, 2.4);
        let (at, ap) = (258.0 * e, self.ap);
        let (meio, lt) = livre(r, at * prop + 10.0);
        let fora = ret(meio - lt / 2.0, r.y + 34.0 * e, lt, at + 10.0);
        q.d.caixa(fora, q.t.raio(12.0), TINTA);
        let tela = fora.recuar(5.0);
        let fundo_id = id("mini fundo");
        let raio = q.t.raio(7.0);
        let s = q.tocar(fundo_id, tela, Papel::Botao, t!("Choose the wallpaper"));
        q.dica(&s, t!("Choose another wallpaper"));
        if s.clicou {
            self.pedir(Acao::EscolherPapel);
        }
        q.d.camada(tela, raio, 1.0);
        let ajuste = match papel.ajuste {
            2 => Ajuste::Esticar,
            3 => Ajuste::Caber,
            _ => Ajuste::Cobrir,
        };
        q.d.ret(tela, Cor::hex(papel.cor).fixa());
        let foto = self.figuras.papel(q, &papel.caminho, tela, ajuste, false, 0.0, 1.0);
        if !foto && (!papel.caminho.is_empty() || self.d.visual.is_none()) {
            paisagem(q, tela, e);
        }
        // A janela da miniatura: cantos, vidro e cor são os de verdade.
        let (lj, aj) = (270.0 * e, 158.0 * e);
        let pulo = q.mola(id(("mini pulo", ap.movimento)), 1.0, SALTO);
        let j = ret(tela.meio().0 - lj / 2.0 - 9.0 * e, tela.y + 34.0 * e, lj, aj).escalar(0.96 + 0.04 * pulo);
        let rj = ap.cantos * e.max(0.7);
        let ri = rj * 0.6;
        if ap.vidro {
            q.d.camada(j, rj, 1.0);
            if !self.figuras.papel(q, &papel.caminho, tela, ajuste, true, 0.0, 1.0) {
                q.d.ret(j, Cor::hex(papel.cor).fixa());
            }
            q.d.ret(j, Cor::hex(0x0e0e14).alfa(0.5));
            q.d.fim_camada();
        } else {
            q.d.caixa(j, rj, Cor::hex(0x131318));
        }
        q.d.contorno(j, rj, BRANCO, 1.0);
        let d = j.recuar(12.0 * e);
        let cinza = if ap.vidro { BRANCO.alfa(0.24) } else { Cor::hex(0x4a4a58) };
        q.d.caixa(ret(d.x, d.y, 90.0 * e, 12.0 * e), ri, BRANCO);
        let lb = (d.l - 16.0 * e) / 3.0;
        for i in 0..3 {
            q.d.caixa(ret(d.x + i as f32 * (lb + 8.0 * e), d.y + 26.0 * e, lb, 62.0 * e), ri, if i == 0 { ap.destaque } else { cinza });
        }
        q.d.caixa(ret(d.x, d.y + 100.0 * e, 84.0 * e, 22.0 * e), ri, ap.destaque);
        // A barra aparece e some como a de verdade.
        let some = q.liga(id("mini barra y"), ap.barra_esconde, SALTO);
        let b = ret(tela.x, tela.y - 17.0 * some * e, tela.l, 20.0 * e);
        q.d.ret(b, if ap.vidro { Cor::hex(0x0e0e14).alfa(0.6) } else { Cor::hex(0x131318) });
        for (i, c) in [ap.destaque, CORAL, AZUL, VERDE].into_iter().enumerate() {
            q.d.caixa(ret(b.x + (8.0 + 15.0 * i as f32) * e, b.y + 5.0 * e, 10.0 * e, 10.0 * e), ri.min(6.0 * e), c);
        }
        q.d.fim_camada();
        let s = q.tocar(id("mini barra"), ret(tela.x, tela.y, tela.l, 26.0 * e), Papel::Chave, t!("Auto-hide the bar"));
        q.estado(s.id, Estado::Ligado(ap.barra_esconde));
        q.marca_foco(&s, 6.0);
        q.dica(&s, if ap.barra_esconde { t!("Keep the bar always visible") } else { t!("Hide the bar") });
        if s.clicou {
            self.mudar(|a| a.barra_esconde = !a.barra_esconde);
        }
        // O canto da janela se arrasta: para dentro arredonda, para fora deixa reto.
        let p = (j.direita() - rj * 0.3, j.base() - rj * 0.3);
        let s = q.tocar(id("mini canto"), ret(p.0 - 14.0, p.1 - 14.0, 28.0, 28.0), Papel::Deslizador, t!("Round the corners"));
        q.estado(s.id, Estado::Valor(ap.cantos / 24.0));
        let g = q.liga(id("mini canto g"), s.sobre || s.segura || s.foco && self.por_teclado, SALTO);
        q.d.circulo(p, 5.0 + 4.0 * g, TINTA);
        q.d.circulo(p, 3.0 + 4.0 * g, ap.destaque);
        if s.sobre || s.segura {
            q.cursor(Cursor::Diagonal);
        }
        q.dica(&s, t!("Drag to round"));
        if s.segura {
            if let Some((x, y)) = q.rato() {
                let v = ((j.direita() - x + j.base() - y) / 2.0 / (0.3 * e.max(0.7))).clamp(0.0, 24.0).round();
                if s.arrasta.is_some() {
                    self.mudar(|a| a.cantos = v);
                }
            }
        }
        if s.foco {
            for (t, d) in [(Tecla::ESQ, -1.0), (Tecla::BAIXO, -1.0), (Tecla::DIR, 1.0), (Tecla::CIMA, 1.0)] {
                if q.tecla(t, Mods::NADA) {
                    self.mudar(|a| a.cantos = (a.cantos + d).clamp(0.0, 24.0));
                }
            }
        }
    }

    pub fn linhas_aparencia(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let ap = self.ap;
        self.escolher_tema(q, l);
        let li = l.linha(q, "vidro", t!("Glass"), t!("Blurs what's behind the windows. Colors stay the same."), 54.0);
        if l.chave(q, &li, t!("Glass"), ap.vidro) {
            self.mudar(|a| a.vidro = !a.vidro);
        }
        let li = l.linha(q, "destaque", t!("Accent color"), t!("Selection, main buttons and switches"), 316.0);
        let propria = !PALETA.iter().any(|(_, c)| c.para_hex() == ap.destaque.para_hex());
        let atual = PALETA.iter().position(|(_, c)| c.para_hex() == ap.destaque.para_hex()).unwrap_or(6);
        l.partes(q, &li, 7, atual);
        for i in 0..7usize {
            let c = ret(li.ctl.x + i as f32 * 46.0, li.ctl.meio().1 - 22.0, 40.0, 44.0);
            let (nome, cor) = PALETA.get(i).map_or((t!("Custom color"), if propria { ap.destaque } else { q.t.campo }), |p| (t!(p.0), p.1));
            let sel = i == atual;
            let s = q.tocar(id((li.id, i)), c, Papel::Aba, nome);
            q.estado(s.id, Estado::Escolhido(sel));
            let g = q.liga(id((s.id, "sel")), sel, SALTO);
            let e = q.mola(
                id((s.id, "e")),
                if s.segura {
                    0.88
                } else if s.sobre {
                    1.12
                } else {
                    1.0
                },
                SALTO,
            );
            let v = c.centro(32.0 * e, 32.0 * e);
            q.d.caixa(v, 16.0 - 6.0 * g, cor);
            if g > 0.01 {
                q.d.contorno(v.recuar(-5.0), 15.0, BRANCO.alfa(g.min(1.0)), 2.0);
            }
            if i == 6 {
                q.d.icone_em(if propria { ic::PINCEL } else { ic::MAIS }, v, 15.0, if propria { cor.tinta() } else { q.t.texto }, 2.4, 1.0);
            }
            q.marca_foco(&s, 12.0);
            q.dica(&s, nome);
            if s.clicou {
                if i < 6 {
                    self.mudar(|a| a.destaque = cor);
                } else {
                    self.cor = Escolha { aberta: true, hexa: Campo::novo(&format!("{:06X}", ap.destaque.do_tema().para_hex())), em: c };
                }
            }
        }
        let li = l.linha(q, "cantos", t!("Corners"), t!("From straight to very round"), FAIXA);
        let girou = matches!(q.evento(), Some(Evento::Roda(_)));
        if let Some(v) = l.faixa(q, &li, t!("Corners"), &format!("{} px", ap.cantos.round()), ap.cantos / CANTOS) {
            let v = passo_dos_cantos(ap.cantos, v, girou);
            self.mudar(|a| a.cantos = v);
        }
        let li = l.linha(q, "movimento", t!("Motion"), t!("Springs, shapes that change and icons that draw themselves"), 54.0);
        if l.chave(q, &li, t!("Motion"), ap.movimento) {
            self.mudar(|a| a.movimento = !a.movimento);
        }
        // Os nomes vão no próprio idioma: quem procura o seu pode não ler o atual.
        let (do_windows, atual) = (tf!("Same as Windows ({})"; self.idiomas.0.nome()), self.idiomas.1);
        let valor = atual.map_or(do_windows.clone(), |i| i.nome().into());
        let c = q.largura_seletor(&valor);
        let li = l.linha(q, "idioma", t!("Language"), t!("Of winshell only. Programs already open switch right away"), c);
        if l.seletor(q, &li, t!("Language"), &valor) {
            let mut v = vec![ItemMenu::novo(do_windows, Acao::Idioma(None)).marcado(atual.is_none())];
            v.extend(Idioma::TODOS.map(|i| ItemMenu::novo(i.nome(), Acao::Idioma(Some(i))).marcado(atual == Some(i))));
            self.menu = Some(Menu::de_botao(v, li.ctl.centro(li.ctl.l, 40.0)));
        }
        l.grupo(q, "Windows", "");
        let Some(v) = self.d.visual.clone() else {
            l.recado(q, t!("Reading the Windows theme…"));
            return;
        };
        let o = [t!("Dark"), t!("Light")];
        let c = q.largura_segmentos(&o);
        let li = l.linha(q, "tema", t!("App theme"), t!("Applies to programs that follow Windows. winshell stays dark."), c);
        if let Some(i) = l.segmentos(q, &li, &o, v.claro as usize) {
            self.pedir(Acao::Visual(Pedido::Claro(i == 1)));
        }
        let nome = std::path::Path::new(&v.papel.caminho).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let sub = if v.papel.rodizio {
            t!("Windows changes the image from time to time. Choose one for the slideshow.").into()
        } else if v.papel.varios {
            t!("Each monitor has its own. Choosing one applies to all of them.").into()
        } else if nome.is_empty() {
            t!("Just a color, no image").into()
        } else {
            nome
        };
        let c = q.largura_botao(t!("Choose image"));
        let li = l.linha(q, "papel", t!("Wallpaper"), &sub, c);
        if l.botao(q, &li, t!("Choose image")) {
            self.pedir(Acao::EscolherPapel);
        }
        let at = t!(visual::ENCAIXES[v.papel.ajuste.min(5)]);
        let c = q.largura_seletor(at);
        let li = l.linha(q, "ajuste", t!("Wallpaper fit"), t!("How the image fills the screen"), c);
        if l.seletor(q, &li, t!("Fit"), at) {
            self.menu = Some(Menu::de_botao(
                visual::ENCAIXES.iter().enumerate().map(|(i, n)| ItemMenu::novo(t!(*n), Acao::Visual(Pedido::Encaixe(i))).marcado(i == v.papel.ajuste)).collect(),
                li.ctl.centro(li.ctl.l, 40.0),
            ));
        }
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "do-windows", t!("More from Windows"), t!("Lock screen, themes, fonts and cursors"), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:personalization".into()));
        }
    }

    /// Um cartão por tema, pintado com as cores dele. Vale na hora em todos os programas.
    fn escolher_tema(&mut self, q: &mut Quadro, l: &mut Linhas) {
        const VAO: f32 = 12.0;
        const ALTURA: f32 = 86.0;
        let parede = self.ap.tema == temas::PAREDE;
        l.grupo(q, t!("Theme"), if parede { t!("Follows the colors of your wallpaper, and changes with it") } else { nome_do_tema(&temas::paleta(self.ap.tema)) });
        // O do papel de parede vem primeiro, com as cores que ele daria agora.
        let todos: Vec<(usize, temas::Paleta)> = std::iter::once(temas::PAREDE).chain(0..temas::TEMAS.len()).map(|i| (i, temas::paleta(i))).collect();
        let n = todos.len();
        let col = (((l.r.l + VAO) / (164.0 + VAO)) as usize).clamp(2, 8);
        let lc = (l.r.l - VAO * (col - 1) as f32) / col as f32;
        let filas = n.div_ceil(col) as f32;
        let li = l.bloco(q, "temas", filas * (ALTURA + VAO) + 6.0);
        l.partes(q, &li, n, todos.iter().position(|t| t.0 == self.ap.tema).unwrap_or(0));
        if !li.na_tela {
            return;
        }
        for (i, (tema, t)) in todos.iter().enumerate() {
            let c = ret(li.toda.x + (i % col) as f32 * (lc + VAO), li.toda.y + 4.0 + (i / col) as f32 * (ALTURA + VAO), lc, ALTURA);
            if c.cruza(&l.janela).is_none() {
                continue;
            }
            let cor = |x: u32| Cor::hex(x).fixa();
            let s = q.tocar(id((li.id, i)), c, Papel::Aba, nome_do_tema(t));
            let sel = *tema == self.ap.tema;
            q.estado(s.id, Estado::Escolhido(sel));
            let g = q.liga(id((s.id, "sel")), sel, SALTO).clamp(0.0, 1.0);
            let h = q.liga(id((s.id, "h")), s.sobre, SALTO);
            let e = if s.segura { 0.97 } else { 1.0 + 0.025 * h };
            let raio = q.t.raio(12.0);
            q.d.transformar(c.meio(), e, 0.0, (0.0, 0.0));
            q.d.caixa(c, raio, cor(t.fundo));
            q.d.contorno(c, raio, cor(t.borda), 1.0);
            q.d.texto(ret(c.x + 14.0, c.y + 11.0, c.l - if sel { 42.0 } else { 22.0 }, 22.0), nome_do_tema(t), &Estilo::novo(14.0).forte(), cor(t.texto));
            // As seis cores; a do destaque do tema é a comprida.
            let (alto, largo) = (22.0, (c.l - 28.0 - 5.0 * 5.0) / 7.4);
            let mut x = c.x + 14.0;
            for (k, v) in t.cores.iter().enumerate() {
                let lb = if k == t.destaque { largo * 2.4 } else { largo };
                let sobe = 3.0 * h * ((k as f32 * 1.3).sin().abs() + 0.4);
                q.d.caixa(ret(x, c.base() - 14.0 - alto - sobe, lb, alto + sobe), q.t.raio(6.0), cor(*v));
                x += lb + 5.0;
            }
            if g > 0.01 {
                q.d.contorno(c.recuar(-3.0), raio + 3.0, BRANCO.alfa(g), 2.5);
                let m = (c.direita() - 21.0, c.y + 21.0);
                q.d.circulo(m, 10.0 * g, cor(t.cores[t.destaque]));
                q.d.icone_em(ic::CERTO, ret(m.0 - 6.0, m.1 - 6.0, 12.0, 12.0), 12.0, cor(t.tinta), 3.0, g);
            }
            q.d.fim_transformar();
            q.marca_foco(&s, raio);
            if s.clicou {
                self.mudar(|a| {
                    a.tema = *tema;
                    a.destaque = t.destaque();
                });
            }
        }
    }

    /// Janelinha com tons prontos e um campo para o código da cor. A mudança aparece na hora.
    pub fn escolher_cor(&mut self, q: &mut Quadro) {
        if !self.cor.aberta {
            return;
        }
        let t = q.t;
        let fora = q.modal(id("cor"));
        let v = q.mola_de(id("cor abre"), 0.0, 1.0, SALTO);
        let (cel, vao) = (30.0, 6.0);
        let l = 12.0 * (cel + vao) - vao + 40.0;
        let r = ret(self.cor.em.direita() - l, self.cor.em.base() + 10.0, l, 262.0).prender(&q.area.recuar(12.0));
        q.tocar(id("cor caixa"), r, Papel::Area, "");
        q.d.transformar((self.cor.em.meio().0, r.y), 0.92 + 0.08 * v, 0.0, (0.0, 0.0));
        q.d.caixa(r, t.raio(14.0), t.solido);
        q.d.contorno(r, t.raio(14.0), t.borda, 1.0);
        let d = r.recuar(20.0);
        q.d.texto(ret(d.x, d.y - 4.0, d.l, 24.0), t!("Custom color"), &Estilo::novo(17.0).negrito(), t.texto);
        let mut nova = None;
        let atual = self.ap.destaque.para_hex();
        for (y, (s, b)) in FORCAS.iter().enumerate() {
            for (x, h) in TONS.iter().enumerate() {
                let c = tom(*h, *s, *b);
                let k = ret(d.x + x as f32 * (cel + vao), d.y + 32.0 + y as f32 * (cel + vao), cel, cel);
                let s = q.tocar(id(("tom", x, y)), k, Papel::Aba, &tf!("Color #{}"; format_args!("{:06X}", c.para_hex())));
                let e = q.mola(id((s.id, "e")), if s.sobre { 1.14 } else { 1.0 }, SALTO);
                q.d.caixa(k.escalar(e), t.raio(8.0), c);
                if c.para_hex() == atual {
                    q.d.contorno(k.recuar(-3.0), t.raio(10.0), BRANCO, 2.0);
                }
                q.marca_foco(&s, t.raio(8.0));
                if s.clicou {
                    nova = Some(c);
                }
            }
        }
        let y = d.y + 32.0 + 4.0 * (cel + vao) + 10.0;
        q.d.caixa(ret(d.x, y, 40.0, 40.0), t.raio(8.0), self.ap.destaque);
        let c =
            q.campo(id("cor hexa"), ret(d.x + 50.0, y, 130.0, 40.0), &mut self.cor.hexa, &OpcoesCampo { dica: t!("Code, like A97BFF"), ..Default::default() });
        if c.mudou {
            nova = ler_hexa(self.cor.hexa.texto()).or(nova);
        } else if let Some(n) = nova {
            self.cor.hexa.por(&format!("{:06X}", n.para_hex()));
        }
        let some = self.ap.destaque.contraste(&Cor::hex(0x131318)) < 2.5;
        let ruim = !self.cor.hexa.texto().is_empty() && ler_hexa(self.cor.hexa.texto()).is_none();
        let aviso = if ruim {
            t!("Use 6 characters from 0 to F")
        } else if some {
            t!("Too dark for the background")
        } else {
            ""
        };
        q.d.texto(ret(d.x + 192.0, y, d.l - 192.0 - 90.0, 40.0), aviso, &Estilo::novo(13.0).linhas(), t.erro);
        let pronto = q.botao(id("cor pronto"), ret(d.direita() - 84.0, y, 84.0, 40.0), t!("Done"), Botao::Principal);
        q.d.fim_transformar();
        if let Some(n) = nova {
            self.mudar(|a| a.destaque = n);
        }
        if fora || pronto || c.enter || c.esc || q.tecla_crua(Tecla::ESC, Mods::NADA) {
            self.cor.aberta = false;
            q.animar();
        }
    }
}
/// Desenho de reserva, enquanto a imagem não chega ou não pode ser aberta.
fn paisagem(q: &Quadro, t: Ret, e: f32) {
    q.d.ret(t, MARINHO);
    q.d.circulo((t.x + 370.0 / 460.0 * t.l, t.y + 66.0 * e), 64.0 * e, CORAL);
    let p = |x: f32, y: f32| (t.x + x * t.l, t.y + y * t.a);
    q.d.poligono(&[p(0.0, 0.62), p(0.30, 0.26), p(0.5, 0.5), p(0.7, 0.4), p(1.0, 0.84), p(1.0, 1.0), p(0.0, 1.0)], VERDE);
}

/// A janela do Windows para escolher um arquivo. Roda depois do quadro, na linha da janela.
pub fn escolher_imagem(dono: Punho, atual: &str) -> Option<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(HSTRING::from(t!("Images")).as_ptr()), pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff;*.webp;*.heic;*.avif;*.jxl") }])
            .ok()?;
        let _ = d.SetTitle(&HSTRING::from(t!("Choose the wallpaper")));
        let _ = d.GetOptions().and_then(|o| d.SetOptions(o | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST));
        if let Some(p) = std::path::Path::new(atual).parent().filter(|p| p.is_dir()) {
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None) {
                let _ = d.SetDefaultFolder(&i);
            }
        }
        d.Show(Some(dono.h)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Os três jeitos de mexer na faixa: arrastar, girar a roda (2% por clique) e as setas (5%).
    #[test]
    fn passo_dos_cantos_em_pixels() {
        for (atual, pedido, girou, quer) in [
            // O ponto sob o mouse, arredondado. Parado, não sai do lugar.
            (12.0, 12.25 / 24.0, false, 12.0),
            (12.0, 11.8 / 24.0, false, 12.0),
            (12.0, 12.6 / 24.0, false, 13.0),
            (3.0, 0.0, false, 0.0),
            (3.0, 1.0, false, 24.0),
            // Um clique da roda vale menos de um pixel, e mesmo assim anda um.
            (12.0, 0.52, true, 13.0),
            (12.0, 0.48, true, 11.0),
            (0.0, 0.0, true, 0.0),
            (24.0, 1.0, true, 24.0),
            // Uma girada forte vale o que andou.
            (12.0, 0.7, true, 17.0),
            // As setas andam um pixel e pouco.
            (12.0, 0.55, false, 13.0),
            (12.0, 0.45, false, 11.0),
        ] {
            assert_eq!(passo_dos_cantos(atual, pedido, girou), quer, "{atual}, {pedido}, {girou}");
        }
    }
    #[test]
    fn codigo_da_cor() {
        assert_eq!(ler_hexa("#a97bff").unwrap().para_hex(), 0xa97bff);
        assert_eq!(ler_hexa("a7f").unwrap().para_hex(), 0xaa77ff);
        for r in ["", "12", "12345g", "1234567", "é"] {
            assert!(ler_hexa(r).is_none(), "{r}");
        }
    }
    #[test]
    fn tons_legiveis() {
        assert_eq!(tom(0.0, 1.0, 1.0).para_hex(), 0xff0000);
        assert_eq!(tom(120.0, 1.0, 1.0).para_hex(), 0x00ff00);
        assert_eq!(tom(240.0, 1.0, 1.0).para_hex(), 0x0000ff);
        let f = Cor::hex(0x131318);
        for h in TONS {
            for (s, v) in FORCAS {
                let c = tom(h, s, v);
                assert!(c.contraste(&f) > 3.0, "{h} {s}");
                assert!(c.contraste(&c.tinta()) > 4.5, "{h} {s}");
            }
        }
    }
    #[test]
    fn nomes() {
        assert_eq!(nome_da_cor(PALETA[0].1), t!(PALETA[0].0).to_lowercase());
        assert_eq!(nome_da_cor(Cor::hex(0x123456)), "cor própria");
    }
}
