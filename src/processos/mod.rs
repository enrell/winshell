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
pub use leitura::{caminho, descricao, Medidor};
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
    let (v, u) = match b {
        b if b >= 1073741824.0 => (b / 1073741824.0, "GB"),
        b if b >= 1048576.0 => (b / 1048576.0, "MB"),
        b => (b / 1024.0, "KB"),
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
    }
}
