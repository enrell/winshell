//! Página Digitar falando: ligar, baixar o modelo, as teclas, as línguas, o microfone e quem faz as contas. O palco mostra os gestos: as
//! teclas que você segura, a que você toca e a faixa que aparece enquanto fala.
use crate::{atalhos_tela::Qual, pecas::*, *};
use winshell::{
    atalhos::{Combo, Fixo},
    ui::*,
    voz::{self, nome_da_lingua, nomes, pacotes, Onde, Situacao, Voz, ESPERAS},
};

/// Uma coisa só que muda. Ela vale sobre a configuração de agora: um menu pode ficar aberto enquanto o resto muda por outro lado.
#[derive(Clone, Debug, PartialEq)]
pub enum Muda {
    Ligado(bool),
    /// `None`: descobre sozinho.
    Lingua(Option<String>),
    /// `None`: o do Windows.
    Microfone(Option<String>),
    Onde(Onde),
    Espera(u32),
}
impl Muda {
    fn em(self, c: &mut Voz) {
        match self {
            Muda::Ligado(x) => c.ligado = x,
            Muda::Lingua(x) => c.lingua = x,
            Muda::Microfone(x) => c.microfone = x,
            Muda::Onde(x) => c.onde = x,
            Muda::Espera(x) => c.espera = x,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Mudar(Muda),
    /// `None`: o pacote em uso.
    Baixar(Option<String>),
    Apagar,
}
/// O que a linha de execução do download, ou a que apaga, conta.
pub enum Passo {
    Baixando(f32),
    /// O pacote pedido, ou por que não deu.
    Fim(Option<String>, Result<(), String>),
    Apagou(Result<(), String>),
}
/// Tenta de novo por um tempo: o serviço de voz ainda segura o modelo até saber que foi desligado.
fn insistir(vezes: u32, pausa: std::time::Duration, mut f: impl FnMut() -> std::io::Result<()>) -> Result<(), String> {
    for _ in 1..vezes {
        if f().is_ok() {
            return Ok(());
        }
        std::thread::sleep(pausa);
    }
    f().map_err(|e| e.to_string())
}
pub struct Mesa {
    pub cfg: Voz,
    situacao: Situacao,
    pronto: bool,
    falta: usize,
    ocupa: u64,
    pub baixando: Option<f32>,
    apagando: bool,
}
impl Default for Mesa {
    fn default() -> Self {
        let mut m = Mesa { cfg: Voz::ler(), situacao: Situacao::ler(), pronto: false, falta: 0, ocupa: 0, baixando: None, apagando: false };
        m.conferir();
        m
    }
}
impl Mesa {
    /// `VOZ_EXEMPLO`: novo, baixando ou erro; sem ela, tudo pronto.
    pub fn exemplo() -> Mesa {
        let caso = std::env::var("VOZ_EXEMPLO").unwrap_or_default();
        let novo = caso == "novo" || caso == "baixando";
        let cfg = Voz { ligado: !novo, pacote: Some("en-es-it-pt".into()), ..Default::default() };
        let falhou = (caso == "erro").then(|| "1".to_string());
        let placa = falhou.is_none().then(|| "Intel(R) UHD Graphics 770".to_string());
        Mesa { cfg, situacao: Situacao { placa, driver: None, falhou }, pronto: !novo, falta: 38_016_698, ocupa: 44_155_000, baixando: (caso == "baixando").then_some(0.42), apagando: false }
    }
    #[cfg(test)]
    pub fn de_teste(&mut self, ligado: bool, pronto: bool) {
        (self.cfg.ligado, self.pronto) = (ligado, pronto);
    }
    fn conferir(&mut self) {
        let (d, p) = (voz::pasta(), self.cfg.pacote().0);
        (self.pronto, self.falta, self.ocupa) = (p.pronto(&d), p.falta(&d), voz::ocupa());
    }
}
fn mega(b: usize) -> usize {
    b.div_ceil(1_000_000)
}

impl Ajustes {
    pub fn resumo_voz(&self) -> String {
        let m = &self.voz;
        if m.baixando.is_some() {
            t!("Downloading…").into()
        } else if m.cfg.ligado && m.pronto {
            let (segurar, tocar) = self.teclas_da_voz();
            segurar.or(tocar).map_or(t!("No shortcut").into(), Combo::nome)
        } else {
            t!("Off|voice").into()
        }
    }
    /// As de segurar e as de tocar.
    fn teclas_da_voz(&self) -> (Option<Combo>, Option<Combo>) {
        let f = &self.atalhos.cfg.fixos;
        (f[Fixo::Ditar as usize], f[Fixo::DitarToque as usize])
    }
    /// O disco e o registro são lidos ao entrar na página e ao voltar para a janela, não a cada quadro.
    pub fn ler_voz(&mut self) {
        if self.modo == Modo::Real {
            self.voz = Mesa { baixando: self.voz.baixando, apagando: self.voz.apagando, ..Default::default() };
        }
    }
    fn gravar_voz(&mut self, q: &mut Quadro) {
        let c = self.voz.cfg.clone();
        if self.modo != Modo::Real || escrita::permitido().is_err() {
            return;
        }
        self.voz.conferir();
        q.depois("gravar voz", move |_| {
            c.gravar();
            voz::recado::avisar();
        });
    }
    pub fn fazer_voz(&mut self, q: &mut Quadro, p: Pedido) {
        match p {
            Pedido::Mudar(m) => {
                // Pedir a placa é dizer "tenta de novo".
                if m == Muda::Onde(Onde::Placa) && self.voz.cfg.onde != Onde::Placa && self.voz.situacao.falhou.take().is_some() && self.modo == Modo::Real {
                    let s = self.voz.situacao.clone();
                    q.depois("esquecer a falha", move |_| s.gravar());
                }
                m.em(&mut self.voz.cfg);
                self.gravar_voz(q);
            }
            Pedido::Baixar(nome) => {
                // O grupo que já está em uso não é um pedido.
                if self.voz.baixando.is_some() || self.voz.apagando || nome.as_deref() == Some(self.voz.cfg.pacote().0.nome) {
                    return;
                }
                self.voz.baixando = Some(0.0);
                let Some(m) = self.motor.as_ref().filter(|_| self.modo == Modo::Real && escrita::permitido().is_ok()) else { return };
                let pacote = nome.as_deref().and_then(pacotes::achar).unwrap_or(self.voz.cfg.pacote().0);
                m.canal.rodar(move |c| {
                    let ultimo = std::cell::Cell::new(-1);
                    let r = pacote.baixar(&voz::pasta(), &|q| {
                        // Um aviso por centésimo basta.
                        if ultimo.replace((q * 100.0) as i32) != (q * 100.0) as i32 {
                            c.mandar(Novidade::Voz(Passo::Baixando(q)));
                        }
                    });
                    c.mandar(Novidade::Voz(Passo::Fim(nome, r)));
                });
            }
            Pedido::Apagar => {
                self.voz.cfg.ligado = false;
                self.gravar_voz(q);
                match self.motor.as_ref().filter(|_| self.modo == Modo::Real && escrita::permitido().is_ok()) {
                    Some(m) => {
                        self.voz.apagando = true;
                        m.canal.rodar(|c| {
                            c.mandar(Novidade::Voz(Passo::Apagou(insistir(12, std::time::Duration::from_millis(250), voz::apagar))));
                        });
                    }
                    None => self.passo_da_voz(q, Passo::Apagou(Ok(()))),
                }
            }
        }
    }
    pub fn passo_da_voz(&mut self, q: &mut Quadro, p: Passo) {
        match p {
            Passo::Baixando(v) => self.voz.baixando = Some(v),
            Passo::Fim(nome, r) => {
                self.voz.baixando = None;
                if let Err(e) = r {
                    self.voz.conferir();
                    return self.dizer(q.agora, e, None);
                }
                // Trocar as línguas não liga quem estava desligado de propósito. O primeiro download é para usar.
                let liga = nome.is_none() || self.voz.cfg.ligado || !self.voz.pronto;
                if nome.is_some() {
                    self.voz.cfg.pacote = nome;
                    self.voz.cfg.lingua = None;
                }
                self.voz.cfg.ligado = liga;
                self.gravar_voz(q);
                if self.modo != Modo::Real {
                    self.voz.pronto = true;
                }
                if !liga {
                    return self.dizer(q.agora, t!("The languages are ready. Turn voice typing on to use them"), None);
                }
                let como = match self.teclas_da_voz() {
                    (Some(c), _) => tf!("Voice typing is on: hold {c} and speak", c = c.nome()),
                    (None, Some(c)) => tf!("Voice typing is on: tap {c} and speak", c = c.nome()),
                    (None, None) => t!("Voice typing is on. Choose the keys below").into(),
                };
                self.dizer(q.agora, como, None);
            }
            Passo::Apagou(r) => {
                self.voz.apagando = false;
                // Mesmo sem conseguir, parte do modelo pode ter saído: o que a página mostra vem do disco.
                if self.modo == Modo::Real {
                    self.voz.conferir();
                } else {
                    (self.voz.pronto, self.voz.ocupa) = (false, 0);
                }
                let t = match r {
                    Ok(()) => t!("The voice model was removed").to_string(),
                    Err(e) => tf!("Couldn't remove the voice model: {e}", e),
                };
                self.dizer(q.agora, t, None);
            }
        }
    }

    // Palco ----------------------------------------------------------------------------------------------------------
    pub fn palco_voz(&mut self, q: &mut Quadro, r: Ret) {
        let z = (r.l / 860.0).min(r.a / 318.0).max(0.5);
        let viva = q.liga(id("voz viva"), self.voz.cfg.ligado && self.voz.pronto, FIRME).clamp(0.0, 1.0);
        let (segurar, tocar) = self.teclas_da_voz();
        // Um grupo de teclas por jeito de falar, com o gesto escrito em cima.
        let mut grupos: Vec<(Fixo, &str, &str, Vec<String>)> = vec![];
        for (f, gesto, linha, c) in [(Fixo::Ditar, t!("Hold"), "atalho-ditar", segurar), (Fixo::DitarToque, t!("Tap|key"), "atalho-ditartoque", tocar)] {
            grupos.extend(c.map(|c| (f, gesto, linha, c.partes())));
        }
        if grupos.is_empty() {
            grupos.push((Fixo::Ditar, "", "atalho-ditar", vec!["?".into()]));
        }
        // As teclas encolhem juntas se a janela for estreita.
        let ou = t!("or|keys");
        let largo = |q: &mut Quadro, p: &str, k: f32| (q.d.largura(p, &Estilo::novo(22.0 * k).forte()) + 44.0 * k).max(72.0 * k);
        let mut medir = |k: f32| {
            let v: Vec<Vec<f32>> = grupos.iter().map(|g| g.3.iter().map(|p| largo(q, p, k)).collect()).collect();
            let entre = q.d.largura(ou, &Estilo::novo(16.0 * k).forte()) + 44.0 * k;
            let total = v.iter().map(|l| l.iter().sum::<f32>() + 12.0 * k * (l.len() - 1) as f32).sum::<f32>() + entre * (v.len() - 1) as f32;
            (v, entre, total)
        };
        let total = medir(z).2;
        let (meio, cabe) = livre(r, total);
        let k = z * (cabe / total).min(1.0);
        let (largos, entre, total) = medir(k);
        let (vao, alto) = (12.0 * k, 72.0 * k);
        let y = r.meio().1 - alto + 10.0 * z;
        let e = Estilo::novo(22.0 * k).forte();
        let mut x = meio - total / 2.0;
        let mut mudar = None;
        for (i, ((f, gesto, linha, partes), largos)) in grupos.iter().zip(&largos).enumerate() {
            if i > 0 {
                q.d.texto(ret(x, y, entre, alto), ou, &Estilo::novo(16.0 * k).forte().centro(), TINTA);
                x += entre;
            }
            let l = largos.iter().sum::<f32>() + vao * (partes.len() - 1) as f32;
            q.d.texto(ret(x - entre / 2.0, y - 32.0 * k, l + entre, 24.0 * k), gesto, &Estilo::novo(16.0 * k).forte().centro(), TINTA);
            let nome = format!("{}: {}", f.nome(), t!("Change the keys"));
            let s = q.tocar(id(("teclas da voz", *linha)), ret(x, y, l, alto), Papel::Botao, &nome);
            q.dica(&s, t!("Change the keys"));
            q.marca_foco(&s, q.t.raio(12.0));
            // Apertadas enquanto o mouse está em cima: é o gesto.
            let desce = q.liga(id(("teclas da voz g", *linha)), s.sobre, SALTO);
            for (p, l) in partes.iter().zip(largos) {
                let c = ret(x, y, *l, alto);
                q.d.caixa(c.mover(0.0, 6.0 * k), 12.0 * k, TINTA.alfa(0.20 + 0.45 * viva));
                let c = c.mover(0.0, 5.0 * k * desce);
                q.d.caixa(c, 12.0 * k, TINTA.alfa(0.14).misturar(TINTA, viva));
                q.d.texto(c, p, &e.centro(), TINTA.misturar(BRANCO, viva));
                x += l + vao;
            }
            x -= vao;
            if s.clicou {
                mudar = Some((*f, *linha));
            }
        }
        if let Some((f, linha)) = mudar {
            self.pedir(Acao::Atalho(atalhos_tela::Pedido::Gravar(Qual::Fixo(f))));
            self.ir(Pagina::Voz, linha);
        }
        // A faixa, como ela aparece no pé da tela.
        let dito = Estilo::novo(16.0 * z).meio();
        let t = match self.voz.baixando {
            Some(v) => tf!("Downloading: {}%"; (v * 100.0) as u32),
            None => t!("Speak, and the text goes where the cursor is.").into(),
        };
        let l = (q.d.largura(&t, &dito) + 84.0 * z).min(r.l - 48.0);
        let f = ret(meio - l / 2.0, y + alto + 34.0 * z, l, 54.0 * z);
        q.d.caixa(f, 16.0 * z, TINTA);
        if let Some(v) = self.voz.baixando {
            let v = q.mola(id("voz baixada"), v, FIRME).clamp(0.0, 1.0);
            q.recortar(ret(f.x, f.y, f.l * v, f.a));
            q.d.caixa(f, 16.0 * z, BRANCO.alfa(0.22));
            q.soltar();
        }
        let c = (f.x + 30.0 * z, f.meio().1);
        q.d.circulo(c, 17.0 * z, AMARELO);
        let icone = if self.voz.baixando.is_some() { ic::BAIXAR } else { ic::MICROFONE };
        q.d.icone(icone, ret(c.0 - 17.0 * z, c.1 - 17.0 * z, 34.0 * z, 34.0 * z), 18.0 * z, TINTA);
        q.d.texto(ret(f.x + 60.0 * z, f.y, f.l - 72.0 * z, f.a), &t, &dito, BRANCO);
    }

    // Linhas ---------------------------------------------------------------------------------------------------------
    pub fn linhas_voz(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let c = self.voz.cfg.clone();
        let mudar = |m: Muda| Acao::Voz(Pedido::Mudar(m));
        let (pacote, minha) = c.pacote();

        // Ligar, ou baixar antes.
        let nome = t!("Voice typing");
        if self.voz.apagando {
            l.linha(q, "ligar", nome, t!("Removing the voice model…"), 0.0);
        } else if let Some(v) = self.voz.baixando {
            let li = l.linha(q, "ligar", nome, &tf!("Downloading the voice model: {}%. You can keep using the PC"; (v * 100.0) as u32), 180.0);
            if let Some(v) = l.vista() {
                v.foca = 0;
            }
            q.progresso(li.ctl.centro(li.ctl.l, 6.0), v);
        } else if self.voz.pronto {
            let (segurar, tocar) = self.teclas_da_voz();
            let como = match (segurar.map(Combo::nome), tocar.map(Combo::nome)) {
                (Some(a), Some(b)) => tf!("Hold {a}, or tap {b}, and speak: the text goes where the cursor is. What you say never leaves this PC", a, b),
                (Some(t), None) => tf!("Hold {t}, speak and release: the text goes where the cursor is. What you say never leaves this PC", t),
                (None, Some(t)) => tf!("Tap {t}, speak and tap again: the text goes where the cursor is. What you say never leaves this PC", t),
                (None, None) => t!("Choose the keys below to start").into(),
            };
            let li = l.linha(q, "ligar", nome, &como, 54.0);
            if l.chave(q, &li, nome, c.ligado) {
                self.pedir(mudar(Muda::Ligado(!c.ligado)));
            }
        } else {
            let b = tf!("Download {} MB"; mega(self.voz.falta));
            let w = q.largura_botao(&b);
            let li = l.linha(q, "ligar", nome, t!("Needs a voice model, downloaded once from Hugging Face. After that it works offline: what you say never leaves this PC"), w);
            if l.botao(q, &li, &b) {
                self.pedir(Acao::Voz(Pedido::Baixar(None)));
            }
        }
        self.linha_atalho(q, l, Qual::Fixo(Fixo::Ditar), t!("Hold them to speak and release to write. Esc throws it away"));
        self.linha_atalho(q, l, Qual::Fixo(Fixo::DitarToque), t!("One tap starts and another writes, without holding anything. Esc throws it away"));

        l.grupo(q, t!("What it understands"), "");
        let v = if pacote.linguas.len() > 4 { tf!("{} and {} more"; nome_da_lingua(minha), pacote.linguas.len() - 1) } else { nomes(pacote.linguas) };
        let w = q.largura_seletor(&v);
        let li = l.linha(q, "modelo", t!("Languages"), if c.pacote.is_none() { t!("Chosen from your Windows language. Another group is another download") } else { t!("You chose this group. Another one is another download") }, w);
        if l.seletor(q, &li, t!("Languages"), &v) && self.voz.baixando.is_none() {
            let do_windows = pacotes::do_windows().0;
            let mut m: Vec<(String, &pacotes::Pacote)> = pacotes::TODOS.iter().map(|p| (nomes(p.linguas), p)).collect();
            m.sort_by_key(|x| (x.1 != do_windows, x.0.to_lowercase()));
            let i = |(n, p): (String, &pacotes::Pacote)| {
                let n = if n.chars().count() > 60 { tf!("{} and {} more"; nome_da_lingua(p.linguas[0]), p.linguas.len() - 1) } else { n };
                ItemMenu::novo(&n, Acao::Voz(Pedido::Baixar(Some(p.nome.into())))).marcado(p == pacote)
            };
            self.menu = Some(Menu::de_botao(m.into_iter().map(i).collect(), li.ctl.centro(li.ctl.l, 40.0)));
        }
        if pacote.linguas.len() > 1 {
            let auto = nomes(&pacote.automaticas(minha));
            let fixa = c.lingua.as_deref().filter(|x| pacote.linguas.contains(x));
            let v = fixa.map_or(t!("Automatic").to_string(), nome_da_lingua);
            let w = q.largura_seletor(&v);
            let sub = if fixa.is_some() { t!("Only this one. It gets short phrases right more often").to_string() } else { tf!("{auto}: it finds out which one you're speaking", auto) };
            let li = l.linha(q, "lingua", t!("Language you speak"), &sub, w);
            if l.seletor(q, &li, t!("Language you speak"), &v) {
                let mut m = vec![ItemMenu::novo(&tf!("Automatic: {auto}", auto), mudar(Muda::Lingua(None))).marcado(fixa.is_none())];
                m.extend(pacote.linguas.iter().map(|x| ItemMenu::novo(&nome_da_lingua(x), mudar(Muda::Lingua(Some(x.to_string())))).marcado(fixa == Some(*x))));
                self.menu = Some(Menu::de_botao(m, li.ctl.centro(li.ctl.l, 40.0)));
            }
        }
        let entradas = self.d.som.as_ref().map(|s| s.entradas.clone()).unwrap_or_default();
        let escolhida = entradas.iter().find(|a| Some(&a.id) == c.microfone.as_ref());
        let v = escolhida.map_or(t!("Same as Windows").to_string(), |a| a.nome.clone());
        let w = q.largura_seletor(&v);
        let li = l.linha(q, "microfone", t!("Microphone"), t!("Open only while it's listening"), w);
        if l.seletor(q, &li, t!("Microphone"), &v) {
            let mut m = vec![ItemMenu::novo(t!("Same as Windows"), mudar(Muda::Microfone(None))).marcado(escolhida.is_none())];
            m.extend(entradas.iter().map(|a| ItemMenu::novo(&a.nome, mudar(Muda::Microfone(Some(a.id.clone())))).marcado(escolhida.is_some_and(|e| e.id == a.id))));
            self.menu = Some(Menu::de_botao(m, li.ctl.centro(li.ctl.l, 40.0)));
        }

        l.grupo(q, t!("How it works"), "");
        let o = [t!("Automatic"), t!("Graphics"), t!("Processor")];
        let s = &self.voz.situacao;
        let falhou = s.falhou.is_some() && c.onde == Onde::Automatico && pacote.na_placa;
        let sub = if !pacote.na_placa {
            t!("The model for these languages only runs on the processor").to_string()
        } else if falhou {
            t!("The graphics driver stopped responding, so the processor took over. Choose Graphics to try again").into()
        } else if c.onde == Onde::Processador {
            t!("A little faster on a strong processor, using more of it").into()
        } else if let Some(p) = &s.placa {
            tf!("Using {p}, which leaves the processor free", p)
        } else {
            t!("Uses Intel integrated graphics when there is one, which leaves the processor free").into()
        };
        let w = q.largura_segmentos(&o);
        let li = l.por(q, "onde", Ficha { titulo: t!("Where it runs"), sub: &sub, controle: w, erro: falhou, ..Default::default() });
        if let Some(i) = l.segmentos(q, &li, &o, c.onde as usize) {
            self.pedir(mudar(Muda::Onde([Onde::Automatico, Onde::Placa, Onde::Processador][i])));
        }
        let o = ESPERAS.map(|n| if n == 0 { t!("Never").to_string() } else { tf!("{n} min", n) });
        let o: Vec<&str> = o.iter().map(String::as_str).collect();
        let w = q.largura_segmentos(&o);
        let li = l.linha(q, "espera", t!("Free the memory after"), t!("The model takes about 100 MB while loaded. It comes back as you start to speak"), w);
        if let Some(i) = l.segmentos(q, &li, &o, ESPERAS.iter().position(|n| *n == c.espera).unwrap_or(1)) {
            self.pedir(mudar(Muda::Espera(ESPERAS[i])));
        }
        if self.voz.ocupa > 0 && self.voz.baixando.is_none() && !self.voz.apagando {
            let w = q.largura_botao(t!("Remove"));
            let li = l.linha(q, "apagar", t!("Voice model"), &tf!("{} on this PC. You can download it again"; tamanho(self.voz.ocupa as f64)), w);
            if l.botao(q, &li, t!("Remove")) {
                self.pedir(Acao::Voz(Pedido::Apagar));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::{cell::Cell, io, time::Duration};
    /// O serviço solta o modelo um instante depois de saber que foi desligado: a primeira recusa não é o fim.
    #[test]
    fn insiste_ate_o_modelo_ser_solto() {
        let n = Cell::new(0);
        let preso = |ate: u32| {
            n.set(0);
            let n = &n;
            move || {
                n.set(n.get() + 1);
                if n.get() > ate { Ok(()) } else { Err(io::Error::from(io::ErrorKind::PermissionDenied)) }
            }
        };
        assert!(insistir(5, Duration::ZERO, preso(0)).is_ok() && n.get() == 1);
        assert!(insistir(5, Duration::ZERO, preso(4)).is_ok() && n.get() == 5);
        assert!(insistir(5, Duration::ZERO, preso(5)).is_err_and(|e| !e.is_empty()) && n.get() == 5);
    }
}
