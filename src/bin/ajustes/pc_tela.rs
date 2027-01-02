//! Página Sistema: as peças do PC em um desenho só, cada uma com o que está em uso agora.
use crate::{
    pc::{Disco, Espera, Estado as Pc},
    pecas::*,
    *,
};
use winshell::ui::*;

fn curto(n: &str) -> String {
    let mut t = n.replace("(R)", "").replace("(TM)", "").replace("(r)", "").replace("(tm)", "");
    for r in ["Intel ", "AMD ", "NVIDIA ", "GeForce ", "12th Gen ", "13th Gen ", "14th Gen ", " CPU", " Processor", " Graphics"] {
        t = t.replace(r, " ");
    }
    let t = t.split('@').next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        n.trim().into()
    } else {
        t
    }
}
fn minutos(m: u32) -> String {
    if m % 60 == 0 {
        tf!("in {}"; plural(m as usize / 60, t!("hour"), t!("hours")))
    } else {
        tf!("in {} min"; m)
    }
}
fn espera(e: Espera) -> String {
    match (e.tela, e.suspender) {
        (0, 0) => t!("the screen and the PC always stay on").into(),
        (t, 0) => tf!("the screen turns off {} and the PC never sleeps"; minutos(t)),
        (0, s) => tf!("the screen always stays on and the PC sleeps {}"; minutos(s)),
        (t, s) => tf!("the screen turns off {}, the PC sleeps {}"; minutos(t), minutos(s)),
    }
}
/// Dia, mês e ano de um instante em segundos desde 1970.
fn data(s: u32) -> String {
    let z = s as i64 / 86400 + 719468;
    let e = z.div_euclid(146097);
    let d = z.rem_euclid(146097);
    let a = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let k = d - (365 * a + a / 4 - a / 100);
    let p = (5 * k + 2) / 153;
    let m = if p < 10 { p + 3 } else { p - 9 };
    let n = [t!("January"), t!("February"), t!("March"), t!("April"), t!("May"), t!("June"), t!("July"), t!("August"), t!("September"), t!("October"), t!("November"), t!("December")];
    tf!("{1} {0}, {2}"; k - (153 * p + 2) / 5 + 1, n[(m - 1).clamp(0, 11) as usize], a + e * 400 + i64::from(m <= 2))
}
fn livre(d: &Disco) -> String {
    tf!("{} free of {}{}"; tamanho(d.livre as f64), tamanho(d.total as f64), match d.rapido {
            Some(true) => " · SSD",
            Some(false) => t!(" · hard drive"),
            None if d.removivel => t!(" · removable"),
            None => "",
        })
}
fn nome_do_disco(d: &Disco) -> String {
    if d.nome.is_empty() {
        tf!("Disk {}"; d.letra)
    } else {
        format!("{} ({})", d.nome, d.letra)
    }
}

impl Ajustes {
    pub fn resumo_pc(&self) -> String {
        let Some(e) = &self.d.pc else { return String::new() };
        let livre = e.discos.iter().find(|d| d.sistema).map(|d| tf!("{} free"; tamanho(d.livre as f64)));
        let gb = format!("{} GB", (e.memoria as f64 / 1073741824.0).ceil());
        livre.map_or(gb.clone(), |l| format!("{gb} · {l}"))
    }
    /// Memória usada e total, agora. É uma chamada instantânea; a cada 2 segundos basta.
    fn uso_da_memoria(&self, q: &mut Quadro) -> (u64, u64) {
        if self.modo == Modo::Exemplo {
            return (12 << 30, 32 << 30);
        }
        if q.janela_ativa() {
            q.acordar_em(2.0);
        }
        pc::memoria()
    }

    pub fn palco_pc(&mut self, q: &mut Quadro, r: Ret) {
        let Some(e) = self.d.pc.clone() else {
            em_espera(q, r, t!("Looking at this PC's parts…"), TINTA);
            return;
        };
        let z = (r.l / 860.0).min(r.a / 318.0);
        let (usada, total) = self.uso_da_memoria(q);
        let discos: Vec<&Disco> = e.discos.iter().take(if r.l < 700.0 { 2 } else { 3 }).collect();
        let pentes = e.pentes.len().clamp(1, 4);
        let (lc, lm, lv, ld) = (124.0, pentes as f32 * 36.0 - 10.0, if e.placas.is_empty() { 0.0 } else { 188.0 }, discos.len() as f32 * 74.0 - 14.0);
        let partes = [lc, lm.max(96.0), lv, ld.max(96.0)];
        let n = partes.iter().filter(|l| **l > 0.0).count() as f32;
        let vao = ((r.l / z - 80.0 - partes.iter().sum::<f32>()) / (n - 1.0).max(1.0)).clamp(18.0, 64.0);
        let mut x = r.meio().0 - (partes.iter().sum::<f32>() + vao * (n - 1.0)) * z / 2.0;
        let topo = r.y + (74.0 * z).max(54.0 * r.a / self.cheio.max(1.0));
        let raio = q.t.raio(10.0) * z;
        let forte = Estilo::novo((16.0 * z).max(13.5)).forte().centro();
        let fino = Estilo::novo((14.0 * z).max(12.5)).centro();
        let mut ir = None;
        let mut peca = |q: &mut Quadro, k: &'static str, l: f32, nome: &str, sub: &str, foco: bool| -> Ret {
            let c = ret(x, topo, l * z, 132.0 * z);
            x += (l + vao) * z;
            let s = q.tocar(id(("peca", k)), ret(c.x - 8.0, c.y - 10.0, c.l + 16.0, c.a + 72.0), Papel::Botao, &format!("{nome}: {sub}"));
            q.dica(&s, t!("See details"));
            if s.clicou {
                ir = Some(k);
            }
            let g = q.mola(
                id((s.id, "g")),
                if s.segura {
                    0.96
                } else if s.sobre {
                    1.04
                } else {
                    1.0
                },
                SALTO,
            );
            if s.foco && foco {
                q.d.contorno(s.ret, 12.0, TINTA, 3.0);
            }
            let lt = (l + vao - 8.0) * z;
            let t = ret(c.meio().0 - lt / 2.0, c.base() + 14.0 * z, lt, 22.0);
            q.d.texto(t, nome, &forte, TINTA);
            q.d.texto(ret(t.x, t.base(), t.l, 20.0), sub, &fino, TINTA);
            q.d.transformar(c.meio(), g, 0.0, (0.0, 0.0));
            c
        };
        let foco = self.por_teclado;
        // Processador: um chip com as perninhas e o número de núcleos.
        let c = peca(q, "processador", lc, t!("Processor"), &curto(&e.processador), foco).centro(112.0 * z, 112.0 * z);
        for i in 0..5 {
            let p = c.x + (18.0 + i as f32 * 17.0) * z;
            q.d.caixa(ret(p, c.y - 9.0 * z, 8.0 * z, c.a + 18.0 * z), 3.0 * z, TINTA);
            let p = c.y + (18.0 + i as f32 * 17.0) * z;
            q.d.caixa(ret(c.x - 9.0 * z, p, c.l + 18.0 * z, 8.0 * z), 3.0 * z, TINTA);
        }
        q.d.caixa(c, raio, TINTA);
        let d = c.recuar(18.0 * z);
        q.d.caixa(d, raio * 0.6, BRANCO);
        q.d.texto(
            ret(d.x, d.y + 8.0 * z, d.l, 40.0 * z),
            &if e.nucleos > 0 { e.nucleos.to_string() } else { "–".into() },
            &Estilo::novo(34.0 * z).negrito().centro(),
            TINTA,
        );
        q.d.texto(ret(d.x, d.y + 46.0 * z, d.l, 18.0 * z), t!("cores"), &Estilo::novo(13.0 * z).centro(), TINTA);
        q.d.fim_transformar();
        // Memória: cada pente enche com o que está em uso.
        let parte = if total > 0 { usada as f32 / total as f32 } else { 0.0 };
        let sub = tf!("{} of {} GB"; numero(usada as f64 / 1073741824.0, 0), (e.memoria as f64 / 1073741824.0).ceil());
        let c = peca(q, "memoria", lm.max(96.0), t!("Memory"), &sub, foco);
        let c = c.centro(lm * z, c.a);
        let v = q.mola(id("memoria usada"), parte, FIRME);
        for i in 0..pentes {
            let p = ret(c.x + i as f32 * 36.0 * z, c.y, 26.0 * z, c.a);
            q.d.caixa(p, raio * 0.6, TINTA);
            let d = p.recuar(4.0 * z);
            let a = d.a * v;
            q.d.caixa(ret(d.x, d.base() - a, d.l, a), raio * 0.4, BRANCO);
        }
        q.d.fim_transformar();
        if let Some(p) = e.placas.first() {
            let c = peca(q, "video", lv, if e.placas.len() > 1 { t!("Graphics cards") } else { t!("Graphics card") }, &curto(&p.nome), foco);
            let c = c.centro(lv * z, 96.0 * z);
            q.d.caixa(ret(c.x + 20.0 * z, c.base() - 4.0, 96.0 * z, 14.0 * z), 3.0 * z, TINTA);
            q.d.caixa(c, raio, TINTA);
            for i in 0..2 {
                let m = (c.x + (50.0 + 88.0 * i as f32) * z, c.meio().1);
                q.d.circulo(m, 35.0 * z, BRANCO);
                for k in 0..6 {
                    q.d.arco(m, 21.0 * z, k as f32 / 6.0, k as f32 / 6.0 + 0.055, TINTA, 13.0 * z);
                }
                q.d.circulo(m, 8.5 * z, TINTA);
            }
            q.d.fim_transformar();
        }
        // Discos: o branco é o que já está ocupado.
        if !discos.is_empty() {
            let s = discos.iter().find(|d| d.sistema).unwrap_or(&discos[0]);
            let sub = tf!("{} free"; tamanho(s.livre as f64));
            let c = peca(q, "discos", ld.max(96.0), if discos.len() > 1 { t!("Disks") } else { t!("Disk") }, &sub, foco);
            let c = c.centro(ld * z, c.a);
            for (i, d) in discos.iter().enumerate() {
                let p = ret(c.x + i as f32 * 74.0 * z, c.y, 60.0 * z, c.a);
                q.d.caixa(p, raio, TINTA);
                let m = p.recuar(6.0 * z);
                let v = q.mola(id(("disco cheio", &d.letra)), d.cheio(), FIRME).clamp(0.0, 1.0);
                q.d.camada(m, raio * 0.6, 1.0);
                q.d.ret(ret(m.x, m.base() - m.a * v, m.l, m.a * v), if d.cheio() > 0.9 { CORAL } else { BRANCO });
                q.d.fim_camada();
                let e = Estilo::novo(18.0 * z).negrito().centro();
                let t = ret(p.x, p.base() - 40.0 * z, p.l, 26.0 * z);
                q.d.texto(t, &d.letra, &e, if d.cheio() > 0.25 { TINTA } else { BRANCO });
            }
            q.d.fim_transformar();
        }
        if let Some(k) = ir {
            self.ir(Pagina::Pc, k);
        }
    }

    pub fn linhas_pc(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(e) = self.d.pc.clone() else {
            return;
        };
        let c = q.largura_botao(t!("Rename in Windows"));
        let li = l.linha(q, "aparelho", &e.nome, if e.modelo.is_empty() { t!("Name of this PC") } else { &e.modelo }, c);
        if l.botao(q, &li, t!("Rename in Windows")) {
            self.pedir(Acao::Abrir("ms-settings:about".into()));
        }
        let ghz = if e.mhz > 0 { format!(" · {} GHz", numero(e.mhz as f64 / 1000.0, 1)) } else { String::new() };
        l.linha(
            q,
            "processador",
            t!("Processor"),
            &if e.nucleos == 0 {
                t!("Windows didn't say").into()
            } else {
                format!(
                    "{}\n{} · {}{ghz}",
                    e.processador.trim(),
                    plural(e.nucleos, t!("core"), t!("cores")),
                    plural(e.fios, t!("thread"), t!("threads"))
                )
            },
            0.0,
        );
        let (usada, total) = self.uso_da_memoria(q);
        let gb = 1073741824.0;
        let pentes = if e.pentes.is_empty() { String::new() } else { tf!(" in {}"; plural(e.pentes.len(), t!("stick"), t!("sticks"))) };
        let ritmo = if e.ritmo > 0 { format!(", {} MT/s", e.ritmo) } else { String::new() };
        let li = l.linha(q, "memoria", t!("Memory"), &format!("{} GB{pentes}{ritmo}", (e.memoria as f64 / gb).ceil()), 250.0);
        if let Some(v) = l.vista() {
            v.foca = 0;
        }
        uso(q, li.ctl, &tf!("{} in use"; tamanho(usada as f64)), usada as f32 / total.max(1) as f32);
        for (i, p) in e.placas.iter().enumerate() {
            let t = if p.memoria as f64 >= gb { tf!("{} GB of its own"; (p.memoria as f64 / gb).round()) } else { String::new() };
            let f = Ficha {
                titulo: &p.nome,
                sub: if i == 0 { t!("Graphics card") } else { t!("Another graphics card") },
                controle: if t.is_empty() { 0.0 } else { 120.0 },
                ..Default::default()
            };
            let li = if i == 0 { l.por(q, "video", f) } else { l.por(q, ("video", i), f) };
            l.valor(q, &li, &t);
        }
        self.linhas_disco(q, l, &e);
        l.grupo(q, "Windows", "");
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(
            q,
            "versao",
            &format!("{} {}", e.edicao, e.versao),
            &tf!("Build {}{}{}"; e.compilacao, if e.arquitetura.is_empty() { String::new() } else { format!(" · {}", e.arquitetura) }, e.instalado.map(|s| tf!(" · installed on {}"; data(s))).unwrap_or_default()),
            c,
        );
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:about".into()));
        }
        let s = if self.modo == Modo::Exemplo { 98_400 } else { pc::ligado_ha() };
        l.linha(q, "ligado", t!("On for"), &pc::duracao(s), 0.0);
        if let Some(b) = &e.bateria {
            let t = match (b.tomada, b.carregando, b.resta) {
                (_, true, _) => t!("Charging").into(),
                (true, ..) => t!("Plugged in").to_string(),
                (_, _, Some(m)) => tf!("{} left"; pc::duracao(m as u64 * 60)),
                _ => t!("On battery").into(),
            };
            let li = l.linha(q, "bateria", t!("Battery"), &t, 250.0);
            if let Some(v) = l.vista() {
                v.foca = 0;
            }
            uso(q, li.ctl, &format!("{}%", b.carga), b.carga as f32 / 100.0);
        }
        let mut t = format!("{}{}", if e.bateria.is_some() { t!("Plugged in, ") } else { "" }, espera(e.tomada));
        if e.bateria.is_some() {
            t += &tf!(". On battery, {}"; espera(e.na_bateria));
        }
        let mut t: String = t.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default() + &t.chars().skip(1).collect::<String>();
        if !e.plano.is_empty() {
            t += &tf!(". Plan: {}"; e.plano);
        }
        let c = q.largura_botao(t!("Change in Windows"));
        let li = l.linha(q, "energia", t!("Power and sleep"), &t, c);
        if l.botao(q, &li, t!("Change in Windows")) {
            self.pedir(Acao::Abrir("ms-settings:powersleep".into()));
        }
        let c = q.largura_botao(t!("Copy"));
        let li = l.linha(q, "copiar", t!("Copy PC information"), t!("To paste into a request for help. No serial numbers or account data."), c);
        if l.botao(q, &li, t!("Copy")) {
            let t = pc::resumo(&e, self.d.telas.as_deref().unwrap_or_default());
            self.pedir(Acao::Copiar(t, t!("Information copied")));
        }
        l.grupo(q, "winshell", "");
        let c = q.largura_botao(t!("Check now"));
        let li = l.linha(q, "versao-winshell", &tf!("Version {}"; winshell::atualizacao::Versao::atual()), t!("Asks GitHub which one is the latest"), c);
        if l.botao(q, &li, t!("Check now")) {
            self.pedir(Acao::ProcurarVersao);
        }
        let li = l.linha(q, "novidades", t!("Tell me about new versions"), t!("Checks GitHub once a day and shows a button in the bar. Nothing is downloaded until you say yes."), 54.0);
        if l.chave(q, &li, t!("Tell me about new versions"), self.avisa_versao) {
            self.pedir(Acao::AvisarVersao(!self.avisa_versao));
        }
    }
    fn linhas_disco(&mut self, q: &mut Quadro, l: &mut Linhas, e: &Pc) {
        l.grupo(q, t!("Disks"), "");
        if e.discos.is_empty() {
            l.recado(q, t!("Windows didn't show any disk."));
        }
        for (i, d) in e.discos.iter().enumerate() {
            let medida = self.d.uso.clone().filter(|u| u.letra == d.letra);
            let lendo = medida.as_ref().is_some_and(|u| u.lendo);
            let b = if lendo {
                t!("Stop")
            } else if medida.is_some() {
                t!("Hide")
            } else {
                t!("What takes space")
            };
            let lb = q.largura_botao(t!("What takes space"));
            let nome = nome_do_disco(d);
            let sub = livre(d);
            let f = Ficha { titulo: &nome, sub: &sub, controle: lb + 176.0, ..Default::default() };
            let li = if i == 0 { l.por(q, "discos", f) } else { l.por(q, ("disco", &d.letra), f) };
            let v = q.mola(id(("barra do disco", &d.letra)), d.cheio(), FIRME);
            trilho(q, li.ctl.esq_de(160.0).centro(160.0, 8.0), v, if d.cheio() > 0.9 { q.t.erro } else { q.t.destaque });
            if l.botao(q, &li, b) {
                if lendo {
                    self.d.uso = None;
                    self.pedir(Acao::Medir(None));
                } else if medida.is_some() {
                    self.d.uso = None;
                } else {
                    self.d.uso = Some(ocupacao::Estado { letra: d.letra.clone(), lendo: true, ..Default::default() });
                    self.pedir(Acao::Medir(Some((d.letra.clone(), d.sistema))));
                }
            }
            if let Some(u) = medida {
                self.partes_do_disco(q, l, d, &u);
            }
        }
        let c = q.largura_botao(t!("Clean up in Windows"));
        let li = l.linha(q, "limpeza", t!("Free up space"), t!("Temporary files, recycle bin and update leftovers. You choose what goes."), c);
        if l.botao(q, &li, t!("Clean up in Windows")) {
            self.pedir(Acao::Abrir("ms-settings:storagesense".into()));
        }
    }
    /// As pastas que mais pesam, em barras. Tocar em uma abre a pasta.
    fn partes_do_disco(&mut self, q: &mut Quadro, l: &mut Linhas, d: &Disco, u: &ocupacao::Estado) {
        let mut p = u.partes.clone();
        p.sort_by_key(|p| std::cmp::Reverse(p.bytes));
        p.truncate(12);
        let usado = (d.total - d.livre.min(d.total)).max(1);
        let t = q.t;
        let visto: u64 = u.partes.iter().map(|p| p.bytes).sum();
        let maior = p.first().map_or(1, |p| p.bytes).max(1);
        l.vao(10.0);
        for x in &p {
            let r = ret(l.r.x, l.y, l.r.l, 38.0);
            l.vao(38.0);
            if r.cruza(&l.janela).is_none() {
                continue;
            }
            let s = q.tocar(id(("parte", &x.caminho)), r, Papel::Item, &format!("{}, {}", x.nome, tamanho(x.bytes as f64)));
            let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
            q.d.caixa(r.recuar_xy(-10.0, 1.0), t.raio(8.0), t.sobre.alfa(t.sobre.a * g));
            q.marca_foco(&s, t.raio(8.0));
            q.dica(&s, t!("Open this folder"));
            if s.clicou {
                self.pedir(Acao::Abrir(x.caminho.clone()));
            }
            let ln = (r.l * 0.34).min(220.0);
            q.d.texto(r.esq_de(ln), &x.nome, &Estilo::novo(14.0), t.texto);
            let b = ret(r.x + ln + 12.0, r.meio().1 - 5.0, r.l - ln - 112.0, 10.0);
            let v = q.mola(id((s.id, "v")), x.bytes as f32 / maior as f32, FIRME).clamp(0.0, 1.0);
            q.d.caixa(ret(b.x, b.y, (b.l * v).max(4.0), b.a), 5.0, t.destaque);
            q.d.texto(r.dir_de(92.0), &tamanho(x.bytes as f64), &Estilo::novo(14.0).forte().direita(), t.texto);
        }
        let resto = usado.saturating_sub(visto);
        let mut t = if u.lendo {
            t!("Adding up the folders. It may take a few minutes on full disks.").to_string()
        } else if visto == 0 {
            t!("Couldn't read the folders on this disk.").into()
        } else {
            tf!("The folders above add up to {}. Outside them there's {}, such as system files and backups."; tamanho(visto as f64), tamanho(resto as f64))
        };
        if u.fechadas > 0 && !u.lendo {
            t += &if u.fechadas == 1 { t!(" 1 folder couldn't be read.").to_string() } else { tf!(" {} folders couldn't be read."; u.fechadas) };
        }
        l.recado(q, &t);
    }
}
fn trilho(q: &Quadro, r: Ret, v: f32, c: Cor) {
    let raio = r.a / 2.0;
    q.d.caixa(r, raio, q.t.ativo);
    let l = (r.l * v.clamp(0.0, 1.0)).max(if v > 0.0 { r.a } else { 0.0 });
    q.d.caixa(ret(r.x, r.y, l, r.a), raio, c);
}
fn uso(q: &Quadro, r: Ret, t: &str, v: f32) {
    q.d.texto(r.esq_de(r.l - 116.0), t, &Estilo::novo(14.0).forte().direita(), q.t.texto);
    trilho(q, r.dir_de(100.0).centro(100.0, 8.0), v, q.t.destaque);
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn datas() {
        assert_eq!(data(0), "1 de janeiro de 1970");
        assert_eq!(data(951_782_400), "29 de fevereiro de 2000");
        assert_eq!(data(1_735_603_200), "31 de dezembro de 2024");
        assert_eq!(data(1_772_323_200), "1 de março de 2026");
    }
    #[test]
    fn nomes_curtos() {
        assert_eq!(curto("12th Gen Intel(R) Core(TM) i5-12400F CPU @ 2.50GHz"), "Core i5-12400F");
        assert_eq!(curto("NVIDIA GeForce RTX 4060"), "RTX 4060");
        assert_eq!(curto(""), "");
    }
    #[test]
    fn esperas() {
        assert_eq!(espera(Espera { tela: 10, suspender: 0 }), "a tela apaga em 10 min e o PC nunca suspende");
        assert_eq!(espera(Espera { tela: 0, suspender: 60 }), "a tela fica sempre ligada e o PC suspende em 1 hora");
        assert_eq!(espera(Espera { tela: 5, suspender: 120 }), "a tela apaga em 5 min, o PC suspende em 2 horas");
        assert_eq!(espera(Espera { tela: 0, suspender: 0 }), "a tela e o PC ficam sempre ligados");
        assert_eq!(minutos(120), "em 2 horas");
    }
}
