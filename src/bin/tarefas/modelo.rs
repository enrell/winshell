//! A conta por trás da tela: que linhas existem, em que ordem e o que cada uma diz. Só lógica.
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet, VecDeque},
};
use winshell::processos::Id;
pub use winshell::procura::simples;
use winshell::{
    processos::{servicos::*, *},
    procura::contem,
    ui::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Recurso {
    Cpu,
    Memoria,
    Gpu,
    Disco,
    Rede,
}
use Recurso::*;
impl Recurso {
    pub const TODOS: [Recurso; 5] = [Cpu, Memoria, Gpu, Disco, Rede];
    pub fn nome(self) -> &'static str {
        [t!("Processor"), t!("Memory"), t!("Graphics"), t!("Disk"), t!("Network")][self as usize]
    }
    pub fn coluna(self) -> &'static str {
        if self == Rede {
            t!("Connections")
        } else {
            self.nome()
        }
    }
    pub fn pergunta(self) -> &'static str {
        [t!("Who's using the processor"), t!("Who's using the memory"), t!("Who's using the graphics card"), t!("Who's using the disk"), t!("Who's connected")][self as usize]
    }
    pub fn cor(self) -> Cor {
        [AZUL, VIOLETA, VERDE, LARANJA, CORAL][self as usize]
    }
    /// O valor que enche a linha inteira quando ninguém passa dele: assim 1% de uso não parece muito.
    pub fn piso(self) -> f64 {
        [12.0, 1.5e9, 12.0, 8e6, 12.0][self as usize]
    }
    pub fn texto(self, v: f64) -> String {
        match self {
            Cpu | Gpu => pct(v),
            Memoria => tamanho(v),
            Disco => por_segundo(v),
            Rede => format!("{v:.0}"),
        }
    }
    /// Do computador inteiro: por cento, menos a rede, em bytes por segundo.
    pub fn geral(self, g: &Geral) -> f64 {
        match self {
            Cpu => g.cpu,
            Memoria => g.memoria_usada as f64 * 100.0 / g.memoria_total.max(1) as f64,
            Gpu => g.gpu.unwrap_or(0.0),
            Disco => g.disco.unwrap_or(0.0),
            Rede => g.baixando + g.enviando,
        }
    }
    pub fn texto_geral(self, v: f64) -> String {
        if self == Rede {
            por_segundo(v)
        } else {
            format!("{v:.0}%")
        }
    }
}
pub fn pct(v: f64) -> String {
    if v < 0.05 {
        "0%".into()
    } else {
        winshell::idioma::decimal(format!("{v:.1}%"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vista {
    /// Só os gráficos.
    Monitor,
    Programas,
    Processos,
    Arvore,
    Servicos,
}
impl Vista {
    pub const TODAS: [Vista; 5] = [Vista::Monitor, Vista::Programas, Vista::Processos, Vista::Arvore, Vista::Servicos];
    pub const NOMES: [&'static str; 5] = [marca!("Monitor|tab"), marca!("Programs"), marca!("Processes"), marca!("Who opened"), marca!("Services")];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coluna {
    Nome,
    Pid,
    De(Recurso),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ordem {
    pub por: Coluna,
    pub desce: bool,
}
impl Ordem {
    /// Clicar de novo inverte. Números começam do maior; nomes, de A a Z.
    pub fn clicar(self, c: Coluna) -> Ordem {
        Ordem { por: c, desce: if self.por == c { !self.desce } else { matches!(c, Coluna::De(_)) } }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Linha {
    pub chave: String,
    pub nome: String,
    pub nota: String,
    /// Nome do arquivo, como `firefox.exe`.
    pub arquivo: String,
    pub caminho: String,
    pub pid: u32,
    pub sessao: u32,
    pub valores: [f64; 5],
    /// O principal primeiro.
    pub ids: Vec<Id>,
    pub janelas: Vec<isize>,
    pub nivel: u8,
    /// Pode mostrar os processos de dentro, e se está mostrando.
    pub abre: Option<bool>,
    pub travado: bool,
    pub pausado: bool,
    pub preso: bool,
    pub threads: u32,
    pub identificadores: u32,
    pub servicos: Vec<String>,
}
fn valores_de(p: &Processo) -> [f64; 5] {
    [p.cpu, p.memoria as f64, p.gpu, p.disco, p.conexoes as f64]
}
pub fn chave_de(i: Id) -> String {
    format!("{}:{}", i.pid, i.criacao)
}

fn de_processo(p: &Processo, serv: &HashMap<u32, Vec<&Servico>>) -> Linha {
    let meus = serv.get(&p.id.pid).map(Vec::as_slice).unwrap_or_default();
    let mut notas: Vec<String> = vec![];
    if p.preso {
        notas.push(t!("ended, but still stuck").into());
    } else if p.travado {
        notas.push(t!("not responding").into());
    }
    if p.pausado && !p.preso {
        notas.push(t!("paused").into());
    }
    let tudo = meus.iter().map(|s| s.titulo.as_str()).collect::<Vec<_>>().join(", ");
    notas.push(if tudo.is_empty() { p.descricao.clone() } else { tudo });
    notas.retain(|n| !n.is_empty());
    Linha {
        chave: chave_de(p.id),
        nome: p.nome.clone(),
        nota: notas.join(" · "),
        arquivo: p.nome.clone(),
        caminho: p.caminho.clone(),
        pid: p.id.pid,
        sessao: p.sessao,
        valores: valores_de(p),
        ids: vec![p.id],
        janelas: p.janelas.clone(),
        travado: p.travado,
        pausado: p.pausado && !p.preso,
        preso: p.preso,
        threads: p.threads,
        identificadores: p.identificadores,
        servicos: meus.iter().map(|s| s.titulo.clone()).collect(),
        ..Default::default()
    }
}
fn de_grupo(mut g: Grupo, por_id: &HashMap<Id, &Processo>, serv: &HashMap<u32, Vec<&Servico>>) -> Linha {
    let dono = |i: &Id| por_id.get(i).copied();
    // O principal é o que tem janela; sem janela, o que abriu os outros, que é o mais antigo.
    g.ids.sort_by_key(|i| (!dono(i).is_some_and(|p| p.janela), i.criacao, i.pid));
    let p = dono(&g.ids[0]);
    let servicos: Vec<String> = g.ids.iter().filter_map(|i| serv.get(&i.pid)).flatten().map(|s| s.titulo.clone()).collect();
    let arquivo = p.map(|p| p.nome.clone()).unwrap_or_default();
    let mut nome = g.nome;
    let mut notas: Vec<String> = vec![];
    if g.preso {
        notas.push(t!("ended, but still stuck").into());
    } else if g.travado {
        notas.push(t!("not responding").into());
    }
    if g.pausado && !g.preso {
        notas.push(t!("paused").into());
    }
    if g.ids.len() > 1 {
        notas.push(tf!("{} processes"; g.ids.len()));
    }
    // Todos os `svchost` têm o mesmo nome; quem diz algo é o serviço que roda dentro.
    if arquivo.eq_ignore_ascii_case("svchost.exe") && !servicos.is_empty() {
        nome = servicos[0].clone();
        notas.push(match servicos.len() {
            1 => t!("service").into(),
            2 => t!("and 1 more service").into(),
            n => tf!("and {} more services"; n - 1),
        });
    } else {
        notas.push(["", t!("in the background"), t!("from Windows")][g.tipo as usize].into());
    }
    notas.retain(|n| !n.is_empty());
    let soma = |f: fn(&Processo) -> u32| g.ids.iter().filter_map(dono).map(f).sum();
    Linha {
        chave: g.chave,
        nome,
        nota: notas.join(" · "),
        arquivo,
        caminho: g.caminho,
        pid: g.ids[0].pid,
        sessao: p.map_or(0, |p| p.sessao),
        valores: [g.cpu.min(100.0), g.memoria as f64, g.gpu, g.disco, g.conexoes as f64],
        threads: soma(|p| p.threads),
        identificadores: soma(|p| p.identificadores),
        ids: g.ids,
        janelas: g.janelas,
        travado: g.travado,
        pausado: g.pausado && !g.preso,
        preso: g.preso,
        servicos,
        ..Default::default()
    }
}

fn comparar(a: &Linha, b: &Linha, o: Ordem) -> Ordering {
    let nome = |a: &Linha, b: &Linha| simples(&a.nome).cmp(&simples(&b.nome));
    let r = match o.por {
        Coluna::Nome => nome(a, b),
        Coluna::Pid => a.pid.cmp(&b.pid),
        Coluna::De(r) => a.valores[r as usize].total_cmp(&b.valores[r as usize]),
    };
    let r = if o.desce { r.reverse() } else { r };
    r.then_with(|| nome(a, b)).then_with(|| a.pid.cmp(&b.pid))
}
fn combina(l: &Linha, f: &str) -> bool {
    f.is_empty()
        || [&l.nome, &l.nota, &l.arquivo, &l.caminho].iter().any(|t| contem(t, f))
        || l.servicos.iter().any(|s| contem(s, f))
        || l.ids.iter().any(|i| i.pid.to_string() == f)
}

pub struct Pedido<'a> {
    pub vista: Vista,
    pub ordem: Ordem,
    /// Em minúsculas.
    pub filtro: &'a str,
    pub abertos: &'a HashSet<String>,
}
pub fn montar(am: &Amostra, servicos: &[Servico], p: &Pedido) -> Vec<Linha> {
    let mut serv: HashMap<u32, Vec<&Servico>> = HashMap::new();
    for s in servicos.iter().filter(|s| s.pid != 0) {
        serv.entry(s.pid).or_default().push(s);
    }
    match p.vista {
        Vista::Programas => {
            let por_id: HashMap<Id, &Processo> = am.processos.iter().map(|p| (p.id, p)).collect();
            let mut g: Vec<Linha> = agrupar(&am.processos).into_iter().map(|g| de_grupo(g, &por_id, &serv)).filter(|l| combina(l, p.filtro)).collect();
            g.sort_by(|a, b| comparar(a, b, p.ordem));
            let mut v = Vec::with_capacity(g.len());
            for mut l in g {
                let aberto = p.abertos.contains(&l.chave);
                l.abre = (l.ids.len() > 1).then_some(aberto);
                let mut dentro: Vec<Linha> = vec![];
                if l.abre == Some(true) {
                    dentro.extend(l.ids.iter().filter_map(|i| por_id.get(i)).map(|p| Linha { nivel: 1, ..de_processo(p, &serv) }));
                    dentro.sort_by(|a, b| comparar(a, b, p.ordem));
                }
                v.push(l);
                v.extend(dentro);
            }
            v
        }
        Vista::Processos => {
            let mut v: Vec<Linha> = am.processos.iter().map(|p| de_processo(p, &serv)).filter(|l| combina(l, p.filtro)).collect();
            v.sort_by(|a, b| comparar(a, b, p.ordem));
            v
        }
        Vista::Arvore => em_arvore(&am.processos, &serv, p),
        Vista::Servicos | Vista::Monitor => vec![],
    }
}
/// Cada processo embaixo de quem o abriu. Os irmãos ficam na ordem escolhida, pelo total de cada galho.
fn em_arvore(l: &[Processo], serv: &HashMap<u32, Vec<&Servico>>, p: &Pedido) -> Vec<Linha> {
    let linhas: Vec<Linha> = l.iter().map(|x| de_processo(x, serv)).collect();
    let onde: HashMap<u32, usize> = l.iter().enumerate().map(|(i, x)| (x.id.pid, i)).collect();
    // Só vale o pai mais velho que o filho; com a mesma idade, o número menor. Assim nunca há ciclo.
    let idade = |i: usize| (l[i].id.criacao, l[i].id.pid);
    let pais: Vec<Option<usize>> = (0..l.len()).map(|i| onde.get(&l[i].pai).copied().filter(|j| idade(*j) < idade(i))).collect();
    let mut filhos: Vec<Vec<usize>> = vec![vec![]; l.len()];
    let mut raizes = vec![];
    for (i, p) in pais.iter().enumerate() {
        match p {
            Some(p) => filhos[*p].push(i),
            None => raizes.push(i),
        }
    }
    // Do mais novo para o mais velho: quando chega a vez de um, os filhos dele já somaram.
    let mut total = linhas.clone();
    let mut fica: Vec<bool> = linhas.iter().map(|x| combina(x, p.filtro)).collect();
    let mut ordem: Vec<usize> = (0..l.len()).collect();
    ordem.sort_by_key(|i| std::cmp::Reverse(idade(*i)));
    for i in ordem {
        if let Some(p) = pais[i] {
            for k in 0..5 {
                total[p].valores[k] += total[i].valores[k];
            }
            fica[p] |= fica[i];
        }
    }
    let ordenar = |v: &mut Vec<usize>| v.sort_by(|a, b| comparar(&total[*b], &total[*a], p.ordem));
    let mut v = Vec::with_capacity(l.len());
    ordenar(&mut raizes);
    let mut pilha: Vec<(usize, u8)> = raizes.into_iter().map(|i| (i, 0)).collect();
    while let Some((i, nivel)) = pilha.pop() {
        if !fica[i] {
            continue;
        }
        v.push(Linha { nivel, ..linhas[i].clone() });
        let mut f = std::mem::take(&mut filhos[i]);
        ordenar(&mut f);
        pilha.extend(f.into_iter().map(|i| (i, nivel.saturating_add(1))));
    }
    v
}
/// Com o mouse na lista, ninguém troca de lugar: você não clica no programa errado. Quem é novo entra logo depois do vizinho.
pub fn manter_ordem(novas: Vec<Linha>, antes: &[Linha]) -> Vec<Linha> {
    let onde: HashMap<&str, usize> = antes.iter().enumerate().map(|(i, l)| (l.chave.as_str(), i)).collect();
    let mut vizinho = (0, 0);
    let mut v: Vec<((usize, usize), Linha)> = novas
        .into_iter()
        .map(|l| {
            vizinho = match onde.get(l.chave.as_str()) {
                Some(i) => (*i, 0),
                None => (vizinho.0, vizinho.1 + 1),
            };
            (vizinho, l)
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}
pub fn servicos_a_mostrar<'a>(l: &'a [Servico], filtro: &str) -> Vec<&'a Servico> {
    let mut v: Vec<&Servico> = l
        .iter()
        .filter(|s| filtro.is_empty() || contem(&s.nome, filtro) || contem(&s.titulo, filtro) || s.pid.to_string() == filtro)
        .collect();
    v.sort_by_cached_key(|s| (s.situacao == Situacao::Parado, simples(&s.titulo)));
    v
}

// História ---------------------------------------------------------------------------------------------------------------
/// Um momento do computador e quem mais usava cada coisa.
#[derive(Clone, Debug)]
pub struct Momento {
    pub geral: Geral,
    pub quando: f64,
    pub maiores: [Vec<(String, f64)>; 5],
}
/// Dez minutos, medindo duas vezes por segundo.
pub const GUARDA: usize = 1200;
pub const GUARDA_LINHA: usize = 60;
#[derive(Default)]
pub struct Historia {
    pub geral: VecDeque<Momento>,
    linhas: HashMap<String, VecDeque<[f32; 4]>>,
}
impl Historia {
    pub fn guardar(&mut self, am: &Amostra, agora: f64) {
        let g = agrupar(&am.processos);
        let valores = |g: &Grupo| [g.cpu, g.memoria as f64, g.gpu, g.disco, g.conexoes as f64];
        let maiores = std::array::from_fn(|k| {
            let mut v: Vec<(f64, &Grupo)> = g.iter().map(|g| (valores(g)[k], g)).filter(|x| x.0 > 0.0).collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            v.into_iter().take(3).map(|(x, g)| (g.nome.clone(), x)).collect()
        });
        self.geral.push_back(Momento { geral: am.geral.clone(), quando: agora, maiores });
        if self.geral.len() > GUARDA {
            self.geral.pop_front();
        }
        let mut antes = std::mem::take(&mut self.linhas);
        let mut por = |chave: String, v: [f64; 5]| {
            let mut f = antes.remove(&chave).unwrap_or_default();
            if f.len() >= GUARDA_LINHA {
                f.pop_front();
            }
            f.push_back([v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32]);
            self.linhas.insert(chave, f);
        };
        for g in &g {
            por(g.chave.clone(), valores(g));
        }
        for p in &am.processos {
            por(chave_de(p.id), valores_de(p));
        }
    }
    pub fn linha(&self, chave: &str, r: Recurso) -> Vec<f32> {
        self.linhas.get(chave).map(|f| f.iter().map(|v| v.get(r as usize).copied().unwrap_or(0.0)).collect()).unwrap_or_default()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn p(pid: u32, pai: u32, nome: &str, cpu: f64) -> Processo {
        Processo { id: Id { pid, criacao: pid as i64 }, pai, nome: nome.into(), caminho: format!(r"C:\{nome}"), cpu, sessao: 1, ..Default::default() }
    }
    const POR_CPU: Ordem = Ordem { por: Coluna::De(Cpu), desce: true };
    fn ver(l: &[Processo], vista: Vista, filtro: &str, abertos: &[&str]) -> Vec<(String, u8)> {
        let am = Amostra { processos: l.to_vec(), ..Default::default() };
        let abertos = abertos.iter().map(|a| a.to_string()).collect();
        montar(&am, &[], &Pedido { vista, ordem: POR_CPU, filtro, abertos: &abertos }).into_iter().map(|l| (format!("{}{}", l.arquivo, l.pid), l.nivel)).collect()
    }
    fn s(v: &[(&str, u8)]) -> Vec<(String, u8)> {
        v.iter().map(|x| (x.0.to_string(), x.1)).collect()
    }
    #[test]
    fn programas_abrem_e_filtram() {
        let l = [p(1, 0, "a.exe", 1.0), p(2, 1, "a.exe", 5.0), p(3, 0, "b.exe", 4.0)];
        assert_eq!(ver(&l, Vista::Programas, "", &[]), s(&[("a.exe1", 0), ("b.exe3", 0)]));
        assert_eq!(ver(&l, Vista::Programas, "", &[r"c:\a.exe"]), s(&[("a.exe1", 0), ("a.exe2", 1), ("a.exe1", 1), ("b.exe3", 0)]));
        assert_eq!(ver(&l, Vista::Programas, "2", &[]), s(&[("a.exe1", 0)]));
        assert_eq!(ver(&l, Vista::Processos, "", &[]), s(&[("a.exe2", 0), ("b.exe3", 0), ("a.exe1", 0)]));
    }
    #[test]
    fn a_arvore_soma_os_galhos_e_mostra_o_caminho_ate_o_achado() {
        let l = [p(1, 0, "raiz.exe", 0.0), p(2, 1, "meio.exe", 1.0), p(3, 2, "folha.exe", 9.0), p(4, 1, "outro.exe", 5.0), p(5, 77, "solto.exe", 2.0)];
        let tudo = s(&[("raiz.exe1", 0), ("meio.exe2", 1), ("folha.exe3", 2), ("outro.exe4", 1), ("solto.exe5", 0)]);
        assert_eq!(ver(&l, Vista::Arvore, "", &[]), tudo);
        assert_eq!(ver(&l, Vista::Arvore, "folha", &[]), tudo[..3]);
        // Dois que se dizem pai um do outro: um deles vira raiz.
        let c = [p(1, 2, "a.exe", 1.0), p(2, 1, "b.exe", 1.0)];
        assert_eq!(ver(&c, Vista::Arvore, "", &[]), s(&[("a.exe1", 0), ("b.exe2", 1)]));
    }
    #[test]
    fn a_ordem_fica_parada() {
        let l = |v: &[&str]| v.iter().map(|c| Linha { chave: c.to_string(), ..Default::default() }).collect::<Vec<_>>();
        let r = manter_ordem(l(&["c", "novo", "a", "b"]), &l(&["a", "b", "sumiu", "c"]));
        assert_eq!(r.iter().map(|l| l.chave.as_str()).collect::<Vec<_>>(), ["a", "b", "c", "novo"]);
    }
    #[test]
    fn servico_da_nome_ao_svchost() {
        let mut x = p(9, 0, "svchost.exe", 1.0);
        x.sessao = 0;
        let sv = |n: &str, pid| Servico { nome: n.into(), titulo: format!("Serviço {n}"), pid, ..Default::default() };
        let am = Amostra { processos: vec![x], ..Default::default() };
        let l = montar(&am, &[sv("A", 9), sv("B", 9), sv("C", 0)], &Pedido { vista: Vista::Programas, ordem: POR_CPU, filtro: "", abertos: &HashSet::new() });
        assert_eq!((l[0].nome.as_str(), l[0].nota.as_str()), ("Serviço A", "e mais 1 serviço"));
        assert_eq!(l[0].servicos.len(), 2);
    }
    #[test]
    fn a_lista_de_servicos() {
        use Situacao::*;
        let sv = |n: &str, t: &str, pid, situacao| Servico { nome: n.into(), titulo: t.into(), pid, situacao, ..Default::default() };
        let l = [sv("Zeta", "Zelador", 12, Rodando), sv("AudioSrv", "Áudio do Windows", 0, Parado), sv("bkp", "Cópias", 44, Pausado), sv("BITS", "árvore", 0, Parado), sv("W32Time", "Hora", 120, Mudando)];
        let ver = |f: &str| servicos_a_mostrar(&l, f).iter().map(|s| s.nome.clone()).collect::<Vec<_>>();
        // Os parados, que são a maioria, ficam no fim. Acento e maiúscula não mudam a ordem.
        assert_eq!(ver(""), ["bkp", "W32Time", "Zeta", "BITS", "AudioSrv"]);
        // Pelo nome curto, pelo título ou pelo número inteiro do processo.
        assert_eq!((ver("bits"), ver("audio do"), ver("12"), ver("nada")), (vec!["BITS".into()], vec!["AudioSrv".into()], vec!["Zeta".into()], vec![]));
    }
    #[test]
    fn a_nota_diz_o_que_ha_de_errado() {
        let ver = |vista, preso, travado, pausado| {
            let x = Processo { preso, travado, pausado, descricao: "Programa A".into(), ..p(1, 0, "a.exe", 1.0) };
            let am = Amostra { processos: vec![x], ..Default::default() };
            let l = montar(&am, &[], &Pedido { vista, ordem: POR_CPU, filtro: "", abertos: &HashSet::new() }).remove(0);
            (l.nota, l.preso, l.travado, l.pausado)
        };
        let (preso, travado, pausado) = (t!("ended, but still stuck"), t!("not responding"), t!("paused"));
        for (vista, fim) in [(Vista::Programas, t!("in the background")), (Vista::Processos, "Programa A")] {
            assert_eq!(ver(vista, false, false, false), (fim.into(), false, false, false));
            // Quem já foi encerrado e não sai não adianta mais retomar nem esperar.
            assert_eq!(ver(vista, true, true, true), (format!("{preso} · {fim}"), true, true, false));
            assert_eq!(ver(vista, false, true, true), (format!("{travado} · {pausado} · {fim}"), false, true, true));
            assert_eq!(ver(vista, false, false, true), (format!("{pausado} · {fim}"), false, false, true));
        }
    }
    #[test]
    fn a_historia_tem_limite() {
        let mut h = Historia::default();
        let mut am = Amostra { processos: vec![p(1, 0, "a.exe", 3.0), p(2, 0, "b.exe", 7.0)], ..Default::default() };
        for i in 0..GUARDA + 100 {
            h.guardar(&am, i as f64);
        }
        assert_eq!((h.geral.len(), h.linha("1:1", Cpu).len()), (GUARDA, GUARDA_LINHA));
        assert_eq!(h.geral[0].maiores[0], [("b.exe".to_string(), 7.0), ("a.exe".to_string(), 3.0)]);
        am.processos.pop();
        h.guardar(&am, 0.0);
        assert!(h.linha("2:2", Cpu).is_empty());
    }
    #[test]
    fn textos() {
        assert_eq!((pct(0.01).as_str(), pct(12.34).as_str()), ("0%", "12,3%"));
        assert_eq!((duracao(59).as_str(), duracao(3700).as_str(), duracao(90000).as_str()), ("59 s", "1 h 1 min", "1 d 1 h"));
        let o = Ordem { por: Coluna::Nome, desce: false }.clicar(Coluna::De(Cpu));
        assert!(o.desce && !o.clicar(Coluna::De(Cpu)).desce);
    }
}
