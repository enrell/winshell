//! A tela congelada: clique em uma janela, arraste um pedaço ou leve o monitor inteiro. Vale para a foto e para o vídeo.
use crate::{cartao, gravando, guardar, tela::{self, Foto, Vez}};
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
    /// Contando antes de gravar esta área da foto.
    Contando(f64, Ret),
    /// Nada mais para mostrar: a gravação vai começar, ou a pessoa desistiu dela.
    Acabou,
}
pub struct Escolha {
    foto: Foto,
    /// A foto já na placa de vídeo, um pedaço por monitor.
    partes: Vec<(Ret, Imagem)>,
    momento: Momento,
    de: Option<(f32, f32)>,
    ultimo: (f32, f32),
    salvar: bool,
    /// Gravar em vez de fotografar.
    video: bool,
    /// Já há uma gravação em andamento: não começa outra.
    ocupado: bool,
    som_do_pc: bool,
    microfone: bool,
    /// Depois de esperar, a foto nova. Nos testes, uma inventada.
    fotografar: fn() -> Option<Foto>,
    _vez: Option<Vez>,
}

pub fn abrir(foto: Foto, vez: Vez, video: bool) -> windows::core::Result<()> {
    tela::fechar_cartao();
    let area = foto.area;
    let op = Opcoes { classe: "WinshellCaptura", titulo: t!("Screen capture"), l: 64.0, a: 64.0, tipo: Tipo::Flutuante { foco: true }, encerra: false, oculta: true, ..Default::default() };
    let p = winshell::ui::abrir(op, Escolha { _vez: Some(vez), video, ocupado: tela::gravando(), ..Escolha::nova(foto) })?;
    tela::fora_da_foto(p.h);
    p.por(tela::para_rect(area));
    p.mostrar(true);
    winshell::lugares::por_na_frente(p.h);
    Ok(())
}

impl Escolha {
    pub fn nova(foto: Foto) -> Escolha {
        let lembra = |n, p| guardar::lembrado(n, p) != 0;
        Escolha { foto, partes: vec![], momento: Momento::Escolhendo, de: None, ultimo: (0.0, 0.0), salvar: guardar::salva_sozinho(), video: false, ocupado: false, som_do_pc: lembra("SomDoPc", 1), microfone: lembra("Microfone", 0), fotografar: tela::congelar, _vez: None }
    }
    fn pronta(&mut self, q: &mut Quadro, r: Ret) {
        if self.video && !self.ocupado {
            return self.contar(q, r);
        }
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
    /// O monitor (na foto) que tem o meio de `r`, e o pedaço de `r` dentro dele: grava-se um monitor de cada vez.
    fn no_monitor(&self, r: Ret) -> (Ret, Ret) {
        let (x, y) = r.meio();
        let m = self.foto.monitor_em((x + self.foto.area.x, y + self.foto.area.y));
        (m, tela::inteiro(r).cruza(&m).unwrap_or(m))
    }
    /// A pílula com a contagem, no meio do que vai ser gravado.
    fn contar(&mut self, q: &mut Quadro, r: Ret) {
        let (_, r) = self.no_monitor(r);
        self.momento = Momento::Contando(q.agora + ESPERA, r);
        let meio = (self.foto.area.x + r.meio().0, self.foto.area.y + r.meio().1);
        let lado = 56.0 * tela::livre(meio).1;
        q.depois("contar", move |p| {
            p.mostrar(false);
            tela::mostrar_quieta(p.h, ret(meio.0 - lado / 2.0, meio.1 - lado / 2.0, lado, lado));
        });
    }
    fn gravar(&mut self, q: &mut Quadro, r: Ret) {
        self.momento = Momento::Acabou;
        let (monitor, r) = self.no_monitor(r);
        let na_tela = |r: Ret| r.mover(self.foto.area.x, self.foto.area.y);
        let (area, monitor, pc, mic) = (na_tela(r), na_tela(monitor), self.som_do_pc, self.microfone);
        q.depois("gravar", move |p| {
            p.mostrar(false);
            if guardar::novo_video().and_then(|d| gravando::abrir(area, monitor, pc, mic, d).ok()).is_none() {
                tela::sair();
            }
            p.fechar();
        });
    }
    /// A pílula com a contagem, enquanto você arruma a tela (antes da foto) ou se prepara (antes do vídeo).
    fn contagem(&mut self, q: &mut Quadro, ate: f64, gravar: Option<Ret>) {
        let falta = ate - q.agora;
        if falta <= 0.0 {
            if let Some(r) = gravar {
                return self.gravar(q, r);
            }
            self.momento = Momento::Escolhendo;
            if let Some(f) = (self.fotografar)() {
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
        // Antes de gravar, um anel vermelho: é um vídeo que vai começar, e não uma foto.
        if gravar.is_some() {
            q.d.contorno(q.area.recuar(2.0), q.area.a / 2.0 - 2.0, CORAL.fixa(), 3.0);
        }
        let s = q.tocar(id("cancelar"), q.area, Papel::Botao, t!("Cancel"));
        if s.sobre {
            q.d.icone(ic::FECHAR, q.area, 20.0, t.texto);
        } else {
            q.d.texto(q.area, &(falta.ceil() as u32).to_string(), &Estilo::novo(24.0).negrito().centro(), t.texto);
        }
        if s.clicou {
            self.momento = Momento::Acabou;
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
    /// Um botão que liga e desliga, com desenho e nome.
    fn liga_desliga(q: &mut Quadro, chave: Id, r: Ret, icone: &str, nome: &str, ligado: bool) -> bool {
        let t = q.t;
        let s = q.tocar(chave, r, Papel::Chave, nome);
        q.estado(s.id, Estado::Ligado(ligado));
        let g = q.liga(id((chave, "g")), s.sobre, FIRME);
        let l = q.liga(id((chave, "l")), ligado, FIRME);
        q.d.caixa(r, t.raio(8.0), t.campo.misturar(t.ativo, g).misturar(t.destaque, l));
        // Desligado, o contorno é o que diz que dá para ligar.
        q.d.contorno(r, t.raio(8.0), t.borda.alfa(t.borda.a * (1.0 - l.clamp(0.0, 1.0))), 1.0);
        let tinta = t.fraco.misturar(t.no_destaque, l);
        let mut c = r.recuar_xy(12.0, 0.0);
        q.d.icone(icone, c.esq(18.0), 18.0, tinta);
        c.esq(8.0);
        q.d.texto(c, nome, &Estilo::novo(14.0).forte(), tinta);
        q.marca_foco(&s, t.raio(8.0));
        s.clicou
    }
    /// O que dá para fazer, no alto do monitor. Sai do caminho enquanto você arrasta.
    fn barra(&mut self, q: &mut Quadro, m: Ret) {
        let t = q.t;
        let e = Estilo::novo(14.0);
        let video = self.video && !self.ocupado;
        let dica = if video { t!("Drag an area or click a window to record") } else { t!("Drag an area or click a window") };
        let texto = |q: &Quadro, s: &str, e: &Estilo| q.d.largura(s, e);
        let lm = if self.ocupado { 0.0 } else { 2.0 * (texto(q, t!("Photo"), &e.forte()).max(texto(q, t!("Video"), &e.forte())) + 28.0) + 6.0 };
        let (ld, lt) = (texto(q, dica, &e) + 24.0, texto(q, t!("Whole screen"), &e.forte()) + 32.0);
        let (le, ls) = (texto(q, t!("Wait 3 s"), &e.forte()) + 32.0, texto(q, t!("Save to folder"), &e) + 82.0);
        let (lp, lv) = (texto(q, t!("PC sound"), &e.forte()) + 50.0, texto(q, t!("Microphone"), &e.forte()) + 50.0);
        let resto = lt + 6.0 + if video { lp + 6.0 + lv + 6.0 } else { le + 6.0 + ls } + 52.0 + if lm > 0.0 { lm + 8.0 } else { 0.0 };
        // Em um monitor estreito a dica é o que sai.
        let ld = if 8.0 + ld + resto > m.l - 16.0 { 0.0 } else { ld };
        let l = 8.0 + ld + resto;
        let v = q.mola_de(id("barra"), 0.0, self.de.is_none() as u8 as f32, SALTO);
        let r = ret((m.meio().0 - l / 2.0).round(), m.y + 24.0 - 100.0 * (1.0 - v), l, 52.0);
        if v < 0.01 {
            return;
        }
        q.tocar(id("barra"), r, Papel::Area, "");
        q.d.caixa(r, t.raio(14.0), t.solido);
        q.d.contorno(r, t.raio(14.0), t.borda, 1.0);
        let mut d = r.recuar(8.0);
        if lm > 0.0 {
            if let Some(i) = q.segmentos(id("modo"), d.esq(lm), &[t!("Photo"), t!("Video")], self.video as usize) {
                self.video = i == 1;
            }
            d.esq(8.0);
        }
        if ld > 0.0 {
            q.d.texto(d.esq(ld).recuar_xy(12.0, 0.0), dica, &e, t.fraco);
        }
        if q.botao(id("inteira"), d.esq(lt), t!("Whole screen"), Botao::Comum) {
            let onde = q.rato().map_or((0.0, 0.0), |p| p);
            let k = self.foto.area.l / q.area.l;
            let r = self.foto.monitor_em((onde.0 * k + self.foto.area.x, onde.1 * k + self.foto.area.y));
            self.pronta(q, r);
        }
        d.esq(6.0);
        if video {
            if Self::liga_desliga(q, id("som do pc"), d.esq(lp), if self.som_do_pc { ic::SOM } else { ic::MUDO }, t!("PC sound"), self.som_do_pc) {
                self.som_do_pc = !self.som_do_pc;
                guardar::lembrar("SomDoPc", self.som_do_pc as u32);
            }
            d.esq(6.0);
            if Self::liga_desliga(q, id("microfone"), d.esq(lv), ic::MICROFONE, t!("Microphone"), self.microfone) {
                self.microfone = !self.microfone;
                guardar::lembrar("Microfone", self.microfone as u32);
            }
        } else if q.botao(id("espera"), d.esq(le), t!("Wait 3 s"), Botao::Comum) {
            self.momento = Momento::Esperando(q.agora + ESPERA);
            let (livre, e) = tela::livre((self.foto.area.x + m.meio().0 * self.foto.area.l / q.area.l, self.foto.area.y + (m.y + 40.0) * self.foto.area.l / q.area.l));
            let lado = 56.0 * e;
            // Esconde antes de encolher: o teclado volta para o programa que estava com ele.
            q.depois("esperar", move |p| {
                p.mostrar(false);
                tela::mostrar_quieta(p.h, ret(livre.meio().0 - lado / 2.0, livre.y + 24.0 * e, lado, lado));
            });
        }
        if !video {
            d.esq(6.0);
            let c = d.esq(ls);
            q.d.texto(c.recuar_xy(12.0, 0.0), t!("Save to folder"), &e, t.texto);
            if q.chave(id("salvar"), c.recuar_xy(8.0, 0.0), t!("Save to folder"), self.salvar) {
                self.salvar = !self.salvar;
                guardar::lembrar("Salvar", self.salvar as u32);
            }
        }
        if q.botao_icone(id("fechar"), d.dir(36.0), ic::FECHAR, t!("Cancel"), false).clicou {
            Self::cancelar(q);
        }
    }
}

impl App for Escolha {
    fn quadro(&mut self, q: &mut Quadro) {
        match self.momento {
            Momento::Esperando(ate) => return self.contagem(q, ate, None),
            Momento::Contando(ate, r) => return self.contagem(q, ate, Some(r)),
            Momento::Acabou => return,
            Momento::Escolhendo => {}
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

        // A lupa ajuda a acertar o pixel de uma foto; em um vídeo só atrapalha.
        if let (Some(p), false, false) = (p, na_barra, self.video && arrastado.is_none()) {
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
                // Se outro programa estiver com a área de transferência, a tela fica aberta para tentar de novo.
                if janela::copiar(&format!("#{:06X}", c.para_hex())) {
                    Self::cancelar(q);
                }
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

#[cfg(test)]
mod tela_de_escolha {
    use super::*;
    use winshell::{
        transferencia::ensaio::{self, Copiado},
        ui::roteiro::Palco,
    };

    /// A escolha sobre uma área de trabalho inventada. Ela vem antes do palco: a placa de vídeo sai depois de quem a usa.
    struct Cena {
        e: Escolha,
        p: Palco,
    }
    impl Cena {
        fn de(foto: Foto, l: f32, a: f32) -> Cena {
            let p = Palco::novo(Opcoes { l, a, tipo: Tipo::Flutuante { foco: true }, ..Default::default() });
            let mut e = Escolha::nova(foto);
            // "Esperar" fotografa de novo: aqui nunca a tela de verdade.
            e.fotografar = outra;
            let mut c = Cena { e, p };
            c.mandar("assenta");
            c
        }
        fn nova() -> Cena {
            Cena::de(tela::amostra().unwrap(), 1280.0, 800.0)
        }
        #[track_caller]
        fn mandar(&mut self, r: &str) {
            self.p.mandar(&mut self.e, r);
        }
        fn pedidos(&self, nome: &str) -> usize {
            self.p.pedidos.iter().filter(|p| **p == nome).count()
        }
    }
    fn lisa(l: u32, a: u32, monitores: Vec<Ret>) -> Foto {
        Foto { px: Pixels { l, a, dados: vec![128; (l * a * 4) as usize] }, area: ret(0.0, 0.0, l as f32, a as f32), monitores, janelas: vec![] }
    }
    fn outra() -> Option<Foto> {
        Some(lisa(64, 40, vec![ret(0.0, 0.0, 64.0, 40.0)]))
    }

    #[test]
    fn a_barra_cabe_em_qualquer_monitor() {
        for (l, a) in [(1280.0, 800.0), (853.0, 480.0), (800.0, 600.0)] {
            let mut c = Cena::de(tela::amostra().unwrap(), l, a);
            let foto = [t!("Photo"), t!("Video"), t!("Whole screen"), t!("Wait 3 s"), t!("Save to folder"), t!("Cancel")];
            let video = [t!("Photo"), t!("Video"), t!("Whole screen"), t!("PC sound"), t!("Microphone"), t!("Cancel")];
            for nomes in [foto, video] {
                assert!(c.p.defeitos().is_empty(), "{l}: {:#?}", c.p.defeitos());
                assert!(c.p.cortados().is_empty(), "{l}: {:?}", c.p.cortados());
                for nome in nomes {
                    let (r, _) = c.p.peca(nome).unwrap_or_else(|| panic!("{l}: sem \"{nome}\""));
                    assert!(r.x >= 0.0 && r.direita() <= l && r.y >= 0.0, "{l}: \"{nome}\" fora da tela: {r:?}");
                }
                c.mandar(&format!("clique_em {}; assenta", t!("Video")));
            }
        }
    }
    #[test]
    fn no_video_a_barra_muda_e_lembra_do_som() {
        let mut c = Cena::nova();
        assert!(c.p.peca(t!("PC sound")).is_none() && c.p.peca(t!("Microphone")).is_none());
        c.mandar(&format!("clique_em {}; assenta", t!("Video")));
        assert!(c.e.video);
        assert!(c.p.peca(t!("Wait 3 s")).is_none() && c.p.peca(t!("Save to folder")).is_none());
        assert!(c.p.textos().contains(&t!("Drag an area or click a window to record")), "{:?}", c.p.textos());
        // O som do PC começa ligado e o microfone desligado; a escolha fica para a próxima.
        assert_eq!((c.e.som_do_pc, c.e.microfone), (true, false));
        c.mandar(&format!("clique_em {}; clique_em {}; assenta", t!("PC sound"), t!("Microphone")));
        assert_eq!((c.e.som_do_pc, c.e.microfone), (false, true));
        let depois = Escolha::nova(lisa(64, 40, vec![ret(0.0, 0.0, 64.0, 40.0)]));
        assert_eq!((depois.som_do_pc, depois.microfone), (false, true));
        assert_eq!(c.p.peca(t!("Microphone")).unwrap().1, Estado::Ligado(true));
        c.mandar(&format!("clique_em {}; assenta", t!("Photo")));
        assert!(!c.e.video && c.p.peca(t!("Wait 3 s")).is_some());
    }
    #[test]
    fn no_video_a_escolha_conta_antes_de_gravar() {
        let mut c = Cena::nova();
        c.e.video = true;
        c.mandar("assenta; arrasta 100 100 400 300; passa 500");
        assert_eq!((c.pedidos("contar"), c.pedidos("capturar"), c.pedidos("gravar")), (1, 0, 0));
        // Contando, só resta desistir.
        assert_eq!(c.p.nomes(), [t!("Cancel")]);
        // No programa a janela vira uma pílula pequena; aqui ela não encolhe, e o ponteiro precisa sair de cima.
        c.mandar("rato -50 -50; passa 100");
        assert_eq!(c.p.textos(), ["3"]);
        c.mandar("passa 3000; assenta");
        assert_eq!(c.pedidos("gravar"), 1);
        c.mandar("passa 3000; assenta");
        assert_eq!(c.pedidos("gravar"), 1, "uma gravação só");
        // Desistindo no meio da contagem, nada é gravado.
        let mut c = Cena::nova();
        c.e.video = true;
        c.mandar(&format!("assenta; clique_em {}; passa 500; clique_em {}; passa 3000; assenta", t!("Whole screen"), t!("Cancel")));
        assert_eq!((c.pedidos("contar"), c.pedidos("cancelar"), c.pedidos("gravar")), (1, 1, 0));
    }
    #[test]
    fn um_video_fica_em_um_monitor_so() {
        let (esquerda, direita) = (ret(0.0, 0.0, 900.0, 600.0), ret(900.0, 0.0, 900.0, 600.0));
        let mut c = Cena::de(lisa(1800, 600, vec![esquerda, direita]), 1800.0, 600.0);
        c.e.video = true;
        // O meio do pedaço está à esquerda: o que passa para a direita fica de fora.
        c.mandar("assenta; arrasta 500 100 1100 300");
        let Momento::Contando(_, r) = c.e.momento else { panic!("não começou a contar") };
        assert_eq!(r, ret(500.0, 100.0, 400.0, 200.0));
    }
    #[test]
    fn com_uma_gravacao_em_andamento_so_se_fotografa() {
        let mut c = Cena::nova();
        (c.e.video, c.e.ocupado) = (true, true);
        c.mandar("assenta");
        assert!(c.p.peca(t!("Video")).is_none() && c.p.peca(t!("PC sound")).is_none());
        c.mandar(&format!("clique_em {}", t!("Whole screen")));
        assert_eq!((c.pedidos("capturar"), c.pedidos("contar")), (1, 0));
    }
    #[test]
    fn clicar_arrastar_e_as_teclas() {
        let mut c = Cena::nova();
        // Um clique em uma janela, um arraste e Enter fazem a foto.
        c.mandar("clique 300 200; arrasta 100 100 400 300; tecla enter");
        assert_eq!((c.pedidos("capturar"), c.pedidos("cancelar")), (3, 0));
        // Esc no meio do arraste desiste só do arraste.
        c.mandar("aperta 100 100; rato 400 400; tecla esc; solta 400 400");
        assert_eq!((c.pedidos("capturar"), c.pedidos("cancelar")), (3, 0));
        c.mandar("tecla esc");
        assert_eq!(c.pedidos("cancelar"), 1);
        c.mandar("direito 500 500");
        assert_eq!(c.pedidos("cancelar"), 2);
        // Setas andam com o ponteiro, uma ou dez posições.
        c.mandar("tecla esq; tecla ctrl+cima");
        assert_eq!(c.pedidos("andar"), 2);
        // "C" copia a cor sob o ponteiro e fecha.
        c.mandar("rato 10 10; tecla c");
        assert_eq!(ensaio::tem(), Copiado::Texto(format!("#{:06X}", MARINHO.para_hex())));
        assert_eq!(c.pedidos("cancelar"), 3);
        c.mandar(&format!("clique_em {}", t!("Whole screen")));
        assert_eq!(c.pedidos("capturar"), 4);
    }
    #[test]
    fn guardar_na_pasta_liga_e_desliga() {
        let mut c = Cena::nova();
        let antes = c.e.salvar;
        for esperado in [!antes, antes] {
            c.mandar(&format!("clique_em {}; assenta", t!("Save to folder")));
            assert_eq!((c.e.salvar, guardar::salva_sozinho()), (esperado, esperado));
        }
    }
    #[test]
    fn esperar_fotografa_de_novo_e_da_para_desistir() {
        let mut c = Cena::nova();
        c.mandar(&format!("clique_em {}; passa 500", t!("Wait 3 s")));
        assert_eq!(c.pedidos("esperar"), 1);
        assert_eq!(c.p.nomes(), [t!("Cancel")]);
        assert_eq!(c.e.foto.px.l, 1280);
        c.mandar("passa 3000; assenta");
        assert_eq!((c.e.foto.px.l, c.pedidos("voltar")), (64, 1), "a foto é a de depois da espera");
        assert!(c.p.peca(t!("Whole screen")).is_some());
        // Desistindo no meio da contagem, nada é fotografado.
        let mut c = Cena::nova();
        c.mandar(&format!("clique_em {}; passa 500; clique_em {}", t!("Wait 3 s"), t!("Cancel")));
        assert_eq!((c.pedidos("cancelar"), c.e.foto.px.l), (1, 1280));
    }
    #[test]
    fn a_barra_fica_no_monitor_do_ponteiro() {
        let (esquerda, direita) = (ret(0.0, 0.0, 900.0, 600.0), ret(900.0, 0.0, 900.0, 600.0));
        let mut c = Cena::de(lisa(1800, 600, vec![direita, esquerda]), 1800.0, 600.0);
        for (x, monitor) in [(100.0, esquerda), (1200.0, direita), (300.0, esquerda)] {
            c.mandar(&format!("rato {x} 300; assenta"));
            let (r, _) = c.p.peca(t!("Whole screen")).unwrap();
            assert!(r.x >= monitor.x && r.direita() <= monitor.direita(), "ponteiro em {x}: {r:?}");
        }
    }
    #[test]
    fn o_macaco_nao_derruba_a_escolha() {
        let mut c = Cena::nova();
        c.p.macaco(&mut c.e, 11, 300);
        let mut c = Cena::nova();
        c.e.video = true;
        c.p.macaco(&mut c.e, 12, 300);
    }
}
