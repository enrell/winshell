//! Dados de exemplo para os testes de tela (`--roteiro … --amostra`): nada é lido do PC. Não entra na versão final.
use crate::{
    estado::Estado,
    servico::{Chegou, Linha, Pedido, Situacao},
};
use std::sync::Arc;
use winshell::{
    copias::{cofre, item::Copia, permissoes::Regra},
    ui::*,
};

const LONGO: &str = "Morning light comes in through the kitchen window and draws a rectangle on the floor. Whoever walks by early knows it is time to open the door, \
water the plants and put the kettle on. The rest of the day comes later, unhurried, in whatever order things show up.\n\n";
fn desenho(l: u32, a: u32, f: impl Fn(f32, f32) -> Option<Cor>) -> Pixels {
    let mut d = vec![0u8; (l * a * 4) as usize];
    for (i, p) in d.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % l) as f32 / l as f32, (i as u32 / l) as f32 / a as f32);
        if let Some(c) = f(x, y) {
            let b = |v: f32| (v * 255.0) as u8;
            p.copy_from_slice(&[b(c.b), b(c.g), b(c.r), 255]);
        }
    }
    Pixels { l, a, dados: d }
}
/// Imagem de exemplo em tamanho de tela.
fn quadro(l: u32, a: u32) -> Pixels {
    desenho(l, a, |x, y| {
        Some(if (x - 0.72).hypot((y - 0.32) * 0.6) < 0.13 {
            AMARELO
        } else if y > 0.55 + 0.25 * (x * 7.0).sin().abs() {
            VERDE
        } else if y > 0.45 + (x - 0.4).abs() * 0.5 {
            VIOLETA
        } else {
            MARINHO
        })
    })
}
pub fn por(s: &mut Estado) {
    let nav = r"C:\Sample\Browser.exe";
    let cod = r"C:\Sample\Code.exe";
    let longo = LONGO.repeat(60);
    let t = |id: u64, min: u64, origem: &str, x: &str| Copiado { id, min, origem: origem.into(), copia: Copia::de_texto(x) };
    let mut l = vec![
        t(1, 0, cod, "fn add(a: u32, b: u32) -> u32 {\n    a + b\n}\n\n#[test]\nfn adds() {\n    assert_eq!(add(2, 2), 4);\n}"),
        t(2, 4, nav, "https://example.com/geometry/triangles?page=3"),
        t(4, 26, r"C:\Sample\Brush.exe", "#FF5A5F"),
        t(5, 58, nav, &longo),
        t(6, 200, r"C:\Windows\System32\notepad.exe", "List: apples, bread, coffee and milk"),
        t(7, 1500, cod, "cargo test --locked"),
        t(8, 4400, nav, "(11) 5555-0100"),
        t(9, 9000, "", "42 Shape Street"),
    ];
    let cab: Vec<u8> = [40u32, 1920, 1080, 1 | 24 << 16, 0, 0, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut d = cab;
    d.resize(40 + 1920 * 1080 * 3, 0);
    l.insert(2, Copiado { id: 3, min: 11, origem: String::new(), copia: Copia(vec![("#8".into(), d)]) });
    let agora = cofre::agora();
    s.itens = l
        .into_iter()
        .filter_map(|c| Some(Arc::new(Linha::nova(c.id, Arc::new(c.copia.meta(&c.origem, agora - c.min * 60_000 - 5_000)?)))))
        .collect();
    s.situacao = Situacao::Pronta;
    s.guarda = true;
    s.programas = vec![
        (r"C:\Sample\Bridge.exe".into(), Regra::Monitor),
        (r"C:\Sample\Capture.exe".into(), Regra::Permitido),
        (r"C:\Sample\Curious.exe".into(), Regra::Barrado),
    ];
    s.tentaram = [(r"C:\Sample\Curious.exe".to_string(), 14), (r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_string(), 1)].into();
    s.sem_nome = 3;
}
struct Copiado {
    id: u64,
    min: u64,
    origem: String,
    copia: Copia,
}
/// Como o serviço responderia.
pub fn responde(s: &mut Estado, p: &Pedido) {
    let r = match p {
        Pedido::Imagem { id, grande, l, a } => {
            let e = (*l as f32 / 1920.0).min(*a as f32 / 1080.0).min(1.0);
            Chegou::Imagem { id: *id, grande: *grande, px: (*id != 77).then(|| quadro(((1920.0 * e) as u32).max(1), ((1080.0 * e) as u32).max(1))) }
        }
        Pedido::Apagar(id) => Chegou::Apagada(*id),
        Pedido::Programa(exe, r) => {
            let mut l = s.programas.clone();
            l.retain(|x| x.0 != *exe);
            l.push((exe.clone(), *r));
            Chegou::Programas(l)
        }
        Pedido::Codigo => Chegou::Codigo("0123-4567-89AB-CDEF-GHJK-MNPQ-RSTV-WXYZ-0123-4567-89AB-CDEF-GHJK-MNPQ".into()),
        Pedido::Recuperar(_) => Chegou::Situacao(Situacao::PrecisaCodigo { errado: true }),
        Pedido::Assumir => Chegou::Situacao(Situacao::Pronta),
        Pedido::Recomecar => {
            s.chegou(Chegou::Todas { itens: vec![], perdidos: 0, presos: false });
            Chegou::Situacao(Situacao::Pronta)
        }
        Pedido::Usar { .. } | Pedido::Guardar(_) => return,
    };
    s.chegou(r);
}
/// Casos difíceis para as fotos.
pub fn caso(s: &mut Estado, nome: &str) {
    match nome {
        "vazio" => {
            s.itens.clear();
            s.programas.clear();
            s.tentaram.clear();
            s.sem_nome = 0;
        }
        "nomes" => {
            let g = "An absurdly long name that doesn't fit anywhere on this screen, not even the biggest one";
            let c = Copia::de_texto(&[g, g, g].join("")).meta(&format!(r"C:\Sample\{g}.exe"), 1).map(Arc::new);
            if let Some(c) = c {
                s.itens = (1..400).map(|i| Arc::new(Linha::nova(i, c.clone()))).collect();
            }
            s.programas = (0..30).map(|i| (format!(r"C:\Sample\{i} {g}.exe"), Regra::Barrado)).collect();
            s.sem_nome = 1_234_567;
        }
        "uso" => s.situacao = Situacao::EmUso,
        "codigo" => s.situacao = Situacao::PrecisaCodigo { errado: false },
        "parada" => s.situacao = Situacao::Parada("There is not enough space on the disk. (os error 112)".into()),
        "erro" => {
            let m = s.itens.iter().find(|i| i.id == 3).map(|i| i.meta.clone());
            if let Some(m) = m {
                s.itens.insert(0, Arc::new(Linha::nova(77, m)));
            }
            (s.perdidos, s.presos) = (48_300, true);
            let e = "There is not enough space on the disk. (os error 112)";
            s.falha = Some((tf!("The last copy wasn't saved: {e}", e), None));
        }
        n => eprintln!("caso desconhecido: {n}"),
    }
}
