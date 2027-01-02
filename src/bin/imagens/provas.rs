//! A janela inteira na memória, sobre uma pasta de fotos feita na hora: o que se vê e o que acontece a cada gesto. Nada daqui chega ao Windows: o que
//! o programa pede para fazer fora do quadro (Lixeira, abrir com, área de transferência) só fica anotado, e a pasta some no fim.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::Win32::{
    Graphics::Imaging::*,
    System::Com::StructuredStorage::PROPVARIANT,
    UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION},
};
use winshell::{
    transferencia::ensaio,
    ui::{roteiro::Palco, *},
};

use crate::{
    acoes::Apagada,
    edicao::Edicao,
    ler::{
        abrir, nunca,
        testes::{gravar, quadrantes, texto, Pasta},
    },
    troca::Cru,
    visor::{Gravacao, Modo, Recado, Visor},
};

/// O Imagens aberto sobre a pasta do teste. O palco vem depois do programa porque a placa de vídeo sai por último.
pub struct Janela {
    pub a: Visor,
    pub p: Palco,
    pub d: Pasta,
}

/// As fotos de toda prova, na ordem da pasta. A quinta não abre.
pub const FOTOS: [&str; 5] = ["1 praia.jpg", "2 recorte.png", "3 animada.gif", "4 mapa.bmp", "5 estragada.jpg"];
pub const PRAIA: (u32, u32) = (640, 480);

pub fn fotos(d: &Path) {
    gravar(&d.join(FOTOS[0]), &GUID_ContainerFormatJpeg, &[quadrantes(PRAIA.0, PRAIA.1)], &[]);
    let mut recorte = quadrantes(300, 200);
    recorte.dados[..300 * 4 * 50].fill(0);
    gravar(&d.join(FOTOS[1]), &GUID_ContainerFormatPng, &[recorte], &[]);
    std::fs::write(d.join(FOTOS[2]), crate::gif::testes::escrever(&[(0, 4, 0, 1, 5), (1, 2, 1, 3, 0), (3, 1, 2, 2, 20)], Some(0))).unwrap();
    gravar(&d.join(FOTOS[3]), &GUID_ContainerFormatBmp, &[quadrantes(200, 400)], &[]);
    std::fs::write(d.join(FOTOS[4]), b"\xFF\xD8\xFFlixo").unwrap();
}

impl Janela {
    /// Aberta na primeira foto de uma pasta com as de sempre.
    pub fn nova(nome: &str) -> Janela {
        let d = Pasta::nova(nome);
        fotos(&d.0);
        let p = d.0.join(FOTOS[0]);
        let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
        j.ate("a pasta", |a| !a.listando && a.chegou());
        j.mandar("assenta");
        j
    }
    pub fn sobre(d: Pasta, pedidos: Vec<PathBuf>, l: f32, a: f32) -> Janela {
        let mut p = Palco::novo(Opcoes { l, a, min: (640.0, 440.0), ..Default::default() });
        p.da_pessoa = FOTOS.map(String::from).into();
        let mut j = Janela { a: Visor::novo(pedidos), p, d };
        j.mandar("passa 16");
        j
    }
    #[track_caller]
    pub fn mandar(&mut self, r: &str) {
        self.p.mandar(&mut self.a, r);
        let d = self.p.defeitos();
        assert!(d.is_empty(), "{r}: {d:#?}");
    }
    /// Deixa as outras linhas de execução trabalharem até `sim`.
    #[track_caller]
    pub fn ate(&mut self, o_que: &str, mut sim: impl FnMut(&mut Visor) -> bool) {
        let fim = Instant::now() + Duration::from_secs(20);
        let (parado, mut esperou) = (self.a.parado(), false);
        while !sim(&mut self.a) {
            assert!(Instant::now() < fim, "esperei demais: {o_que}. Foto: {:?}. À vista: {:?}", self.nome(), self.p.nomes());
            self.mandar("passa 16");
            std::thread::sleep(Duration::from_millis(1));
            esperou = true;
        }
        // Com o PC cheio a espera é longa, e os controles sumiriam no meio do teste.
        if esperou {
            self.a.por_parado(parado);
            self.mandar("assenta");
        }
    }
    /// Vai à foto deste nome e espera ela aparecer.
    #[track_caller]
    pub fn ver(&mut self, nome: &str) {
        let i = self.a.fotos.iter().position(|f| f.nome == nome).unwrap_or_else(|| panic!("{nome} não está na lista"));
        self.a.ir(i);
        // A miniatura já conta como "chegou": espera a foto inteira, ou o motivo de não vir.
        self.ate(nome, |a| a.chegou() && (a.pronta().is_some() || a.falha().is_some()));
        self.mandar("assenta");
    }
    pub fn nome(&self) -> String {
        self.a.foto().map(|f| f.nome.clone()).unwrap_or_default()
    }
    /// Algo mudou na pasta, e a lista nova já chegou.
    #[track_caller]
    pub fn reler(&mut self) {
        let (vez, antes) = (self.a.vez, self.a.lista_pedida);
        self.a.correio().mandar(Recado::PastaMudou(vez));
        self.ate("a pasta de novo", move |a| a.lista_aplicada > antes && !a.listando);
    }
    /// Como logo depois de abrir: na primeira foto, sem edição, sem filtro e sem nada aberto por cima.
    fn limpa(&mut self) {
        let a = &mut self.a;
        (a.janela, a.menu, a.recado, a.apres.menu) = (crate::janelas::Janela::Nenhuma, None, None, None);
        (a.info, a.em_tela_cheia, a.so_favoritas) = (false, false, false);
        a.sair_dos_modos();
        a.historicos.clear();
        a.apagando.clear();
        a.filtrar(None);
        a.ir(0);
        a.vista.ajustar();
        self.ate("a primeira", |a| a.chegou());
        self.mandar("sai; assenta");
        self.p.pedidos.clear();
    }
    /// A medida com que a foto ficaria no arquivo.
    fn medida(&self) -> (u32, u32) {
        self.a.edicao().medida(self.a.medida())
    }
    /// Como o X da janela. `true`: nada segurou.
    pub fn fecha(&mut self) -> bool {
        self.a.fechar(Punho { h: Default::default() })
    }
    pub fn recado(&self) -> &str {
        self.a.recado.as_ref().map_or("", |r| &r.texto)
    }
}

/// Outro programa mexendo na pasta: espera a vez se o nosso está lendo o arquivo nesse instante.
fn insiste(f: impl Fn() -> std::io::Result<()>) {
    let fim = Instant::now() + Duration::from_secs(20);
    while let Err(e) = f() {
        assert!(Instant::now() < fim, "{e}");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn regravar(p: &Path, px: Pixels) {
    let novo = p.with_extension("novo");
    gravar(&novo, &GUID_ContainerFormatJpeg, &[px], &[]);
    insiste(|| std::fs::rename(&novo, p));
}

/// Uma mudança que pergunta antes de se perder.
fn clara() -> Edicao {
    Edicao { luz: 0.4, ..Default::default() }
}

// Tela inicial -------------------------------------------------------------------------------------------------------------
/// As preferências deste teste, separadas das dos outros que correm ao mesmo tempo.
fn so_dele(j: &mut Janela, chave: &str) {
    // Uma janela que começou na tela inicial já pediu as listas comuns a todos os testes: a resposta precisa chegar antes da troca, ou cairia
    // sobre as listas deste.
    if j.a.inicio.pediu { j.ate("o começo", |a| a.inicio.leu); }
    j.a.inicio = Default::default();
    j.a.prefs = crate::prefs::Prefs::de(chave);
}
#[test]
fn a_tela_inicial_mostra_o_que_acabou_de_ser_visto() {
    let d = Pasta::nova("inicial");
    fotos(&d.0);
    let chave = "Imagens da tela inicial";
    let mut j = Janela::sobre(d, vec![], 1280.0, 800.0);
    so_dele(&mut j, chave);
    j.a.voltar_ao_inicio();
    j.mandar("assenta");
    assert!(j.p.textos().contains(&t!("Open an image to start")) && j.p.tem(t!("Open images")) && j.p.tem(t!("Open folder")));
    // Abre, olha por um instante duas fotos, marca uma e volta.
    let pasta = j.d.0.clone();
    j.a.abrir(vec![pasta]);
    j.ate("a pasta", |a| !a.listando && a.chegou());
    j.mandar("passa 1000");
    j.ver(FOTOS[1]);
    j.mandar("passa 1000; tecla f; assenta");
    let vistas = [j.d.0.join(FOTOS[1]), j.d.0.join(FOTOS[0])];
    assert_eq!((&j.a.prefs.listas.recentes[..], &j.a.prefs.listas.favoritas[..]), (&vistas[..], &vistas[..1]));
    // Nessa hora, outra janela marca mais uma.
    let mut outra = crate::prefs::Prefs::de(chave);
    outra.favoritar(&j.d.0.join(FOTOS[3]), true);
    drop(outra);
    j.a.voltar_ao_inicio();
    // Com um disco de rede desligado a resposta demora: as portas de entrada não esperam por ela.
    j.a.inicio = Default::default();
    j.a.inicio.pediu = true;
    j.mandar("assenta");
    assert!(j.p.tem(t!("Open images")) && j.p.tem(t!("Open folder")) && j.p.textos().contains(&t!("Last viewed")), "{:?}", j.p.nomes());
    j.a.voltar_ao_inicio();
    j.ate("a tela inicial", |a| a.inicio.leu);
    j.mandar("assenta");
    assert!(j.p.tem(FOTOS[0]) && j.p.tem(FOTOS[1]) && !j.p.tem(FOTOS[3]));
    j.mandar(&format!("clique_em {}; assenta", t!("Favorites")));
    assert!(!j.p.tem(FOTOS[0]) && j.p.tem(FOTOS[1]) && j.p.tem(FOTOS[3]));
    // Da grade, abre a marcada na sequência das favoritas.
    j.mandar(&format!("clique_em {}", FOTOS[1]));
    j.ate("a favorita", |a| !a.listando && a.chegou());
    assert_eq!((j.nome().as_str(), j.a.fotos.len()), (FOTOS[1], 2));
    // Uma que sumiu do disco não aparece mais, e limpar leva todas. `leu` ainda vale da visita anterior: sem zerar, a conferência
    // aconteceria antes de a pasta ser lida de novo.
    j.a.voltar_ao_inicio();
    j.a.inicio.leu = false;
    insiste(|| std::fs::remove_file(j.d.0.join(FOTOS[0])));
    j.ate("a tela inicial", |a| a.inicio.leu && a.inicio.pediu);
    j.mandar(&format!("assenta; clique_em {}; assenta", t!("Last viewed")));
    assert!(!j.p.tem(FOTOS[0]) && j.p.tem(FOTOS[1]), "{:?}", j.p.nomes());
    j.mandar(&format!("clique_em {}", t!("Clear last viewed")));
    j.ate("limpar", |a| a.inicio.leu && a.inicio.pediu && a.inicio.recentes.is_empty());
    assert!(j.a.prefs.listas.recentes.is_empty() && j.a.prefs.listas.favoritas.len() == 2);
}

// Passar de foto -----------------------------------------------------------------------------------------------------------
#[test]
fn passar_de_foto() {
    let mut j = Janela::nova("passar");
    assert_eq!((j.nome().as_str(), j.a.fotos.len(), j.a.medida()), (FOTOS[0], 5, PRAIA));
    for (gesto, nome) in [
        ("tecla dir", FOTOS[1]),
        ("tecla espaco", FOTOS[2]),
        ("tecla baixo", FOTOS[3]),
        ("tecla dir", FOTOS[4]),
        // Depois da última vem a primeira, e antes da primeira, a última.
        ("tecla dir", FOTOS[0]),
        ("tecla esq", FOTOS[4]),
        ("tecla inicio", FOTOS[0]),
        ("tecla fim", FOTOS[4]),
        ("tecla apaga", FOTOS[3]),
        ("tecla inicio", FOTOS[0]),
    ] {
        j.mandar(gesto);
        j.ate(nome, |a| a.chegou());
        j.mandar("assenta");
        assert_eq!(j.nome(), nome, "{gesto}");
        assert_eq!(j.a.falha().is_some(), nome == FOTOS[4], "{nome}");
        assert_eq!(j.p.textos().contains(&t!("The file is damaged")), nome == FOTOS[4], "{nome}");
        let p = j.p.pixels(&mut j.a).unwrap();
        let meio = ((p.a / 2 * p.l + p.l / 2) * 4) as usize;
        assert!(nome == FOTOS[4] || p.dados[meio..meio + 3].iter().any(|c| *c > 60), "{nome}: nada no meio da tela");
    }
    // Pelas setas dos lados e pela tira de miniaturas.
    j.mandar(&format!("rato 30 400; assenta; clique_em {}", t!("Next")));
    assert_eq!(j.nome(), FOTOS[1]);
    j.mandar(&format!("clique_em {}", t!("Previous")));
    assert_eq!(j.nome(), FOTOS[0]);
    j.mandar(&format!("assenta; clique_em {}; assenta", FOTOS[3]));
    assert_eq!(j.nome(), FOTOS[3]);
    assert!(j.p.pedidos.iter().all(|p| ["aceitar arquivos soltos", "título da janela"].contains(p)), "{:?}", j.p.pedidos);
}

#[test]
fn abrir_outra_pasta_comeca_na_primeira() {
    // Nasce antes da janela para só ser apagada depois dela.
    let outra = Pasta::nova("outra2");
    let mut j = Janela::nova("outra1");
    j.ver(FOTOS[3]);
    // A mesma pasta relida continua na foto que está na tela, mesmo com outra antes dela.
    gravar(&j.d.0.join("0 nova.png"), &GUID_ContainerFormatPng, &[quadrantes(40, 40)], &[]);
    j.reler();
    assert_eq!((j.nome().as_str(), j.a.atual), (FOTOS[3], 4));
    fotos(&outra.0);
    j.a.abrir(vec![outra.0.clone()]);
    j.ate("a outra pasta", |a| !a.listando && a.chegou());
    assert_eq!((j.nome().as_str(), j.a.fotos.len()), (FOTOS[0], 5));
    // Um arquivo pedido pelo nome continua sendo ele.
    j.a.abrir(vec![outra.0.join(FOTOS[2])]);
    j.ate("o arquivo pedido", |a| !a.listando && a.chegou());
    assert_eq!(j.nome(), FOTOS[2]);
}
/// Um pen drive tirado e posto de volta: depois de tentar de novo, as mudanças na pasta voltam a aparecer sozinhas.
#[test]
fn a_pasta_que_volta_e_vigiada_de_novo() {
    let mut j = Janela::nova("volta");
    let d = j.d.0.clone();
    j.ate("a pasta sumir", |a| {
        let _ = std::fs::remove_dir_all(&d);
        a.falha_lista.is_some()
    });
    j.mandar("assenta");
    j.ate("a pasta voltar", |_| std::fs::create_dir_all(&d).is_ok());
    fotos(&d);
    j.mandar(&format!("clique_em {}", t!("Try again")));
    j.ate("as fotos", |a| !a.listando && a.chegou());
    gravar(&d.join("0 nova.png"), &GUID_ContainerFormatPng, &[quadrantes(40, 40)], &[]);
    j.ate("a foto nova", |a| a.fotos.len() == 6);
}
/// Numa pasta grande, uma leitura pedida antes pode terminar depois: ela não vale mais.
#[test]
fn a_leitura_atrasada_nao_desfaz_a_nova() {
    let mut j = Janela::nova("atrasada");
    j.reler();
    let (vez, velho, fotos) = (j.a.vez, j.a.lista_aplicada - 1, j.a.fotos.len());
    assert!(fotos > 0);
    j.a.correio().mandar(Recado::Lista { vez, pedido: velho, r: Ok(vec![]), abrir: None, pasta: None, completa: true, vigia: None });
    j.mandar("passa 16");
    assert_eq!(j.a.fotos.len(), fotos);
    // A do pedido que vale, sim: é a segunda parte de uma abertura.
    let vale = j.a.lista_aplicada;
    j.a.correio().mandar(Recado::Lista { vez, pedido: vale, r: Ok(vec![]), abrir: None, pasta: None, completa: true, vigia: None });
    j.mandar("passa 16");
    assert_eq!(j.a.fotos.len(), 0);
}
/// Cada arquivo que entra na pasta a faz ser lida de novo: o aviso de uma foto que não abre não pode sumir e voltar.
#[test]
fn o_aviso_de_falha_nao_pisca() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut j = Janela::nova("pisca");
    let vale = |j: &mut Janela, aviso: &str| {
        for i in 0..3 {
            std::fs::write(j.d.0.join(format!("nota {i}.txt")), "x").unwrap();
            let (vez, antes) = (j.a.vez, j.a.lista_pedida);
            j.a.correio().mandar(Recado::PastaMudou(vez));
            while j.a.lista_aplicada <= antes {
                j.mandar("passa 16");
                assert!(j.p.textos().contains(&aviso), "sumiu: {:?}", j.p.textos());
            }
            for _ in 0..20 {
                j.mandar("passa 16");
                assert!(j.p.textos().contains(&aviso), "sumiu: {:?}", j.p.textos());
            }
        }
    };
    j.ver(FOTOS[4]);
    vale(&mut j, t!("The file is damaged"));
    // Presa por outro programa, e depois solta: o aviso fica até a foto poder aparecer no lugar dele.
    let p = j.d.0.join("6 presa.png");
    gravar(&p, &GUID_ContainerFormatPng, &[quadrantes(80, 60)], &[]);
    let presa = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
    j.reler();
    j.ver("6 presa.png");
    vale(&mut j, t!("Another program is using the file"));
    drop(presa);
    j.reler();
    j.ate("a foto solta", |a| a.falha().is_none());
    j.mandar("assenta");
    assert_eq!(j.a.medida(), (80, 60));
}

/// O fim de um PNG que não acabou de ser baixado falta: a foto aparece com o aviso, e só uma cópia pode ser salva.
#[test]
fn foto_incompleta_avisa_e_so_deixa_salvar_copia() {
    let d = Pasta::nova("incompleta");
    let p = d.0.join("meia.png");
    // Cores que não se repetem: a compressão não pode juntar tudo no começo do arquivo.
    let mut s = 7u32;
    let dados = (0..400 * 300)
        .flat_map(|_| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
            [(s >> 8) as u8, (s >> 16) as u8, (s >> 24) as u8, 255]
        })
        .collect();
    gravar(&p, &GUID_ContainerFormatPng, &[Pixels { l: 400, a: 300, dados }], &[]);
    let b = std::fs::read(&p).unwrap();
    std::fs::write(&p, &b[..b.len() * 2 / 3]).unwrap();
    let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
    j.p.da_pessoa = vec!["meia.png".into()];
    j.ate("a foto", |a| !a.listando && a.chegou());
    j.mandar("assenta");
    assert!(j.a.medida() == (400, 300) && j.p.textos().contains(&t!("Incomplete file")), "{:?}", j.p.textos());
    let antes = na_pasta(&j.d.0);
    j.mandar("tecla r; assenta; tecla ctrl+shift+s; assenta");
    assert!(matches!(j.a.janela, crate::janelas::Janela::Salvar(_)), "{}", j.recado());
    j.mandar("tecla enter");
    j.ate("a cópia", |a| a.gravando.is_empty());
    let depois = na_pasta(&j.d.0);
    assert!(depois.len() == 2 && depois.contains(&antes[0]), "{}", j.recado());
}
/// Com a tecla segura, ou apertada de novo antes de a próxima aparecer, só vai para a Lixeira a foto que se está vendo.
#[test]
fn del_segurada_apaga_uma_so() {
    let mut j = Janela::nova("del");
    let pedidos = |j: &Janela| j.p.pedidos.iter().filter(|p| **p == "mover para a Lixeira").count();
    j.mandar("tecla del; repete del; repete del; repete del; repete del");
    assert_eq!((pedidos(&j), j.a.fotos.len(), j.nome().as_str()), (1, 4, FOTOS[1]));
    j.ate("a próxima", |a| a.chegou());
    j.mandar("repete del; repete del; assenta");
    assert_eq!(pedidos(&j), 1);
    // A Lixeira recusou: a foto volta para a lista, com o motivo.
    let foto = j.a.apagando.iter().next().cloned().unwrap();
    let foto = std::sync::Arc::new(crate::lista::Foto::de(&foto).unwrap());
    j.a.correio().mandar(Recado::Apagou { foto, r: Err("não deu".into()) });
    j.mandar("passa 16; assenta");
    assert_eq!((j.a.fotos.len(), j.a.apagando.len(), j.recado()), (5, 0, "não deu"));
}

// Favoritas ----------------------------------------------------------------------------------------------------------------
#[test]
fn so_as_favoritas() {
    let mut j = Janela::nova("favoritas");
    so_dele(&mut j, "Imagens das favoritas");
    j.mandar("tecla shift+f; assenta");
    assert!(j.a.fotos.is_empty() && j.p.textos().contains(&t!("No favorites here")), "{:?}", j.p.textos());
    j.mandar(&format!("clique_em {}", t!("Show all")));
    j.ate("todas", |a| a.chegou());
    assert_eq!((j.a.fotos.len(), j.nome().as_str()), (5, FOTOS[0]));
    j.mandar("tecla f");
    j.ver(FOTOS[3]);
    j.mandar("tecla f; tecla shift+f; assenta");
    let conta = |a: u32, b: u32| tf!("{} of {}"; a, b);
    assert!(j.nome() == FOTOS[3] && j.p.textos().contains(&t!("Favorites only")) && j.p.textos().contains(&&*conta(2, 2)), "{:?}", j.p.textos());
    j.mandar("tecla dir");
    j.ate("a primeira favorita", |a| a.chegou());
    assert_eq!(j.nome(), FOTOS[0]);
    // Desmarcada com o filtro ligado, sai dele na hora; a última leva à frase de que não há nenhuma.
    j.mandar("tecla f");
    j.ate("a que sobrou", |a| a.chegou());
    assert_eq!((j.nome().as_str(), j.a.fotos.len()), (FOTOS[3], 1));
    j.mandar(&format!("rato 640 30; assenta; clique_em {}; assenta", t!("Show all")));
    assert_eq!((j.nome().as_str(), j.a.fotos.len()), (FOTOS[3], 5));
    j.mandar("tecla shift+f; tecla f; assenta");
    assert!(j.a.fotos.is_empty() && j.a.prefs.listas.favoritas.is_empty() && j.p.textos().contains(&t!("No favorites here")));
}

// Apresentação e animação --------------------------------------------------------------------------------------------------
#[test]
fn apresentacao_passa_sozinha_e_devolve_a_janela() {
    let mut j = Janela::nova("apresentar");
    so_dele(&mut j, "Imagens da apresentação");
    j.a.prefs.intervalo = 2;
    j.mandar("tecla f5; passa 16");
    assert!(j.a.modo == Modo::Apresentar && j.a.em_tela_cheia && j.p.pedidos.ends_with(&["tela cheia", "não dormir"]), "{:?}", j.p.pedidos);
    // Cada uma fica o tempo pedido, e a que não abre passa depressa.
    for (i, nome) in [FOTOS[1], FOTOS[2], FOTOS[3], FOTOS[4], FOTOS[0]].into_iter().enumerate() {
        let antes = j.a.agora;
        j.ate(nome, |a| a.foto().is_some_and(|f| f.nome == nome) && a.chegou());
        let ficou = j.a.agora - antes;
        assert!(if i == 4 { (0.9..1.9).contains(&ficou) } else { ficou > 1.9 }, "{nome}: {ficou}");
    }
    j.mandar("passa 1000; tecla espaco; passa 9000");
    assert!(j.nome() == FOTOS[0] && j.a.apres.pausada && j.p.pedidos.last() == Some(&"pode dormir"), "pausada, fica onde está");
    // Pelas teclas e pela barra, que aparece com o mouse.
    j.mandar("tecla dir; tecla dir; tecla esq");
    assert_eq!(j.nome(), FOTOS[1]);
    j.mandar(&format!("rato 640 500; assenta; clique_em {}; clique_em {}; clique_em {}; assenta", t!("Next"), t!("Next"), t!("Previous")));
    assert_eq!(j.nome(), FOTOS[2]);
    j.mandar(&format!("clique_em {}; assenta; clique_em {}; assenta", tf!("Time per photo: {tempo}", tempo = "2 s"), t!("1 minute")));
    assert_eq!(j.a.prefs.intervalo, 60);
    j.mandar(&format!("clique_em {}; passa 9000", t!("Continue")));
    assert!(!j.a.apres.pausada && j.nome() == FOTOS[2], "agora cada uma fica um minuto");
    // Sorteada, mostra todas uma vez antes de repetir.
    j.mandar("tecla s; passa 16");
    let mut vistas = vec![j.nome()];
    for _ in 0..4 {
        j.mandar("tecla dir; passa 16");
        vistas.push(j.nome());
    }
    vistas.sort();
    assert!(j.a.prefs.aleatoria && vistas == FOTOS, "{vistas:?}");
    j.mandar("tecla s; tecla esc; assenta");
    assert!(j.a.modo == Modo::Ver && !j.a.em_tela_cheia && !j.a.prefs.aleatoria);
    // Quem já estava em tela cheia continua nela.
    j.mandar("tecla f11; tecla f5; assenta; tecla f5; assenta");
    assert!(j.a.modo == Modo::Ver && j.a.em_tela_cheia);
    j.mandar(&format!("rato 640 20; assenta; clique_em {}; assenta", t!("Exit full screen")));
    assert!(!j.a.em_tela_cheia);
}
#[test]
fn animacao_toca_pausa_e_anda_de_quadro_em_quadro() {
    let mut j = Janela::nova("gif");
    j.ver(FOTOS[2]);
    let em = |j: &Janela| j.a.tocador.as_ref().map(|t| (t.em, t.tocando));
    for n in [1, 2, 0, 1] { j.ate("a animação andar", |a| a.tocador.as_ref().is_some_and(|t| t.em == n && t.px.is_some())); }
    j.mandar("tecla espaco; passa 2000");
    assert_eq!(em(&j), Some((1, false)));
    // Vírgula e ponto: o palco as conhece pelo número da tecla, 188 e 190.
    for (gesto, n) in [
        ("tecla \u{be}".to_string(), 2),
        ("repete \u{be}".to_string(), 0),
        ("tecla \u{bc}".to_string(), 2),
        (format!("rato 640 30; assenta; clique_em {}", t!("Previous frame")), 1),
        (format!("clique_em {}", t!("Next frame")), 2),
    ] {
        j.mandar(&gesto);
        j.ate(&gesto, |a| a.tocador.as_ref().is_some_and(|t| t.em == n));
    }
    j.mandar(&format!("clique_em {}", t!("Play")));
    j.ate("tocar de novo", |a| a.tocador.as_ref().is_some_and(|t| t.tocando && t.em == 0));
    // Editar vale para o quadro que está na tela, e a animação espera por isso.
    j.mandar("tecla r; assenta");
    let (n, _) = em(&j).unwrap();
    j.mandar("passa 1000; tecla espaco; assenta");
    assert_eq!((em(&j), j.recado(), j.medida()), (Some((n, false)), t!("Save or discard your edit to play the animation"), (1, 4)));
}
/// As que tocam um número certo de vezes param no fim. Muitas não dizem quantas, e então é uma só: pedir de novo tem de tocar de novo.
#[test]
fn animacao_que_acabou_toca_de_novo() {
    let mut j = Janela::nova("gif2");
    for (nome, vezes, quantas) in [("6 uma vez.gif", None, 1), ("7 duas vezes.gif", Some(1), 2)] {
        let quadros = [(0, 4, 0, 1, 10), (1, 2, 1, 1, 10), (2, 1, 1, 1, 10)];
        std::fs::write(j.d.0.join(nome), crate::gif::testes::escrever(&quadros, vezes)).unwrap();
        j.p.da_pessoa.push(nome.into());
        j.reler();
        // Sem esperar a tela assentar, para contar desde o primeiro quadro.
        j.a.ir(j.a.fotos.iter().position(|f| f.nome == nome).unwrap());
        for _ in 0..3 {
            let (mut antes, mut comecos) = (9, 0);
            j.ate("a animação acabar", |a| {
                let Some(t) = a.tocador.as_ref().filter(|t| t.px.is_some() && a.chegou()) else { return false };
                comecos += (t.em == 0 && antes != 0) as u32;
                antes = t.em;
                !t.tocando
            });
            assert_eq!((j.a.tocador.as_ref().unwrap().em, comecos), (2, quantas), "{nome}");
            j.mandar("tecla espaco");
        }
    }
}

// Informações --------------------------------------------------------------------------------------------------------------
#[test]
fn painel_de_informacoes() {
    let d = Pasta::nova("painel");
    let p = d.0.join("viagem.jpg");
    let meta = [
        ("/app1/ifd/exif/{ushort=36867}", texto("2026:12:24 18:20:05")),
        ("System.Photo.CameraManufacturer", texto("Fujifilm")),
        ("System.Photo.CameraModel", texto("X-T5")),
        ("/app1/ifd/exif/{ushort=33434}", PROPVARIANT::from((250u64 << 32) | 1)),
        ("/app1/ifd/exif/{ushort=34855}", PROPVARIANT::from(200u16)),
    ];
    gravar(&p, &GUID_ContainerFormatJpeg, &[quadrantes(PRAIA.0, PRAIA.1)], &meta);
    std::fs::write(d.0.join("zz estragada.jpg"), b"\xFF\xD8\xFFlixo").unwrap();
    let pasta = d.0.clone();
    let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
    j.p.da_pessoa = vec!["viagem.jpg".into(), "zz estragada.jpg".into()];
    j.ate("a foto", |a| !a.listando && a.chegou());
    j.mandar("tecla i");
    j.ate("as informações", |a| !a.infos.is_empty() && !a.cores.is_empty());
    j.mandar("assenta");
    for t in ["viagem.jpg", "640 × 480", "JPEG, 24 bits", "Fujifilm X-T5", "1/250 s, ISO 200", t!("Colors in the image"), t!("Light and colors"), t!("Dark")] {
        assert!(j.p.textos().contains(&t), "{t}: {:?}", j.p.textos());
    }
    // Uma cor e a pasta se copiam com um clique; com a área de transferência presa, a janela diz.
    let cor = j.p.nomes().iter().find_map(|n| n.split_once('#').map(|c| format!("#{}", c.1))).unwrap();
    j.mandar(&format!("clique_em {cor}; assenta"));
    assert_eq!(ensaio::tem(), ensaio::Copiado::Texto(cor.clone()));
    assert!(j.p.textos().contains(&&*tf!("{} copied|color"; cor)), "{:?}", j.p.textos());
    j.mandar(&format!("clique_em {}: ; assenta", t!("Folder")));
    assert_eq!((ensaio::tem(), j.recado()), (ensaio::Copiado::Texto(pasta.display().to_string()), t!("Folder path copied")));
    ensaio::presa();
    j.mandar(&format!("clique_em {cor}; assenta"));
    assert_eq!(j.recado(), t!("Couldn't copy"));
    ensaio::com(None);
    // A edição por salvar conta com que medida a foto ficaria.
    j.mandar("tecla r; assenta");
    assert!(j.p.textos().contains(&t!("Edited")) && j.p.textos().contains(&"480 × 640"), "{:?}", j.p.textos());
    // Sem altura para tudo, rola.
    j.mandar("tamanho 900 460; assenta");
    let antes = j.p.peca(&cor).unwrap().0.y;
    j.mandar("roda 800 300 -1; assenta");
    assert!(j.p.peca(&cor).is_none_or(|c| c.0.y < antes));
    // De uma que não abre, só o que o arquivo diz por fora. Esc fecha.
    j.mandar("tamanho 1280 800; tecla dir");
    j.ate("a estragada", |a| a.chegou());
    j.mandar("assenta");
    assert!(j.p.textos().contains(&"zz estragada.jpg") && j.p.textos().contains(&t!("Size")) && !j.p.textos().contains(&t!("Colors in the image")));
    j.mandar("tecla esc; assenta");
    assert!(!j.a.info && !j.p.textos().contains(&t!("Size")));
}

// Salvar -------------------------------------------------------------------------------------------------------------------
/// Os arquivos da pasta, para saber que nada mais mudou nela.
fn na_pasta(d: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect();
    v.sort();
    v
}
/// O Windows troca o arquivo em dois passos: uma leitura da pasta no meio não o vê, e não é por isso que a tela muda de foto.
#[test]
fn a_leitura_no_meio_da_gravacao_nao_troca_de_foto() {
    let mut j = Janela::nova("meio");
    let (chave, nome) = (j.a.chave().unwrap(), j.nome());
    let sem: Vec<_> = j.a.fotos.iter().filter(|f| f.nome != nome).cloned().collect();
    let lista = |j: &mut Janela, pedido: u64| {
        let vez = j.a.vez;
        j.a.correio().mandar(Recado::Lista { vez, pedido, r: Ok(sem.clone()), abrir: None, pasta: None, completa: true, vigia: None });
        j.mandar("passa 16");
    };
    let pedido = j.a.lista_aplicada;
    j.a.gravando.push(Gravacao { chave, edicao: Default::default(), por_cima: true });
    lista(&mut j, pedido);
    assert_eq!((j.nome(), j.a.fotos.len()), (nome.clone(), sem.len() + 1));
    // Gravado, a que ficou para trás não vale mais.
    let g = Gravacao { chave, edicao: Default::default(), por_cima: true };
    let foto = j.a.fotos[j.a.atual].as_ref().clone();
    j.a.correio().mandar(Recado::Salvou { g, r: Ok(foto) });
    lista(&mut j, pedido);
    assert_eq!(j.nome(), nome);
}
#[test]
fn salvar_por_cima_troca_so_a_foto_da_tela() {
    let mut j = Janela::nova("porcima");
    let antes = na_pasta(&j.d.0);
    // Sem mudança não há o que salvar.
    j.mandar("tecla ctrl+shift+s; assenta");
    assert!(!j.a.janela.aberta() && j.recado() == t!("Nothing changed in this photo"), "{}", j.recado());
    j.mandar(&format!("tecla r; assenta; tecla ctrl+shift+s; assenta; clique_em {}; assenta", t!("Cancel")));
    assert!(na_pasta(&j.d.0) == antes && j.a.gravando.is_empty());
    j.mandar(&format!("tecla ctrl+shift+s; assenta; clique_em {}", t!("Replace original")));
    j.ate("gravar", |a| a.gravando.is_empty());
    assert_eq!(j.recado(), t!("Saved over the original"));
    j.ate("a versão nova", |a| a.chegou() && a.medida() == (PRAIA.1, PRAIA.0));
    assert!(j.a.edicao().nenhuma() && j.fecha());
    let depois = na_pasta(&j.d.0);
    assert!(depois.len() == 5 && depois[0].1 != antes[0].1 && depois[1..] == antes[1..]);
    // Um GIF e uma foto que não abre não podem ser trocados.
    j.ver(FOTOS[2]);
    j.a.editar(clara(), 0);
    j.mandar("assenta; tecla ctrl+shift+s; assenta");
    assert!(matches!(j.a.janela, crate::janelas::Janela::Salvar(_)) && j.recado() == t!("This format only allows saving a copy"), "{}", j.recado());
}
#[test]
fn copia_de_uma_foto_de_nome_comprido() {
    let d = Pasta::nova("nomao");
    let p = d.0.join(format!("{}.png", "ç".repeat(251)));
    // O codificador do Windows não aceita um caminho deste tamanho: o nome vem depois.
    gravar(&d.0.join("a.png"), &GUID_ContainerFormatPng, &[quadrantes(40, 30)], &[]);
    std::fs::rename(d.0.join("a.png"), &p).unwrap();
    let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
    j.ate("a foto", |a| !a.listando && a.chegou());
    // À mão, um nome que não cabe com a extensão é recusado antes de gravar.
    j.mandar(&format!("tecla ctrl+s; assenta; texto {}; tecla enter; assenta", "x".repeat(253)));
    assert!(j.a.gravando.is_empty() && j.p.textos().contains(&t!("The name is too long.")), "{:?}", j.p.textos());
    j.mandar("tecla esc; assenta; tecla ctrl+s; assenta; tecla enter");
    j.ate("a cópia", |a| a.gravando.is_empty());
    assert!(!j.a.janela.aberta() && na_pasta(&j.d.0).len() == 2, "{}", j.recado());
}
/// Uma gravação demorada não pode mexer no que a pessoa já está fazendo em outra foto, nem levar o que ela mudou depois.
#[test]
fn gravacao_que_termina_so_mexe_no_que_e_dela() {
    let mut j = Janela::nova("gravando");
    let praia = j.a.foto().unwrap();
    let salvou = |j: &mut Janela, g: &Gravacao, r: Result<(), &str>| {
        j.a.correio().mandar(Recado::Salvou { g: g.clone(), r: r.map(|_| (*praia).clone()).map_err(String::from) });
        j.mandar("passa 16; assenta");
    };
    j.a.editar(clara(), 0);
    let g = Gravacao { chave: j.a.chave().unwrap(), edicao: clara(), por_cima: false };
    j.a.gravando.push(g.clone());
    // Mudou mais depois de pedir a cópia: isso ainda não foi salvo.
    let mais = Edicao { contraste: 0.3, ..clara() };
    j.a.editar(mais, 0);
    assert!(!j.fecha() && !j.a.janela.aberta(), "fechar no meio cortaria a gravação");
    salvou(&mut j, &g, Err("não deu"));
    assert_eq!((j.a.edicao(), j.recado(), j.a.gravando.len()), (mais, "não deu", 0));
    j.a.gravando.push(g.clone());
    salvou(&mut j, &g, Ok(()));
    assert_eq!(j.a.edicao(), mais);
    // Trocando o original, a foto espera: nada de editar a versão que está saindo.
    let g = Gravacao { chave: g.chave, edicao: mais, por_cima: true };
    j.a.gravando.push(g.clone());
    for t in ["r", "ctrl+z", "c", "f2", "del", "ctrl+s"] {
        j.mandar(&format!("tecla {t}; assenta"));
        assert!(j.a.edicao() == mais && j.a.modo == Modo::Ver && !j.a.janela.aberta() && j.recado() == t!("Saving…"), "{t}: {}", j.recado());
    }
    // Em outra foto dá para continuar: o corte começado e a janela aberta ficam, dê certo ou não.
    j.ver(FOTOS[1]);
    j.mandar("tecla c; assenta");
    salvou(&mut j, &g, Err("não deu"));
    assert_eq!((j.a.modo, j.recado()), (Modo::Cortar, "não deu"));
    j.a.gravando.push(g.clone());
    j.mandar("tecla ctrl+s; assenta");
    salvou(&mut j, &g, Err("não deu de novo"));
    assert!(j.a.janela.aberta() && j.recado() == "não deu de novo" && !j.p.textos().contains(&"não deu"), "{:?}", j.p.textos());
    j.a.gravando.push(g.clone());
    salvou(&mut j, &g, Ok(()));
    assert!(j.a.janela.aberta() && j.a.modo == Modo::Cortar && j.nome() == FOTOS[1]);
    j.mandar("tecla esc; tecla esc; assenta");
    j.ver(FOTOS[0]);
    assert!(j.a.edicao().nenhuma() && j.fecha());
}

/// Outro programa mexe na foto com uma pergunta aberta sobre ela: o sim não pode valer para a que tomou o lugar.
#[test]
fn a_pergunta_vale_so_para_a_foto_dela() {
    let perdeu = |nome: &str| tf!("Another program changed “{nome}”, and the edit you hadn't saved is gone", nome);
    for (caso, abre) in [("renomear", "tecla f2"), ("papel", ""), ("cortar", "tecla c"), ("salvar", "tecla ctrl+s"), ("por cima", "tecla ctrl+shift+s")] {
        for some in [true, false] {
            let mut j = Janela::nova(&format!("alvo{caso}{some}"));
            let praia = j.d.0.join(FOTOS[0]);
            j.a.editar(clara(), 0);
            j.mandar(&format!("assenta; {abre}; assenta"));
            if caso == "papel" {
                j.a.janela = crate::janelas::Janela::Papel(j.a.foto().unwrap());
                j.mandar("assenta");
            }
            assert!(j.a.janela.aberta() != (caso == "cortar"), "{caso}");
            if some { insiste(|| std::fs::remove_file(&praia)) } else { regravar(&praia, quadrantes(200, 100)) }
            j.reler();
            // Trocar o nome e usar de papel de parede continuam valendo para o arquivo, com qualquer conteúdo.
            let fica = !some && matches!(caso, "renomear" | "papel");
            assert!(j.a.janela.aberta() == fica && j.a.modo == Modo::Ver, "{caso} {some}");
            assert_eq!(j.recado(), if some { t!("The photo on screen changed, so nothing was done").to_string() } else { perdeu(FOTOS[0]) }, "{caso}");
            assert!(j.a.edicao().nenhuma() && j.a.por_salvar() == 0, "{caso} {some}");
            if !fica {
                // O teclado volta à foto: nada do que estava aberto responde mais.
                j.mandar("assenta; tecla enter; tecla esc; assenta");
                assert!(!j.p.pedidos.iter().any(|p| ["renomear", "papel de parede"].contains(p)), "{:?}", j.p.pedidos);
                assert!(j.a.gravando.is_empty() && j.a.edicao().nenhuma(), "{caso} {some}");
            }
            assert_eq!(j.nome(), if some { FOTOS[1] } else { FOTOS[0] });
        }
    }
}

// Fechar -------------------------------------------------------------------------------------------------------------------
#[test]
fn fechar_so_pergunta_pelo_que_ainda_da_para_salvar() {
    // Nasce antes da janela para só ser apagada depois dela.
    let outra = Pasta::nova("fechar2");
    let mut j = Janela::nova("fechar1");
    let praia = j.a.foto().unwrap();
    assert!(j.fecha());
    j.a.editar(clara(), 0);
    j.mandar("assenta");
    assert!(!j.fecha());
    j.mandar(&format!("assenta; clique_em {}; assenta", t!("Cancel")));
    assert!(!j.a.janela.aberta());
    // Apagada, não há mais o que salvar nela.
    j.mandar("tecla del; passa 16");
    assert_eq!((j.nome().as_str(), j.a.por_salvar()), (FOTOS[1], 0));
    let lixo = j.d.0.join("na lixeira");
    insiste(|| std::fs::rename(&praia.caminho, &lixo));
    j.a.correio().mandar(Recado::Apagou { foto: praia.clone(), r: Ok(Some(Apagada { era: praia.caminho.clone(), na_lixeira: lixo.clone() })) });
    j.reler();
    assert!(j.fecha(), "{}", j.a.por_salvar());
    // De volta da Lixeira, a edição volta com ela.
    insiste(|| std::fs::rename(&lixo, &praia.caminho));
    j.a.correio().mandar(Recado::Voltou { era: praia.caminho.clone(), r: Ok(()) });
    j.reler();
    assert_eq!((j.nome().as_str(), j.a.edicao(), j.a.por_salvar()), (FOTOS[0], clara(), 1));
    // Com outra pasta aberta, a pergunta leva à foto de onde ela está.
    fotos(&outra.0);
    j.a.abrir(vec![outra.0.clone()]);
    j.ate("a outra pasta", |a| !a.listando && a.chegou());
    assert!(j.a.edicao().nenhuma() && !j.fecha());
    j.mandar(&format!("assenta; clique_em {}", t!("See changes")));
    j.ate("a foto editada", |a| !a.listando && a.chegou());
    assert_eq!((j.a.foto().unwrap().caminho.clone(), j.a.edicao(), j.a.fotos.len()), (praia.caminho.clone(), clara(), 5));
    // Tirada da pasta por outro programa, também não há o que salvar.
    insiste(|| std::fs::remove_file(&praia.caminho));
    j.reler();
    assert!(j.fecha());
}
/// Desligar o computador não pode levar uma edição sem perguntar, nem cortar uma gravação no meio.
#[test]
fn desligar_pergunta_o_mesmo_que_fechar() {
    let mut j = Janela::nova("desligar");
    let p = Punho { h: Default::default() };
    assert_eq!(j.a.mensagem(p, WM_QUERYENDSESSION, 0, 0), None);
    j.a.editar(clara(), 0);
    assert_eq!(j.a.mensagem(p, WM_QUERYENDSESSION, 0, 0), Some(0));
    j.mandar("assenta");
    assert!(j.p.textos().contains(&t!("Close without saving?")));
    // A pessoa desistiu de desligar e manda fechar assim mesmo: da próxima vez, nada segura.
    assert_eq!(j.a.mensagem(p, WM_ENDSESSION, 0, 0), None);
    j.mandar(&format!("clique_em {}", t!("Close without saving")));
    assert!(j.p.pedidos.contains(&"fechar"));
    assert_eq!(j.a.mensagem(p, WM_QUERYENDSESSION, 0, 0), None);
    // No meio de uma gravação, espera; ela termina e a janela fecha sozinha, para o Windows seguir.
    let g = Gravacao { chave: 1, edicao: clara(), por_cima: false };
    j.a.gravando.push(g.clone());
    assert_eq!(j.a.mensagem(p, WM_QUERYENDSESSION, 0, 0), Some(0));
    j.mandar("passa 16");
    assert_eq!(j.p.pedidos.iter().filter(|p| **p == "fechar").count(), 1);
    j.a.gravando.clear();
    j.mandar("passa 16");
    assert_eq!(j.p.pedidos.iter().filter(|p| **p == "fechar").count(), 2);
}
#[test]
fn a_edicao_de_uma_pagina_e_achada_de_novo() {
    let d = Pasta::nova("paginas");
    let p = d.0.join("varias.tif");
    gravar(&p, &GUID_ContainerFormatTiff, &[quadrantes(60, 40), quadrantes(80, 40), quadrantes(100, 40)], &[]);
    let mut j = Janela::sobre(d, vec![p.clone()], 1280.0, 800.0);
    j.ate("a primeira página", |a| !a.listando && a.chegou());
    let vira = |j: &mut Janela, tecla: &str, m: (u32, u32)| {
        j.mandar(tecla);
        j.ate(tecla, |a| a.chegou() && a.medida() == m);
    };
    vira(&mut j, "tecla pgdn", (80, 40));
    j.a.editar(clara(), 0);
    vira(&mut j, "tecla pgdn", (100, 40));
    assert!(j.a.edicao().nenhuma() && !j.fecha());
    vira(&mut j, &format!("assenta; clique_em {}", t!("See changes")), (80, 40));
    assert_eq!(j.a.edicao(), clara());
    // Com outro nome, continua na mesma página e com a mesma edição.
    let (de, para) = (j.a.foto().unwrap(), j.d.0.join("outro nome.tif"));
    insiste(|| std::fs::rename(&p, &para));
    j.a.correio().mandar(Recado::Renomeou { de, r: Ok(para) });
    j.reler();
    j.ate("a foto renomeada", |a| a.chegou());
    assert_eq!((j.nome().as_str(), j.a.medida(), j.a.edicao(), j.a.por_salvar()), ("outro nome.tif", (80, 40), clara(), 1));
}

// Colar --------------------------------------------------------------------------------------------------------------------
/// Uma captura de página inteira passa do maior lado que a placa de vídeo aceita: a tela mostra uma redução, e a cópia salva é a inteira.
#[test]
fn colar_uma_tira_comprida_mostra_e_salva() {
    let d = Pasta::nova("colar");
    let mut j = Janela::sobre(d, vec![], 1280.0, 800.0);
    let png = winshell::transferencia::em_png(&quadrantes(100, 17_000)).unwrap();
    let pasta = j.d.0.clone();
    j.a.correio().mandar(Recado::Colou(Cru::Png(png).abrir(Some(pasta.clone()))));
    j.ate("a imagem colada", |a| a.chegou());
    j.mandar("assenta");
    assert_eq!((j.a.medida(), j.a.da_para_editar()), ((100, 17_000), true));
    let p = j.p.pixels(&mut j.a).unwrap();
    let meio = ((p.a / 4 * p.l + p.l / 2 - 1) * 4) as usize;
    assert!(p.dados[meio..meio + 3].iter().any(|c| *c > 100), "nada na tela");
    // A cópia vai para a pasta Imagens da pessoa, que aqui é a do teste, e não para um caminho adivinhado.
    j.mandar("tecla r; assenta; tecla ctrl+s; assenta; tecla enter");
    j.ate("a cópia", |a| a.gravando.is_empty());
    assert!(j.recado().contains(t!("Pasted image")), "{}", j.recado());
    let salvas: Vec<_> = std::fs::read_dir(&pasta).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(salvas.len(), 1, "{salvas:?}");
    let lida = abrir(&salvas[0], None).unwrap().para_tela(None, &nunca).unwrap().px;
    assert_eq!((lida.l, lida.a), (17_000, 100));
}

// Zoom ---------------------------------------------------------------------------------------------------------------------
/// Onde a foto está na janela de sempre, sem o painel.
fn onde(j: &Janela) -> Ret {
    j.a.imagem_na_tela(ret(0.0, 0.0, 1280.0, 800.0))
}
/// A cor no ponto da janela: R, G e B.
fn cor_em(j: &mut Janela, (x, y): (f32, f32)) -> [u8; 3] {
    let p = j.p.pixels(&mut j.a).unwrap();
    let i = ((y as u32 * p.l + x as u32) * 4) as usize;
    [p.dados[i + 2], p.dados[i + 1], p.dados[i]]
}
#[track_caller]
fn cem(j: &Janela) -> u32 {
    (j.a.vista.porcento() * 100.0).round() as u32
}
#[test]
fn zoom_pelo_teclado_pelo_mouse_e_pelos_botoes() {
    let d = Pasta::nova("zoom");
    let p = d.0.join("grande.jpg");
    gravar(&p, &GUID_ContainerFormatJpeg, &[quadrantes(2560, 1600)], &[]);
    let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
    j.ate("a foto", |a| !a.listando && a.chegou());
    j.mandar("assenta");
    assert_eq!((cem(&j), j.a.vista.no_ajuste(), onde(&j)), (50, true, ret(0.0, 0.0, 1280.0, 800.0)));
    for (gesto, n) in [
        ("tecla 1", 100),
        ("tecla mais", 150),
        ("repete mais", 225),
        ("tecla menos", 150),
        ("tecla 0", 50),
        // Do ajuste não se passa para menos.
        ("tecla menos", 50),
        ("duplo 300 200", 100),
        ("duplo 300 200", 50),
        ("tecla 1", 100),
        ("tecla esc", 50),
    ] {
        j.mandar(&format!("{gesto}; assenta"));
        assert_eq!((cem(&j), j.a.vista.no_ajuste()), (n, n == 50), "{gesto}");
    }
    // A roda aproxima o que está embaixo do mouse, e ele continua ali.
    let parte = |j: &Janela, x: f32, y: f32| ((x - onde(j).x) / onde(j).l, (y - onde(j).y) / onde(j).a);
    let antes = parte(&j, 400.0, 300.0);
    j.mandar("roda 400 300 1; roda 400 300 1; roda 400 300 1; roda 400 300 1; assenta");
    let depois = parte(&j, 400.0, 300.0);
    assert!(cem(&j) > 100 && (antes.0 - depois.0).abs() < 0.002 && (antes.1 - depois.1).abs() < 0.002, "{antes:?} {depois:?}");
    // Ampliada, arrastar leva a foto com a mão, e Ctrl com as setas também.
    let antes = onde(&j);
    j.mandar("aperta 600 400; rato 500 350; passa 200; solta 500 350; assenta");
    assert!((onde(&j).x - antes.x + 100.0).abs() < 1.0 && (onde(&j).y - antes.y + 50.0).abs() < 1.0, "{antes:?} {:?}", onde(&j));
    let antes = onde(&j);
    j.mandar("tecla ctrl+dir; assenta");
    assert!(onde(&j).x < antes.x - 50.0 && j.a.atual == 0);
    // Na resolução cheia, os pixels vêm do arquivo, em ladrilhos.
    j.mandar("tecla 0; assenta; tecla 1");
    j.ate("os ladrilhos", |a| a.cheia.is_some() && !a.buscando_nitidez());
    j.mandar("assenta");
    assert_eq!(onde(&j), ret(-640.0, -400.0, 2560.0, 1600.0));
    for (p, cor) in [((560.0, 320.0), [255, 0, 0]), ((720.0, 320.0), [0, 255, 0]), ((560.0, 480.0), [0, 0, 255])] {
        let c = cor_em(&mut j, p);
        assert!(c.iter().zip(cor).all(|(a, b): (&u8, u8)| a.abs_diff(b) < 30), "{p:?}: {c:?}, era {cor:?}");
    }
    // Pelo número da barra e pela régua, com o mouse e com o teclado.
    j.mandar("rato 640 760; assenta; clique_em 100%; assenta");
    assert_eq!(cem(&j), 50);
    let (r, _) = j.p.peca("Zoom").unwrap();
    j.mandar(&format!("clique {} {}; assenta", r.direita() - 1.0, r.meio().1));
    assert!(cem(&j) > 2500, "{}", cem(&j));
    j.mandar("tecla 0; assenta; sai; passa 4000");
    assert!(!j.p.tem("Zoom"), "os controles saem da frente da foto");
}
/// Uma tira de tela inteira copiada do celular: mais comprida do que a placa de vídeo aceita em uma imagem só.
#[test]
fn foto_enorme_e_fina() {
    let d = Pasta::nova("fina");
    let p = d.0.join("tira.png");
    gravar(&p, &GUID_ContainerFormatPng, &[quadrantes(20_000, 24)], &[]);
    gravar(&d.0.join("tira em pé.png"), &GUID_ContainerFormatPng, &[quadrantes(24, 20_000)], &[]);
    let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
    j.p.da_pessoa = vec!["tira.png".into(), "tira em pé.png".into()];
    j.ate("a foto", |a| !a.listando && a.chegou());
    j.mandar("assenta; tecla i; assenta; tecla i; assenta");
    assert_eq!((j.a.medida(), j.a.fotos.len()), ((20_000, 24), 2));
    let r = onde(&j);
    assert!(r.l == 1280.0 && r.a < 2.0 && cor_em(&mut j, (200.0, 399.9))[0] > 100, "{r:?}");
    j.mandar("tecla 1");
    j.ate("os ladrilhos", |a| a.cheia.is_some() && !a.buscando_nitidez());
    j.mandar("assenta");
    assert_eq!((onde(&j).l, onde(&j).a), (20_000.0, 24.0));
    for (x, cor) in [(600.0, [255, 0, 0]), (680.0, [0, 255, 0])] { assert_eq!(cor_em(&mut j, (x, 392.0)), cor); }
    // Até o fim da tira, e com ela girada, cortada e em outra medida.
    j.mandar("tecla mais; tecla mais; tecla mais; assenta; tecla 0; tecla r; assenta; tecla 1; assenta; tecla c; assenta; clique_em 1:1; assenta");
    assert_eq!(j.medida(), (24, 24));
    j.mandar("tecla esc; assenta; tecla t; assenta; clique_em 50%; assenta; tecla enter; assenta");
    assert_eq!(j.medida(), (12, 10_000));
    j.ver("tira em pé.png");
    assert!(onde(&j).a == 800.0 && onde(&j).l < 2.0);
}

// Janela, menu e atalhos ---------------------------------------------------------------------------------------------------
/// Em todo tamanho, o que se aperta está dentro da janela, nada fica por cima dele, e nenhum texto sai cortado.
#[test]
fn tudo_cabe_em_qualquer_tamanho() {
    let mut j = Janela::nova("cabe");
    so_dele(&mut j, "Imagens do tamanho");
    for (l, a) in [(640.0, 440.0), (800.0, 600.0), (1000.0, 640.0), (1280.0, 800.0), (2560.0, 1400.0)] {
        for (caso, entra, por_cima) in [
            ("ver", "rato 300 20", false),
            ("cortar", "tecla c", false),
            ("cor", "tecla l", false),
            ("tamanho", "tecla t", false),
            ("apresentar", "tecla f5; rato 300 300", false),
            ("informações", "tecla i", false),
            ("editada e favorita", "tecla r; tecla f; tecla shift+f; rato 300 20", false),
            ("animação", "tecla dir; tecla dir; rato 300 20", false),
            ("estragada", "tecla fim", false),
            ("sem favoritas", "tecla shift+f", false),
            ("menu", "tecla menu", true),
            ("atalhos", "tecla f1", true),
            ("salvar", "tecla ctrl+s", true),
            ("por cima", "tecla r; tecla ctrl+shift+s", true),
            ("renomear", "tecla f2", true),
            ("sair", "tecla r", true),
        ] {
            j.limpa();
            j.mandar(&format!("tamanho {l} {a}; {entra}"));
            if caso == "sair" {
                j.a.editar(clara(), 0);
                assert!(!j.fecha());
            }
            j.ate(caso, |a| a.chegou() || a.fotos.is_empty());
            if caso == "animação" { j.ate(caso, |a| a.tocador.as_ref().is_some_and(|t| t.n == 3)); }
            j.mandar("assenta");
            assert!(j.p.cortados().is_empty(), "{caso} em {l}: {:?}", j.p.cortados());
            let pecas: Vec<(&str, Ret)> = j.p.nomes().into_iter().map(|n| (n, j.p.peca(n).unwrap().0)).collect();
            for (i, (nome, r)) in pecas.iter().enumerate() {
                assert!(r.x >= -0.5 && r.y >= -0.5 && r.direita() <= l + 0.5 && r.base() <= a + 0.5, "{caso} em {l}: {nome} sai da janela, {r:?}");
                // A foto, o título e o corte são o fundo de outras peças.
                if por_cima || [t!("Photo"), t!("Title"), t!("Crop area")].contains(nome) { continue; }
                let dono = pecas.iter().rposition(|(_, x)| x.contem(r.meio())).unwrap();
                assert!(dono <= i || pecas[dono].0 == *nome, "{caso} em {l}: {} fica por cima de {nome}", pecas[dono].0);
            }
        }
        if j.a.prefs.favorita(&j.d.0.join(FOTOS[0])) { j.a.prefs.favoritar(&j.d.0.join(FOTOS[0]), false); }
    }
}
/// Um aviso pode dizer onde ficou a foto original de uma gravação que parou no meio: cortado, ou rápido demais, ninguém a acharia.
#[test]
fn aviso_comprido_aparece_inteiro_e_da_tempo_de_ler() {
    let mut j = Janela::nova("aviso");
    let nome = format!("{}.jpg.winshell-old", "Aniversário na praia 2026 ".repeat(8));
    let comprido = tf!("The save stopped halfway. The original photo is in the same folder, named “{}”."; nome);
    for (l, a) in [(640.0, 440.0), (1280.0, 800.0)] {
        for acao in [true, false] {
            j.limpa();
            j.mandar(&format!("tamanho {l} {a}"));
            if acao { j.a.dizer_com(comprido.clone(), t!("Undo"), crate::comandos::Acao::Desfazer); } else { j.a.dizer(comprido.clone()); }
            j.mandar("assenta");
            assert!(j.p.cortados().is_empty(), "{l}: {:?}", j.p.cortados());
            let r = j.p.peca(&comprido).unwrap().0;
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.direita() <= l && r.base() <= a, "{l}: {r:?}");
        }
        j.mandar("passa 12000");
        assert_eq!(j.recado(), comprido);
        j.mandar("passa 12000");
        assert_eq!(j.recado(), "");
    }
    // Um curto continua em uma linha só, e sai logo.
    j.a.dizer(t!("Saving…"));
    j.mandar("assenta");
    assert_eq!(j.p.peca(t!("Saving…")).unwrap().0.a, 48.0);
    j.mandar("passa 4500");
    assert_eq!(j.recado(), "");
}
/// O que se vê e o que foi pedido ao Windows, para comparar dois jeitos de mandar a mesma coisa.
fn retrato(j: &Janela) -> String {
    let a = &j.a;
    let favorita = a.foto().is_some_and(|f| a.prefs.favorita(&f.caminho));
    let janela = std::mem::discriminant(&a.janela);
    format!(
        "{:?} {:?} {} {} {:?} {} {} {} {favorita} {janela:?} {:?}",
        a.modo, a.edicao(), cem(j), a.vista.no_ajuste(), a.info, a.em_tela_cheia, a.so_favoritas, a.apagando.len(), j.p.pedidos
    )
}
/// Cada item do menu faz o mesmo que a tecla escrita nele.
#[test]
fn o_menu_e_as_teclas_fazem_o_mesmo() {
    let mut j = Janela::nova("atalhos");
    so_dele(&mut j, "Imagens dos atalhos");
    let (editar, exibir) = (t!("Edit"), t!("View|menu"));
    for (sub, item, tecla, escrito) in [
        ("", t!("Add to favorites"), "f", "F"),
        ("", t!("Information"), "i", "I"),
        ("", t!("Slideshow"), "f5", "F5"),
        (editar, t!("Crop and straighten"), "c", "C"),
        (editar, t!("Light and color"), "l", "L"),
        (editar, t!("Resize"), "t", "T"),
        (editar, t!("Rotate right"), "r", "R"),
        (editar, t!("Rotate left"), "shift+r", "Shift+R"),
        (editar, t!("Flip"), "h", "H"),
        (editar, t!("Flip vertically"), "v", "V"),
        ("", t!("Save a copy…"), "ctrl+s", "Ctrl+S"),
        ("", t!("Save over original…"), "ctrl+shift+s", "Ctrl+Shift+S"),
        ("", t!("Copy image"), "ctrl+c", "Ctrl+C"),
        ("", t!("Copy file"), "ctrl+shift+c", "Ctrl+Shift+C"),
        ("", t!("Rename…"), "f2", "F2"),
        ("", t!("Show in folder"), "ctrl+e", "Ctrl+E"),
        ("", t!("Print…"), "ctrl+p", "Ctrl+P"),
        (exibir, t!("Fit to window"), "0", "0"),
        (exibir, t!("Actual size"), "1", "1"),
        (exibir, t!("Full screen"), "f11", "F11"),
        (exibir, t!("Favorites only"), "shift+f", "Shift+F"),
        ("", t!("Open…"), "ctrl+o", "Ctrl+O"),
        ("", t!("Paste"), "ctrl+v", "Ctrl+V"),
        ("", t!("Keyboard shortcuts"), "?", "?"),
        ("", t!("Move to the Recycle Bin"), "del", "Del"),
    ] {
        let mut faz = |pelo_menu: bool| {
            j.limpa();
            let praia = j.d.0.join(FOTOS[0]);
            j.a.prefs.favoritar(&praia, false);
            // Ampliada e com uma edição, para todo item ter o que mudar.
            if item == t!("Save over original…") { j.a.editar(clara(), 0); }
            j.a.vista.ir_para(1.5, (0.0, 0.0));
            j.mandar("assenta");
            let antes = retrato(&j);
            if pelo_menu {
                j.mandar("direito 640 300; assenta");
                if !sub.is_empty() { j.mandar(&format!("clique_em {sub}; assenta")); }
                assert!(j.p.textos().contains(&escrito), "{item}: {:?}", j.p.textos());
                j.mandar(&format!("clique_em {item}"));
            } else if tecla == "?" {
                j.mandar("texto ?");
            } else {
                j.mandar(&format!("tecla {tecla}"));
            }
            // Copiar a imagem sai de outra linha de execução.
            let fim = Instant::now() + Duration::from_secs(20);
            while retrato(&j) == antes {
                assert!(Instant::now() < fim, "{item}: nada aconteceu, pelo menu: {pelo_menu}");
                j.mandar("passa 16");
                std::thread::sleep(Duration::from_millis(1));
            }
            j.mandar("assenta");
            retrato(&j)
        };
        assert_eq!(faz(true), faz(false), "{item}");
    }
}
/// O original só pode ser trocado por outro do mesmo formato: a extensão não basta, e o que tem mais de uma imagem não entra.
#[test]
fn formato_em_que_o_original_pode_ser_gravado() {
    use crate::gravar::Formato;
    let d = Pasta::nova("formato");
    fotos(&d.0);
    gravar(&d.0.join("6 mentira.jpg"), &GUID_ContainerFormatPng, &[quadrantes(40, 40)], &[]);
    gravar(&d.0.join("7 paginas.tif"), &GUID_ContainerFormatTiff, &[quadrantes(40, 40), quadrantes(40, 40)], &[]);
    gravar(&d.0.join("8 uma.tif"), &GUID_ContainerFormatTiff, &[quadrantes(40, 40)], &[]);
    let p = d.0.join(FOTOS[0]);
    let mut j = Janela::sobre(d, vec![p], 1280.0, 800.0);
    j.p.da_pessoa.extend(["6 mentira.jpg", "7 paginas.tif", "8 uma.tif"].map(String::from));
    j.ate("a pasta", |a| !a.listando && a.chegou());
    for (nome, formato) in [
        (FOTOS[0], Some(Formato::Jpeg)),
        (FOTOS[1], Some(Formato::Png)),
        (FOTOS[2], None),
        (FOTOS[3], Some(Formato::Bmp)),
        (FOTOS[4], None),
        ("6 mentira.jpg", None),
        ("7 paginas.tif", None),
        ("8 uma.tif", Some(Formato::Tiff)),
    ] {
        j.ver(nome);
        assert_eq!(j.a.formato_original(), formato, "{nome}");
    }
}

// Edição -------------------------------------------------------------------------------------------------------------------
/// Cada mudança volta uma por uma, pelo teclado e pela cápsula do alto, e sair da edição volta ao que era antes dela.
#[test]
fn desfazer_e_refazer() {
    let mut j = Janela::nova("desfazer");
    j.mandar("tecla r; assenta; tecla h; assenta; tecla v; assenta; tecla shift+r; assenta");
    let fim = j.a.edicao();
    let mut passos = vec![];
    for _ in 0..4 {
        passos.push(j.a.edicao());
        j.mandar("tecla ctrl+z; assenta");
    }
    assert!(j.a.edicao().nenhuma() && !j.p.textos().contains(&t!("Not saved")));
    j.mandar("tecla ctrl+z; assenta");
    for (i, t) in ["ctrl+y", "ctrl+shift+z", "repete ctrl+y", "ctrl+y"].into_iter().enumerate() {
        j.mandar(&format!("{}; assenta", if t.starts_with("repete") { t.into() } else { format!("tecla {t}") }));
        assert_eq!(j.a.edicao(), passos[3 - i], "{t}");
    }
    assert_eq!(j.a.edicao(), fim);
    // Só giros não perguntam ao fechar, mas aparecem como não salvos.
    j.mandar(&format!("rato 640 30; assenta; clique_em {}; assenta", t!("Undo")));
    assert!(j.a.edicao() == passos[1] && j.p.textos().contains(&t!("Not saved")));
    j.mandar(&format!("clique_em {}; assenta", t!("Discard the changes")));
    assert!(j.a.edicao().nenhuma() && j.fecha());
    j.mandar("tecla ctrl+z; assenta");
    assert_eq!(j.a.edicao(), passos[1]);
    // Luz e cor: cada arraste é um passo só.
    j.mandar("tecla l; assenta");
    let (r, _) = j.p.peca(t!("Contrast")).unwrap();
    let (x, y) = r.meio();
    j.mandar(&format!("aperta {x} {y}; rato {} {y}; rato {} {y}; solta {} {y}; assenta", x + 20.0, x + 40.0, x + 60.0));
    let c = j.a.edicao().contraste;
    assert!(c > 0.3 && c < 1.0, "{c}");
    let (olho, _) = j.p.peca(t!("Hold to see the original colors")).unwrap();
    j.mandar(&format!("aperta {} {}; passa 100", olho.meio().0, olho.meio().1));
    assert!(j.a.mesa.original);
    j.mandar(&format!("solta {} {}; assenta; tecla ctrl+z; assenta", olho.meio().0, olho.meio().1));
    assert!(!j.a.mesa.original && j.a.edicao() == passos[1]);
    j.mandar(&format!("tecla ctrl+y; assenta; clique_em {}; assenta", t!("Cancel")));
    assert_eq!((j.a.modo, j.a.edicao()), (Modo::Ver, passos[1]));
    // Com o mouse ou com o teclado na régua, Enter conclui.
    let (r, _) = { j.mandar("tecla l; assenta"); j.p.peca(t!("Warmth")).unwrap() };
    j.mandar(&format!("clique {} {}; assenta; tecla enter; assenta", r.meio().0 + 30.0, r.meio().1));
    let c = j.a.edicao().calor;
    assert!(j.a.modo == Modo::Ver && c > 0.0, "{:?} {c}", j.a.modo);
    j.mandar("tecla l; assenta");
    while j.p.foco() != Some(t!("Warmth")) { j.mandar("tecla tab"); }
    j.mandar("repete dir; repete dir; assenta; tecla enter; assenta");
    assert!(j.a.modo == Modo::Ver && j.a.edicao().calor > c, "{:?} {:?}", j.a.modo, j.a.edicao());
}
/// Quem clicou em um botão continua passando as fotos com o Espaço: a tecla não pode repetir o botão, que às vezes é a Lixeira.
#[test]
fn o_botao_clicado_nao_fica_com_o_teclado() {
    let mut j = Janela::nova("foco");
    j.mandar(&format!("rato 640 760; assenta; clique_em {}; assenta", t!("Add to favorites")));
    assert!(j.a.prefs.favorita(&j.d.0.join(FOTOS[0])) && j.p.foco().is_none(), "{:?}", j.p.foco());
    j.mandar(&format!("tecla espaco; assenta; clique_em {}; assenta", t!("Move to the Recycle Bin")));
    assert_eq!((j.nome().as_str(), j.a.apagando.len()), (FOTOS[2], 1));
    j.ate("a foto", |a| a.chegou());
    j.mandar("tecla dir; assenta");
    j.ate("a seguinte", |a| a.chegou());
    j.mandar("tecla espaco; assenta; tecla enter; assenta");
    assert_eq!((j.nome().as_str(), j.a.apagando.len()), (FOTOS[4], 1));
}
/// As ferramentas ficam na faixa de cima, a mesma que move a janela: o clique tem de ser delas.
#[test]
fn as_ferramentas_do_topo_recebem_o_mouse() {
    for l in [1280.0, 900.0] {
        let mut j = Janela::nova(&format!("ferramentas{l}"));
        j.mandar(&format!("tamanho {l} 800; tecla c; assenta"));
        let gira = |j: &mut Janela, nome: &str| {
            j.mandar(&format!("clique_em {nome}; assenta"));
            j.medida()
        };
        assert_eq!(gira(&mut j, t!("Rotate right")), (480, 640), "{l}");
        assert_eq!(gira(&mut j, t!("Undo")), PRAIA, "{l}");
        assert_eq!(gira(&mut j, t!("Redo")), (480, 640), "{l}");
        assert_eq!(gira(&mut j, t!("Rotate left")), PRAIA, "{l}");
        gira(&mut j, t!("Flip"));
        assert!(j.a.edicao().giro.espelho, "{l}");
        for (nome, modo) in [(t!("Light and color"), Modo::Cor), (t!("Size"), Modo::Tamanho), (t!("Crop"), Modo::Cortar)] {
            gira(&mut j, nome);
            assert_eq!(j.a.modo, modo, "{l}");
        }
    }
}
#[test]
fn nivelar_e_voltar_devolve_o_corte() {
    let mut j = Janela::nova("nivelar");
    j.mandar("tecla c; assenta");
    assert_eq!(j.a.modo, Modo::Cortar);
    // Um corte feito à mão, encostado no alto à esquerda.
    let (r, _) = j.p.peca(t!("Bottom right corner")).unwrap();
    let (x, y) = r.meio();
    j.mandar(&format!("arrasta {x} {y} {} {}; assenta", x - 120.0, y - 60.0));
    let antes = j.medida();
    assert!(antes.0 < PRAIA.0 && antes.1 < PRAIA.1, "{antes:?}");
    let (r, _) = j.p.peca(t!("Straighten")).unwrap();
    let (x, y) = r.meio();
    j.mandar(&format!("aperta {x} {y}; rato {} {y}", x + r.l / 3.0));
    assert!(j.a.edicao().nivel > 5.0 && j.medida().0 < antes.0, "{:?}", j.a.edicao());
    j.mandar(&format!("rato {x} {y}; solta {x} {y}; assenta"));
    assert_eq!((j.a.edicao().nivel, j.medida()), (0.0, antes));
}
#[test]
fn mudar_o_tamanho_e_depois_cortar() {
    let mut j = Janela::nova("tamanho");
    j.mandar("tecla t; assenta; clique_em 50%; assenta");
    assert_eq!((j.a.modo, j.medida()), (Modo::Tamanho, (320, 240)));
    // Um quadrado do corte continua quadrado, na metade do tamanho.
    j.mandar(&format!("clique_em {}; assenta; clique_em 1:1; assenta", t!("Crop")));
    assert_eq!((j.a.modo, j.medida()), (Modo::Cortar, (240, 240)));
    j.mandar(&format!("clique_em {}; assenta", t!("Done|edit")));
    assert_eq!((j.a.modo, j.medida()), (Modo::Ver, (240, 240)));
}

// Ao acaso -----------------------------------------------------------------------------------------------------------------
/// O programa sem a escolha pelo teclado no menu da foto: o macaco é filtrado pelo nome da peça, e com as setas e o Enter o menu aceitaria qualquer item.
struct MenuSoComMouse(Visor);
impl App for MenuSoComMouse {
    fn quadro(&mut self, q: &mut Quadro) {
        let escolhe = matches!(q.evento(), Some(quadro::Evento::Tecla { tecla: quadro::Tecla::ENTER | quadro::Tecla::ESPACO, .. }));
        if escolhe && self.0.menu.is_some() { q.consumir(); }
        self.0.quadro(q);
    }
}
/// Gestos ao acaso em todas as telas, sem as peças que apagam, gravam, trocam nomes ou chamam outro programa: nada quebra, e a pasta fica como estava.
fn ao_acaso(nome: &str, semente: u32, (l, a): (f32, f32), prepara: impl FnOnce(&mut Janela)) {
    let fora = [
        t!("Move to the Recycle Bin"),
        t!("Save a copy"),
        t!("Save a copy…"),
        t!("Save"),
        t!("Save over original…"),
        t!("Replace original"),
        t!("Rename"),
        t!("Rename…"),
        t!("Open with…"),
        t!("Show in folder"),
        t!("Print…"),
        t!("Set as wallpaper…"),
        t!("See in Microsoft Store"),
        t!("Open…"),
        t!("Open images"),
        t!("Open images…"),
        t!("Open folder"),
        t!("Open another…"),
        t!("Open another folder…"),
        t!("Close without saving"),
        t!("Close"),
    ];
    let pode = |n: &str| !fora.contains(&n);
    let mut j = Janela::nova(nome);
    so_dele(&mut j, &format!("Imagens do {nome}"));
    let antes = na_pasta(&j.d.0);
    j.mandar(&format!("tamanho {l} {a}"));
    prepara(&mut j);
    let mut m = MenuSoComMouse(std::mem::replace(&mut j.a, Visor::novo(vec![])));
    for s in 0..3 {
        j.p.macaco_em(&mut m, semente + s, 200, pode);
        let proibidos = ["mover para a Lixeira", "abrir com", "imprimir", "mostrar na pasta", "papel de parede", "abrir a Microsoft Store", "escolher o que abrir"];
        assert!(!j.p.pedidos.iter().any(|p| proibidos.contains(p)), "{:?}", j.p.pedidos);
        assert!(m.0.atual < m.0.fotos.len().max(1) && m.0.gravando.is_empty());
    }
    j.a = m.0;
    assert!(na_pasta(&j.d.0) == antes);
    // Depois de tudo, a janela continua servindo.
    let pasta = j.d.0.clone();
    j.a.abrir(vec![pasta]);
    j.ate("a pasta", |a| !a.listando && (a.fotos.len() == 5 || a.so_favoritas));
    j.limpa();
    j.ver(FOTOS[1]);
    assert_eq!(j.a.medida(), (300, 200));
}
#[test]
fn gestos_ao_acaso_em_uma_pasta() {
    ao_acaso("macaco1", 1, (1280.0, 800.0), |_| {});
}
#[test]
fn gestos_ao_acaso_na_janela_pequena() {
    ao_acaso("macaco2", 11, (900.0, 600.0), |_| {});
}
#[test]
fn gestos_ao_acaso_na_tela_inicial() {
    ao_acaso("macaco3", 21, (1280.0, 800.0), |j| {
        for f in &FOTOS[..3] {
            j.a.prefs.favoritar(&j.d.0.join(f), true);
            j.a.prefs.viu(&j.d.0.join(f));
        }
        j.a.voltar_ao_inicio();
        j.ate("a tela inicial", |a| a.inicio.leu);
    });
}
#[test]
fn gestos_ao_acaso_em_uma_imagem_colada() {
    ao_acaso("macaco4", 31, (1100.0, 740.0), |j| {
        let png = winshell::transferencia::em_png(&quadrantes(300, 200)).unwrap();
        j.a.correio().mandar(Recado::Colou(Cru::Png(png).abrir(Some(j.d.0.clone()))));
        j.ate("a imagem colada", |a| a.colada.is_some() && a.chegou());
    });
}
