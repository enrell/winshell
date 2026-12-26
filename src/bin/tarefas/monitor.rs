//! A tela Monitor: só gráficos, de ponta a ponta. Processador em cima; memória, vídeo, disco e rede embaixo; temperaturas ao lado.
//! O mouse em qualquer gráfico mostra o mesmo momento em todos.
use crate::{faixa::grafico, modelo::*, *};
use winshell::processos::calor::{Calor, Peca};

pub const TEMPOS: [(u32, &str); 3] = [(60, "1 min"), (300, "5 min"), (600, "10 min")];

fn cor_da_peca(p: Peca) -> Cor {
    match p {
        Peca::Processador => AZUL,
        Peca::Video => VERDE,
        Peca::Disco => LARANJA,
    }
}
pub fn em_graus(g: f64) -> String {
    format!("{g:.0} °C")
}
impl Tarefas {
    pub fn monitor(&mut self, q: &mut Quadro, r: Ret) {
        let mut r = r;
        let lado = r.dir(if r.l >= 1000.0 { 300.0 } else { 236.0 });
        let antes = self.apontado.take();
        let alto = (r.a * 0.4).round();
        let meio = ((r.a - alto) / 2.0).round();
        let l = (r.l / 2.0).round();
        for (i, rec) in Recurso::TODOS.into_iter().enumerate() {
            let b = match i {
                0 => ret(r.x, r.y, r.l, alto),
                i => {
                    let (x, y) = ((i - 1) % 2, (i - 1) / 2);
                    let y0 = r.y + alto + y as f32 * meio;
                    ret(r.x + x as f32 * l, y0, if x == 0 { l } else { r.l - l }, if y == 0 { meio } else { r.base() - y0 })
                }
            };
            self.parede(q, b, rec, antes);
        }
        self.temperaturas(q, lado, antes);
        if self.apontado != antes {
            q.animar();
        }
    }

    fn parede(&mut self, q: &mut Quadro, b: Ret, rec: Recurso, atras: Option<f32>) {
        let cor = rec.cor();
        let s = q.tocar(id(("parede", rec)), b, Papel::Botao, &tf!("{}: see who's using it"; rec.nome()));
        let g = q.liga(id(("parede g", rec)), s.sobre, FIRME);
        q.d.ret(b, Cor::hex(0x131318).misturar(cor, 0.12 + 0.05 * g));
        if s.clicou {
            self.escolher(rec);
            self.ver(Vista::Programas);
            q.animar();
        }
        let miolo = b.recuar_xy(16.0, 12.0);
        let nome = Estilo::novo(15.0).forte();
        let Some(ultimo) = self.historia.geral.back().cloned() else {
            q.d.texto(ret(miolo.x, miolo.y, miolo.l, 20.0), rec.nome(), &nome, BRANCO);
            return;
        };
        let teto = if rec == Recurso::Rede { self.teto_da_rede() } else { 100.0 };
        let cabem = self.cabem();
        let area = ret(b.x, miolo.y + 64.0, b.l, (b.base() - miolo.y - 64.0).max(20.0));
        let serie = |f: &dyn Fn(&Geral) -> f64| -> Vec<f32> { self.vistos().map(|m| (f(&m.geral) / teto) as f32).collect() };
        q.recortar(b);
        for k in [0.0, 0.5] {
            q.d.ret(ret(area.x, (area.y + (area.a - 4.0) * k).round() + 2.0, area.l, 1.0), cor.alfa(0.22));
        }
        grafico(q, area, &serie(&|g| rec.geral(g)), cabem, cor.misturar(TINTA, 0.35), cor);
        if rec == Recurso::Rede {
            // Por cima, só o que sai.
            grafico(q, area, &serie(&|g| g.enviando), cabem, cor.alfa(0.0), BRANCO);
        }
        if s.sobre {
            if let Some((x, _)) = q.rato() {
                self.apontado = Some(((b.direita() - x) / b.l).clamp(0.0, 1.0));
            }
        }
        let (m, ha) = self.no_tempo(atras).map_or((ultimo, None), |(m, s)| (m.clone(), Some(s)));
        if let (Some(f), Some(_)) = (atras, ha) {
            let passo = area.l / (cabem - 1) as f32;
            let k = ((f * b.l) / passo).round();
            let x = b.direita() - k * passo;
            let y = area.base() - 1.0 - (rec.geral(&m.geral) / teto).clamp(0.0, 1.0) as f32 * (area.a - 4.0);
            q.d.linha((x, area.y - 4.0), (x, b.base()), BRANCO.alfa(0.8), 1.5);
            q.d.circulo((x, y), 5.0, BRANCO);
        }
        q.soltar();
        // Nome, número e fatos.
        let nome_dito = match ha {
            Some(s) if s > 0 => tf!("{}, {} ago"; rec.nome(), duracao(s)),
            _ => rec.nome().to_string(),
        };
        let nada = rec == Recurso::Gpu && m.geral.gpu.is_none() || rec == Recurso::Disco && m.geral.disco.is_none();
        let valor = if nada { "–".into() } else { rec.texto_geral(rec.geral(&m.geral)) };
        let ev = Estilo::novo(if rec == Recurso::Cpu { 38.0 } else { 30.0 }).negrito();
        q.d.texto(ret(miolo.x, miolo.y - 2.0, miolo.l, 22.0), &nome_dito, &nome, BRANCO);
        q.d.texto(ret(miolo.x, miolo.y + 18.0, miolo.l, 46.0), &valor, &ev, BRANCO);
        let mut c = miolo;
        c.esq(q.d.largura(&valor, &ev).max(q.d.largura(&nome_dito, &nome)).max(100.0) + 28.0);
        if rec == Recurso::Cpu {
            let n = m.geral.nucleos.len().max(1);
            let lb = (c.l * 0.4 / n as f32).clamp(4.0, 13.0).floor();
            if c.l > lb * n as f32 + 130.0 {
                let d = c.dir(lb * n as f32);
                for (i, v) in m.geral.nucleos.iter().enumerate() {
                    let f = ret(d.x + i as f32 * lb, d.y, lb - 2.0, 52.0);
                    q.d.ret(f, cor.alfa(0.25));
                    let h = (f.a * v / 100.0).max(2.0);
                    q.d.ret(ret(f.x, f.base() - h, f.l, h), cor);
                }
                c.dir(20.0);
            }
        }
        let fatos: Vec<(String, String)> = if ha.is_some() {
            m.maiores[rec as usize].iter().map(|(n, v)| (n.clone(), if rec == Recurso::Rede { if *v == 1.0 { t!("1 connection").into() } else { tf!("{} connections"; format_args!("{v:.0}")) } } else { rec.texto(*v) })).collect()
        } else {
            self.fatos(rec, &m.geral)
        };
        let colunas = ((c.l + 14.0) / 118.0).floor().max(0.0) as usize;
        let largo = ((c.l + 14.0) / fatos.len().clamp(1, colunas.max(1)) as f32).min(170.0);
        for (i, (r, v)) in fatos.iter().take(colunas).enumerate() {
            let x = c.x + i as f32 * largo;
            // A linha branca do gráfico da rede é o que sai.
            let marca = if rec == Recurso::Rede && ha.is_none() && r == t!("Uploading") { 16.0 } else { 0.0 };
            if marca > 0.0 {
                q.d.caixa(ret(x, c.y + 8.0, 11.0, 3.0), 1.5, BRANCO);
            }
            q.d.texto(ret(x + marca, c.y - 1.0, largo - 14.0 - marca, 20.0), r, &Estilo::novo(13.0), BRANCO.alfa(0.78));
            q.d.texto(ret(x, c.y + 20.0, largo - 14.0, 22.0), v, &Estilo::novo(15.0).forte(), BRANCO);
        }
        q.marca_foco(&Resposta { ret: b.recuar(4.0), ..s }, 2.0);
    }
    /// O momento apontado e há quantos segundos foi. `f` vai de 0 (agora) a 1 (o começo do gráfico).
    fn no_tempo(&self, f: Option<f32>) -> Option<(&Momento, u64)> {
        let k = (f? * (self.cabem() - 1) as f32).round() as usize;
        let g = &self.historia.geral;
        let m = g.get(g.len().checked_sub(1 + k)?)?;
        Some((m, (g.back()?.quando - m.quando).round().max(0.0) as u64))
    }

    fn temperaturas(&mut self, q: &mut Quadro, r: Ret, atras: Option<f32>) {
        let t = q.t;
        let mut c = r.recuar_xy(18.0, 12.0);
        let topo = c.topo(38.0);
        q.d.texto(ret(topo.x, topo.y - 2.0, topo.l, 26.0), t!("Temperatures"), &Estilo::novo(17.0).negrito(), t.texto);
        let Some(ultimo) = self.historia.geral.back() else { return };
        let pecas = ultimo.geral.calores.clone();
        let sem_cpu = !pecas.iter().any(|p| p.peca == Peca::Processador) && ultimo.quando - self.monitor_desde > 8.0;
        let frase = if pecas.is_empty() { t!("No part of this PC reported its temperature.") } else { t!("The processor didn't answer. It needs the PawnIO driver, or MSI Afterburner open.") };
        let e = Estilo::novo(13.0).linhas();
        let aviso = if sem_cpu { q.d.altura(frase, &e, c.l) + 22.0 } else { 0.0 };
        let cada = ((c.a - aviso) / pecas.len().max(1) as f32).clamp(118.0, 168.0).floor();
        let total = cada * pecas.len() as f32 + aviso;
        let rola = q.rolar(id("temperaturas"), c, total);
        q.recortar(c);
        let momento = self.no_tempo(atras).map(|m| &m.0.geral.calores);
        for (i, p) in pecas.iter().enumerate() {
            let b = ret(c.x, c.y + i as f32 * cada - rola, c.l, cada - 14.0);
            if b.base() < c.y || b.y > c.base() {
                continue;
            }
            self.peca(q, b, p, momento.map(|m| m.iter().find(|x| mesma(x, p))));
        }
        if sem_cpu {
            q.d.texto(ret(c.x, c.y + cada * pecas.len() as f32 - rola + 6.0, c.l, aviso), frase, &e, t.fraco);
        }
        q.soltar();
        q.barra_rolagem(id("temperaturas"), ret(r.x, c.y, r.l, c.a));
    }
    /// `naquele`: o momento apontado, e a leitura desta peça nele, se houve.
    fn peca(&self, q: &Quadro, b: Ret, p: &Calor, naquele: Option<Option<&Calor>>) {
        let t = q.t;
        let cor = cor_da_peca(p.peca);
        let serie: Vec<Option<f64>> = self.vistos().map(|m| m.geral.calores.iter().find(|x| mesma(x, p)).map(|x| x.graus)).collect();
        let agora = naquele.unwrap_or(Some(p));
        let perto = agora.and_then(|a| a.limite.map(|l| l - a.graus)).unwrap_or(99.0);
        let quente = if perto <= 0.0 { Some((t!("too hot"), CORAL)) } else if perto <= 10.0 { Some((t!("hot"), AMARELO)) } else { None };
        let e = Estilo::novo(26.0).negrito();
        let graus = agora.map_or("–".into(), |a| em_graus(a.graus));
        let l = q.d.largura(&graus, &e) + 8.0;
        q.d.texto(ret(b.direita() - l, b.y - 2.0, l, 36.0), &graus, &e.direita(), quente.map_or(t.texto, |x| x.1));
        let nome = ret(b.x, b.y, b.l - l - 8.0, 20.0);
        q.d.texto(nome, p.peca.nome(), &Estilo::novo(14.0).forte(), t.texto);
        let mut sub = if p.peca == Peca::Processador { String::new() } else { p.nome.clone() };
        if let Some((x, _)) = quente {
            sub = x.into();
        }
        q.d.texto(ret(b.x, b.y + 19.0, nome.l, 18.0), &sub, &Estilo::novo(12.0), quente.map_or(t.fraco, |x| x.1));
        let maior = serie.iter().flatten().copied().fold(p.graus, f64::max);
        let pe = match p.giros {
            Some(g) => tf!("Highest {}, fan at {g} rpm", g; em_graus(maior)),
            None => tf!("Highest {}"; em_graus(maior)),
        };
        q.d.texto(ret(b.x, b.base() - 18.0, b.l, 18.0), &pe, &Estilo::novo(12.0), t.fraco);
        let area = ret(b.x, b.y + 42.0, b.l, (b.a - 66.0).max(12.0));
        q.d.ret(area, Cor::hex(0x131318).misturar(cor, 0.14));
        // De 20 °C ao limite da peça. Onde faltou leitura, falta gráfico.
        let teto = p.limite.unwrap_or(100.0);
        let cabem = self.cabem();
        let passo = area.l / (cabem - 1) as f32;
        let mut fim = serie.len();
        for trecho in serie.split(Option::is_none).rev() {
            if !trecho.is_empty() {
                let v: Vec<f32> = trecho.iter().flatten().map(|g| ((g - 20.0) / (teto - 20.0)) as f32).collect();
                let depois = (serie.len() - fim) as f32 * passo;
                let n = ((area.l - depois) / passo) as usize + 1;
                if n >= 2 {
                    grafico(q, ret(area.x, area.y, (n - 1) as f32 * passo, area.a), &v, n, cor.misturar(TINTA, 0.35), cor);
                }
            }
            fim = fim.saturating_sub(trecho.len() + 1);
        }
    }
}
fn mesma(a: &Calor, b: &Calor) -> bool {
    a.peca == b.peca && a.nome == b.nome
}
