//! O que o programa lembra, em `HKCU\Software\winshell\Imagens`. Sem `unsafe`.
use std::path::{Path, PathBuf};
use winshell::tela::Preferencias;

use crate::{gravar::Formato, lista::Ordem};

/// Quantas das últimas vistas ficam na tela inicial.
const RECENTES: usize = 24;
/// O registro aceita textos grandes, mas a leitura para em 64 KB; listas maiores são divididas.
const PEDACO: usize = 28_000;

pub struct Prefs { pub recentes: Vec<PathBuf>, pub favoritas: Vec<PathBuf>, /// Segundos entre as fotos da apresentação.
    pub intervalo: u32, pub aleatoria: bool, pub ordem: Ordem, pub formato: Formato, pub qualidade: u32 }

fn abrir() -> Option<Preferencias> { Preferencias::abrir("Imagens") }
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

impl Prefs {
    pub fn ler() -> Prefs {
        let mut p = Prefs { recentes: vec![], favoritas: vec![], intervalo: 5, aleatoria: false, ordem: Ordem::Nome, formato: Formato::Jpeg, qualidade: 90 };
        let Some(k) = abrir() else { return p };
        p.recentes = k.texto("Recentes").map(|t| separar(&t).take(RECENTES).collect()).unwrap_or_default();
        p.favoritas = (
            0..k.numero("Favoritas").unwrap_or(0).min(64)
        ).filter_map(|i| k.texto(&format!("Favoritas{i}"))).flat_map(|t| separar(&t).collect::<Vec<_>>()).collect();
        p.intervalo = k.numero("Intervalo").unwrap_or(5).clamp(1, 60);
        p.aleatoria = k.numero("Aleatoria") == Some(1);
        p.ordem = match k.numero("Ordem") { Some(1) => Ordem::Data, Some(2) => Ordem::Tamanho, _ => Ordem::Nome };
        p.formato = Formato::de_numero(k.numero("Formato").unwrap_or(0));
        p.qualidade = k.numero("Qualidade").unwrap_or(90).clamp(10, 100);
        p
    }
    pub fn gravar_simples(&self) {
        let Some(k) = abrir() else { return };
        for (n, v) in [
            ("Intervalo", self.intervalo), ("Aleatoria", self.aleatoria as u32), ("Ordem", self.ordem as u32), ("Formato", self.formato as u32),
            ("Qualidade", self.qualidade)
        ] {
            k.gravar_numero(n, v);
        }
    }
    fn gravar_recentes(&self) { if let Some(k) = abrir() { k.gravar_texto("Recentes", juntar(&self.recentes).first().map_or("", |t| t)); } }
    fn gravar_favoritas(&self) {
        let Some(k) = abrir() else { return };
        let v = juntar(&self.favoritas);
        let antes = k.numero("Favoritas").unwrap_or(0).min(64);
        for (i, t) in v.iter().enumerate() { k.gravar_texto(&format!("Favoritas{i}"), t); }
        k.gravar_numero("Favoritas", v.len() as u32);
        for i in v.len() as u32..antes { k.apagar(&format!("Favoritas{i}")); }
    }
    /// Põe no topo das últimas vistas.
    pub fn viu(&mut self, p: &Path) {
        if self.recentes.first().is_some_and(|r| mesmo(r, p)) { return; }
        self.recentes.retain(|r| !mesmo(r, p));
        self.recentes.insert(0, p.to_path_buf());
        self.recentes.truncate(RECENTES);
        self.gravar_recentes();
    }
    pub fn limpar_recentes(&mut self) { self.recentes.clear(); self.gravar_recentes(); }
    pub fn favorita(&self, p: &Path) -> bool { self.favoritas.iter().any(|f| mesmo(f, p)) }
    /// Marca ou desmarca. Devolve como ficou.
    pub fn favoritar(&mut self, p: &Path, sim: bool) {
        self.favoritas.retain(|f| !mesmo(f, p));
        if sim { self.favoritas.push(p.to_path_buf()); }
        self.gravar_favoritas();
    }
    /// O arquivo mudou de nome: a marca de favorita e as últimas vistas vão junto.
    pub fn renomeou(&mut self, de: &Path, para: &Path) {
        let (mut f, mut r) = (false, false);
        for p in &mut self.favoritas { if mesmo(p, de) { *p = para.to_path_buf(); f = true; } }
        for p in &mut self.recentes { if mesmo(p, de) { *p = para.to_path_buf(); r = true; } }
        if f { self.gravar_favoritas(); }
        if r { self.gravar_recentes(); }
    }
}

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
}
