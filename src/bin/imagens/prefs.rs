//! O que o programa lembra, em `HKCU\Software\winshell\Imagens`. Sem `unsafe`.
//! Pode haver várias janelas abertas, cada uma em um processo: o que se grava é a mudança sobre o que está guardado agora, nunca a lista que esta
//! janela leu ao abrir. Isso corre em uma linha de execução própria, na ordem em que foi pedido.
use std::{path::{Path, PathBuf}, sync::mpsc::{channel, Receiver, Sender}, thread::JoinHandle};
use winshell::tela::Preferencias;

use crate::{gravar::Formato, lista::Ordem};

/// Quantas das últimas vistas ficam na tela inicial.
const RECENTES: usize = 24;
/// O registro aceita textos grandes, mas a leitura para em 64 KB; listas maiores são divididas.
const PEDACO: usize = 28_000;

/// `|` não pode existir em um caminho do Windows, então serve de separador.
fn juntar(v: &[PathBuf]) -> Vec<String> {
    let mut r = vec![String::new()];
    for p in v {
        let p = p.to_string_lossy();
        if r.last().is_some_and(|u| !u.is_empty() && u.len() + p.len() + 1 > PEDACO) { r.push(String::new()); }
        if let Some(u) = r.last_mut() { if !u.is_empty() { u.push('|'); } u.push_str(&p); }
    }
    r
}
fn separar(t: &str) -> impl Iterator<Item = PathBuf> + '_ { t.split('|').filter(|p| !p.is_empty()).map(PathBuf::from) }
/// O Windows não diferencia maiúsculas em caminhos.
pub fn mesmo(a: &Path, b: &Path) -> bool { a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase() }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listas { pub recentes: Vec<PathBuf>, pub favoritas: Vec<PathBuf> }
enum Mudanca { Viu(PathBuf), EsquecerVistas, Favorita(PathBuf, bool), Renomeou(PathBuf, PathBuf) }

impl Listas {
    fn ler(k: &Preferencias) -> Listas {
        Listas {
            recentes: k.texto("Recentes").map(|t| separar(&t).take(RECENTES).collect()).unwrap_or_default(),
            favoritas: (
                0..k.numero("Favoritas").unwrap_or(0).min(64)
            ).filter_map(|i| k.texto(&format!("Favoritas{i}"))).flat_map(|t| separar(&t).collect::<Vec<_>>()).collect(),
        }
    }
    fn gravar(&self, k: &Preferencias, antes: &Listas) {
        if self.recentes != antes.recentes { k.gravar_texto("Recentes", juntar(&self.recentes).first().map_or("", |t| t)); }
        if self.favoritas == antes.favoritas { return; }
        let v = juntar(&self.favoritas);
        let havia = k.numero("Favoritas").unwrap_or(0).min(64);
        for (i, t) in v.iter().enumerate() { k.gravar_texto(&format!("Favoritas{i}"), t); }
        k.gravar_numero("Favoritas", v.len() as u32);
        for i in v.len() as u32..havia { k.apagar(&format!("Favoritas{i}")); }
    }
    fn mudar(&mut self, m: &Mudanca) {
        let Listas { recentes, favoritas } = self;
        match m {
            Mudanca::Viu(p) => { recentes.retain(|r| !mesmo(r, p)); recentes.insert(0, p.clone()); recentes.truncate(RECENTES); }
            Mudanca::EsquecerVistas => recentes.clear(),
            Mudanca::Favorita(p, sim) => { favoritas.retain(|f| !mesmo(f, p)); if *sim { favoritas.push(p.clone()); } }
            Mudanca::Renomeou(de, para) => for p in favoritas.iter_mut().chain(recentes) { if mesmo(p, de) { *p = para.clone(); } },
        }
    }
}

enum Pedido { Listas(Mudanca), Numero(&'static str, u32), Reler(Box<dyn FnOnce(Listas) + Send>) }
fn trabalhar(chave: String, pedidos: Receiver<Pedido>) {
    for p in pedidos {
        let Some(k) = Preferencias::abrir(&chave) else { continue };
        match p {
            Pedido::Listas(m) => { let antes = Listas::ler(&k); let mut l = antes.clone(); l.mudar(&m); l.gravar(&k, &antes); }
            Pedido::Numero(n, v) => k.gravar_numero(n, v),
            Pedido::Reler(diz) => diz(Listas::ler(&k)),
        }
    }
}

pub struct Prefs { pub listas: Listas, /// Quantas vezes as listas mudaram por esta janela.
    pub vez: u64, /// Segundos entre as fotos da apresentação.
    pub intervalo: u32, pub aleatoria: bool, pub ordem: Ordem, pub formato: Formato, pub qualidade: u32,
    chave: String, /// Os números como foram lidos ou gravados por último: só o que mudou aqui vai para o registro.
    guardados: [u32; 5], fila: Option<(Sender<Pedido>, JoinHandle<()>)> }

impl Prefs {
    pub fn ler() -> Prefs { Prefs::de("Imagens") }
    pub fn de(chave: &str) -> Prefs {
        let mut p = Prefs {
            listas: Listas::default(), vez: 0, intervalo: 5, aleatoria: false, ordem: Ordem::Nome, formato: Formato::Jpeg, qualidade: 90,
            chave: chave.into(), guardados: [0; 5], fila: None
        };
        if let Some(k) = Preferencias::abrir(chave) {
            p.listas = Listas::ler(&k);
            p.intervalo = k.numero("Intervalo").unwrap_or(5).clamp(1, 60);
            p.aleatoria = k.numero("Aleatoria") == Some(1);
            p.ordem = match k.numero("Ordem") { Some(1) => Ordem::Data, Some(2) => Ordem::Tamanho, _ => Ordem::Nome };
            p.formato = Formato::de_numero(k.numero("Formato").unwrap_or(0));
            p.qualidade = k.numero("Qualidade").unwrap_or(90).clamp(10, 100);
        }
        p.guardados = p.numeros().map(|n| n.1);
        p
    }
    fn numeros(&self) -> [(&'static str, u32); 5] {
        [
            ("Intervalo", self.intervalo), ("Aleatoria", self.aleatoria as u32), ("Ordem", self.ordem as u32), ("Formato", self.formato as u32),
            ("Qualidade", self.qualidade)
        ]
    }
    fn pedir(&mut self, p: Pedido) {
        let (tx, _) = self.fila.get_or_insert_with(|| { let (tx, rx) = channel(); let k = self.chave.clone(); (tx, std::thread::spawn(move || trabalhar(k, rx))) });
        let _ = tx.send(p);
    }
    fn mudar(&mut self, m: Mudanca) { self.vez += 1; self.listas.mudar(&m); self.pedir(Pedido::Listas(m)); }
    pub fn gravar_simples(&mut self) {
        for (i, (n, v)) in self.numeros().into_iter().enumerate() { if self.guardados[i] != v { self.guardados[i] = v; self.pedir(Pedido::Numero(n, v)); } }
    }
    /// As listas como estão guardadas, com o que as outras janelas mudaram. `diz` corre em outra linha e não pode demorar: as gravações esperam por ela.
    pub fn reler(&mut self, diz: impl FnOnce(Listas) + Send + 'static) { self.pedir(Pedido::Reler(Box::new(diz))); }
    /// Põe no topo das últimas vistas.
    pub fn viu(&mut self, p: &Path) { if self.listas.recentes.first().is_none_or(|r| !mesmo(r, p)) { self.mudar(Mudanca::Viu(p.into())); } }
    pub fn limpar_recentes(&mut self) { self.mudar(Mudanca::EsquecerVistas); }
    pub fn favorita(&self, p: &Path) -> bool { self.listas.favoritas.iter().any(|f| mesmo(f, p)) }
    pub fn favoritar(&mut self, p: &Path, sim: bool) { self.mudar(Mudanca::Favorita(p.into(), sim)); }
    /// O arquivo mudou de nome: a marca de favorita e as últimas vistas vão junto.
    pub fn renomeou(&mut self, de: &Path, para: &Path) { self.mudar(Mudanca::Renomeou(de.into(), para.into())); }
}
/// Sai só depois de gravar o que foi pedido.
impl Drop for Prefs { fn drop(&mut self) { if let Some((tx, fim)) = self.fila.take() { drop(tx); let _ = fim.join(); } } }

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn listas_grandes_se_dividem_e_voltam_iguais() {
        let v: Vec<PathBuf> = (0..3000).map(|i| PathBuf::from(format!(r"C:\Fotos\Viagem número {i}\imagem com nome comprido {i}.jpg"))).collect();
        let j = juntar(&v);
        assert!(j.len() > 3 && j.iter().all(|t| t.encode_utf16().count() * 2 < 65_536));
        assert_eq!(j.iter().flat_map(|t| separar(t).collect::<Vec<_>>()).collect::<Vec<_>>(), v);
        assert_eq!(juntar(&[]), [""]); assert_eq!(separar("").count(), 0);
    }
    #[test]
    fn maiusculas_nao_importam() { assert!(mesmo(Path::new(r"C:\Á\b.JPG"), Path::new(r"c:\á\B.jpg"))); assert!(!mesmo(Path::new("a"), Path::new("b"))); }
    /// Duas janelas abertas antes de qualquer mudança: a segunda a gravar não pode apagar o que a primeira guardou.
    #[test]
    fn duas_janelas_somam_o_que_mudam() {
        winshell::tela::preferencias_de_teste();
        let chave = "Imagens de duas janelas";
        let (mut a, mut b) = (Prefs::de(chave), Prefs::de(chave));
        let p = |n: &str| PathBuf::from(format!(r"C:\{n}.jpg"));
        for n in ["1", "2"] { a.favoritar(&p(n), true); a.viu(&p(n)); }
        a.intervalo = 8;
        a.gravar_simples();
        drop(a);
        b.favoritar(&p("3"), true);
        b.viu(&p("3"));
        b.ordem = Ordem::Data;
        b.gravar_simples();
        // Desmarcar uma que só a outra janela marcou, e mudar o nome de outra dela.
        b.favoritar(&p("1"), false);
        b.renomeou(&p("2"), &p("dois"));
        let (tx, rx) = channel();
        b.reler(move |l| tx.send(l).unwrap());
        let l = rx.recv().unwrap();
        assert_eq!((&l.favoritas, &l.recentes), (&vec![p("dois"), p("3")], &vec![p("3"), p("dois"), p("1")]));
        drop(b);
        let mut c = Prefs::de(chave);
        assert_eq!((&c.listas, c.intervalo, c.ordem), (&l, 8, Ordem::Data));
        c.limpar_recentes();
        drop(c);
        assert_eq!(Prefs::de(chave).listas, Listas { recentes: vec![], favoritas: l.favoritas });
    }
}
