//! Dados de exemplo para os testes de tela (`--roteiro … --amostra`): nada é lido do PC. Não entra na versão final.
#![cfg_attr(not(debug_assertions), allow(dead_code))]
use crate::{
    estado::Estado,
    motor::{
        aparelhos::{Radio, Rede},
        apps,
        avisos::{Acesso, Aviso},
        bandeja::Icone,
        indice::Achado,
        janelas::Janela,
        midia::Musica,
        recentes::Recente,
        som::{Canal, Saida, Volume},
        tempo::{Data, Momento},
        Entrada,
    },
};
use std::rc::Rc;
use winshell::ui::{Cor, Pixels, AMARELO, AZUL, CORAL, LARANJA, MARINHO, VERDE, VIOLETA};

const PROGRAMAS: [(&str, &str); 12] = [
    ("winshell-arquivos.exe", "Files"),
    ("nav", "Browser"),
    ("ter", "Terminal"),
    ("winshell-notas.exe", "Notes"),
    ("mus", "Music"),
    ("winshell-imagens.exe", "Images"),
    ("winshell-ajustes.exe", "Settings"),
    ("winshell-tarefas.exe", "Tasks"),
    ("jog", "Games"),
    ("cha", "Chat"),
    ("cod", "Code"),
    ("cal", "Calculator"),
];
fn e(chave: &str, nome: &str) -> Entrada {
    Entrada { chave: chave.into(), nome: nome.into(), abrir: chave.into() }
}
fn j(h: isize, chave: &str, titulo: &str) -> Janela {
    Janela { h, titulo: titulo.into(), chave: chave.into(), z: h as usize }
}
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
/// Dias da semana de dezembro de 2026, em centenas de nanossegundos desde 1601, como os arquivos guardam.
fn quando(dia: u32, hora: u64) -> u64 {
    let d = Data { ano: 2026, mes: 12, dia };
    (d.dias() as u64 + 134_774) * 864_000_000_000 + hora * 36_000_000_000
}

pub fn por(s: &mut Estado) {
    s.hora = "23:42".into();
    s.hoje = Data { ano: 2026, mes: 12, dia: 25 };
    s.catalogo = PROGRAMAS.iter().map(|(c, n)| e(c, n)).collect();
    for n in [
        "Sketchpad",
        "Camera",
        "Mail",
        "Video Editor",
        "Sound Recorder",
        "Maps",
        "Print Panel",
        "Whiteboard",
        "World Clock",
        "Translator",
        "Zipper",
        "7-Archive",
        "Water and Wind",
    ] {
        s.catalogo.push(e(&apps::simples(n).replace(' ', "-"), n));
    }
    s.catalogo_em = Some(0.0);
    s.fixos = PROGRAMAS[..7].iter().map(|(c, n)| e(c, n)).collect();
    s.fixos_guardados = true;
    s.fixos_menu = Some(PROGRAMAS.iter().map(|(c, n)| e(c, n)).collect());
    s.usos = [("winshell-ajustes.exe", 9), ("winshell-arquivos.exe", 7), ("nav", 5)].map(|(c, n)| (c.to_string(), n)).into();
    s.por_janelas(
        vec![
            j(1, "winshell-arquivos.exe", "Projects"),
            j(2, "nav", "Research"),
            j(3, "nav", "Reading"),
            j(4, "nav", "Map"),
            j(5, "ter", "Terminal"),
            j(6, "mus", "Triangle"),
        ],
        1,
    );
    s.areas = crate::motor::areas::Areas { nomes: vec![String::new(), String::new(), "Study".into()], atual: 0 };
    s.uso = (23, 61);
    if let Ok(mut h) = s.historia.lock() {
        *h = (0..crate::motor::uso::GUARDA).map(|i| (i as f32 * 0.31, i as f32)).map(|(x, i)| ((18.0 + 12.0 * x.sin() + 9.0 * (x * 2.7).cos()) as u8, (54.0 + i * 0.12 + 1.5 * x.sin()) as u8)).collect();
    }
    let gasto = |c: &str, n: &str, cpu, mb: u64, h| crate::motor::uso::Gasto { caminho: c.into(), nome: n.into(), cpu, memoria: mb << 20, janela: h };
    let l = [
        gasto("nav", "Browser", 11.4, 2310, Some(2)),
        gasto("mus", "Music", 4.2, 310, Some(6)),
        gasto("cod", "Code Editor", 3.1, 1240, None),
        gasto("winshell-arquivos.exe", "Files", 1.3, 62, Some(1)),
        gasto("ter", "Terminal", 0.6, 148, Some(5)),
    ];
    let mut m = l.to_vec();
    m.sort_by_key(|g| std::cmp::Reverse(g.memoria));
    use winshell::processos::{calor::{Calor, Peca}, Geral};
    let calor = |peca: Peca, graus| Calor { peca, nome: peca.nome().into(), graus, limite: Some(100.0), giros: None };
    let geral = Geral {
        ghz: Some(3.4),
        memoria_usada: (9.8 * 1073741824.0) as u64,
        memoria_total: 16 << 30,
        gpu: Some(12.0),
        disco: Some(4.0),
        lendo: 1.4e6,
        gravando: 3.2e5,
        baixando: 2.6e6,
        enviando: 8.4e4,
        ligado_ha: 12_300,
        calores: vec![calor(Peca::Processador, 52.0), calor(Peca::Video, 48.0), calor(Peca::Disco, 41.0)],
        ..Default::default()
    };
    s.detalhe = Some(Box::new(crate::motor::uso::Detalhe { geral, maiores: [l.to_vec(), m] }));
    s.barra.por("plugin:clima", Some(2));
    s.barra.andar("plugin:clima", -9);
    s.saidas_plugins.insert("clima".into(), winshell::plugins::Saida { texto: "21 °C".into(), dica: "Clear sky".into(), classe: winshell::plugins::Classe::Bom });
    s.do_programa.insert(
        "nav".into(),
        [("Reading.html", 24), ("Camera manual.pdf", 20)]
            .map(|(n, d)| Recente { nome: n.into(), caminho: format!(r"C:\Sample\{n}"), quando: quando(d, 15) })
            .to_vec(),
    );
    s.som = Some(Volume { nivel: 0.38, mudo: false, saida: "Speakers".into() });
    s.saidas = vec![
        Saida { id: "a".into(), nome: "Speakers".into(), atual: true },
        Saida { id: "b".into(), nome: "Earbuds".into(), atual: false },
    ];
    s.canais = vec![
        Canal { chave: "sistema".into(), nome: String::new(), nivel: 1.0, mudo: false },
        Canal { chave: "nav".into(), nome: "Browser".into(), nivel: 0.62, mudo: false },
        Canal { chave: "mus".into(), nome: "Music".into(), nivel: 0.8, mudo: true },
    ];
    s.rede = Rede { nome: "Network".into(), barras: None, internet: true };
    s.radios = vec![];
    s.brilho = Some(0.8);
    s.luz = Some(false);
    let capa = desenho(112, 112, |x, y| {
        let r = (x - 0.5).hypot(y - 0.5);
        Some(if y > 0.5 && (x - 0.5).abs() < (y - 0.5) {
            VERDE
        } else if r < 0.22 {
            AMARELO
        } else if r < 0.36 {
            MARINHO
        } else {
            CORAL
        })
    });
    s.capa = capa.para_tela().ok();
    s.musica = Some(Musica {
        titulo: "Triangle".into(),
        artista: "Flat Studio".into(),
        capa: None,
        tocando: true,
        volta: true,
        avanca: true,
        pausa: true,
    });
    let m = |h, min| Some(Momento { data: s.hoje, hora: h, min });
    let a = |id, app: &str, q, titulo: &str, texto: &str| Aviso {
        id,
        programa: app.into(),
        app: app.into(),
        titulo: titulo.into(),
        texto: texto.into(),
        quando: q,
    };
    s.avisos = vec![
        a(1, "Browser", m(23, 30), "", "geometric-font.zip finished downloading"),
        a(2, "Chat", m(22, 58), "", "You have 2 new messages"),
        a(3, "winshell", m(21, 14), "", "A new program wants to start with Windows"),
    ];
    s.acesso = Acesso::Sim;
    let ic = |i: u32, c: Cor, dica: &str| Icone {
        dono: 100 + i as isize,
        id: i,
        imagem: Some(Rc::new(desenho(40, 40, move |x, y| ((x - 0.5).hypot(y - 0.5) < 0.45 && (i % 2 == 0 || (x + y) < 1.2)).then_some(c)))),
        dica: dica.into(),
        chave: format!("c:\\amostra\\p{i}.exe|{i}"),
        ..Default::default()
    };
    s.bandeja.icones = vec![
        ic(1, VERDE, "Synced"),
        ic(2, AZUL, "Backup up to date"),
        ic(3, LARANJA, "Sound card"),
        ic(4, VIOLETA, "Recorder"),
        ic(5, CORAL, "Chat"),
    ];
    s.a_vista = Some(Default::default());
}
/// Como o índice responderia.
pub fn arquivos(q: &str) -> Vec<Achado> {
    [
        ("Shell architecture.md", false, 8_400),
        ("Mountains at dawn.jpg", false, 4_210_000),
        ("Budget 2027.xlsx", false, 91_000),
        ("Camera manual.pdf", false, 12_600_000),
        ("Classes", true, 0),
    ]
    .iter()
    .filter(|a| apps::pontos(a.0, &apps::simples(q)) > 0)
    .map(|(n, p, t)| Achado {
        nome: n.to_string(),
        caminho: format!(r"C:\Sample\Documents\{n}"),
        pasta: *p,
        mudou: Some(Momento { data: Data { ano: 2026, mes: 12, dia: 24 }, hora: 18, min: 5 }),
        tamanho: *t,
    })
    .collect()
}
/// Casos difíceis para as fotos.
pub fn caso(s: &mut Estado, nome: &str) {
    match nome {
        "vazio" => {
            s.avisos.clear();
            s.catalogo.clear();
            s.fixos.truncate(1);
            s.fixos_menu = Some(vec![]);
            s.por_janelas(vec![], 0);
            s.bandeja.icones.clear();
            s.musica = None;
            s.brilho = None;
            s.canais.clear();
        }
        "sem-rede" => {
            s.rede = Rede::default();
            if let Some(v) = &mut s.som {
                v.mudo = true;
            }
            s.bateria = Some((14, false));
            s.acesso = Acesso::Nao;
            s.avisos.clear();
            s.radios = vec![Radio { bluetooth: true, ligado: true }];
            s.usuario = "Test account".into();
        }
        "cheio" => {
            let n = s.catalogo.clone();
            s.fixos = n;
            s.a_vista = Some(s.bandeja.icones.iter().take(3).map(|i| i.chave.clone()).collect());
            s.bateria = Some((76, true));
            let mut l = s.janelas.clone();
            for i in 0..9 {
                l.push(j(20 + i, "ter", &format!("Session {i}")));
            }
            l.push(j(40, "zipador", "Zipper"));
            s.por_janelas(l, 40);
            s.piscando = vec![(6, s.agora)];
            for i in 4..15 {
                s.avisos.push(Aviso {
                    id: i,
                    app: "Chat".into(),
                    titulo: format!("Message {i}"),
                    texto: "Alert text".into(),
                    ..Default::default()
                });
            }
        }
        "nomes" => {
            let g = "An absurdly long name that doesn't fit anywhere on this screen, not even the biggest one";
            for x in s.catalogo.iter_mut().chain(s.fixos.iter_mut()).chain(s.fixos_menu.iter_mut().flatten()) {
                x.nome = format!("{} {g}", x.nome);
            }
            let l = s.janelas.iter().map(|x| Janela { titulo: format!("{} {g}", x.titulo), ..x.clone() }).collect();
            s.por_janelas(l, 1);
            for a in &mut s.avisos {
                a.app = g.into();
                a.titulo = g.into();
                a.texto = [g, g, g].join(" ");
            }
            if let Some(v) = &mut s.som {
                v.saida = g.into();
            }
            for x in s.saidas.iter_mut() {
                x.nome = g.into();
            }
            for x in s.canais.iter_mut() {
                x.nome = g.into();
            }
            if let Some(m) = &mut s.musica {
                m.titulo = g.into();
                m.artista = g.into();
            }
            for i in &mut s.bandeja.icones {
                i.dica = g.into();
            }
            s.usuario = g.into();
            s.rede = Rede { nome: g.into(), barras: Some(3), internet: true };
        }
        _ => println!("CASO DESCONHECIDO: {nome}"),
    }
    s.montar();
}
