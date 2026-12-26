//! A tela congelada: clique em uma janela, arraste um pedaço ou leve o monitor inteiro.
use crate::{cartao, guardar, tela::{self, Foto, Vez}};
use winshell::ui::*;

const ESPERA: f64 = 3.0;

/// O retângulo entre dois pontos. Com `quadrado`, os lados ficam iguais e o canto de partida não sai do lugar.
fn entre(a: (f32, f32), b: (f32, f32), quadrado: bool) -> Ret {
    let (mut dx, mut dy) = (b.0 - a.0, b.1 - a.1);
    if quadrado {
        let l = dx.abs().max(dy.abs());
        (dx, dy) = (l.copysign(dx), l.copysign(dy));
    }
    ret(a.0.min(a.0 + dx), a.1.min(a.1 + dy), dx.abs(), dy.abs())
}

enum Momento {
    Escolhendo,
    /// A escolha sumiu e volta com uma foto nova nesta hora.
    Esperando(f64),
}
pub struct Escolha {
    foto: Foto,
    /// A foto já na placa de vídeo, um pedaço por monitor.
    partes: Vec<(Ret, Imagem)>,
    momento: Momento,
    de: Option<(f32, f32)>,
    ultimo: (f32, f32),
    salvar: bool,
    _vez: Option<Vez>,
}

pub fn abrir(foto: Foto, vez: Vez) -> windows::core::Result<()> {
    tela::fechar_cartao();
    let area = foto.area;
    let op = Opcoes { classe: "WinshellCaptura", titulo: t!("Screen capture"), l: 64.0, a: 64.0, tipo: Tipo::Flutuante { foco: true }, encerra: false, oculta: true, ..Default::default() };
    let p = winshell::ui::abrir(op, Escolha { _vez: Some(vez), ..Escolha::nova(foto) })?;
    tela::fora_da_foto(p.h);
    p.por(tela::para_rect(area));
    p.mostrar(true);
    winshell::lugares::por_na_frente(p.h);
    Ok(())
}

impl Escolha {
    pub fn nova(foto: Foto) -> Escolha {
        Escolha { foto, partes: vec![], momento: Momento::Escolhendo, de: None, ultimo: (0.0, 0.0), salvar: guardar::salva_sozinho(), _vez: None }
    }
    fn pronta(&mut self, q: &mut Quadro, r: Ret) {
        let (px, onde) = (self.foto.recorte(r), self.foto.area);
        let em = (onde.x + r.meio().0, onde.y + r.meio().1);
        q.depois("capturar", move |p| {
            p.mostrar(false);
            if cartao::abrir(px, em).is_err() {
                tela::sair();
            }
            p.fechar();
        });
    }
    fn cancelar(q: &mut Quadro) {
        q.depois("cancelar", |p| {
            p.fechar();
            tela::sair();
        });
    }
    /// A janela mais à frente sob o ponto; sem nenhuma, o monitor.
    fn alvo(&self, p: (f32, f32)) -> Ret {
        self.foto.janelas.iter().find(|j| j.contem(p)).copied().unwrap_or_else(|| self.foto.monitor_em((p.0 + self.foto.area.x, p.1 + self.foto.area.y)))
    }
    /// A pílula com a contagem, enquanto você arruma a tela.
    fn contagem(&mut self, q: &mut Quadro, ate: f64) {
        let falta = ate - q.agora;
        if falta <= 0.0 {
            self.momento = Momento::Escolhendo;
            if let Some(f) = tela::congelar() {
                self.foto = f;
            }
            self.partes.clear();
            let area = self.foto.area;
            q.depois("voltar", move |p| {
                p.por(tela::para_rect(area));
                p.mostrar(true);
                winshell::lugares::por_na_frente(p.h);
            });
            return;
        }
        q.acordar_em(falta.fract().max(0.02));
        let t = q.t;
        q.d.caixa(q.area, q.area.a / 2.0, t.solido);
        let s = q.tocar(id("cancelar"), q.area, Papel::Botao, t!("Cancel"));
        if s.sobre {
            q.d.icone(ic::FECHAR, q.area, 20.0, t.texto);
        } else {
            q.d.texto(q.area, &(falta.ceil() as u32).to_string(), &Estilo::novo(24.0).negrito().centro(), t.texto);
        }
        if s.clicou {
            Self::cancelar(q);
        }
    }
    /// Pixels ampliados em volta do ponteiro, com a medida ou a cor embaixo.
    fn lupa(&self, q: &mut Quadro, p: (f32, f32), e: f32, legenda: &str) {
        let t = q.t;
        let (c, l, lado) = (5i32, 11.0, 9.0);
        let (px, py) = ((p.0 * e) as i32, (p.1 * e) as i32);
        let caixa = ret(0.0, 0.0, l * lado, l * lado + 30.0);
        let m = self.foto.monitor_em((px as f32 + self.foto.area.x, py as f32 + self.foto.area.y));
        let m = ret(m.x / e, m.y / e, m.l / e, m.a / e);
        // Do outro lado do ponteiro quando não cabe.
        let x = if p.0 + 24.0 + caixa.l > m.direita() { p.0 - 24.0 - caixa.l } else { p.0 + 24.0 };
        let y = if p.1 + 24.0 + caixa.a > m.base() { p.1 - 24.0 - caixa.a } else { p.1 + 24.0 };
        let r = caixa.mover(x.round(), y.round());
        q.d.caixa(r.recuar(-2.0), t.raio(10.0), t.solido);
        for i in -c..=c {
            for j in -c..=c {
                if let Some(cor) = self.cor(px + i, py + j) {
                    q.d.ret(ret(r.x + (i + c) as f32 * lado, r.y + (j + c) as f32 * lado, lado, lado), cor);
                }
            }
        }
        let meio = ret(r.x + c as f32 * lado, r.y + c as f32 * lado, lado, lado);
        q.d.contorno(meio.recuar(-2.0), 0.0, TINTA.fixa(), 1.0);
        q.d.contorno(meio.recuar(-1.0), 0.0, BRANCO.fixa(), 1.0);
        q.d.texto(ret(r.x, r.base() - 30.0, r.l, 30.0), legenda, &Estilo::novo(13.0).forte().centro(), t.texto);
    }
    fn cor(&self, x: i32, y: i32) -> Option<Cor> {
        let p = &self.foto.px;
        if x < 0 || y < 0 || x >= p.l as i32 || y >= p.a as i32 {
            return None;
        }
        let i = (y as usize * p.l as usize + x as usize) * 4;
        let c = &p.dados[i..i + 3];
        Some(Cor::hex((c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32).fixa())
    }
    /// O que dá para fazer, no alto do monitor. Sai do caminho enquanto você arrasta.
    fn barra(&mut self, q: &mut Quadro, m: Ret) {
        let t = q.t;
        let e = Estilo::novo(14.0);
        let dica = t!("Drag an area or click a window");
        let (ld, lt, le) = (q.d.largura(dica, &e) + 32.0, q.d.largura(t!("Whole screen"), &e.forte()) + 32.0, q.d.largura(t!("Wait 3 s"), &e.forte()) + 32.0);
        let ls = q.d.largura(t!("Save to folder"), &e) + 82.0;
        let l = 8.0 + ld + lt + 6.0 + le + 6.0 + ls + 48.0;
        let v = q.mola_de(id("barra"), 0.0, self.de.is_none() as u8 as f32, SALTO);
        let r = ret((m.meio().0 - l / 2.0).round(), m.y + 24.0 - 100.0 * (1.0 - v), l, 52.0);
        if v < 0.01 {
            return;
        }
        q.tocar(id("barra"), r, Papel::Area, "");
        q.d.caixa(r, t.raio(14.0), t.solido);
        q.d.contorno(r, t.raio(14.0), t.borda, 1.0);
        let mut d = r.recuar(8.0);
        q.d.texto(d.esq(ld).recuar_xy(12.0, 0.0), dica, &e, t.fraco);
        if q.botao(id("inteira"), d.esq(lt), t!("Whole screen"), Botao::Comum) {
            let onde = q.rato().map_or((0.0, 0.0), |p| p);
            let k = self.foto.area.l / q.area.l;
            let r = self.foto.monitor_em((onde.0 * k + self.foto.area.x, onde.1 * k + self.foto.area.y));
            self.pronta(q, r);
        }
        d.esq(6.0);
        if q.botao(id("espera"), d.esq(le), t!("Wait 3 s"), Botao::Comum) {
            self.momento = Momento::Esperando(q.agora + ESPERA);
            let (livre, e) = tela::livre((self.foto.area.x + m.meio().0 * self.foto.area.l / q.area.l, self.foto.area.y + (m.y + 40.0) * self.foto.area.l / q.area.l));
            let lado = 56.0 * e;
            // Esconde antes de encolher: o teclado volta para o programa que estava com ele.
            q.depois("esperar", move |p| {
                p.mostrar(false);
                tela::mostrar_quieta(p.h, ret(livre.meio().0 - lado / 2.0, livre.y + 24.0 * e, lado, lado));
            });
        }
        d.esq(6.0);
        let c = d.esq(ls);
        q.d.texto(c.recuar_xy(12.0, 0.0), t!("Save to folder"), &e, t.texto);
        if q.chave(id("salvar"), c.recuar_xy(8.0, 0.0), t!("Save to folder"), self.salvar) {
            self.salvar = !self.salvar;
            guardar::lembrar("Salvar", self.salvar as u32);
        }
        if q.botao_icone(id("fechar"), d.dir(36.0), ic::FECHAR, t!("Cancel"), false).clicou {
            Self::cancelar(q);
        }
    }
}

impl App for Escolha {
    fn quadro(&mut self, q: &mut Quadro) {
        if let Momento::Esperando(ate) = self.momento {
            return self.contagem(q, ate);
        }
        // Pixels da foto por pixel lógico da janela.
        let e = self.foto.area.l / q.area.l.max(1.0);
        if self.partes.is_empty() {
            self.partes = self.foto.monitores.iter().filter_map(|m| Some((*m, self.foto.recorte(*m).para_tela().ok()?))).collect();
        }
        let logico = |r: Ret| ret(r.x / e, r.y / e, r.l / e, r.a / e);
        for (m, i) in &self.partes {
            q.d.imagem(i, logico(*m), Ajuste::Esticar, 0.0, 1.0);
        }
        let s = q.tocar(id("tela"), q.area, Papel::Area, t!("Screen"));
        if s.sobre || s.segura {
            q.cursor(Cursor::Mira);
        }
        // Fora da janela, como na hora em que o botão é solto por outro programa, vale o último lugar.
        let p = q.rato();
        if s.apertou {
            self.de = p;
        }
        if let (Some(a), Some(p), true) = (self.de, p, tela::espaco()) {
            self.de = Some((a.0 + p.0 - self.ultimo.0, a.1 + p.1 - self.ultimo.1));
        }
        self.ultimo = p.unwrap_or(self.ultimo);
        let fisico = (self.ultimo.0 * e, self.ultimo.1 * e);
        let arrastado = self.de.filter(|_| s.arrasta.is_some()).map(|a| entre((a.0 * e, a.1 * e), fisico, q.mods().shift)).and_then(|r| r.cruza(&ret(0.0, 0.0, self.foto.area.l, self.foto.area.a)));
        let na_barra = q.rato().is_some() && !s.sobre && !s.segura;
        let alvo = arrastado.unwrap_or_else(|| self.alvo(fisico));
        if s.soltou {
            // Sem ponteiro, o Windows tomou o mouse no meio do gesto; sem partida, foi Esc. Nada foi escolhido.
            if self.de.take().is_some() && p.is_some() {
                self.pronta(q, alvo);
            }
        }

        // O alvo desliza de uma janela para outra; ao arrastar, segue o ponteiro sem atraso.
        let v = logico(tela::inteiro(alvo));
        let v = if arrastado.is_some() {
            for (n, x) in [("x", v.x), ("y", v.y), ("l", v.l), ("a", v.a)] {
                q.mola_de(id(("alvo", n)), x, x, Jeito { rigidez: 9000.0, amortecimento: 190.0 });
            }
            v
        } else {
            let mut m = |n, x| q.mola(id(("alvo", n)), x, FIRME);
            ret(m("x", v.x), m("y", v.y), m("l", v.l), m("a", v.a))
        };
        let escuro = Cor::hex(0x000000).fixa().alfa(0.5 * q.mola_de(id("escuro"), 0.0, 1.0, FIRME));
        let a = q.area;
        for r in [ret(0.0, 0.0, a.l, v.y), ret(0.0, v.base(), a.l, a.a - v.base()), ret(0.0, v.y, v.x, v.a), ret(v.direita(), v.y, a.l - v.direita(), v.a)] {
            q.d.ret(r, escuro);
        }
        q.d.contorno(v.recuar(-2.0), 0.0, q.t.destaque, 2.0);

        if let (Some(p), false) = (p, na_barra) {
            let t = match arrastado {
                Some(r) => format!("{} × {}", tela::inteiro(r).l, tela::inteiro(r).a),
                None => self.cor(fisico.0 as i32, fisico.1 as i32).map_or(String::new(), |c| format!("#{:06X}", c.para_hex())),
            };
            self.lupa(q, p, e, &t);
        }
        let m = logico(self.foto.monitor_em((fisico.0 + self.foto.area.x, fisico.1 + self.foto.area.y)));
        self.barra(q, m);

        if q.tecla(Tecla::ESC, Mods::NADA) || s.direito {
            if self.de.take().is_none() || s.direito {
                Self::cancelar(q);
            }
        }
        if q.tecla(Tecla::ENTER, Mods::NADA) {
            let r = self.foto.monitor_em((fisico.0 + self.foto.area.x, fisico.1 + self.foto.area.y));
            self.pronta(q, r);
        }
        if q.tecla(Tecla::de('C'), Mods::NADA) || q.tecla(Tecla::de('C'), Mods::CTRL) {
            if let Some(c) = self.cor(fisico.0 as i32, fisico.1 as i32) {
                janela::copiar(&format!("#{:06X}", c.para_hex()));
                Self::cancelar(q);
            }
        }
        for (t, dx, dy) in [(Tecla::ESQ, -1, 0), (Tecla::DIR, 1, 0), (Tecla::CIMA, 0, -1), (Tecla::BAIXO, 0, 1)] {
            for (m, n) in [(Mods::NADA, 1), (Mods::CTRL, 10)] {
                if q.tecla(t, m) {
                    q.depois("andar", move |_| tela::andar(dx * n, dy * n));
                }
            }
        }
    }
    fn dispositivo_novo(&mut self) {
        self.partes.clear();
    }
    /// A janela cobre monitores de escalas diferentes: a troca de escala não pode mudar o tamanho dela.
    fn mensagem(&mut self, _: Punho, m: u32, _: usize, _: isize) -> Option<isize> {
        (m == windows::Win32::UI::WindowsAndMessaging::WM_DPICHANGED).then_some(0)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn retangulo_entre_pontos() {
        assert_eq!(entre((10.0, 10.0), (4.0, 30.0), false), ret(4.0, 10.0, 6.0, 20.0));
        // O quadrado cresce para o lado do ponteiro.
        assert_eq!(entre((10.0, 10.0), (4.0, 30.0), true), ret(-10.0, 10.0, 20.0, 20.0));
        assert_eq!(entre((10.0, 10.0), (40.0, 5.0), true), ret(10.0, -20.0, 30.0, 30.0));
    }
    #[test]
    fn janela_da_frente_ganha() {
        let e = Escolha::nova(Foto {
            px: Pixels { l: 1, a: 1, dados: vec![0; 4] },
            area: ret(0.0, 0.0, 100.0, 100.0),
            monitores: vec![ret(0.0, 0.0, 100.0, 100.0)],
            janelas: vec![ret(10.0, 10.0, 20.0, 20.0), ret(0.0, 0.0, 50.0, 50.0)],
        });
        assert_eq!(e.alvo((15.0, 15.0)), ret(10.0, 10.0, 20.0, 20.0));
        assert_eq!(e.alvo((40.0, 40.0)), ret(0.0, 0.0, 50.0, 50.0));
        assert_eq!(e.alvo((90.0, 90.0)), ret(0.0, 0.0, 100.0, 100.0));
        assert_eq!(e.cor(5, 0), None);
    }
}
