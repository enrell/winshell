//! O que ocupa cada disco. A conta percorre o disco inteiro com prioridade baixa, só quando você abre "Este
//! computador", e fica guardada: da próxima vez aparece na hora.
use super::{enderecos::*, fundo::*, itens::*, listar};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use winshell::{
    tela::Preferencias,
    ui::{Cor, AMARELO, AZUL, CORAL, LARANJA, VERDE, VIOLETA},
};

pub const PARTES: [(&str, Cor); 7] = [
    (marca!("Games"), VIOLETA),
    (marca!("Apps"), AZUL),
    (marca!("Photos and videos"), CORAL),
    (marca!("Music"), VERDE),
    (marca!("Documents"), Cor::hex(0xcdcdd8)),
    ("Windows", AMARELO),
    (marca!("Others"), LARANJA),
];
const JOGOS: usize = 0;
const APPS: usize = 1;
const FOTOS: usize = 2;
const MUSICAS: usize = 3;
const DOCS: usize = 4;
const WINDOWS: usize = 5;
const OUTROS: usize = 6;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Uso {
    pub partes: [u64; 7],
    /// Quando a conta terminou. 0: ainda está contando.
    pub quando: i64,
}
impl Uso {
    /// Encaixa a conta no que o disco diz estar ocupado: arquivos com dois nomes são contados duas vezes no Windows.
    pub fn ajustado(&self, ocupado: u64) -> [u64; 7] {
        let mut p = self.partes;
        let soma: u64 = p.iter().sum();
        if soma > ocupado {
            let mut sobra = soma - ocupado;
            for i in [WINDOWS, APPS, OUTROS, JOGOS, DOCS, MUSICAS, FOTOS] {
                let t = sobra.min(p[i]);
                p[i] -= t;
                sobra -= t;
            }
        } else if self.quando > 0 {
            p[OUTROS] += ocupado - soma;
        }
        p
    }
}
fn chave(raiz: &str) -> String {
    format!("Uso {}", raiz.trim_end_matches('\\'))
}
pub fn guardado(p: &Option<Preferencias>, raiz: &str) -> Option<Uso> {
    if let Some(a) = amostra() {
        let t = std::fs::read_to_string(a.join("uso.txt")).ok()?;
        return t.lines().find_map(|l| l.strip_prefix(raiz)).and_then(|l| ler(l.trim_start_matches('|')));
    }
    ler(&p.as_ref()?.texto(&chave(raiz))?)
}
fn ler(t: &str) -> Option<Uso> {
    let n: Vec<u64> = t.split(';').map_while(|x| x.trim().parse().ok()).collect();
    if n.len() != 8 {
        return None;
    }
    let mut u = Uso { quando: n[7] as i64, ..Default::default() };
    u.partes.copy_from_slice(&n[..7]);
    Some(u)
}
pub fn guardar(p: &Option<Preferencias>, raiz: &str, u: &Uso) {
    if let Some(p) = p {
        let t: Vec<String> = u.partes.iter().copied().chain([u.quando as u64]).map(|v| v.to_string()).collect();
        p.gravar_texto(&chave(raiz), &t.join(";"));
    }
}
/// Em que parte entra cada pasta e, dentro das comuns, cada arquivo.
fn da_pasta(pai: Option<usize>, nivel: u32, nome: &str) -> Option<usize> {
    if pai.is_some() && pai != Some(APPS) {
        return pai;
    }
    let n = nome.to_lowercase();
    if ["steamapps", "steamlibrary", "xboxgames", "epic games", "gog games", "gog galaxy", "riot games", "ubisoft game launcher", "ea games", "jogos", "games"]
        .contains(&n.as_str())
    {
        return Some(JOGOS);
    }
    if nivel == 0 {
        if n.starts_with("windows") || n.starts_with("$win") || ["system volume information", "recovery", "perflogs", "$recycle.bin"].contains(&n.as_str()) {
            return Some(if n == "$recycle.bin" { OUTROS } else { WINDOWS });
        }
        if n.starts_with("program files") || n == "programdata" {
            return Some(APPS);
        }
    }
    if n == "appdata" {
        return Some(APPS);
    }
    pai
}
fn do_arquivo(pasta: Option<usize>, nivel: u32, i: &Item) -> usize {
    if let Some(p) = pasta {
        return p;
    }
    if nivel == 0 && ["pagefile.sys", "hiberfil.sys", "swapfile.sys"].contains(&i.nome.to_lowercase().as_str()) {
        return WINDOWS;
    }
    match i.tipo {
        Tipo::Imagem | Tipo::Video => FOTOS,
        Tipo::Musica => MUSICAS,
        Tipo::Documento | Tipo::Pdf | Tipo::Planilha | Tipo::Apresentacao => DOCS,
        _ => OUTROS,
    }
}
pub fn medir(raiz: String, canal: Canal, parar: Parar) {
    trabalhar("medir disco", move || {
        baixa_prioridade();
        let mut u = Uso::default();
        let mut fila: Vec<(PathBuf, Option<usize>, u32)> = vec![(PathBuf::from(&raiz), None, 0)];
        let mut desde = Instant::now();
        while let Some((d, parte, nivel)) = fila.pop() {
            let _ = listar::pasta(&d, &parar, &mut |i| {
                if i.entra() {
                    fila.push((d.join(&i.nome), da_pasta(parte, nivel, &i.nome), nivel + 1));
                } else if !i.pasta && !i.na_nuvem() {
                    u.partes[do_arquivo(parte, nivel, &i)] += i.tam;
                }
                true
            });
            if parar.parou() {
                return;
            }
            if desde.elapsed() > Duration::from_millis(500) {
                desde = Instant::now();
                if !canal.mandar(Novidade::Uso(raiz.clone(), u.clone())) {
                    return;
                }
            }
        }
        u.quando = agora();
        canal.mandar(Novidade::Uso(raiz, u));
    });
}
/// Medir de novo depois de uma semana.
pub fn velho(u: &Uso) -> bool {
    agora() - u.quando > 7 * DIA
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn a_conta_do_disco_entra_no_onedrive() {
        let m = crate::operacoes::provas::com_onedrive("disco onedrive");
        let (tx, rx) = std::sync::mpsc::channel();
        let raiz = m.join("raiz").to_string_lossy().into_owned();
        medir(raiz, Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador() }, Parar::default());
        let u = loop {
            match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                Novidade::Uso(_, u) if u.quando > 0 => break u,
                _ => {}
            }
        };
        assert_eq!(u.partes.iter().sum::<u64>(), 2 + 3 + 4);
    }
    #[test]
    fn cada_coisa_em_sua_parte() {
        assert_eq!(da_pasta(None, 0, "Windows"), Some(WINDOWS));
        assert_eq!(da_pasta(None, 0, "Program Files (x86)"), Some(APPS));
        assert_eq!(da_pasta(Some(APPS), 2, "steamapps"), Some(JOGOS));
        assert_eq!(da_pasta(Some(JOGOS), 3, "windows"), Some(JOGOS));
        assert_eq!(da_pasta(None, 3, "Windows"), None);
        assert_eq!(da_pasta(None, 2, "AppData"), Some(APPS));
        let i = |n: &str| Item::novo(n.into(), false, 1, 0, 0, 0);
        assert_eq!(
            [
                do_arquivo(None, 0, &i("pagefile.sys")),
                do_arquivo(None, 3, &i("a.mp4")),
                do_arquivo(Some(JOGOS), 3, &i("a.mp4")),
                do_arquivo(None, 3, &i("x.bin"))
            ],
            [WINDOWS, FOTOS, JOGOS, OUTROS]
        );
    }
    #[test]
    fn conta_fecha_com_o_disco() {
        let mut u = Uso { partes: [10, 10, 10, 0, 0, 50, 0], quando: 0 };
        assert_eq!(u.ajustado(60), [10, 10, 10, 0, 0, 30, 0]);
        assert_eq!(u.ajustado(100), u.partes);
        u.quando = 1;
        assert_eq!(u.ajustado(100)[OUTROS], 20);
        assert_eq!(u.ajustado(5).iter().sum::<u64>(), 5);
        assert_eq!(ler("1;2;3;4;5;6;7;8").unwrap().partes[6], 7);
        assert_eq!(ler("1;2"), None);
    }
}
