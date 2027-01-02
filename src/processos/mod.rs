//! Leitura de processos e desempenho para o gerenciador de tarefas, e o que dá para fazer com um processo.
//! Nada aqui guarda histórico nem fala com a rede: cada leitura é uma foto do momento.
mod acoes;
pub mod calor;
mod contadores;
mod detalhe;
mod leitura;
pub mod servicos;
pub use acoes::*;
pub use detalhe::*;
pub use leitura::{caminho, descricao, texto_do_executavel, Medidor};
use std::collections::HashMap;

/// O número de um processo é reaproveitado; junto com a hora em que ele começou, é único.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Id {
    pub pid: u32,
    pub criacao: i64,
}
#[derive(Clone, Debug, Default)]
pub struct Processo {
    pub id: Id,
    pub pai: u32,
    pub nome: String,
    pub descricao: String,
    pub caminho: String,
    /// De 0 a 100, do computador inteiro.
    pub cpu: f64,
    pub memoria: u64,
    /// Bytes por segundo, lidos e gravados.
    pub disco: f64,
    /// De 0 a 100, na parte da placa que ele mais usa.
    pub gpu: f64,
    pub gpu_memoria: u64,
    pub conexoes: u32,
    pub threads: u32,
    pub identificadores: u32,
    pub sessao: u32,
    pub janela: bool,
    /// As janelas à mostra, a de cima primeiro.
    pub janelas: Vec<isize>,
    pub travado: bool,
    pub pausado: bool,
    /// Já foi encerrado, mas o Windows não o solta: quase sempre um driver que não respondeu.
    pub preso: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Geral {
    pub cpu: f64,
    pub nucleos: Vec<f32>,
    pub ghz: Option<f64>,
    pub memoria_usada: u64,
    pub memoria_total: u64,
    /// Memória que guarda arquivos já lidos e é devolvida quando alguém precisa.
    pub cache: u64,
    /// Tudo que os programas pediram, na memória e no arquivo de paginação, e quanto cabe.
    pub reservada: u64,
    pub reservavel: u64,
    /// O disco mais ocupado agora, de 0 a 100.
    pub disco: Option<f64>,
    pub discos: Vec<(String, f64)>,
    pub lendo: f64,
    pub gravando: f64,
    pub baixando: f64,
    pub enviando: f64,
    pub gpu: Option<f64>,
    pub gpu_memoria: Option<u64>,
    pub ligado_ha: u64,
    /// Quem mede preenche; o `Medidor` não lê temperaturas.
    pub calores: Vec<calor::Calor>,
}
#[derive(Clone, Debug, Default)]
pub struct Amostra {
    pub processos: Vec<Processo>,
    pub geral: Geral,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tipo {
    Janela,
    #[default]
    Fundo,
    Windows,
}
impl Processo {
    pub fn tipo(&self) -> Tipo {
        if self.janela {
            Tipo::Janela
        } else if self.sessao == 0 || self.caminho.is_empty() || self.caminho.to_ascii_lowercase().contains(r":\windows\") {
            Tipo::Windows
        } else {
            Tipo::Fundo
        }
    }
    pub fn titulo(&self) -> &str {
        if self.descricao.is_empty() {
            &self.nome
        } else {
            &self.descricao
        }
    }
}

/// Os processos do mesmo programa. Os da sessão 0 (serviços) ficam separados: encerrar uma linha nunca derruba todos os `svchost` de uma vez.
#[derive(Clone, Debug, Default)]
pub struct Grupo {
    pub chave: String,
    pub nome: String,
    pub caminho: String,
    pub cpu: f64,
    pub memoria: u64,
    pub disco: f64,
    pub gpu: f64,
    pub conexoes: u32,
    pub tipo: Tipo,
    pub janela: bool,
    pub janelas: Vec<isize>,
    pub travado: bool,
    /// Todos pausados.
    pub pausado: bool,
    /// Todos presos: um que ainda roda conta mais que o que ficou para trás.
    pub preso: bool,
    pub ids: Vec<Id>,
}
pub fn agrupar(l: &[Processo]) -> Vec<Grupo> {
    let mut m: HashMap<String, Grupo> = HashMap::new();
    for p in l {
        let mut chave = if p.caminho.is_empty() { p.nome.to_lowercase() } else { p.caminho.to_lowercase() };
        if p.sessao == 0 {
            chave = format!("{chave}*{}*{}", p.id.pid, p.id.criacao);
        }
        let g = m.entry(chave.clone()).or_insert_with(|| Grupo {
            chave,
            nome: p.titulo().into(),
            caminho: p.caminho.clone(),
            tipo: Tipo::Windows,
            pausado: true,
            preso: true,
            ..Default::default()
        });
        g.cpu += p.cpu;
        g.memoria += p.memoria;
        g.disco += p.disco;
        g.gpu = (g.gpu + p.gpu).min(100.0);
        g.conexoes += p.conexoes;
        g.tipo = g.tipo.min(p.tipo());
        g.janela |= p.janela;
        g.janelas.extend(&p.janelas);
        g.travado |= p.travado;
        g.pausado &= p.pausado;
        g.preso &= p.preso;
        g.ids.push(p.id);
    }
    m.into_values().collect()
}
/// O processo e tudo o que ele abriu. Um "pai" mais novo que o filho é só um número reaproveitado.
pub fn arvore(l: &[Processo], raiz: Id) -> Vec<Id> {
    let mut v = vec![raiz];
    let mut i = 0;
    while i < v.len() {
        let p = v[i];
        for f in l {
            if f.pai == p.pid && f.id.criacao >= p.criacao && !v.contains(&f.id) {
                v.push(f.id);
            }
        }
        i += 1;
    }
    v
}
/// Devolve a barra do Windows se a nossa acabar de qualquer jeito.
const GUARDA: &str = "winshell-guarda.exe";
/// Os processos a encerrar com uma linha da lista. Com `tudo`, também o que eles abriram, menos o guarda: sem ele, encerrar o winshell deixaria o PC sem
/// barra nenhuma. Encerrar o próprio guarda é escolha sua. `eu` é quem encerra: só entra se foi ele o escolhido, e por último, ou ninguém acabaria o resto.
pub fn a_encerrar(l: &[Processo], linha: &[Id], tudo: bool, eu: u32) -> Vec<Id> {
    let mut v = linha.to_vec();
    if tudo {
        for i in linha.iter().flat_map(|i| arvore(l, *i)) {
            if i.pid != eu && !v.contains(&i) && !l.iter().any(|p| p.id == i && p.nome.eq_ignore_ascii_case(GUARDA)) {
                v.push(i);
            }
        }
    }
    v.sort_by_key(|i| i.pid == eu);
    v
}
/// Quem abriu este processo, se ainda está aberto.
pub fn pai<'a>(l: &'a [Processo], p: &Processo) -> Option<&'a Processo> {
    l.iter().find(|x| x.id.pid == p.pai && x.id != p.id && x.id.criacao <= p.id.criacao)
}
pub fn por_segundo(v: f64) -> String {
    if v < 52.0 {
        "0 KB/s".into()
    } else {
        format!("{}/s", tamanho(v))
    }
}
/// "2 d 3 h", "3 h 20 min", "45 s".
pub fn duracao(s: u64) -> String {
    match s {
        s if s >= 86400 => format!("{} d {} h", s / 86400, s % 86400 / 3600),
        s if s >= 3600 => format!("{} h {} min", s / 3600, s % 3600 / 60),
        s if s >= 60 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}
pub fn em_graus(g: f64) -> String {
    format!("{g:.0} °C")
}
pub fn tamanho(b: f64) -> String {
    // Um pouco antes de 1024, que é onde o arredondamento já escreveria "1024,0 KB".
    const PASSA: f64 = 1023.95;
    let (v, u) = match b / 1024.0 {
        k if k >= PASSA * 1024.0 => (k / 1048576.0, "GB"),
        k if k >= PASSA => (k / 1024.0, "MB"),
        k => (k, "KB"),
    };
    crate::idioma::decimal(format!("{v:.1} {u}"))
}

#[cfg(test)]
mod testes {
    use super::*;
    fn p(pid: u32, criacao: i64, pai: u32, c: &str) -> Processo {
        Processo { id: Id { pid, criacao }, pai, caminho: c.into(), nome: "x".into(), sessao: 1, cpu: 1.0, memoria: 10, ..Default::default() }
    }
    #[test]
    fn agrupa_e_segue_a_arvore() {
        let l = [p(1, 1, 0, r"C:\A.exe"), p(2, 2, 1, r"c:\a.exe"), p(3, 3, 2, r"C:\b.exe"), p(4, 0, 1, r"C:\velho.exe")];
        let g = agrupar(&l);
        let a = g.iter().find(|g| g.ids.len() == 2).unwrap();
        assert_eq!((a.memoria, a.cpu, g.len()), (20, 2.0, 3));
        let mut s = l.clone();
        for p in &mut s {
            p.sessao = 0;
        }
        assert_eq!(agrupar(&s).len(), 4);
        assert_eq!(arvore(&l, l[0].id).iter().map(|i| i.pid).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(pai(&l, &l[2]).map(|p| p.id.pid), Some(2));
        assert!(pai(&l, &l[3]).is_none(), "o pai é mais novo que o filho");
        // Um ciclo termina.
        let mut a = l[..2].to_vec();
        a[0].pai = 2;
        a[0].id.criacao = 2;
        assert_eq!(arvore(&a, a[0].id).len(), 2);
    }
    #[test]
    fn encerrar_o_winshell_deixa_o_guarda() {
        let casa = |n: &str| format!(r"C:\Program Files\winshell\{n}");
        let mut l = vec![p(1, 1, 0, &casa("winshell.exe")), p(2, 2, 1, &casa("winshell-guarda.exe")), p(3, 3, 1, r"C:\jogo.exe"), p(4, 4, 3, r"C:\filho.exe"), p(5, 5, 9, r"C:\outro.exe")];
        l.iter_mut().for_each(|x| x.nome = x.caminho.rsplit('\\').next().unwrap().into());
        let linha = |n: &str| agrupar(&l).into_iter().find(|g| g.caminho.ends_with(n)).unwrap().ids;
        let ids = |n: &str, tudo| a_encerrar(&l, &linha(n), tudo, 0).iter().map(|i| i.pid).collect::<Vec<_>>();
        assert_eq!((ids("winshell.exe", false), ids("winshell.exe", true)), (vec![1], vec![1, 3, 4]));
        assert_eq!(ids("winshell-guarda.exe", true), [2]);
        // Um guarda do tempo em que ele era outro `winshell.exe` sairia junto, na mesma linha.
        l[1].caminho = l[0].caminho.clone();
        assert_eq!(agrupar(&l).iter().find(|g| g.caminho.ends_with("winshell.exe")).unwrap().ids.len(), 2);
    }
    /// Encerrado no meio, o Tarefas deixaria o resto da lista por encerrar e não contaria nada a ninguém.
    #[test]
    fn quem_encerra_nao_se_encerra_no_meio() {
        let l = [p(1, 1, 0, r"C:\explorer.exe"), p(2, 2, 1, r"C:\tarefas.exe"), p(3, 3, 1, r"C:\jogo.exe"), p(4, 4, 2, r"C:\aberto-daqui.exe"), p(5, 5, 1, r"C:\tarefas.exe")];
        let ids = |linha: &[u32], tudo| a_encerrar(&l, &linha.iter().map(|n| l[*n as usize - 1].id).collect::<Vec<_>>(), tudo, 2).iter().map(|i| i.pid).collect::<Vec<_>>();
        assert_eq!(ids(&[1], true), [1, 3, 5, 4]);
        // Escolhido de propósito, é o último.
        assert_eq!((ids(&[2, 5], false), ids(&[2, 5], true)), (vec![5, 2], vec![5, 4, 2]));
        assert_eq!(ids(&[2], false), [2]);
    }
    #[test]
    fn um_grupo_so_esta_pausado_se_todos_estao() {
        let mut l = [p(1, 1, 0, r"C:\A.exe"), p(2, 2, 1, r"c:\a.exe")];
        l[0].pausado = true;
        assert!(!agrupar(&l)[0].pausado);
        l[1].pausado = true;
        l[1].janela = true;
        let g = agrupar(&l);
        assert!(g[0].pausado && g[0].tipo == Tipo::Janela);
    }
    #[test]
    fn tipos() {
        assert_eq!(p(1, 1, 0, r"C:\Windows\System32\x.exe").tipo(), Tipo::Windows);
        assert_eq!(p(1, 1, 0, r"C:\Programas\x.exe").tipo(), Tipo::Fundo);
    }
    #[test]
    fn tamanhos() {
        assert_eq!((tamanho(1536.0).as_str(), tamanho(1572864.0).as_str()), ("1,5 KB", "1,5 MB"));
        let t = |b: f64| tamanho(b);
        assert_eq!([t(0.0), t(1048524.0), t(1048575.0), t(1048576.0), t(1073741823.0), t(1073741824.0), t(5e12)], ["0,0 KB", "1023,9 KB", "1,0 MB", "1,0 MB", "1,0 GB", "1,0 GB", "4656,6 GB"]);
        assert_eq!([0.0, 51.9, 52.0, 1024.0, 3.5 * 1048576.0].map(por_segundo), ["0 KB/s", "0 KB/s", "0,1 KB/s", "1,0 KB/s", "3,5 MB/s"]);
    }
    #[test]
    fn duracoes() {
        let d = [0, 59, 60, 3599, 3600, 86399, 86400, 10 * 86400 + 7200].map(duracao);
        assert_eq!(d, ["0 s", "59 s", "1 min", "59 min", "1 h 0 min", "23 h 59 min", "1 d 0 h", "10 d 2 h"]);
    }
}
