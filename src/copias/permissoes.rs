//! Quais programas podem ler sozinhos. A identidade de cada um é o caminho completo do executável, sem contar a versão no nome das pastas.
//! O caminho vazio vale por todos os que leem sem dizer quem são.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Regra {
    Permitido,
    Barrado,
    /// Programa que lê sozinho a cada cópia, como os de sincronização. Recebe cada cópia poucas vezes e nunca a que ele mesmo fez:
    /// sem isso, cada entrega geraria um aviso, e ele leria sem parar.
    Monitor,
}
/// Por que nome um programa é lembrado. Muitos levam a versão na pasta (`app-1.0.9163`): sem tirá-la, a sua escolha se perderia a cada atualização.
pub fn chave(exe: &str) -> String {
    let exe = exe.to_lowercase();
    let Some((pasta, arq)) = exe.rsplit_once('\\') else { return exe };
    // Em um caminho de rede, números com pontos podem ser o endereço de outro PC.
    if pasta.starts_with(r"\\") {
        return exe;
    }
    let (mut o, mut resto) = (String::new(), pasta);
    while let Some(i) = resto.find(|c: char| c.is_ascii_digit()) {
        let n = resto[i..].find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(resto.len() - i);
        let numero = resto[i..i + n].trim_end_matches('.');
        o += &resto[..i];
        o += if numero.contains('.') { "*" } else { numero };
        o += &resto[i + numero.len()..i + n];
        resto = &resto[i + n..];
    }
    format!("{o}{resto}\\{arq}")
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Permissoes(BTreeMap<String, (String, Regra)>);
impl Permissoes {
    pub fn regra(&self, exe: &str) -> Option<Regra> {
        self.0.get(&chave(exe)).map(|r| r.1)
    }
    pub fn definir(&mut self, exe: &str, r: Regra) {
        self.0.insert(chave(exe), (exe.into(), r));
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
        // Quem não se identifica tem caminho vazio, e a escolha também fica guardada.
        p.definir("", Regra::Permitido);
        let p = Permissoes::desempacotar(&p.empacotar());
        assert_eq!((p.regra(""), p.regra("x.exe"), p.lista().len()), (Some(Regra::Permitido), None, 3));
    }
    #[test]
    fn a_escolha_sobrevive_a_atualizacao() {
        let mut p = Permissoes::default();
        for (antes, depois) in [
            (r"C:\Users\a\AppData\Local\Discord\app-1.0.9163\Discord.exe", r"C:\Users\a\AppData\Local\Discord\app-1.0.10001\Discord.exe"),
            (r"C:\Program Files\WindowsApps\M.Term_1.21.3231.0_x64__8wek\T.exe", r"C:\Program Files\WindowsApps\M.Term_1.22.1.0_x64__8wek\T.exe"),
            (r"C:\Edge\131.0.2903.86\webview.exe", r"c:\edge\132.0.1\WebView.exe"),
        ] {
            assert_eq!(p.regra(depois), None);
            p.definir(antes, Regra::Permitido);
            assert_eq!(p.regra(depois), Some(Regra::Permitido), "{depois}");
            p.definir(depois, Regra::Barrado);
            assert_eq!(p.regra(antes), Some(Regra::Barrado), "é o mesmo programa: uma escolha só");
        }
        assert_eq!(p.lista().len(), 3);
        // O caminho guardado é o de verdade.
        assert!(p.lista().iter().any(|x| x.0 == r"c:\edge\132.0.1\WebView.exe"));
        // Nenhum destes é a mesma coisa com outra versão.
        for (a, b) in [
            (r"C:\A\1.0\x.exe", r"C:\B\1.0\x.exe"),
            (r"C:\A\1.0\x.exe", r"C:\A\1.0\y.exe"),
            (r"C:\A 2\x.exe", r"C:\A 3\x.exe"),
            (r"C:\A\x1.0.exe", r"C:\A\x2.0.exe"),
            (r"\\10.0.0.1\p\x.exe", r"\\10.0.0.2\p\x.exe"),
            (r"C:\A\x.exe", "x.exe"),
        ] {
            assert_ne!(chave(a), chave(b));
        }
        assert_eq!((chave(""), chave(r"C:\é 1.\v2.0.\X.exe")), (String::new(), r"c:\é 1.\v*.\x.exe".into()));
    }
}
