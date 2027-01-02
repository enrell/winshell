//! Página Tela: os monitores aparecem no lugar e na proporção de verdade. Com mais de um, arraste para arrumar.
use crate::{
    brilho::Brilho,
    monitor::{Hdr, Modo, Monitor, Pedido, Topologia},
    pecas::*,
    *,
};
use winshell::ui::*;

#[derive(Default)]
pub struct Mesa {
    /// Saída do monitor que as linhas mostram; vazio é o principal.
    escolhido: String,
    brilho: f64,
    /// Uma leitura do brilho chegou com o dedo na faixa e foi deixada de lado: falta perguntar de novo ao monitor.
    deve_ler: bool,
    /// Uma mudança de imagem foi pedida e ainda não acabou. Fechar a janela agora tem de desfazê-la.
    pub experiencia: bool,
    solto: Option<(String, f32, f32)>,
}
impl Mesa {
    /// O monitor demora a responder: enquanto o dedo está na faixa, a leitura antiga não vale.
    pub fn mexeu(&mut self, agora: f64) {
        self.brilho = agora;
    }
    pub fn mexendo(&self, agora: f64) -> bool {
        self.brilho > 0.0 && agora - self.brilho < QUIETO
    }
    /// Chegou uma leitura: vale já? Com o dedo na faixa ela pode ser de antes do toque, e fica para uma pergunta nova; a de uma recusa vale sempre.
    pub fn leitura(&mut self, recusou: bool, agora: f64) -> bool {
        let vale = recusou || !self.mexendo(agora);
        self.deve_ler = !vale;
        vale
    }
    /// `Some(0)`: a faixa foi solta e é hora de perguntar de novo. Antes disso, quanto falta.
    fn falta_ler(&self, agora: f64) -> Option<f64> {
        self.deve_ler.then(|| (self.brilho + QUIETO - agora).max(0.0))
    }
}
/// Quanto tempo depois do último toque na faixa do brilho o monitor já diz a verdade.
const QUIETO: f64 = 1.0;
/// Escala para os monitores caberem em `r` e o meio deles na área de trabalho.
fn encaixe(ms: &[Monitor], r: Ret) -> (f32, f32, f32) {
    let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for m in ms {
        let (x, y) = (m.x as f32, m.y as f32);
        a = (a.0.min(x), a.1.min(y));
        b = (b.0.max(x + m.atual.l as f32), b.1.max(y + m.atual.a as f32));
    }
    ((r.l / (b.0 - a.0).max(1.0)).min(r.a / (b.1 - a.1).max(1.0)), (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}
fn res(l: u32, a: u32) -> String {
    format!("{l} × {a}")
}

impl Ajustes {
    /// Pergunta o brilho a todos os monitores que se conhece.
    pub fn ler_brilho(&mut self) {
        self.tela.deve_ler = false;
        if let Some(t) = self.d.telas.as_ref().filter(|t| !t.is_empty()) {
            self.pedidos.push(Acao::LerBrilho(t.iter().map(|m| brilho::Tela { saida: m.saida.clone(), punho: m.punho, interna: m.interna }).collect()));
        }
    }
    /// A leitura que chegou no meio de um arraste foi deixada de lado: refaz a pergunta quando a faixa é solta.
    pub fn cuidar_do_brilho(&mut self, q: &mut Quadro) {
        match self.tela.falta_ler(q.agora) {
            Some(s) if s > 0.0 => q.acordar_em(s),
            Some(_) => self.ler_brilho(),
            None => {}
        }
    }
    fn monitor(&self) -> Option<&Monitor> {
        let t = self.d.telas.as_ref()?;
        t.iter().find(|m| m.saida == self.tela.escolhido).or_else(|| t.iter().find(|m| m.principal)).or(t.first())
    }
    pub fn resumo_tela(&self) -> String {
        let Some(t) = &self.d.telas else { return String::new() };
        match t.len() {
            0 => t!("No monitor in sight").into(),
            1 => format!("{}% · {} Hz", t[0].escala, t[0].atual.hz),
            n => tf!("{n} monitors · {} Hz", n; t.iter().find(|m| m.principal).unwrap_or(&t[0]).atual.hz),
        }
    }
    fn escuro(&self, saida: &str) -> f32 {
        match self.d.brilhos.get(saida) {
            Some(Brilho::Valor(v)) => (100 - (*v).min(100)) as f32 / 140.0,
            _ => 0.0,
        }
    }

    pub fn palco_tela(&mut self, q: &mut Quadro, r: Ret) {
        let e = r.a / 318.0;
        let Some(ms) = self.d.telas.clone() else {
            em_espera(q, r, t!("Looking for monitors…"), TINTA);
            return;
        };
        if ms.is_empty() {
            q.d.texto(r, t!("Windows didn't show any monitor"), &Estilo::novo(18.0).negrito().centro(), TINTA);
            return;
        }
        if ms.len() == 1 {
            let m = &ms[0];
            let prop = q.mola(id("monitor proporção"), m.atual.l as f32 / m.atual.a.max(1) as f32, SALTO).max(0.2);
            let a = 230.0 * e;
            let (meio, l) = livre(r, a * prop + 16.0);
            let l = l - 16.0;
            let a = (l / prop).min(a);
            let fora = ret(meio - l / 2.0 - 8.0, r.y + 28.0 * e + 230.0 * e - a, l + 16.0, a + 16.0);
            q.d.ret(ret(meio - 45.0 * e, fora.base() - 2.0, 90.0 * e, 18.0 * e), TINTA);
            q.d.caixa(ret(meio - 90.0 * e, fora.base() + 15.0 * e, 180.0 * e, 8.0 * e), 4.0 * e, TINTA);
            self.vidraca(q, fora, m, e, true, None);
            return;
        }
        let area = ret(r.x + 60.0, r.y + 40.0 * e, r.l - 120.0, r.a - 84.0 * e);
        // As molas andam na medida da área de trabalho: rolar a página não balança o desenho.
        let (z, cx, cy) = encaixe(&ms, area);
        let (cx, cy) = (q.mola(id("monitores x"), cx, SALTO), q.mola(id("monitores y"), cy, SALTO));
        let z = q.mola(id("monitores z"), z / area.a, FIRME) * area.a;
        let m = area.meio();
        let lugar = |x: f32, y: f32, t: Modo| ret(m.0 + (x - cx) * z, m.1 + (y - cy) * z, t.l as f32 * z, t.a as f32 * z).recuar(2.0);
        let atual = self.monitor().map(|m| m.saida.clone()).unwrap_or_default();
        let mut por_cima = None;
        for (i, m) in ms.iter().enumerate() {
            let k = id(("monitor", i));
            let alvo = lugar(m.x as f32, m.y as f32, m.atual);
            let s = q.tocar(k, alvo, Papel::Aba, &format!("{}, {}", m.nome, res(m.atual.l, m.atual.a)));
            q.estado(k, Estado::Escolhido(m.saida == atual));
            if s.apertou || s.clicou {
                self.tela.escolhido = m.saida.clone();
            }
            if s.sobre || s.segura {
                q.cursor(Cursor::Mover);
            }
            q.dica(&s, t!("Drag to arrange, or use Shift and the arrows"));
            let anda = s.arrasta.filter(|(x, y)| x.abs() + y.abs() > 6.0);
            if s.segura {
                self.tela.solto = anda.map(|(x, y)| (m.saida.clone(), x, y));
            }
            if s.soltou {
                if let Some((_, x, y)) = self.tela.solto.take().filter(|d| d.0 == m.saida) {
                    self.arrumar(&ms, i, (m.x + (x / z) as i32, m.y + (y / z) as i32));
                }
            }
            if s.foco {
                for (t, x, y) in [(Tecla::ESQ, -1, 0), (Tecla::DIR, 1, 0), (Tecla::CIMA, 0, -1), (Tecla::BAIXO, 0, 1)] {
                    if q.tecla(t, Mods::SHIFT) {
                        let (l, a) = (m.atual.l as i32, m.atual.a as i32);
                        self.arrumar(&ms, i, (m.x + x * l * 2, m.y + y * a * 2));
                    }
                }
            }
            // Na mão ele segue o ponteiro; solto, desliza até encaixar.
            let (px, py) = anda.unwrap_or_default();
            let jeito = if anda.is_some() { FIRME } else { SALTO };
            let (x, y) = (q.mola(id((k, "x")), m.x as f32 + px / z, jeito), q.mola(id((k, "y")), m.y as f32 + py / z, jeito));
            if anda.is_some() {
                por_cima = Some((i, alvo.mover(px, py)));
                continue;
            }
            let f = lugar(x, y, m.atual);
            self.vidraca(q, f, m, e * 0.8, m.saida == atual, Some(i + 1));
            if s.foco && self.por_teclado {
                q.d.contorno(f.recuar(-4.0), 12.0, TINTA, 3.0);
            }
        }
        if let Some((i, f)) = por_cima {
            self.vidraca(q, f, &ms[i], e * 0.8, true, Some(i + 1));
        }
    }
    fn arrumar(&mut self, ms: &[Monitor], i: usize, para: (i32, i32)) {
        let v = monitor::arranjar(ms, i, para);
        if v.iter().zip(ms).any(|(p, m)| *p != (m.x, m.y)) {
            self.pedir(Acao::Tela(Pedido::Arranjo(ms.iter().zip(v).map(|(m, (x, y))| (m.saida.clone(), x, y)).collect())));
        }
    }
    /// Um monitor: moldura preta e tela clara com o que ele é. O brilho escurece a tela do desenho junto com a de verdade.
    fn vidraca(&self, q: &mut Quadro, f: Ret, m: &Monitor, e: f32, atual: bool, numero: Option<usize>) {
        let b = if numero.is_some() { 5.0 } else { 8.0 };
        q.d.caixa(f, q.t.raio(12.0), TINTA);
        let t = f.recuar(b);
        let raio = q.t.raio(6.0);
        let a = q.mola(id(("claro", &m.saida)), if atual { 1.0 } else { 0.0 }, FIRME);
        q.d.camada(t, raio, 1.0);
        q.d.ret(t, Cor::hex(0xbcd4ff).misturar(BRANCO, a));
        let z = q.mola(id(("escala", &m.saida)), m.escala as f32 / 100.0, SALTO).clamp(0.8, 2.6) * e;
        let x = t.x + (20.0 * e).min(t.l * 0.08);
        let l = t.l - 2.0 * (x - t.x);
        let mut y = t.y + (16.0 * e).min(t.a * 0.1);
        let titulo = Estilo::novo(22.0 * z).negrito();
        q.d.texto(ret(x, y, l, 30.0 * z), &m.nome, &titulo, TINTA);
        y += 32.0 * z;
        q.d.texto(ret(x, y, l, 20.0 * z), &res(m.atual.l, m.atual.a), &Estilo::novo(14.0 * z), TINTA);
        y += 20.0 * z;
        q.d.texto(ret(x, y, l, 20.0 * z), &format!("{} Hz · {}%", m.atual.hz, m.escala), &Estilo::novo(14.0 * z), TINTA);
        y += 32.0 * z;
        if m.principal && numero.is_some() {
            let n = Estilo::novo(13.0 * z).forte().centro();
            let lp = q.d.largura(t!("Main"), &n) + 24.0 * z;
            let c = ret(x, y, lp, 28.0 * z);
            q.d.caixa(c, q.t.raio(8.0) * z, TINTA);
            q.d.texto(c, t!("Main"), &n, BRANCO);
        }
        if let Some(n) = numero {
            q.d.texto(ret(t.x, t.base() - 46.0 * e, t.l - 14.0 * e, 40.0 * e), &n.to_string(), &Estilo::novo(34.0 * e).negrito().direita(), TINTA);
        }
        let esc = q.mola(id(("escuro", &m.saida)), self.escuro(&m.saida), FIRME);
        if esc > 0.0 {
            q.d.ret(t, Cor::hex(0).alfa(esc.min(0.72)));
        }
        q.d.fim_camada();
    }

    pub fn linhas_tela(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(m) = self.monitor().cloned() else {
            if self.d.telas.is_some() {
                l.recado(q, t!("No monitor answered. Check the cable and press F5."));
            }
            return;
        };
        let ms = self.d.telas.clone().unwrap_or_default();
        let s = m.saida.clone();
        if ms.len() > 1 {
            let c = if m.principal { 90.0 } else { q.largura_botao(t!("Make it the main one")) };
            let li = l.linha(
                q,
                "principal",
                &m.nome,
                if m.principal {
                    t!("This is the main monitor: the bar and notifications live here")
                } else {
                    t!("Tap another monitor in the drawing to change its settings")
                },
                c,
            );
            if m.principal {
                l.valor(q, &li, t!("Main"));
            } else if l.botao(q, &li, t!("Make it the main one")) {
                let i = ms.iter().position(|x| x.saida == s).unwrap_or(0);
                let v = monitor::com_principal(&ms, i);
                self.pedir(Acao::Tela(Pedido::Arranjo(ms.iter().zip(v).map(|(m, (x, y))| (m.saida.clone(), x, y)).collect())));
            }
        }
        let c = q.largura_segmentos(&["100%"]).max(q.largura_botao(t!("Change in Windows"))) + 60.0;
        let li = l.linha(q, "escala", t!("Scale"), t!("Size of letters, buttons and icons"), c);
        q.d.texto(li.ctl.esq_de(52.0), &format!("{}%", m.escala), &Estilo::novo(14.0).forte().direita(), q.t.texto);
        if l.botao(q, &li, t!("Change in Windows")) {
            self.pedir(Acao::Abrir("ms-settings:display".into()));
        }
        match self.d.brilhos.get(&s).copied() {
            Some(Brilho::Valor(v)) => {
                let li = l.linha(q, "brilho", t!("Brightness"), if m.interna { t!("Of this device's screen") } else { t!("The monitor obeys through the cable") }, FAIXA);
                if let Some(n) = l.faixa(q, &li, t!("Brightness"), &format!("{v}%"), v as f32 / 100.0) {
                    let n = (n * 100.0).round() as u32;
                    if n != v {
                        self.pedir(Acao::Brilho(s.clone(), n));
                    }
                }
            }
            Some(Brilho::NaoAceita) => {
                l.linha(q, "brilho", t!("Brightness"), t!("This monitor can't be controlled through the cable. Use its own buttons."), 0.0);
            }
            None => {
                l.linha(q, "brilho", t!("Brightness"), t!("Asking the monitor…"), 0.0);
            }
        }
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "noite", t!("Night light"), t!("Warmer colors for the evening. Windows only lets you turn it on from its own screen."), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:nightlight".into()));
        }
        let hz = m.frequencias(m.atual.l, m.atual.a);
        let nomes: Vec<String> = hz.iter().map(|h| format!("{h} Hz")).collect();
        let o: Vec<&str> = nomes.iter().map(|n| n.as_str()).collect();
        let i = hz.iter().position(|h| *h == m.atual.hz).unwrap_or(0);
        let sub = t!("How many times per second the screen is redrawn");
        let modo = |h: u32| Acao::Tela(Pedido::Modo(s.clone(), Modo { hz: h, ..m.atual }));
        if hz.len() < 2 {
            let li = l.linha(q, "hz", t!("Refresh rate"), sub, 90.0);
            l.valor(q, &li, &format!("{} Hz", m.atual.hz));
        } else if hz.len() < 5 {
            let c = q.largura_segmentos(&o);
            let li = l.linha(q, "hz", t!("Refresh rate"), sub, c);
            if let Some(n) = l.segmentos(q, &li, &o, i) {
                self.pedir(modo(hz[n]));
            }
        } else {
            let c = q.largura_seletor(&nomes[i]);
            let li = l.linha(q, "hz", t!("Refresh rate"), sub, c);
            if l.seletor(q, &li, t!("Refresh rate"), &nomes[i]) {
                self.menu = Some(Menu::de_botao(
                    hz.iter().rev().map(|h| ItemMenu::novo(format!("{h} Hz"), modo(*h)).marcado(*h == m.atual.hz)).collect(),
                    li.ctl.centro(li.ctl.l, 40.0),
                ));
            }
        }
        let at = res(m.atual.l, m.atual.a);
        let c = q.largura_seletor(&at);
        let li = l.linha(q, "resolucao", t!("Resolution"), t!("How many dots make up the picture. Goes back on its own if you don't confirm."), c);
        if l.seletor(q, &li, t!("Resolution"), &at) {
            let v: Vec<_> = m.resolucoes().into_iter().filter(|(l, a)| *l >= 800 && *a >= 600 || (*l, *a) == (m.atual.l, m.atual.a)).collect();
            self.menu = Some(Menu::de_botao(
                v.into_iter()
                    .map(|(l, a)| ItemMenu::novo(res(l, a), Acao::Tela(Pedido::Modo(s.clone(), m.modo_para(l, a)))).marcado((l, a) == (m.atual.l, m.atual.a)))
                    .collect(),
                li.ctl.centro(li.ctl.l, 40.0),
            ));
        }
        let g = monitor::nome_do_giro(m.giro);
        let c = q.largura_seletor(g);
        let li = l.linha(q, "orientacao", t!("Orientation"), t!("For screens that rotate"), c);
        if l.seletor(q, &li, t!("Orientation"), g) {
            self.menu = Some(Menu::de_botao(
                (0..4).map(|n| ItemMenu::novo(monitor::nome_do_giro(n), Acao::Tela(Pedido::Girar(s.clone(), n))).marcado(n == m.giro % 4)).collect(),
                li.ctl.centro(li.ctl.l, 40.0),
            ));
        }
        if m.hdr == Hdr::NaoTem {
            l.linha(q, "hdr", "HDR", t!("This monitor doesn't support it"), 0.0);
        } else {
            let on = m.hdr == Hdr::Ligado;
            let li = l.linha(q, "hdr", "HDR", t!("More contrast and color in movies and games made for it"), 54.0);
            if l.chave(q, &li, "HDR", on) {
                self.pedir(Acao::Tela(Pedido::Hdr(s.clone(), !on)));
            }
        }
        let c = q.largura_seletor(t!("Choose"));
        let li = l.linha(
            q,
            "varios",
            t!("Multiple monitors"),
            if ms.len() > 1 {
                t!("Extend, repeat the picture or use just one")
            } else {
                t!("Only one monitor in sight. If you connected another, choose how to use them both.")
            },
            c,
        );
        if l.seletor(q, &li, t!("Multiple monitors"), t!("Choose")) {
            let t = |n: &str, t| ItemMenu::novo(n, Acao::Tela(Pedido::Topologia(t)));
            self.menu = Some(Menu::de_botao(
                vec![
                    t(t!("Extend"), Topologia::Estender),
                    t(t!("Same picture on both"), Topologia::Duplicar),
                    // Os nomes do Windows, porque quem decide qual é cada uma é ele: a do PC não é sempre a principal.
                    t(t!("PC screen only"), Topologia::SoEste),
                    t(t!("Second screen only"), Topologia::SoOutro),
                ],
                li.ctl.centro(li.ctl.l, 40.0),
            ));
        }
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "sem fio", t!("Wireless display"), t!("Send the picture to a TV or projector"), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings-connectabledevices:devicediscovery".into()));
        }
        self.linhas_placa(q, l);
    }
    /// Qual placa de vídeo desenha os programas do winshell.
    fn linhas_placa(&mut self, q: &mut Quadro, l: &mut Linhas) {
        use gpu::Uso;
        let Some(v) = self.d.pc.as_ref().map(|p| p.placas.clone()).filter(|v| !v.is_empty()) else { return };
        l.grupo(q, t!("Graphics card"), t!("Of winshell's own programs"));
        if let [p] = &v[..] {
            let c = q.largura_seletor(&p.nome).max(120.0);
            let li = l.linha(q, "placa", t!("Who draws"), t!("This PC has only one graphics card"), c);
            l.valor(q, &li, &p.nome);
            return;
        }
        let com_tela = v.iter().any(|p| p.com_tela);
        for u in [Uso::Tudo, Uso::Player] {
            let escolhida = self.placas[u as usize].clone();
            let p = escolhida.as_ref().map(|c| v.iter().find(|p| p.chave == *c));
            let (chave, titulo, padrao) =
                if u == Uso::Tudo { ("placa", t!("Who draws"), t!("Automatic|card")) } else { ("placa-player", t!("In the player"), t!("Same as the others")) };
            let (valor, sub) = match p {
                _ if self.testando_placa == Some(u) => (t!("Testing…"), t!("Checking that the card responds before switching")),
                Some(Some(_)) if escolhida.as_ref().is_some_and(|c| self.mudas.contains(c)) => {
                    (padrao, t!("The card you chose stopped responding. Windows chooses until the PC restarts."))
                }
                None if u == Uso::Tudo => (padrao, t!("Windows chooses. The bar and its panels draw on the processor and don't change.")),
                None => (padrao, t!("Video is the heaviest work: a stronger card may help with 4K")),
                Some(None) => (t!("Not found"), t!("The card you chose is no longer in this PC. Windows is choosing.")),
                Some(Some(p)) if com_tela && !p.com_tela => (&p.nome[..], t!("No monitor is connected to it: every picture has to be copied to the other card, which uses more power")),
                Some(Some(p)) => (&p.nome[..], t!("Your monitor is connected to it: the shortest way to the screen")),
            };
            let c = q.largura_seletor(valor);
            let li = l.linha(q, chave, titulo, sub, c);
            if l.seletor(q, &li, titulo, valor) && self.testando_placa.is_none() {
                let mut m = vec![ItemMenu::novo(padrao, Acao::Placa(u, None)).marcado(escolhida.is_none())];
                m.extend(v.iter().map(|p| ItemMenu::novo(p.nome.clone(), Acao::Placa(u, Some(p.chave.clone()))).marcado(escolhida.as_ref() == Some(&p.chave))));
                self.menu = Some(Menu::de_botao(m, li.ctl.centro(li.ctl.l, 40.0)));
            }
        }
    }
    /// Depois de mudar resolução, posição ou giro: sem resposta, volta sozinho.
    pub fn confirmar_tela(&mut self, q: &mut Quadro) {
        let Some((prazo, desde)) = self.d.confirmar else { return };
        let resta = (prazo as f64 - (q.agora - desde)).max(0.0);
        let n = resta.ceil() as usize;
        q.acordar_em((resta - (n as f64 - 1.0)).clamp(0.02, 1.0));
        let t = tf!("If you don't answer, the screen goes back to how it was in {}."; plural(n, t!("second"), t!("seconds")));
        // Sem ver a tela, quem aperta Enter às cegas quer a imagem de volta.
        if let Some(i) = q.dialogo_com(id("confirmar tela"), t!("Does it look good?"), &t, &[(t!("Keep"), Botao::Principal), (t!("Go back"), Botao::Comum)], 1) {
            self.d.confirmar = None;
            self.pedir(Acao::Tela(if i == 0 { Pedido::Manter } else { Pedido::Voltar }));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn m(x: i32, y: i32, l: u32, a: u32) -> Monitor {
        Monitor { x, y, atual: Modo { l, a, hz: 60 }, ..Default::default() }
    }
    #[test]
    fn encaixe_guarda_a_proporcao() {
        let v = [m(0, 0, 1920, 1080), m(-1080, -400, 1080, 1920)];
        let r = ret(100.0, 50.0, 600.0, 200.0);
        let (e, cx, cy) = encaixe(&v, r);
        let (x, y) = (r.meio().0 - cx * e, r.meio().1 - cy * e);
        for m in &v {
            let c = ret(x + m.x as f32 * e, y + m.y as f32 * e, m.atual.l as f32 * e, m.atual.a as f32 * e);
            assert!(c.x >= r.x - 0.1 && c.y >= r.y - 0.1 && c.direita() <= r.direita() + 0.1 && c.base() <= r.base() + 0.1);
        }
        let (e, ..) = encaixe(&[m(0, 0, 0, 0)], r);
        assert!(e.is_finite());
    }
    #[test]
    fn brilho_em_uso() {
        let mut t = Mesa::default();
        assert!(!t.mexendo(0.5));
        t.mexeu(5.0);
        assert!(t.mexendo(5.9) && !t.mexendo(6.1));
    }
    #[test]
    fn leitura_no_meio_do_arraste_e_refeita() {
        let mut t = Mesa::default();
        assert!(t.leitura(false, 9.0) && t.falta_ler(9.0).is_none());
        t.mexeu(10.0);
        // A que vem de uma recusa é a verdade: vale na hora, e não sobra nada a perguntar.
        assert!(t.leitura(true, 10.1) && t.falta_ler(10.1).is_none());
        // As outras podem ser de antes do toque.
        assert!(!t.leitura(false, 10.3));
        assert!((t.falta_ler(10.3).unwrap() - 0.7).abs() < 1e-6);
        // Mexeu de novo: espera mais.
        t.mexeu(10.9);
        assert!(t.falta_ler(11.1).unwrap() > 0.7);
        assert_eq!(t.falta_ler(12.0), Some(0.0));
        assert!(t.leitura(false, 12.1) && t.falta_ler(12.1).is_none());
    }
}
