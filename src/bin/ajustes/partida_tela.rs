//! Página Inicialização: a cascata do que abriu na última entrada. Tocar em uma barra liga ou desliga o programa.
use crate::{
    partida::{Como, Estado as Lista, Grupo, Item, Pedido},
    pecas::*,
    *,
};
use winshell::ui::*;

#[derive(Default)]
pub struct Mesa {
    aberta: String,
    tarefas: bool,
    servicos: bool,
}
fn segundos(v: f64) -> String {
    format!("{} s", numero(v, 1))
}
/// O que se mede de cada um, em uma frase.
fn medida(i: &Item) -> String {
    let t = match i.tempo {
        Some(t) => match t.levou {
            Some(l) => tf!("{} to open"; segundos(l)),
            None => tf!("started {} after sign-in"; segundos(t.inicio)),
        },
        None if !i.ativo => t!("Off").into(),
        None => t!("Not measured at the last sign-in").into(),
    };
    match i.memoria {
        Some(m) => tf!("{t} · using {} now", t; tamanho(m as f64)),
        None => t,
    }
}
/// Só dá para virar direto no desenho o que não pede administrador.
fn simples(i: &Item) -> bool {
    matches!(i.como, Como::Marca { raiz: escrita::Raiz::Conta, .. })
}
/// Quem entra na cascata, na ordem em que abriu. Ligado e sem medição vem depois, se couber.
fn cascata(e: &Lista, cabem: usize) -> Vec<&Item> {
    let mut v: Vec<&Item> = e.itens.iter().filter(|i| i.grupo == Grupo::Programa && i.tempo.is_some()).collect();
    let chave = |i: &&Item| i.tempo.map_or(f64::MAX, |t| t.inicio);
    if v.is_empty() {
        v = e.itens.iter().filter(|i| i.grupo == Grupo::Programa && i.ativo).collect();
    } else if v.len() > cabem {
        v.sort_by(|a, b| {
            let p = |i: &Item| i.tempo.and_then(|t| t.levou).unwrap_or(0.0);
            p(b).total_cmp(&p(a))
        });
        v.truncate(cabem);
    }
    v.sort_by(|a, b| chave(a).total_cmp(&chave(b)));
    let sem = e.itens.iter().filter(|i| i.grupo == Grupo::Programa && i.ativo && i.tempo.is_none());
    if v.iter().any(|i| i.tempo.is_some()) {
        v.extend(sem);
    }
    v.truncate(cabem);
    v
}

impl Ajustes {
    pub fn resumo_partida(&self) -> String {
        let p = |n| plural(n, t!("program"), t!("programs"));
        match (&self.d.partida, self.d.contagem) {
            (Some(e), _) => {
                let n = p(e.ligados());
                match e.pronto {
                    Some(s) => format!("{n} · {}", segundos(s)),
                    None => n,
                }
            }
            (None, Some(n)) => p(n),
            _ => String::new(),
        }
    }

    pub fn palco_partida(&mut self, q: &mut Quadro, r: Ret) {
        let margem = if r.l < 640.0 { 26.0 } else { 40.0 };
        let e = r.a / 318.0;
        let esq = ret(r.x + margem, r.y + 24.0 * e, 178.0, r.a);
        let forte = Estilo::novo(15.0).forte();
        let Some(d) = self.d.partida.clone() else {
            em_espera(q, r, t!("Reading what opens with the PC…"), TINTA);
            return;
        };
        let (acima, n, baixo) = match d.pronto {
            Some(s) => (t!("Everything open in"), numero(s, 1), t!("seconds after signing in")),
            None => (t!("Open with the PC"), d.ligados().to_string(), t!("Windows didn't keep the times of the last sign-in")),
        };
        q.d.texto(ret(esq.x, esq.y, esq.l, 22.0), acima, &forte, TINTA);
        q.d.texto(ret(esq.x - 2.0, esq.y + 22.0, esq.l + 40.0, 68.0), &n, &Estilo::novo(64.0).negrito(), TINTA);
        q.d.texto(ret(esq.x, esq.y + 90.0, esq.l, 60.0), baixo, &Estilo::novo(15.0).linhas().no_topo(), TINTA);
        let area = ret(esq.direita() + 26.0, r.y + 24.0 * e, r.direita() - margem - esq.direita() - 26.0, r.a - 42.0 * e);
        let cabem = ((self.cheio * (1.0 - 42.0 / 318.0) + 5.0) / 31.0) as usize;
        let v = cascata(&d, cabem);
        if v.is_empty() {
            q.d.texto(area, t!("No program opens on its own."), &Estilo::novo(18.0).negrito().linhas(), TINTA);
            return;
        }
        let passo = ((area.a + 7.0) / v.len() as f32).min(39.0);
        let h = passo - 7.0;
        let y0 = area.y + (area.a - passo * v.len() as f32 + 7.0) / 2.0;
        let medido = v.iter().any(|i| i.tempo.is_some());
        let fim = v.iter().filter_map(|i| i.tempo).map(|t| t.inicio + t.levou.unwrap_or(0.0)).fold(0.5, f64::max);
        let util = (area.l - 170.0).max(area.l * 0.5);
        let mut mudar = None;
        for (n, i) in v.iter().enumerate() {
            let y = y0 + n as f32 * passo;
            let k = id(("cascata", &i.id));
            let on = q.liga(id((k, "on")), i.ativo, SALTO);
            let (x, l) = i.tempo.map_or((0.0, 0.0), |t| ((t.inicio / fim) as f32 * util, (t.levou.unwrap_or(0.0) / fim) as f32 * util));
            let l = l.max(if h > 24.0 { 10.0 } else { 8.0 }) * on.max(0.0);
            let nome = Estilo::novo(if h > 24.0 { 15.0 } else { 13.0 }).forte();
            let sem = medido && i.tempo.is_none();
            let rotulo = if sem { tf!("{}, not measured"; i.nome) } else { i.nome.clone() };
            let ln = q.d.largura(&rotulo, &nome);
            let (bx, tx) = if medido && !sem { (area.x + x, area.x + x + l + 10.0) } else { (area.x, area.x + 20.0) };
            let tx = tx.min(area.direita() - ln.min(150.0));
            let zona = ret(bx - 6.0, y - 3.0, (tx - bx + ln + 18.0).min(area.direita() - bx + 6.0), h + 6.0);
            let pode = simples(i);
            let s = q.tocar(k, zona, if pode { Papel::Chave } else { Papel::Botao }, &i.nome);
            if pode {
                q.estado(k, Estado::Ligado(i.ativo));
            }
            let g = q.liga(id((k, "g")), s.sobre, FIRME);
            q.d.caixa(zona, q.t.raio(8.0), TINTA.alfa(0.10 * g));
            if i.tempo.and_then(|t| t.levou).is_some() {
                q.d.caixa(ret(bx, y, l, h), q.t.raio(6.0).min(l / 2.0), TINTA);
            } else if sem {
                q.d.contorno(ret(bx, y + h / 2.0 - 5.0, 10.0, 10.0), 5.0, TINTA.alfa(0.6), 2.0);
            } else {
                q.d.circulo((bx + 5.0, y + h / 2.0), 5.0 * on.max(0.0), TINTA);
            }
            let forca = if sem { 0.7 } else { 0.55 + 0.45 * on.clamp(0.0, 1.0) };
            q.d.texto(ret(tx, y, area.direita() - tx, h), &rotulo, &nome, TINTA.alfa(forca));
            if s.foco && self.por_teclado {
                q.d.contorno(zona, q.t.raio(8.0), TINTA, 2.0);
            }
            q.dica(&s, &format!("{}: {}", i.nome, medida(i)));
            if s.clicou {
                if pode {
                    mudar = Some(Acao::Partida(Pedido::Ligar(i.id.clone(), !i.ativo)));
                } else {
                    mudar = Some(Acao::Ir(Pagina::Partida, i.id.clone()));
                }
            }
        }
        if let Some(a) = mudar {
            self.pedir(a);
        }
    }

    pub fn linhas_partida(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(e) = self.d.partida.clone() else {
            l.recado(q, t!("Looking at the registry, folders, tasks and services…"));
            return;
        };
        let de = |g: Grupo| e.itens.iter().filter(move |i| i.grupo == g);
        let procurado = |l: &Linhas, g: Grupo| l.mem.ir.is_some_and(|k| de(g).any(|i| id(("linha", &i.id)) == k));
        if procurado(l, Grupo::Tarefa) {
            self.partida.tarefas = true;
        }
        if procurado(l, Grupo::Servico) {
            self.partida.servicos = true;
        }
        for i in de(Grupo::Programa) {
            self.linha_partida(q, l, i);
        }
        if de(Grupo::Programa).next().is_none() {
            l.recado(q, t!("No program opens on its own when you sign in."));
        }
        l.grupo(q, t!("Besides programs"), "");
        let botao = |a: bool| if a { t!("Hide") } else { t!("Show") };
        let n = de(Grupo::Tarefa).count();
        let t = botao(self.partida.tarefas);
        let c = if n > 0 { q.largura_botao(t) } else { 0.0 };
        let li = l.linha(
            q,
            "tarefas",
            t!("Tasks at sign-in"),
            &if n == 0 {
                t!("No installed program uses the scheduler to open").into()
            } else {
                tf!("{} in the scheduler from installed programs"; plural(n, t!("task"), t!("tasks")))
            },
            c,
        );
        if n > 0 && l.botao(q, &li, t) {
            self.partida.tarefas = !self.partida.tarefas;
        }
        if self.partida.tarefas {
            for i in de(Grupo::Tarefa) {
                self.linha_partida(q, l, i);
            }
        }
        let n = de(Grupo::Servico).count();
        let t = botao(self.partida.servicos);
        let c = if n > 0 { q.largura_botao(t) } else { 0.0 };
        let li = l.linha(
            q,
            "servicos",
            t!("Services from other programs"),
            &if n == 0 {
                t!("Only the ones from Windows").into()
            } else {
                tf!("{} in the background, even before you sign in"; plural(n, t!("service runs"), t!("services run")))
            },
            c,
        );
        if n > 0 && l.botao(q, &li, t) {
            self.partida.servicos = !self.partida.servicos;
        }
        if self.partida.servicos {
            for i in de(Grupo::Servico) {
                self.linha_partida(q, l, i);
            }
            let c = q.largura_botao(t!("Open"));
            let li = l.linha(q, "services", t!("Change services"), t!("On the Windows screen, carefully: programs may stop working"), c);
            if l.botao(q, &li, t!("Open")) {
                self.pedir(Acao::Abrir("services.msc".into()));
            }
        }
        if let Some(p) = completa() {
            let c = q.largura_botao(t!("Open"));
            let li = l.linha(q, "completa", t!("Everything that starts with the PC"), t!("The full list, including what belongs to Windows"), c);
            if l.botao(q, &li, t!("Open")) {
                self.pedir(Acao::Abrir(p.into()));
            }
        }
        if !e.lacunas.is_empty() {
            l.recado(q, &tf!("Windows didn't allow reading: {}."; e.lacunas.join(", ")));
        }
    }
    fn linha_partida(&mut self, q: &mut Quadro, l: &mut Linhas, i: &Item) {
        let aberta = self.partida.aberta == i.id;
        let sub = if let Some(a) = i.atencao.first() {
            a.clone()
        } else if !i.existe && !i.arquivo.is_empty() {
            t!("The file no longer exists: it's safe to turn this off").into()
        } else if i.grupo == Grupo::Programa {
            medida(i)
        } else {
            [i.editor.as_str(), &i.memoria.map(|m| tf!("using {} now"; tamanho(m as f64))).unwrap_or_default()]
                .iter()
                .filter(|t| !t.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let li = l.por(q, &i.id, Ficha { titulo: &i.nome, sub: &sub, controle: 54.0 + 48.0, recuo: 48.0, erro: !i.atencao.is_empty() });
        let k = li.id;
        if li.na_tela {
            let f = li.figura.esq_de(32.0).centro(32.0, 32.0);
            if !self.figuras.icone(q, if i.arquivo.is_empty() { "" } else { &i.arquivo }, f) {
                q.d.icone(
                    match i.grupo {
                        Grupo::Programa => ic::APPS,
                        Grupo::Tarefa => ic::CALENDARIO,
                        Grupo::Servico => ic::AJUSTES,
                    },
                    f,
                    22.0,
                    q.t.fraco,
                );
            }
            // Tocar na linha abre os detalhes; a chave, por cima, só liga e desliga.
            let s = q.tocar(id((k, "toque")), li.toda, Papel::Area, &i.nome);
            if s.sobre {
                q.cursor(Cursor::Mao);
            }
            let r = li.ctl.dir_de(40.0).centro(40.0, 40.0);
            let b = q.botao_icone(id((k, "outra")), r, if aberta { ic::ACIMA } else { ic::ABAIXO }, &tf!("Details for {}"; i.nome), false);
            if let Some(v) = l.vista() {
                v.outra = b.id;
            }
            if s.clicou || b.clicou {
                self.partida.aberta = if aberta { String::new() } else { i.id.clone() };
            }
            let c = Linha { ctl: li.ctl.esq_de(54.0), ..li };
            match &i.como {
                Como::Nao(p) => {
                    if let Some(v) = l.vista() {
                        v.foca = b.id;
                    }
                    let t = if i.ativo { t!("On") } else { t!("Off") };
                    q.d.texto(ret(c.ctl.x - 40.0, c.ctl.y, 90.0, c.ctl.a), t, &Estilo::novo(14.0).direita(), q.t.fraco);
                    let _ = p;
                }
                _ => {
                    if l.chave(q, &c, &tf!("Open {} with the PC"; i.nome), i.ativo) {
                        self.pedir(Acao::Partida(Pedido::Ligar(i.id.clone(), !i.ativo)));
                    }
                }
            }
        }
        let v = q.liga(id((k, "abre")), aberta, FIRME).clamp(0.0, 1.0);
        if v > 0.0 {
            self.detalhes(q, l, i, v);
        }
    }
    /// O que se sabe do item, com altura que cresce ao abrir.
    fn detalhes(&mut self, q: &mut Quadro, l: &mut Linhas, i: &Item, v: f32) {
        let mut d: Vec<(&str, String)> = vec![];
        let mut por = |n, t: String| {
            if !t.is_empty() {
                d.push((n, t));
            }
        };
        por(
            t!("Publisher"),
            if i.editor.is_empty() {
                if i.arquivo.is_empty() {
                    String::new()
                } else {
                    t!("Not signed").into()
                }
            } else {
                i.editor.clone()
            },
        );
        por(t!("Comes from"), i.origem.to_string());
        por(t!("Where it is"), i.local.clone());
        por(t!("Command"), i.comando.clone());
        if let Some(t) = i.tempo {
            por(
                t!("At the last sign-in"),
                match t.levou {
                    Some(d) => tf!("Open after {}, took {}"; segundos(t.inicio), segundos(d)),
                    None => tf!("Started after {}"; segundos(t.inicio)),
                },
            );
        }
        for a in &i.atencao {
            por(t!("Warning"), a.clone());
        }
        if let Como::Nao(p) = i.como {
            por(t!("Why it can't be changed here"), p.into());
        }
        if i.admin || matches!(i.como, Como::Marca { raiz: escrita::Raiz::Pc, .. }) {
            por(t!("Permission"), t!("Applies to every account: Windows asks for an administrator to change it").into());
        }
        let e = Estilo::novo(14.0).linhas().no_topo();
        let x = l.r.x + 48.0;
        let rot = 150.0;
        let lt = l.r.direita() - x - rot - 8.0;
        let alturas: Vec<f32> = d.iter().map(|(_, t)| q.d.altura(t, &e, lt).min(80.0)).collect();
        let loja = i.id.starts_with("Loja");
        let botoes = i.existe || !i.comando.is_empty() || loja;
        let total = alturas.iter().sum::<f32>() + 7.0 * d.len() as f32 + if botoes { 60.0 } else { 14.0 };
        let r = ret(l.r.x, l.y, l.r.l, total * v);
        if r.cruza(&l.janela).is_some() {
            q.recortar(r);
            q.d.camada(r, 0.0, v);
            let mut y = r.y + 10.0;
            for ((n, t), a) in d.iter().zip(&alturas) {
                q.d.texto(ret(x, y, rot, 20.0), n, &Estilo::novo(14.0).no_topo(), q.t.fraco);
                q.d.texto(ret(x + rot, y, lt, *a), t, &e, q.t.texto);
                y += a + 7.0;
            }
            if botoes {
                let mut bx = x;
                let mut botao = |q: &mut Quadro, n: &'static str, a: Acao| {
                    let c = q.largura_botao(n);
                    if q.botao(id((&i.id, n)), ret(bx, y + 2.0, c, 38.0), n, Botao::Comum) {
                        self.pedidos.push(a);
                    }
                    bx += c + 10.0;
                };
                if i.existe {
                    botao(q, t!("Open folder"), Acao::MostrarNaPasta(i.arquivo.clone()));
                }
                if !i.comando.is_empty() {
                    botao(q, t!("Copy command"), Acao::Copiar(i.comando.clone(), t!("Command copied")));
                }
                if loja {
                    botao(q, t!("Change in Windows"), Acao::Abrir("ms-settings:startupapps".into()));
                }
            }
            q.d.fim_camada();
            q.soltar();
            q.d.ret(ret(r.x, r.base() - 1.0, r.l, 1.0), q.t.divisa);
        }
        l.y += total * v;
    }
}
/// O programa irmão com a lista inteira, se foi instalado junto.
fn completa() -> Option<&'static str> {
    static P: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        Some(std::env::current_exe().ok()?.with_file_name("winshell-inicio.exe")).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
    })
    .as_deref()
}

#[cfg(test)]
mod testes {
    use super::*;
    use partida::Tempo;
    fn i(n: &str, t: Option<(f64, Option<f64>)>, ativo: bool) -> Item {
        Item {
            id: n.into(),
            nome: n.into(),
            grupo: Grupo::Programa,
            ativo,
            como: Como::Nao(""),
            editor: String::new(),
            comando: String::new(),
            arquivo: String::new(),
            existe: true,
            origem: "",
            local: String::new(),
            admin: false,
            atencao: vec![],
            tempo: t.map(|(inicio, levou)| Tempo { inicio, levou }),
            memoria: None,
        }
    }
    #[test]
    fn cascata_em_ordem_e_sem_estourar() {
        let e = Lista {
            itens: vec![i("c", Some((5.0, Some(1.0))), true), i("a", Some((0.0, Some(3.0))), true), i("b", Some((3.0, Some(0.1))), false), i("x", None, true)],
            ..Default::default()
        };
        let n = |v: Vec<&Item>| v.iter().map(|i| i.nome.clone()).collect::<String>();
        assert_eq!(n(cascata(&e, 9)), "abcx"); // sem medição vai para o fim
        assert_eq!(n(cascata(&e, 2)), "ac"); // cortam-se os mais rápidos
        let s = Lista { itens: vec![i("a", None, true), i("b", None, false)], ..Default::default() };
        assert_eq!(n(cascata(&s, 9)), "a");
        assert!(cascata(&Lista::default(), 5).is_empty());
    }
    #[test]
    fn frases() {
        assert_eq!(medida(&i("a", Some((1.0, Some(2.44))), true)), "2,4 s para abrir");
        assert_eq!(medida(&i("a", Some((1.0, None)), true)), "começou 1,0 s depois de entrar");
        assert_eq!(medida(&i("a", None, false)), "Desligado");
        let mut m = i("a", None, true);
        m.memoria = Some(200 * 1048576);
        assert_eq!(medida(&m), "Sem medição na última entrada · usa 200 MB agora");
    }
}
