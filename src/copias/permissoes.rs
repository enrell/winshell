//! Quais programas podem ler sozinhos. A identidade de cada um é o caminho completo do executável.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Regra {
    Permitido,
    Barrado,
    /// Programa que lê sozinho a cada cópia, como os de sincronização. Recebe cada cópia poucas vezes e nunca a que ele mesmo fez:
    /// sem isso, cada entrega geraria um aviso, e ele leria sem parar.
    Monitor,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Permissoes(BTreeMap<String, (String, Regra)>);
impl Permissoes {
    pub fn regra(&self, exe: &str) -> Option<Regra> {
        self.0.get(&exe.to_lowercase()).map(|r| r.1)
    }
    pub fn definir(&mut self, exe: &str, r: Regra) {
        self.0.insert(exe.to_lowercase(), (exe.into(), r));
    }
    pub fn lista(&self) -> Vec<(String, Regra)> {
        self.0.values().cloned().collect()
    }
    pub fn empacotar(&self) -> Vec<u8> {
        let letra = |r: &Regra| match r {
            Regra::Permitido => 'P',
            Regra::Barrado => 'B',
            Regra::Monitor => 'M',
        };
        self.0.values().map(|(e, r)| format!("{}{e}\n", letra(r))).collect::<String>().into_bytes()
    }
    pub fn desempacotar(b: &[u8]) -> Self {
        let mut p = Self::default();
        for l in String::from_utf8_lossy(b).lines() {
            let r = match l.chars().next() {
                Some('P') => Regra::Permitido,
                Some('B') => Regra::Barrado,
                Some('M') => Regra::Monitor,
                _ => continue,
            };
            p.definir(&l[1..], r);
        }
        p
    }
}
/// O nome do arquivo no fim de um caminho.
pub fn nome(exe: &str) -> &str {
    exe.rsplit('\\').next().unwrap_or(exe)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn vai_e_volta() {
        let mut p = Permissoes::default();
        p.definir(r"C:\A\Um.exe", Regra::Permitido);
        p.definir(r"C:\B\Dois.exe", Regra::Monitor);
        p.definir(r"c:\a\um.EXE", Regra::Barrado);
        assert_eq!(p.regra(r"C:\a\UM.exe"), Some(Regra::Barrado));
        assert_eq!(p.lista().len(), 2);
        assert_eq!(Permissoes::desempacotar(&p.empacotar()), p);
        assert_eq!(Permissoes::desempacotar(b"X\n\nlixo\n"), Permissoes::default());
        assert_eq!(nome(r"C:\B\Dois.exe"), "Dois.exe");
    }
}
