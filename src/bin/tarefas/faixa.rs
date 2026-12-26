//! A faixa de cima: cinco blocos de cor, um por parte do computador. O escolhido abre e manda na lista de baixo.
use crate::{modelo::*, monitor::em_graus, Tarefas};
use winshell::{
    processos::{calor::Peca, *},
    ui::*,
};

const ABERTO: f32 = 3.4;

impl Tarefas {
    pub fn faixa(&mut self, q: &mut Quadro, r: Ret) {
        let t = q.t;
        let abre: [f32; 5] = std::array::from_fn(|i| q.liga(id(("bloco", i)), Recurso::TODOS[i] == self.recurso, FIRME));
        let soma: f32 = abre.iter().map(|a| 1.0 + (ABERTO - 1.0) * a).sum();
        let mut x = r.x;
        for (i, rec) in Recurso::TODOS.into_iter().enumerate() {
            let fim = if i == 4 { r.direita() } else { (x + r.l * (1.0 + (ABERTO - 1.0) * abre[i]) / soma).round() };
            let b = ret(x, r.y, fim - x, r.a);
            x = fim;
            let a = abre[i].clamp(0.0, 1.0);
            let s = q.tocar(id(("bloco tocar", i)), b, Papel::Aba, rec.nome());
            q.estado(s.id, Estado::Escolhido(rec == self.recurso));
            let g = q.liga(id(("bloco g", i)), s.sobre && rec != self.recurso, FIRME);
            let cor = rec.cor();
            let escuro = Cor::hex(0x131318).misturar(cor, 0.12 + 0.10 * g);
            q.d.ret(b, escuro.misturar(cor, a));
            if s.clicou && rec != self.recurso {
                self.escolher(rec);
                q.animar();
            }
            q.recortar(b);
            self.bloco(q, b, rec, a);
            q.soltar();
            if s.foco && q.foco_visivel() {
                q.d.contorno(b.recuar(3.0), 0.0, BRANCO.misturar(TINTA, a), 2.0);
            }
        }
        q.d.ret(ret(r.x, r.base(), r.l, 1.0), t.divisa.alfa(0.0));
    }

    fn bloco(&mut self, q: &mut Quadro, b: Ret, rec: Recurso, a: f32) {
        let cor = rec.cor();
        let tinta = BRANCO.misturar(TINTA, a);
        let miolo = b.recuar_xy(if b.l < 120.0 { 12.0 } else { 16.0 }, 14.0);
        let Some(ultimo) = self.historia.geral.back() else {
            q.d.texto(ret(miolo.x, miolo.y, miolo.l, 20.0), rec.nome(), &Estilo::novo(14.0).forte(), tinta);
            return;
        };
        // Gráfico.
        let alto = b.a * 0.44;
        let area = ret(b.x, b.base() - alto, b.l, alto);
        let teto = if rec == Recurso::Rede { self.teto_da_rede() } else { 100.0 };
        let vistos: Vec<f32> = self.vistos().map(|m| (rec.geral(&m.geral) / teto) as f32).collect();
        let passo = area.l / (self.cabem() - 1) as f32;
        let fundo = cor.misturar(TINTA, 0.10 + 0.14 * a);
        grafico(q, area, &vistos, self.cabem(), fundo, cor.misturar(TINTA, 0.86 * a));
        // Passando o mouse, o bloco aberto conta aquele momento.
        let mut momento = ultimo;
        let mut atras = None;
        if a > 0.9 {
            if let Some((mx, _)) = q.rato().filter(|p| area.contem(*p) && !q.em_modal()) {
                let k = ((area.direita() - mx) / passo).round() as usize;
                if k < vistos.len() {
                    momento = &self.historia.geral[self.historia.geral.len() - 1 - k];
                    atras = Some((ultimo.quando - momento.quando).round() as u64);
                    let x = area.direita() - k as f32 * passo;
                    let y = area.base() - vistos[vistos.len() - 1 - k].clamp(0.0, 1.0) * (area.a - 4.0);
                    q.d.linha((x, area.y - 4.0), (x, area.base()), TINTA, 2.0);
                    q.d.circulo((x, y), 5.0, TINTA);
                }
            }
        }
        // Nome e número.
        let nome = match atras {
            Some(0) => tf!("{} now"; rec.nome()),
            Some(s) => tf!("{} ago|start"; duracao(s)),
            None => rec.nome().to_string(),
        };
        let valor = match rec {
            Recurso::Gpu if momento.geral.gpu.is_none() => "–".into(),
            Recurso::Disco if momento.geral.disco.is_none() => "–".into(),
            _ => rec.texto_geral(rec.geral(&momento.geral)),
        };
        let tam = 24.0 + 14.0 * a;
        let ev = Estilo::novo(tam).negrito();
        let folga = q.d.largura(&valor, &ev);
        let ev = Estilo::novo((tam * (miolo.l * 0.96 / folga.max(1.0)).min(1.0)).max(14.0)).negrito();
        let en = Estilo::novo(14.0).forte();
        let en = Estilo::novo((14.0 * (miolo.l * 0.96 / q.d.largura(&nome, &en).max(1.0)).min(1.0)).max(12.0)).forte();
        let ld = q.d.largura(&valor, &ev).max(q.d.largura(&nome, &en));
        q.d.texto(ret(miolo.x, miolo.y - 2.0, miolo.l, 20.0), &nome, &en, tinta);
        q.d.texto(ret(miolo.x, miolo.y + 19.0, miolo.l, tam + 8.0), &valor, &ev, tinta);
        // Fatos, à direita do número: só no bloco aberto.
        let alfa = ((a - 0.6) / 0.4).clamp(0.0, 1.0);
        let mut c = miolo;
        c.esq(ld.max(116.0) + 24.0);
        if alfa <= 0.0 || c.l < 60.0 {
            return;
        }
        let tinta = tinta.alfa(alfa);
        let rotulo = Estilo::novo(13.0).meio();
        let forte = Estilo::novo(15.0).forte();
        let fatos: Vec<(String, String)> = if atras.is_some() {
            momento.maiores[rec as usize].iter().map(|(n, v)| (n.clone(), rec.texto(*v))).collect()
        } else {
            self.fatos(rec, &momento.geral)
        };
        if rec == Recurso::Cpu && atras.is_none() {
            let n = momento.geral.nucleos.len().max(1);
            let lb = (c.l * 0.42 / n as f32).clamp(3.0, 11.0).floor();
            let l = lb * n as f32;
            if c.l > l + 130.0 {
                let d = c.dir(l);
                let bar = ret(d.x, d.y, d.l, b.a - alto - 26.0);
                for (i, v) in momento.geral.nucleos.iter().enumerate() {
                    let f = ret(bar.x + i as f32 * lb, bar.y, lb - 2.0, bar.a);
                    q.d.ret(f, cor.misturar(TINTA, 0.22).alfa(alfa));
                    let h = (bar.a * v / 100.0).max(2.0);
                    q.d.ret(ret(f.x, f.base() - h, f.l, h), tinta);
                }
                let s = q.tocar(id("nucleos"), bar, Papel::Area, t!("Usage of each core"));
                q.dica(&s, &tf!("Usage of each of the {n} cores", n));
                c.dir(20.0);
            }
        }
        // Colunas de dois andares, quando a altura deixa.
        let andares = if b.a > 170.0 { 2 } else { 1 };
        let cabem = ((c.l + 14.0) / 112.0).floor().max(1.0) as usize;
        let colunas = fatos.len().div_ceil(andares).min(cabem).max(1);
        let l = ((c.l + 14.0) / colunas as f32).min(170.0);
        for (i, (r, v)) in fatos.iter().take(colunas * andares).enumerate() {
            let f = ret(c.x + (i / andares) as f32 * l, c.y + (i % andares) as f32 * 46.0, l - 14.0, 0.0);
            q.d.texto(ret(f.x, f.y - 2.0, f.l, 20.0), r, &rotulo, tinta);
            q.d.texto(ret(f.x, f.y + 17.0, f.l, 22.0), v, &forte, tinta);
        }
    }
    pub fn fatos(&self, rec: Recurso, g: &Geral) -> Vec<(String, String)> {
        let par = |a: &str, b: String| (a.to_string(), b);
        let t = |b: u64| tamanho(b as f64);
        let calor = |p: Peca| g.calores.iter().find(|c| c.peca == p).map(|c| (t!("Temperature").to_string(), em_graus(c.graus)));
        match rec {
            Recurso::Cpu => {
                let mut v = vec![];
                if let Some(x) = g.ghz {
                    v.push(par(t!("Speed"), winshell::idioma::decimal(format!("{x:.2} GHz"))));
                }
                v.extend(calor(Peca::Processador));
                v.push(par(t!("Processes"), self.am.as_ref().map_or(0, |a| a.processos.len()).to_string()));
                v.push(par(t!("Up for"), duracao(g.ligado_ha)));
                v
            }
            Recurso::Memoria => vec![
                par(t!("In use"), t(g.memoria_usada)),
                par(t!("Out of"), t(g.memoria_total)),
                par(t!("Files at hand"), t(g.cache)),
                par(t!("Committed"), t(g.reservada)),
            ],
            Recurso::Gpu => {
                let mut v = vec![];
                v.extend(calor(Peca::Video));
                if let Some(m) = g.gpu_memoria {
                    v.push(par(t!("Graphics card memory"), t(m)));
                }
                if g.gpu.is_none() {
                    v.push(par(t!("No reading"), t!("Windows doesn't say").into()));
                }
                v
            }
            Recurso::Disco => {
                let mut v = vec![par(t!("Reading"), por_segundo(g.lendo)), par(t!("Writing"), por_segundo(g.gravando))];
                v.extend(g.discos.iter().map(|(n, x)| (n.clone(), tf!("{x}% busy", x = format_args!("{x:.0}")))));
                v
            }
            Recurso::Rede => {
                let n: u32 = self.am.as_ref().map_or(0, |a| a.processos.iter().map(|p| p.conexoes).sum());
                vec![par(t!("Downloading"), por_segundo(g.baixando)), par(t!("Uploading"), por_segundo(g.enviando)), par(t!("Connections"), n.to_string()), par(t!("Top of the chart"), por_segundo(self.teto_da_rede()))]
            }
        }
    }
    /// Quantos momentos cabem no gráfico e os que já existem, do mais velho ao mais novo.
    pub fn cabem(&self) -> usize {
        ((self.janela_s as f32 / self.intervalo.as_secs_f32()) as usize).clamp(20, GUARDA)
    }
    pub fn vistos(&self) -> impl Iterator<Item = &Momento> {
        let n = self.historia.geral.len();
        self.historia.geral.range(n.saturating_sub(self.cabem())..)
    }
    pub fn teto_da_rede(&self) -> f64 {
        let m = self.vistos().map(|m| Recurso::Rede.geral(&m.geral)).fold(0.0, f64::max);
        [128e3, 512e3, 1e6, 2e6, 5e6, 1e7, 2e7, 5e7, 1e8, 2e8, 5e8, 1e9].into_iter().find(|t| *t >= m).unwrap_or(m.max(1.0))
    }
}
/// Área cheia com a linha por cima; o mais novo encosta na direita. Valores de 0 a 1.
pub fn grafico(q: &Quadro, r: Ret, v: &[f32], cabem: usize, area: Cor, linha: Cor) {
    if v.len() < 2 || cabem < 2 {
        return;
    }
    let passo = r.l / (cabem - 1) as f32;
    let mut p: Vec<(f32, f32)> = v
        .iter()
        .rev()
        .take(cabem)
        .enumerate()
        .map(|(k, v)| (r.direita() - k as f32 * passo, r.base() - 1.0 - v.clamp(0.0, 1.0) * (r.a - 4.0)))
        .collect();
    let fim = p.last().map_or(r.x, |x| x.0);
    let topo = p.clone();
    p.push((fim, r.base()));
    p.push((r.direita(), r.base()));
    q.d.poligono(&p, area);
    q.d.pontos(&topo, linha, 2.0);
}
