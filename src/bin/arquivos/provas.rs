//! O Arquivos inteiro na memória, aberto em uma pasta temporária: o que se vê e o que acontece a cada gesto.
//! Nada daqui chega ao que é da pessoa. A casa, os discos e as preferências são de mentira; o que abriria em outro programa é só
//! anotado; e uma operação espera o teste mandar, e só mexe dentro da pasta dele.
use crate::{
    app::*,
    enderecos::*,
    fundo::*,
    itens::*,
    lista::*,
    operacoes::{self, Andamento, Pedido, Resultado, Volta},
    som, transferencia,
};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};
use winshell::{
    tela::Preferencias,
    ui::{roteiro::Palco, Cursor, Opcoes},
};

// O que sairia da janela ------------------------------------------------------------------------------------------------
struct Pedida {
    id: u32,
    p: Pedido,
    canal: Canal,
    _a: Arc<Andamento>,
}
thread_local! {
    /// O que seria aberto fora daqui.
    static SAIU: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    /// As operações à espera do teste. Sem uma `Tela` daqui, elas vão direto para o motor de verdade.
    static PEDIDAS: RefCell<Option<Vec<Pedida>>> = const { RefCell::new(None) };
}
pub fn anotar(t: String) {
    SAIU.with_borrow_mut(|v| v.push(t));
}
/// Entra no lugar de `operacoes::comecar`.
pub fn comecar(id: u32, p: Pedido, canal: Canal, dono: isize, soltando: Option<som::Soltando>) -> Arc<Andamento> {
    PEDIDAS.with_borrow_mut(|v| match v {
        Some(v) => {
            let a = Arc::<Andamento>::default();
            v.push(Pedida { id, p, canal, _a: a.clone() });
            a
        }
        None => operacoes::comecar(id, p, canal, dono, soltando),
    })
}
fn ultimo(p: &Path) -> String {
    p.file_name().map_or_else(|| p.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
}
fn dizer(p: &Pedido) -> String {
    let n = |v: &[operacoes::Alvo]| v.iter().map(|i| i.nome.as_str()).collect::<Vec<_>>().join(", ");
    match p {
        Pedido::Levar { itens, para, mover, .. } => format!("{} {} para {}", if *mover { "mover" } else { "copiar" }, n(itens), ultimo(para)),
        Pedido::Excluir { itens, de_vez } => format!("excluir {}{}", n(itens), if *de_vez { " de vez" } else { "" }),
        Pedido::Renomear(v) => v.iter().map(|(a, n)| format!("renomear {} para {n}", a.nome)).collect::<Vec<_>>().join(", "),
        Pedido::Criar { nome, .. } => format!("criar {nome}"),
        o => format!("{o:?}").split([' ', '(', '{']).next().unwrap_or_default().to_lowercase(),
    }
}

// As pastas ---------------------------------------------------------------------------------------------------------------
/// A casa de mentira, com uma pasta de cada tipo. Existe enquanto houver uma janela aberta em algum teste.
struct Casa;
static ABERTAS: Mutex<usize> = Mutex::new(0);
fn abertas() -> MutexGuard<'static, usize> {
    ABERTAS.lock().unwrap_or_else(|e| e.into_inner())
}
fn casa_de_mentira() -> &'static Path {
    amostra().unwrap()
}
impl Casa {
    fn nova() -> Casa {
        let mut n = abertas();
        if *n == 0 {
            apagar(casa_de_mentira().parent().unwrap());
            for c in conhecidas() {
                escrever(
                    &c.caminho,
                    match c.chave {
                        "Documents" => &[("carta.txt", "querida"), ("contas.txt", "1 + 1"), ("Projetos/barco.txt", "vela"), ("vazia/", "")],
                        "Downloads" => &[("nota.pdf", "nota"), ("programa.zip", "nada"), ("praia.bmp", "foto 40 30")],
                        "Pictures" => &[("a.bmp", "foto 40 30"), ("b.bmp", "foto 30 40"), ("c.bmp", "foto 60 20"), ("d.bmp", "foto 20 20"), ("Viagem/e.bmp", "foto 9 9")],
                        "Music" => &[("faixa 1.mp3", ""), ("faixa 2.mp3", "")],
                        "Videos" => &[("filme.mp4", "")],
                        _ => &[("lembrete.txt", "pão")],
                    },
                );
            }
            // Letras que não existem neste PC: clicar no disco não abre nada de ninguém.
            let mut letras = (b'A'..=b'Z').rev().map(char::from).filter(|l| !Path::new(&format!("{l}:\\")).exists());
            let (a, b) = (letras.next().unwrap(), letras.next().unwrap());
            fs::write(casa_de_mentira().join("discos.txt"), format!("{a}:\\|Dados|fixo|1000000000|400000000\n{b}:\\|Chaveiro|pendrive|16000000|15000000\n")).unwrap();
            fs::write(casa_de_mentira().join("recentes.txt"), ["Documents|carta.txt", "Pictures|a.bmp"].map(|r| {
                let (c, n) = r.split_once('|').unwrap();
                format!("{}\\{n}\n", ultimo(&conhecidas().iter().find(|x| x.chave == c).unwrap().caminho))
            }).concat()).unwrap();
        }
        *n += 1;
        Casa
    }
}
impl Drop for Casa {
    fn drop(&mut self) {
        let mut n = abertas();
        *n -= 1;
        if *n == 0 {
            apagar(casa_de_mentira().parent().unwrap());
        }
    }
}
/// Outra linha de execução pode estar acabando de ler.
fn apagar(p: &Path) {
    for _ in 0..50 {
        if fs::remove_dir_all(longo(p)).is_ok() || !p.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
/// Caminho e conteúdo. Com barra no fim é uma pasta vazia; `foto 40 30` é uma imagem de verdade, deste tamanho.
fn escrever(em: &Path, arquivos: &[(&str, &str)]) {
    for (n, texto) in arquivos {
        let p = em.join(n.replace('/', "\\"));
        if n.ends_with('/') {
            fs::create_dir_all(p).unwrap();
            continue;
        }
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        match texto.strip_prefix("foto ").and_then(|t| t.split_once(' ')) {
            Some((l, a)) => fs::write(p, bmp(l.parse().unwrap(), a.parse().unwrap())).unwrap(),
            None => fs::write(p, texto).unwrap(),
        }
    }
}
fn bmp(l: u32, a: u32) -> Vec<u8> {
    let linha = (l * 3).div_ceil(4) * 4;
    let mut b = b"BM".to_vec();
    for n in [54 + linha * a, 0, 54, 40, l, a, 1 | 24 << 16, 0, linha * a, 0, 0, 0, 0] {
        b.extend(n.to_le_bytes());
    }
    b.resize((54 + linha * a) as usize, 0x90);
    b
}

// A janela ---------------------------------------------------------------------------------------------------------------
/// Uma janela aberta em uma pasta só dela. O palco vem quase por último porque a placa de vídeo sai depois do programa; as pastas, depois
/// de todos.
struct Tela {
    j: crate::Janela,
    p: Palco,
    pasta: PathBuf,
    _casa: Casa,
}
impl Drop for Tela {
    fn drop(&mut self) {
        if let Some(a) = &mut self.j.dentro {
            a.encerrar();
        }
        PEDIDAS.set(Some(vec![]));
        SAIU.take();
    }
}
impl Tela {
    fn nova(nome: &str, arquivos: &[(&str, &str)]) -> Tela {
        Tela::abrir(nome, arquivos, |p| p.to_string_lossy().into())
    }
    /// Aberta com este pedido na linha de comando.
    fn abrir(nome: &str, arquivos: &[(&str, &str)], pedido: impl Fn(&Path) -> String) -> Tela {
        let casa = Casa::nova();
        let pasta = casa_de_mentira().join("Provas").join(nome);
        apagar(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        escrever(&pasta, arquivos);
        PEDIDAS.with_borrow_mut(|v| _ = v.get_or_insert_default());
        let p = Palco::novo(Opcoes { l: 1152.0, a: 752.0, ..Default::default() });
        let mut t = Tela { j: crate::Janela { pedido: Some(pedido(&pasta)), dentro: None }, p, pasta, _casa: casa };
        // As animações só gastariam tempo; quem precisa delas liga.
        t.p.ap.movimento = false;
        t.mandar("assenta");
        t.chegar();
        t
    }
    #[track_caller]
    fn mandar(&mut self, r: &str) {
        self.p.mandar(&mut self.j, r);
    }
    fn a(&self) -> &Arquivos {
        self.j.dentro.as_ref().unwrap()
    }
    fn am(&mut self) -> &mut Arquivos {
        self.j.dentro.as_mut().unwrap()
    }
    /// Espera o que corre em outras linhas de execução, com folga para um PC ocupado.
    #[track_caller]
    fn esperar(&mut self, o_que: &str, f: impl Fn(&Arquivos) -> bool) {
        for _ in 0..3000 {
            if f(self.a()) {
                return self.mandar("passa 40");
            }
            self.mandar("espera 5");
        }
        panic!("não aconteceu: {o_que}\nLista: {:?}\nÀ vista: {:?}", self.lista(), self.p.nomes());
    }
    #[track_caller]
    fn esperar_lista(&mut self, nomes: &[&str]) {
        let l = nomes.to_vec();
        self.esperar(&format!("a lista ser {l:?}"), |a| {
            let v = &a.a().v().lista;
            v.len() == l.len() && (0..l.len()).all(|p| v.em(p).is_some_and(|i| i.nome == l[p]))
        });
    }
    /// A lista do lugar atual chegou inteira.
    #[track_caller]
    fn chegar(&mut self) {
        self.esperar("abrir o lugar", |a| a.a().vista.carga > 0 && a.a().vista.estado != Estado::Carregando && !a.a().vista.sujo);
    }
    /// Os nomes, na ordem da tela.
    fn lista(&self) -> Vec<String> {
        let l = &self.a().a().v().lista;
        (0..l.len()).filter_map(|p| l.em(p)).map(|i| i.nome.clone()).collect()
    }
    fn escolhidos(&self) -> Vec<String> {
        let l = &self.a().a().v().lista;
        l.escolhidos().into_iter().filter_map(|p| l.em(p)).map(|i| i.nome.clone()).collect()
    }
    fn local(&self) -> String {
        self.a().a().local.nome()
    }
    fn aviso(&self) -> &str {
        self.a().aviso.as_ref().map_or("", |a| &a.texto)
    }
    /// O meio da linha de um item, ou de qualquer peça com este nome.
    #[track_caller]
    fn meio(&self, nome: &str) -> (f32, f32) {
        match self.p.peca(nome) {
            Some(p) => p.0.meio(),
            None => panic!("não achei {nome} em {:?}", self.p.nomes()),
        }
    }
    /// O vazio da linha, longe do nome.
    fn vazio(&self, nome: &str) -> (f32, f32) {
        let r = self.p.peca(nome).unwrap().0;
        (r.direita() - 6.0, r.meio().1)
    }
    /// Em cima do nome: dali, arrastar leva o item.
    fn nome(&self, nome: &str) -> (f32, f32) {
        let r = self.p.peca(nome).unwrap().0;
        (r.x + 50.0, r.meio().1)
    }
    fn aperta(&mut self, p: (f32, f32)) {
        self.mandar(&format!("aperta {} {}", p.0, p.1));
    }
    /// O segundo aperto de um clique duplo.
    fn aperta_de_novo(&mut self, p: (f32, f32)) {
        self.mandar(&format!("aperta {} {} 2", p.0, p.1));
    }
    fn anda(&mut self, p: (f32, f32)) {
        self.mandar(&format!("rato {} {}; passa 20", p.0, p.1));
    }
    fn solta(&mut self, p: (f32, f32)) {
        self.mandar(&format!("solta {} {}", p.0, p.1));
    }
    /// As operações pedidas até aqui, ainda por fazer.
    fn pedidas(&self) -> Vec<String> {
        PEDIDAS.with_borrow(|v| v.iter().flatten().map(|p| dizer(&p.p)).collect())
    }
    fn saiu(&self) -> Vec<String> {
        SAIU.take()
    }
    /// Faz de verdade o que foi pedido, e espera a janela saber. Excluir não passa pela Lixeira.
    #[track_caller]
    fn fazer(&mut self) {
        let pedidas = PEDIDAS.with_borrow_mut(|v| v.as_mut().map(std::mem::take)).unwrap_or_default();
        let ids: Vec<u32> = pedidas.iter().map(|p| p.id).collect();
        for p in pedidas {
            let daqui = |x: &Path| assert!(dentro(&self.pasta, x), "fora da pasta do teste: {x:?}");
            match &p.p {
                Pedido::Excluir { itens, .. } => {
                    for i in itens {
                        daqui(&i.caminho);
                        if i.pasta { fs::remove_dir_all(&i.caminho) } else { fs::remove_file(&i.caminho) }.unwrap();
                    }
                    p.canal.mandar(Novidade::Operacao(p.id, Resultado { feitos: itens.len(), ..Default::default() }));
                    continue;
                }
                // Substituir, e desfazer o que foi criado, mandam para a Lixeira de verdade: isso fica com as provas das operações, que limpam.
                Pedido::Levar { itens, para, conflito: None, .. } => {
                    daqui(para);
                    itens.iter().for_each(|i| daqui(&i.caminho));
                }
                Pedido::Renomear(v) => v.iter().for_each(|i| daqui(&i.0.caminho)),
                Pedido::Criar { em, .. } => daqui(em),
                Pedido::Desfazer(v) if !v.iter().any(|x| matches!(x, Volta::Tirar(_))) => {}
                o => panic!("as provas não fazem {o:?}"),
            }
            operacoes::comecar(p.id, p.p, p.canal, 0, None);
        }
        // O que elas fizerem pedir fica para a próxima vez.
        self.esperar("acabarem as operações", |a| !a.trabalhos.iter().any(|t| ids.contains(&t.id)));
    }
    /// O que foi pedido termina assim, e nada muda no disco.
    fn responder(&mut self, f: impl Fn(&Pedido) -> Resultado) {
        for p in PEDIDAS.with_borrow_mut(|v| v.as_mut().map(std::mem::take)).unwrap_or_default() {
            p.canal.mandar(Novidade::Operacao(p.id, f(&p.p)));
        }
        self.mandar("passa 40");
    }
    /// Uma notícia de outra linha de execução, na ordem que o teste quer.
    fn chega(&mut self, n: Novidade) {
        self.a().canal.mandar(n);
        self.mandar("passa 40");
    }
    fn carga(&self) -> u32 {
        self.a().a().vista.carga
    }
    fn recusar(&mut self, por_que: &str) {
        self.responder(|_| Resultado { erros: vec![("a.txt".into(), por_que.into())], ..Default::default() });
    }
    /// Como no teclado de verdade: a tecla desce e, se ninguém a usar, vem a letra.
    fn digitar(&mut self, texto: &str) {
        if !texto.is_empty() {
            self.mandar(&format!("digita {texto}"));
        }
    }
    /// O nome que está sendo escrito.
    fn nome_aberto(&self) -> Option<&str> {
        self.a().renomeando.as_ref().map(|r| r.campo.texto())
    }
}

const NADA: [&str; 0] = [];

// Apertar, arrastar, soltar e Esc ------------------------------------------------------------------------------------------
#[test]
fn clicar_escolhe_do_jeito_do_windows() {
    let mut t = Tela::nova("clique", &[("a.txt", ""), ("b.txt", ""), ("c.txt", ""), ("d.txt", ""), ("e.txt", "")]);
    t.mandar("clique_em b.txt");
    assert_eq!(t.escolhidos(), ["b.txt"]);
    t.mandar("mods shift; clique_em d.txt; mods");
    assert_eq!(t.escolhidos(), ["b.txt", "c.txt", "d.txt"]);
    t.mandar("mods ctrl; clique_em c.txt; clique_em a.txt; mods");
    assert_eq!(t.escolhidos(), ["a.txt", "b.txt", "d.txt"]);
    // Clicar em um dos escolhidos fica só com ele, mas só ao soltar.
    let b = t.meio("b.txt");
    t.aperta(b);
    assert_eq!(t.escolhidos().len(), 3);
    t.solta(b);
    assert_eq!(t.escolhidos(), ["b.txt"]);
    t.mandar("clique 500 600");
    assert_eq!(t.escolhidos(), NADA);
    assert_eq!((t.pedidas().len(), t.saiu().len()), (0, 0));
}
#[test]
fn dois_cliques_abrem() {
    let mut t = Tela::nova("duplo", &[("a.txt", ""), ("pasta/dentro.txt", "")]);
    t.mandar("duplo_em a.txt");
    assert_eq!(t.saiu(), ["abrir a.txt"]);
    t.mandar("duplo_em pasta");
    t.chegar();
    assert_eq!((t.local(), t.lista()), ("pasta".into(), vec!["dentro.txt".to_string()]));
}
/// Um arquivo que acaba de chegar empurra a lista entre um clique e outro: o segundo cairia no vizinho, e o abriria.
#[test]
fn a_lista_que_anda_entre_os_cliques_nao_abre_o_vizinho() {
    let mut t = Tela::nova("duplo que anda", &[("b.txt", ""), ("c.txt", ""), ("d.txt", "")]);
    let c = t.meio("c.txt");
    t.aperta(c);
    t.solta(c);
    fs::write(t.pasta.join("a.txt"), "").unwrap();
    t.esperar("a lista andar", |a| a.a().v().lista.len() == 4);
    t.aperta_de_novo(c);
    t.solta(c);
    assert_eq!((t.saiu(), t.escolhidos()), (vec![], vec!["b.txt".to_string()]));
    // Dali em diante, dois cliques voltam a valer.
    t.mandar("duplo_em c.txt");
    assert_eq!(t.saiu(), ["abrir c.txt"]);
}
/// No Início um clique já abre a pasta. O segundo, de quem clica duas vezes por hábito, abria também o que surgisse embaixo do mouse.
#[test]
fn dois_cliques_no_inicio_abrem_so_uma_pasta() {
    let cheia: Vec<String> = (10..40).map(|n| format!("cheia/sub {n}/")).collect();
    let mut t = Tela::nova("duplo no inicio", &cheia.iter().map(|n| (n.as_str(), "")).collect::<Vec<_>>());
    let p = t.pasta.join("cheia");
    t.am().por_fixadas(vec![p]);
    t.am().ir(Local::Inicio);
    t.chegar();
    let c = t.meio("cheia");
    t.aperta(c);
    t.solta(c);
    t.esperar("abrir a pasta", |a| a.a().local.nome() == "cheia" && a.a().vista.lista.len() == 30);
    t.aperta_de_novo(c);
    t.solta(c);
    t.mandar("passa 40");
    assert_eq!((t.local(), t.escolhidos()), ("cheia".into(), vec![]));
}
#[test]
fn arrastar_para_uma_pasta_move() {
    let mut t = Tela::nova("arrasta", &[("a.txt", "a"), ("b.txt", "b"), ("c.txt", "c"), ("destino/", "")]);
    let (a, d) = (t.nome("a.txt"), t.meio("destino"));
    t.aperta(a);
    t.anda(d);
    assert!(t.a().arrastando.is_some());
    t.solta(d);
    assert_eq!(t.pedidas(), ["mover a.txt para destino"]);
    t.fazer();
    t.esperar_lista(&["destino", "b.txt", "c.txt"]);
    assert_eq!(t.aviso(), "a.txt: movido");
    // Soltar no próprio lugar não faz nada, e Ctrl copia.
    let b = t.nome("b.txt");
    t.aperta(b);
    t.anda((500.0, 600.0));
    t.solta((500.0, 600.0));
    assert_eq!(t.pedidas(), NADA);
    t.mandar("mods ctrl");
    t.aperta(b);
    t.anda(d);
    t.solta(d);
    assert_eq!(t.pedidas(), ["copiar b.txt para destino"]);
}
/// Depois do Esc o botão continua apertado: o próximo movimento recomeçava o arraste, e soltar em cima de uma pasta movia mesmo assim.
#[test]
fn esc_cancela_o_arraste_ate_soltar() {
    let mut t = Tela::nova("esc arraste", &[("a.txt", ""), ("b.txt", ""), ("destino/", "")]);
    let (a, b, d) = (t.nome("a.txt"), t.meio("b.txt"), t.meio("destino"));
    t.aperta(a);
    t.anda(d);
    assert!(t.a().arrastando.is_some());
    t.mandar("tecla esc");
    assert!(t.a().arrastando.is_none());
    for p in [b, a, d] {
        t.anda(p);
        assert!(t.a().arrastando.is_none() && t.a().laco.is_none());
    }
    t.solta(d);
    assert_eq!((t.pedidas(), t.escolhidos()), (vec![], vec!["a.txt".to_string()]));
    // O gesto seguinte volta a valer.
    t.aperta(a);
    t.anda(d);
    t.solta(d);
    assert_eq!(t.pedidas(), ["mover a.txt para destino"]);
}
#[test]
fn esc_cancela_o_laco_e_devolve_a_selecao() {
    let mut t = Tela::nova("esc laço", &[("a.txt", ""), ("b.txt", ""), ("c.txt", ""), ("d.txt", "")]);
    t.mandar("clique_em a.txt; mods ctrl");
    let c = t.meio("c.txt");
    t.aperta((500.0, 600.0));
    t.anda(c);
    assert_eq!(t.escolhidos(), ["a.txt", "c.txt", "d.txt"]);
    t.mandar("mods; tecla esc");
    assert_eq!(t.escolhidos(), ["a.txt"]);
    let b = t.meio("b.txt");
    t.anda(b);
    t.solta(b);
    assert_eq!((t.escolhidos(), t.a().laco.is_none()), (vec!["a.txt".to_string()], true));
    // Sem gesto nenhum no meio, Esc tira a seleção.
    t.mandar("tecla esc");
    assert_eq!(t.escolhidos(), NADA);
}
/// Com Ctrl ou Shift o clique já mudava a seleção ao descer: arrastar três levava só dois, ou uma faixa.
#[test]
fn arrastar_um_escolhido_com_ctrl_ou_shift_leva_todos() {
    for (tecla, verbo) in [("ctrl", "copiar"), ("shift", "mover")] {
        let mut t = Tela::nova(&format!("arrasta com {tecla}"), &[("a.txt", ""), ("b.txt", ""), ("c.txt", ""), ("d.txt", ""), ("destino/", "")]);
        t.mandar(&format!("clique_em a.txt; mods ctrl; clique_em b.txt; clique_em d.txt; mods {tecla}"));
        let (b, d) = (t.nome("b.txt"), t.meio("destino"));
        t.aperta(b);
        t.anda(d);
        t.solta(d);
        assert_eq!(t.pedidas(), [format!("{verbo} a.txt, b.txt, d.txt para destino")]);
        assert_eq!(t.escolhidos(), ["a.txt", "b.txt", "d.txt"]);
    }
}
/// O laço que começa no vazio de uma linha, com Ctrl, perdia quem já estava escolhido.
#[test]
fn laco_do_vazio_da_linha_soma_com_ctrl() {
    let mut t = Tela::nova("laço na linha", &[("a.txt", ""), ("b.txt", ""), ("c.txt", ""), ("d.txt", ""), ("e.txt", "")]);
    t.mandar("clique_em a.txt; mods ctrl");
    let (c, d) = (t.vazio("c.txt"), t.vazio("d.txt"));
    t.aperta(c);
    t.anda((d.0 - 200.0, d.1));
    assert_eq!(t.escolhidos(), ["a.txt", "c.txt", "d.txt"]);
    t.solta((d.0 - 200.0, d.1));
    assert_eq!((t.escolhidos().len(), t.a().laco.is_none(), t.pedidas().len()), (3, true, 0));
    // Sem Ctrl recomeça, e em cima do nome é um arraste.
    t.mandar("mods; clique 500 600");
    t.aperta(c);
    t.anda((d.0 - 200.0, d.1));
    assert_eq!(t.escolhidos(), ["c.txt", "d.txt"]);
    t.solta(d);
    let n = t.nome("e.txt");
    t.aperta(n);
    t.anda((n.0 + 60.0, n.1));
    assert!(t.a().laco.is_none() && t.a().arrastando.is_some());
}
/// O botão direito no meio de um arraste desiste dele, como no Explorer.
#[test]
fn o_outro_botao_desiste_do_arraste() {
    let mut t = Tela::nova("outro botão", &[("a.txt", ""), ("destino/", "")]);
    let (a, d) = (t.nome("a.txt"), t.meio("destino"));
    t.aperta(a);
    t.anda(d);
    t.mandar(&format!("direito {} {}", d.0, d.1));
    assert!(t.a().arrastando.is_none() && t.a().menu_aberto().is_none());
    t.solta(d);
    assert_eq!(t.pedidas(), NADA);
}
/// Parar em cima de uma aba a abre, e ali se pode soltar.
#[test]
fn arrastar_para_outra_aba() {
    let mut t = Tela::nova("arrasta aba", &[("a.txt", "a"), ("outra/b.txt", "b")]);
    t.mandar("meio_em outra; passa 40");
    assert_eq!((t.a().abas.len(), t.a().aba), (2, 0));
    let (a, aba) = (t.nome("a.txt"), t.a().rets_abas[1].meio());
    t.aperta(a);
    t.anda(aba);
    t.mandar("passa 1500");
    assert_eq!(t.a().aba, 1);
    t.chegar();
    assert!(t.a().arrastando.is_some());
    t.anda((500.0, 500.0));
    t.solta((500.0, 500.0));
    assert_eq!(t.pedidas(), ["mover a.txt para outra"]);
}
#[test]
fn sair_da_janela_passa_o_arraste_ao_windows() {
    let mut t = Tela::nova("arrasta fora", &[("a.txt", "")]);
    let a = t.nome("a.txt");
    t.aperta(a);
    t.anda((600.0, 400.0));
    assert_eq!(t.p.pedidos.len(), 0);
    t.anda((600.0, 760.0));
    assert_eq!((t.p.pedidos.as_slice(), t.a().arrastando.is_none()), (&["arrastar para fora"][..], true));
    // De volta, com o botão ainda apertado, não recomeça.
    t.anda(a);
    t.anda((600.0, 400.0));
    assert!(t.a().arrastando.is_none() && t.a().laco.is_none());
}

// Quem fica escolhido, e o nome que se escreve -----------------------------------------------------------------------------
/// O pior defeito que a lista já teve: renomear um, clicar em outro, e o Delete seguinte apagar o primeiro.
#[test]
fn renomear_e_clicar_em_outro_nao_troca_a_selecao() {
    for (de, outro) in [("a.txt", "b.txt"), ("c.txt", "a.txt")] {
        let mut t = Tela::nova(&format!("renomeia {de}"), &[("a.txt", ""), ("b.txt", ""), ("c.txt", ""), ("d.txt", "")]);
        t.mandar(&format!("clique_em {de}; tecla f2"));
        t.digitar("novo");
        t.mandar(&format!("clique_em {outro}"));
        assert_eq!((t.pedidas(), t.nome_aberto()), (vec![format!("renomear {de} para novo.txt")], None));
        assert_eq!(t.escolhidos(), [outro]);
        t.fazer();
        t.esperar("o nome mudar", |a| a.a().v().lista.itens.iter().any(|i| i.nome == "novo.txt"));
        t.mandar("passa 300");
        assert_eq!(t.escolhidos(), [outro]);
        t.mandar("tecla delete");
        assert_eq!(t.pedidas(), [format!("excluir {outro}")]);
    }
}
/// O nome novo aparece na hora, no mesmo item. Se o Windows recusar, volta o de antes.
#[test]
fn o_nome_muda_na_hora_e_volta_se_for_recusado() {
    let mut t = Tela::nova("nome na hora", &[("a.txt", "a"), ("b.txt", "b"), ("c.txt", "c")]);
    t.mandar("clique_em b.txt; tecla f2");
    let quem = t.a().a().v().lista.cursor;
    t.digitar("zebra");
    t.mandar("tecla enter");
    assert_eq!((t.lista().join(" "), t.escolhidos().join(" ")), ("a.txt c.txt zebra.txt".into(), "zebra.txt".into()));
    assert_eq!(t.a().a().v().lista.cursor, quem);
    // Até o Windows acabar, o arquivo ainda está no endereço de antes.
    assert_eq!(t.a().escolhidos()[0].caminho, t.pasta.join("b.txt"));
    t.recusar("sem permissão");
    assert_eq!((t.lista().join(" "), t.escolhidos().join(" ")), ("a.txt b.txt c.txt".into(), "b.txt".into()));
    assert_eq!((t.aviso(), t.a().escolhidos()[0].caminho.clone()), ("a.txt: sem permissão", t.pasta.join("b.txt")));
    // Desta vez dá certo, e as teclas seguintes valem para ele.
    t.mandar("tecla f2");
    t.digitar("zebra");
    t.mandar("tecla enter");
    t.fazer();
    assert_eq!(t.a().escolhidos()[0].caminho, t.pasta.join("zebra.txt"));
    t.mandar("tecla cima");
    assert_eq!(t.escolhidos(), ["c.txt"]);
}
/// Uma cópia longa acaba quando a pessoa já está fazendo outra coisa: o que está escolhido não muda embaixo do menu.
#[test]
fn a_copia_que_acaba_nao_mexe_no_que_esta_escolhido() {
    let mut t = Tela::nova("cópia longa", &[("a.txt", "a"), ("b.txt", "b"), ("outra/c.txt", "c"), ("outra/d.txt", "d")]);
    let colar = |t: &mut Tela| {
        t.mandar("duplo_em outra");
        t.chegar();
        t.mandar("tecla ctrl+a; tecla ctrl+c; tecla alt+esq");
        t.chegar();
        t.mandar("tecla ctrl+v");
        assert_eq!(t.pedidas(), [format!("copiar c.txt, d.txt para {}", ultimo(&t.pasta))]);
    };
    colar(&mut t);
    t.mandar("direito_em a.txt; assenta");
    assert!(t.a().menu_aberto().is_some());
    t.fazer();
    t.esperar_lista(&["outra", "a.txt", "b.txt", "c.txt", "d.txt"]);
    t.mandar("clique_em Excluir; passa 40");
    assert_eq!(t.pedidas(), ["excluir a.txt"]);
    t.responder(|_| Resultado { cancelado: true, ..Default::default() });
    // Quem só esperou encontra escolhido o que chegou.
    for n in ["c.txt", "d.txt"] {
        fs::remove_file(t.pasta.join(n)).unwrap();
    }
    t.esperar_lista(&["outra", "a.txt", "b.txt"]);
    colar(&mut t);
    t.fazer();
    t.esperar_lista(&["outra", "a.txt", "b.txt", "c.txt", "d.txt"]);
    assert_eq!(t.escolhidos(), ["c.txt", "d.txt"]);
}
/// Pedir uma pasta nova e sair antes de ela surgir abria o nome para escrever bem depois, na volta.
#[test]
fn criar_e_sair_nao_abre_o_nome_na_volta() {
    let mut t = Tela::nova("cria e sai", &[("a.txt", ""), ("outra/b.txt", "")]);
    t.mandar("tecla ctrl+shift+n");
    assert_eq!(t.pedidas(), ["criar Nova pasta"]);
    t.mandar("duplo_em outra");
    t.chegar();
    t.fazer();
    t.mandar("tecla alt+esq");
    t.esperar_lista(&["Nova pasta", "outra", "a.txt"]);
    assert_eq!(t.nome_aberto(), None);
}
/// Pelo `%TEMP%` se chega a uma pasta pelo nome curto, e o Windows responde às operações com o nome inteiro.
#[test]
fn numa_pasta_de_nome_curto_o_resultado_e_reconhecido() {
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    let mut t = Tela::nova("curto", &[("pasta de nome comprido/a.txt", ""), ("pasta de nome comprido/b.txt", "")]);
    let longa = t.pasta.join("pasta de nome comprido");
    let mut b = [0u16; 1024];
    let n = unsafe { GetShortPathNameW(&crate::itens::largo(&longa), Some(&mut b)) } as usize;
    let curto = PathBuf::from(String::from_utf16_lossy(&b[..n]));
    // Há discos que não criam nomes curtos.
    let Some(nome) = curto.file_name().filter(|n| n.to_string_lossy().contains('~')) else { return };
    let curta = t.pasta.join(nome);
    t.am().ir(Local::Pasta(curta.clone()));
    t.chegar();
    t.mandar("clique_em a.txt; tecla f2");
    t.digitar("zebra");
    t.mandar("tecla enter");
    t.fazer();
    t.esperar_lista(&["b.txt", "zebra.txt"]);
    assert_eq!((t.escolhidos(), t.a().escolhidos()[0].caminho.clone()), (vec!["zebra.txt".to_string()], curta.join("zebra.txt")));
    t.mandar("tecla ctrl+shift+n");
    t.fazer();
    t.esperar("o nome da pasta nova abrir", |a| a.renomeando.is_some());
    assert_eq!(t.nome_aberto(), Some("Nova pasta"));
    t.mandar("tecla esc; tecla ctrl+c; tecla ctrl+v");
    t.fazer();
    t.esperar("a cópia ficar escolhida", |a| a.a().v().lista.len() == 4 && a.a().v().lista.resumo().0 == 1);
    assert!(t.escolhidos()[0].starts_with("Nova pasta "), "{:?}", t.escolhidos());
}
/// Quem pede uma pasta nova já sai digitando: as letras são do nome dela, e não da procura na lista; e Enter não abre o que estava escolhido.
#[test]
fn a_pasta_nova_ja_nasce_com_o_nome_aberto() {
    for (antes, depois) in [("", "Fotos 2"), ("Fo", "tos 2"), ("Fotos 2", "")] {
        let mut t = Tela::nova(&format!("cria {}", antes.len()), &[("a.txt", ""), ("foto.txt", ""), ("zebra/", "")]);
        t.mandar("clique_em a.txt; tecla ctrl+shift+n");
        assert_eq!(t.pedidas(), ["criar Nova pasta"]);
        t.digitar(antes);
        if depois.is_empty() {
            t.mandar("tecla enter");
        }
        assert_eq!((t.escolhidos(), t.saiu()), (vec!["a.txt".to_string()], vec![]));
        t.fazer();
        if !depois.is_empty() {
            assert_eq!(t.nome_aberto(), Some(if antes.is_empty() { "Nova pasta" } else { antes }));
            t.digitar(depois);
            t.mandar("tecla enter");
        }
        assert_eq!((t.pedidas(), t.nome_aberto()), (vec!["renomear Nova pasta para Fotos 2".to_string()], None));
        t.fazer();
        t.esperar_lista(&["Fotos 2", "zebra", "a.txt", "foto.txt"]);
        assert_eq!(t.escolhidos(), ["Fotos 2"]);
    }
}
/// Até o campo aparecer, as teclas iam para a lista: F2 em um arquivo fora da vista e Delete em seguida o excluía.
#[test]
fn com_o_nome_aberto_as_teclas_nao_chegam_a_lista() {
    let muitos: Vec<String> = (10..90).map(|n| format!("arquivo {n}.txt")).collect();
    let mut t = Tela::nova("nome longe", &muitos.iter().map(|n| (n.as_str(), "")).collect::<Vec<_>>());
    t.p.ap.movimento = true;
    t.mandar("passa 900; tecla fim; passa 900; roda 500 400 60; passa 900");
    assert_eq!((t.escolhidos(), t.p.tem("arquivo 89.txt")), (vec!["arquivo 89.txt".to_string()], false));
    t.mandar("tecla f2; tecla delete; tecla ctrl+a; tecla baixo; tecla enter");
    t.mandar("passa 900");
    assert_eq!((t.pedidas(), t.saiu(), t.escolhidos().len()), (vec![], vec![], 1));
    // Com o campo à vista, Delete só mexe no texto, e Esc desiste.
    t.mandar("clique_em arquivo 85.txt; tecla f2; passa 300; tecla delete");
    assert_eq!(t.nome_aberto(), Some(".txt"));
    t.mandar("tecla esc");
    assert_eq!((t.nome_aberto(), t.pedidas().len(), t.escolhidos()), (None, 0, vec!["arquivo 85.txt".to_string()]));
    // Rolar para longe guarda o que foi escrito, como sair do campo.
    t.mandar("tecla f2; passa 300");
    t.digitar("novo");
    t.mandar("roda 500 400 60; passa 900");
    assert_eq!((t.pedidas(), t.nome_aberto()), (vec!["renomear arquivo 85.txt para novo.txt".to_string()], None));
}
/// Sair do campo com um nome que não serve o deixava aberto sem o teclado: Esc não o fechava, e nada mais podia ser arrastado.
#[test]
fn sair_com_um_nome_que_nao_serve_fecha_o_campo() {
    let mut t = Tela::nova("nome ruim", &[("a.txt", ""), ("b.txt", ""), ("destino/", "")]);
    for (nome, por_que) in [("b", "Já existe um com esse nome"), ("con", "Esse nome é reservado pelo Windows.")] {
        t.mandar("clique_em a.txt; tecla f2");
        t.digitar(nome);
        // Com Enter dá tempo de corrigir.
        t.mandar("tecla enter; passa 40");
        assert_eq!(t.nome_aberto().map(str::len), Some(nome.len() + 4));
        t.mandar("clique 600 600; passa 40");
        assert_eq!((t.nome_aberto(), t.pedidas().len()), (None, 0), "{nome}");
        assert!(t.aviso().contains(por_que), "{}", t.aviso());
    }
    let (b, d) = (t.nome("b.txt"), t.meio("destino"));
    t.aperta(b);
    t.anda(d);
    t.solta(d);
    assert_eq!(t.pedidas(), ["mover b.txt para destino"]);
}
#[test]
fn o_arquivo_que_some_fecha_o_nome() {
    let mut t = Tela::nova("nome sem dono", &[("a.txt", ""), ("b.txt", "")]);
    t.mandar("clique_em a.txt; tecla f2");
    t.digitar("no");
    fs::remove_file(t.pasta.join("a.txt")).unwrap();
    t.esperar_lista(&["b.txt"]);
    assert_eq!((t.nome_aberto(), t.aviso()), (None, "O arquivo não existe mais"));
    t.mandar("tecla baixo; tecla delete");
    assert_eq!(t.pedidas(), ["excluir b.txt"]);
}
/// Trocar de aba, sair da pasta ou abrir o menu de outro arquivo é sair do campo: o que foi escrito vale.
#[test]
fn sair_do_lugar_guarda_o_nome() {
    for gesto in ["tecla ctrl+t", "tecla alt+cima", "direito_em b.txt", "direito 600 600", "tecla ctrl+shift+n", "tecla tab"] {
        let mut t = Tela::nova("nome que sai", &[("a.txt", ""), ("b.txt", "")]);
        t.mandar("clique_em a.txt; tecla f2");
        t.digitar("novo");
        t.mandar(&format!("{gesto}; passa 40"));
        assert_eq!((t.pedidas()[0].as_str(), t.nome_aberto()), ("renomear a.txt para novo.txt", None), "{gesto}");
    }
}
/// Fechar outra aba com o botão do meio não tem nada com o nome que está sendo escrito nesta.
#[test]
fn fechar_outra_aba_nao_perde_o_nome() {
    let mut t = Tela::nova("nome e abas", &[("a.txt", ""), ("outra/b.txt", "")]);
    t.mandar("meio_em outra; passa 40; clique_em a.txt; tecla f2");
    t.digitar("novo");
    let aba = t.a().rets_abas[1].meio();
    t.mandar(&format!("meio {} {}; passa 40", aba.0, aba.1));
    assert_eq!((t.a().abas.len(), t.nome_aberto()), (1, Some("novo.txt")));
    t.mandar("tecla enter");
    assert_eq!(t.pedidas(), ["renomear a.txt para novo.txt"]);
}
/// Vários de uma vez também mudam na hora, e só os recusados voltam.
#[test]
fn renomear_varios_muda_na_hora() {
    let mut t = Tela::nova("nomes na hora", &[("a.txt", ""), ("b.txt", ""), ("c.txt", ""), ("d.txt", "")]);
    t.mandar("clique_em a.txt; mods shift; clique_em c.txt; mods; tecla f2; assenta");
    t.digitar("praia");
    t.mandar("tecla enter; passa 40");
    let novos = ["praia (1).txt", "praia (2).txt", "praia (3).txt"];
    assert_eq!((t.lista()[1..].to_vec(), t.escolhidos()), (novos.map(String::from).to_vec(), novos.map(String::from).to_vec()));
    let pasta = t.pasta.clone();
    t.responder(|_| Resultado { feitos: 2, criados: [0, 2].map(|k| pasta.join(novos[k])).to_vec(), erros: vec![("b.txt".into(), "sem permissão".into())], ..Default::default() });
    assert_eq!((t.lista(), t.escolhidos().len()), (["b.txt", "d.txt", novos[0], novos[2]].map(String::from).to_vec(), 3));
}

// Buscar ----------------------------------------------------------------------------------------------------------------------
/// O item, como o disco ou a Lixeira o contaria.
fn item(nome: &str) -> Item {
    Item::novo(nome.trim_end_matches('/').into(), nome.ends_with('/'), 10, agora(), agora(), 0)
}
/// Pesquisar na Lixeira procurava nos documentos, e Excluir ali apagava um arquivo vivo.
#[test]
fn pesquisar_na_lixeira_so_mostra_o_que_esta_nela() {
    let mut t = Tela::nova("busca na lixeira", &[("a.txt", "")]);
    t.mandar("clique_em Lixeira");
    t.chegar();
    t.chega(Novidade::Tudo(t.carga(), Ok(["carta velha.txt", "conta.pdf", "Cartão/"].map(item).into())));
    t.mandar("tecla ctrl+f; digita carta; passa 600; espera 200");
    assert_eq!((t.local(), t.lista()), ("Lixeira".to_string(), vec!["Cartão".to_string(), "carta velha.txt".into()]));
    assert!(!t.p.tem("Qualquer tipo"), "{:?}", t.p.nomes());
    // O que está escondido não entra em "Selecionar tudo".
    t.mandar("tecla enter; tecla ctrl+a");
    assert_eq!(t.a().escolhidos().iter().map(|a| a.nome.as_str()).collect::<Vec<_>>(), ["Cartão", "carta velha.txt"]);
    t.mandar("tecla ctrl+f; tecla ctrl+a; digita xyz; passa 600");
    assert_eq!(t.lista(), NADA);
    assert!(t.p.textos().iter().any(|t| t.contains("xyz") && t.starts_with("Nada")), "{:?}", t.p.textos());
    t.mandar("tecla esc; passa 40");
    assert_eq!(t.lista().len(), 3);
}
/// Tudo o que a busca mostra tem de existir onde ela diz que está.
#[track_caller]
fn conferir_enderecos(t: &Tela) {
    for i in &t.a().a().v().lista.itens {
        let p = i.onde(Path::new(""));
        assert!(p.exists() && p.file_name().unwrap() == i.nome.as_str() && p.parent() == Some(Path::new(&i.ex().de)), "{} em {p:?}, {:?}", i.nome, i.ex().de);
    }
}
fn buscando(nome: &str, texto: &str, acha: &[&str]) -> Tela {
    let mut t = Tela::nova(
        nome,
        &[("ata.txt", "1"), ("pirata.txt", "2"), ("sub/ata 2.txt", "3"), ("sub/ata velha/ata 3.txt", "4"), ("sub/ata velha/outro.txt", "5"), ("ver ata/", ""), ("zelo.txt", "")],
    );
    t.mandar(&format!("tecla ctrl+f; digita {texto}; tecla enter"));
    t.esperar("a busca acabar", |a| a.a().buscando() && a.a().v().carga > 0 && a.a().v().estado == Estado::Pronta && !a.a().v().sujo);
    assert_eq!(t.lista(), acha);
    conferir_enderecos(&t);
    t
}
const ATAS: [&str; 6] = ["ata velha", "ver ata", "ata 2.txt", "ata 3.txt", "ata.txt", "pirata.txt"];
/// O que foi excluído continuava no resultado, e dava para abrir, excluir e renomear o que já não existia.
#[test]
fn o_resultado_da_busca_acompanha_o_que_foi_excluido() {
    let mut t = buscando("busca exclui", "ata", &ATAS);
    t.mandar("clique_em ata.txt; tecla del");
    assert_eq!(t.pedidas(), ["excluir ata.txt"]);
    t.fazer();
    t.esperar_lista(&["ata velha", "ver ata", "ata 2.txt", "ata 3.txt", "pirata.txt"]);
    // Com a pasta vai o que estava dentro dela.
    t.mandar("clique_em ata velha; tecla del");
    t.fazer();
    t.esperar_lista(&["ver ata", "ata 2.txt", "pirata.txt"]);
    conferir_enderecos(&t);
    // Apagado por outro programa.
    fs::remove_file(t.pasta.join("pirata.txt")).unwrap();
    t.esperar_lista(&["ver ata", "ata 2.txt"]);
    // E em outra aba.
    t.mandar("tecla ctrl+t; passa 40");
    assert_eq!(t.a().abas.len(), 2);
    let sub = t.pasta.join("sub");
    t.am().ir(Local::Pasta(sub));
    t.mandar("assenta");
    t.chegar();
    t.mandar("clique_em ata 2.txt; tecla del");
    t.fazer();
    t.mandar("tecla ctrl+tab");
    t.esperar_lista(&["ver ata"]);
}
#[test]
fn o_resultado_da_busca_acompanha_nomes_e_mudancas() {
    let mut t = buscando("busca renomeia", "ata", &ATAS);
    t.mandar("clique_em ata velha; tecla f2; tecla ctrl+a; digita atas de maio; tecla enter");
    t.fazer();
    t.esperar_lista(&["atas de maio", "ver ata", "ata 2.txt", "ata 3.txt", "ata.txt", "pirata.txt"]);
    conferir_enderecos(&t);
    assert_eq!(t.escolhidos(), ["atas de maio"]);
    // Movido para uma pasta que também está na busca: muda de endereço, e leva junto o que tem dentro.
    let (de, para) = (t.nome("atas de maio"), t.meio("ver ata"));
    t.aperta(de);
    t.anda(para);
    t.solta(para);
    assert_eq!(t.pedidas(), ["mover atas de maio para ver ata"]);
    t.fazer();
    t.esperar("o endereço mudar", |a| a.a().v().lista.itens.iter().any(|i| i.nome == "ata 3.txt" && i.ex().de.ends_with(r"ver ata\atas de maio")));
    assert_eq!(t.lista().len(), 6);
    conferir_enderecos(&t);
    // Desfazer traz de volta o que o resultado já tinha deixado para trás.
    t.mandar("clique_em ata.txt; tecla f2; tecla ctrl+a; digita zero.txt; tecla enter");
    t.fazer();
    conferir_enderecos(&t);
    t.mandar("tecla ctrl+z");
    assert_eq!(t.pedidas(), ["desfazer"]);
    t.fazer();
    t.esperar_lista(&["atas de maio", "ver ata", "ata 2.txt", "ata 3.txt", "ata.txt", "pirata.txt"]);
    conferir_enderecos(&t);
}

// O que chega de outras linhas de execução ------------------------------------------------------------------------------------
impl Tela {
    /// Volta ao instante em que a pasta está sendo lida e nada apareceu ainda.
    fn lendo(&mut self) -> u32 {
        let v = &mut self.am().am().vista;
        v.lista.limpar();
        v.lista.vai_ler();
        (v.estado, v.sujo) = (Estado::Carregando, true);
        v.carga
    }
}
/// Em uma pasta lenta, o aviso do disco chega antes do pedaço da lista que tem o mesmo arquivo: ele aparecia duas vezes, e o que já tinha
/// sido apagado voltava.
#[test]
fn o_que_muda_durante_a_leitura_nao_se_repete() {
    let mut t = Tela::nova("leitura", &[("a.txt", ""), ("b.txt", ""), ("c.txt", "")]);
    let c = t.lendo();
    t.chega(Novidade::Mudou(c, vec![("c.txt".into(), Some(item("c.txt"))), ("b.txt".into(), None)]));
    // Quem acabou de chegar já aparece, sem esperar o fim.
    assert_eq!(t.lista(), ["c.txt"]);
    t.chega(Novidade::Itens(c, ["a.txt", "b.txt"].map(item).into()));
    t.chega(Novidade::Itens(c, vec![item("c.txt")]));
    t.chega(Novidade::Fim(c, None));
    assert_eq!(t.lista(), ["a.txt", "c.txt"]);
    // Depois da leitura, o que volta volta.
    t.chega(Novidade::Mudou(c, vec![("b.txt".into(), Some(item("b.txt")))]));
    assert_eq!(t.lista(), ["a.txt", "b.txt", "c.txt"]);
}
#[test]
fn atualizar_durante_a_leitura_espera_ela_acabar() {
    let mut t = Tela::nova("leitura e F5", &[("a.txt", ""), ("b.txt", "")]);
    let c = t.lendo();
    t.chega(Novidade::Refazer(c));
    t.mandar("espera 100");
    t.chega(Novidade::Itens(c, ["a.txt", "b.txt"].map(item).into()));
    t.chega(Novidade::Fim(c, None));
    t.mandar("espera 100");
    t.esperar_lista(&["a.txt", "b.txt"]);
    // F5 é a pessoa pedindo de novo: a leitura parada fica para trás.
    t.lendo();
    t.mandar("tecla f5");
    t.esperar_lista(&["a.txt", "b.txt"]);
}
/// Apagado enquanto a pasta era lida de novo: a leitura, mais velha que o aviso, o trazia de volta.
#[test]
fn uma_leitura_velha_nao_desfaz_o_aviso() {
    let mut t = Tela::nova("leitura velha", &[("a.txt", ""), ("b.txt", "")]);
    let c = t.carga();
    t.a().canal.mandar(Novidade::Mudou(c, vec![("a.txt".into(), None)]));
    t.am().recarregar(0);
    t.mandar("espera 150");
    assert_eq!(t.lista(), ["b.txt"]);
}
/// Um endereço de rede pode levar meio minuto para responder. A resposta é da aba e do lugar de onde o pedido saiu.
#[test]
fn o_endereco_lento_abre_na_aba_de_onde_saiu() {
    let mut t = Tela::nova("endereco lento", &[("a.txt", ""), ("outra/b.txt", ""), ("longe/c.txt", "")]);
    let longe = Local::Pasta(t.pasta.join("longe"));
    let de = (t.a().a().n, t.carga());
    let chega = |t: &mut Tela, destino| t.chega(Novidade::Destino { nova_aba: false, destino, de });
    t.mandar("meio_em outra; passa 40; tecla ctrl+tab");
    t.chegar();
    assert_eq!((t.a().aba, t.local()), (1, "outra".to_string()));
    t.mandar("clique_em b.txt; tecla f2");
    chega(&mut t, Destino::Ir(longe.clone(), Some("c.txt".into())));
    assert_eq!((t.local(), t.nome_aberto()), ("outra".to_string(), Some("b.txt")));
    t.mandar("tecla esc; tecla ctrl+tab");
    t.chegar();
    assert_eq!((t.local(), t.escolhidos()), ("longe".to_string(), vec!["c.txt".to_string()]));
    // A pessoa já foi para outro lugar: o que ela pediu antes não a leva embora, nem reclama.
    t.mandar("tecla alt+esq");
    t.chegar();
    chega(&mut t, Destino::Ir(longe.clone(), None));
    chega(&mut t, Destino::Falha("não existe".into()));
    assert_eq!((t.local(), t.aviso()), ("endereco lento".to_string(), ""));
    // A aba de onde saiu já fechou.
    let de = (999, 1);
    t.chega(Novidade::Destino { nova_aba: false, destino: Destino::Ir(longe, None), de });
    assert_eq!(t.local(), "endereco lento");
}

// Preferências ----------------------------------------------------------------------------------------------------------------
/// O que outra janela, ou a versão de antes, guardou. Cada teste tem as suas.
fn guardado(nome: &str) -> Preferencias {
    winshell::tela::preferencias_de_teste();
    Preferencias::abrir(&format!("{nome} {:?}", std::thread::current().id())).unwrap()
}
/// As escolhas moravam em uma chave com o nome traduzido: trocar o idioma do PC escondia todas.
#[test]
fn as_escolhas_de_antes_vem_junto() {
    let pasta = casa_de_mentira().join("Provas").join("escolhas");
    let fixada = pasta.join("fixada");
    let velhas = guardado("Files");
    velhas.gravar_numero("Extensoes", 0);
    velhas.gravar_texto("Fixadas", &fixada.to_string_lossy());
    drop(velhas);
    let por_pasta = Preferencias::abrir(&format!("Files {:?}\\Pastas", std::thread::current().id())).unwrap();
    por_pasta.gravar_texto(&pasta.to_string_lossy().to_lowercase(), "grade;80;t-;nada");
    let mut t = Tela::nova("escolhas", &[("a.txt", ""), ("fixada/", "")]);
    assert_eq!((t.a().gosto.extensoes, t.a().fixadas.clone()), (false, vec![fixada.clone()]));
    assert_eq!(t.a().a().jeito, Jeito::ler("grade;80;t-;nada"));
    // Só da primeira vez: o que for escolhido daqui em diante não é desfeito por elas.
    t.am().desafixar(&fixada);
    drop(t);
    let t = Tela::nova("escolhas", &[("a.txt", "")]);
    assert_eq!(t.a().fixadas, Vec::<PathBuf>::new());
}
/// Duas janelas: cada uma gravava a lista inteira que tinha na memória, e apagava o que a outra fixou.
#[test]
fn outra_janela_nao_perde_o_que_fixou() {
    let mut t = Tela::nova("duas janelas", &[("um/", ""), ("dois/", ""), ("tres/", "")]);
    let p = |n: &str| casa_de_mentira().join("Provas").join("duas janelas").join(n);
    t.esperar("as fixadas do Windows", |a| a.prefs.as_ref().unwrap().texto("Fixadas").is_some());
    let fixadas = || guardado("Arquivos").texto("Fixadas").unwrap().lines().map(|l| ultimo(Path::new(l))).collect::<Vec<_>>();
    t.am().fixar(&p("um"), None);
    let outra = guardado("Arquivos");
    outra.gravar_texto("Fixadas", &[p("um"), p("dois")].map(|p| p.to_string_lossy().into_owned()).join("\n"));
    t.am().fixar(&p("tres"), Some(0));
    assert_eq!(fixadas(), ["tres", "um", "dois"]);
    t.am().desafixar(&p("um"));
    assert_eq!(fixadas(), ["tres", "dois"]);
    // Trocar a ordem também conta com a lista da tela.
    t.am().fixar(&p("tres"), Some(2));
    assert_eq!(fixadas(), ["dois", "tres"]);
    t.am().fixar(&p("tres"), Some(0));
    t.am().fixar(&p("tres"), Some(0));
    assert_eq!(fixadas(), ["tres", "dois"]);
    // O mesmo com os gostos: cada janela grava só o que mudou nela.
    outra.gravar_numero("Extensoes", 0);
    t.mandar("tecla alt+p");
    assert_eq!((outra.numero("Painel"), outra.numero("Extensoes")), (Some(0), Some(0)));
}
/// O jeito de ver é da pasta, venha ela com ou sem barra no fim, e o de antes continua valendo.
#[test]
fn o_jeito_da_pasta_vale_com_barra_no_fim() {
    let mut t = Tela::nova("barra no fim", &[("a.txt", ""), ("sub/b.txt", "")]);
    let sub = t.pasta.join("sub");
    t.mandar("duplo_em sub");
    t.chegar();
    t.am().mudar_jeito(|j| j.visao = Visao::Grade);
    t.mandar("tecla alt+esq");
    t.chegar();
    let com_barra = format!("{}\\", sub.display());
    t.mandar("tecla ctrl+l");
    t.digitar(&com_barra);
    t.mandar("tecla enter");
    t.esperar("abrir sub", |a| a.a().local == Local::Pasta(sub.clone()));
    t.chegar();
    assert_eq!((t.a().a().jeito.visao, t.lista()), (Visao::Grade, vec!["b.txt".to_string()]));
}
/// Ordenar o resultado da busca é ordenar a pasta: o escolhido fica guardado para ela, e ela voltava na ordem de antes.
#[test]
fn ordenar_durante_a_busca_vale_na_pasta() {
    let mut t = Tela::nova("ordem e busca", &[("a.txt", "maior"), ("b.txt", "1"), ("c.txt", "123")]);
    t.mandar("tecla ctrl+f; digita txt; tecla enter");
    t.esperar("a busca acabar", |a| a.a().buscando() && a.a().v().estado == Estado::Pronta && a.a().v().lista.len() == 3);
    t.am().mudar_jeito(|j| j.ordem = Some((Ordem::Tamanho, true)));
    t.mandar("passa 40");
    assert_eq!(t.lista(), ["a.txt", "c.txt", "b.txt"]);
    // Sem texto, a pasta volta a aparecer, ainda com o campo aberto.
    t.mandar("tecla ctrl+f; tecla ctrl+a; tecla apaga; passa 600");
    assert_eq!((t.a().a().buscando(), t.lista()), (false, ["a.txt", "c.txt", "b.txt"].map(String::from).to_vec()));
}
/// À meia-noite "Hoje" vira "Ontem" em todas as abas, e não só na que está à vista.
#[test]
fn a_meia_noite_vale_em_todas_as_abas() {
    let mut t = Tela::nova("meia noite", &[("a.txt", ""), ("outra/b.txt", "")]);
    t.mandar("meio_em outra; passa 40; tecla ctrl+tab");
    t.chegar();
    t.mandar("tecla ctrl+tab; passa 40");
    let antes: Vec<u32> = t.a().abas.iter().map(|a| a.vista.arrumacoes).collect();
    t.am().relogio.hoje -= 2 * DIA;
    t.mandar("passa 40; tecla ctrl+tab; passa 40");
    let depois: Vec<u32> = t.a().abas.iter().map(|a| a.vista.arrumacoes).collect();
    assert_eq!(depois, antes.iter().map(|n| n + 1).collect::<Vec<_>>());
}
/// Clicar duas vezes em um trecho do caminho ia para a pasta e, no segundo clique, abria o campo de escrever o endereço.
#[test]
fn dois_cliques_no_caminho_so_navegam() {
    let mut t = Tela::nova("dois no caminho", &[("a.txt", ""), ("sub/fundo/", "")]);
    t.mandar("duplo_em sub");
    t.chegar();
    let p = t.meio("dois no caminho");
    t.aperta(p);
    t.solta(p);
    t.aperta_de_novo(p);
    t.solta(p);
    t.chegar();
    assert_eq!((t.local(), t.a().endereco.is_some()), ("dois no caminho".to_string(), false));
    // Com um clique só, no mesmo lugar, o campo abre.
    t.mandar("clique_em Editar o caminho");
    assert!(t.a().endereco.is_some());
    // Na casa o caminho é outro, e o segundo clique cairia em um trecho dele.
    t.mandar("assenta; tecla esc; assenta");
    let casa = t.a().abas[0].local.trilha()[0].clone();
    let p = t.p.peca("Provas").unwrap().0;
    let p = (p.x - 25.0, p.meio().1);
    for _ in 0..2 {
        t.aperta(p);
        t.solta(p);
        t.aperta_de_novo(p);
        t.solta(p);
        t.chegar();
        t.mandar("passa 400");
        assert_eq!((t.a().a().local.clone(), t.p.tem("Menu"), t.a().endereco.is_some()), (casa.1.clone(), false, false));
        t.mandar("tecla alt+esq");
        t.chegar();
        t.mandar("assenta");
    }
    // O teclado não tem segundo clique.
    while t.p.foco() != Some("Provas") {
        t.mandar("tecla tab");
    }
    t.mandar("tecla enter");
    t.chegar();
    assert_eq!(t.local(), "Provas");
}

// Larguras, menus e avisos ----------------------------------------------------------------------------------------------------
/// Alargada até o fim, a prévia tomava o lugar mínimo dos arquivos e sumia, sem jeito de voltar pelo mouse.
#[test]
fn a_previa_alargada_continua_a_vista() {
    let mut t = Tela::nova("previa larga", &[("a.txt", "texto")]);
    t.mandar("clique_em a.txt");
    let (x, y) = t.meio("Largura da prévia");
    for k in [-4.0, 0.0, 3.5] {
        t.mandar(&format!("rato {} {y}; passa 50", x + k));
        assert_eq!(t.p.cursor(), Cursor::Lados, "a beirada inteira serve, {k}");
    }
    let arrasta = |t: &mut Tela, x: f32, para: f32| t.mandar(&format!("arrasta {x} {y} {para} {y}; assenta"));
    arrasta(&mut t, x, 20.0);
    let larga = t.a().gosto.painel_l;
    assert!(t.a().painel_a_vista && larga > 400.0, "{larga}");
    // Em uma janela menor ela encolhe antes de sair, e volta ao tamanho escolhido quando couber.
    let painel = |t: &Tela| 1152.0 - t.meio("Largura da prévia").0;
    let antes = painel(&t);
    t.mandar("tamanho 1000 700; assenta");
    assert!(t.a().painel_a_vista);
    t.mandar("tamanho 600 700; assenta");
    assert!(!t.a().painel_a_vista);
    t.mandar("tamanho 1152 752; assenta");
    assert_eq!((painel(&t), t.a().gosto.painel_l), (antes, larga));
    let (x, _) = t.meio("Largura da prévia");
    arrasta(&mut t, x, 1140.0);
    assert!(t.a().painel_a_vista && t.a().gosto.painel_l == 220.0);
}
/// A coluna alargada ao máximo deixava o nome com menos que o mínimo, e a própria coluna saía da tela.
#[test]
fn a_coluna_alargada_continua_a_vista() {
    let mut t = Tela::nova("coluna larga", &[("a.txt", "texto")]);
    t.mandar("tecla alt+p; assenta");
    let titulos = |t: &Tela| t.p.nomes().iter().filter(|n| n.starts_with("Ordenar por")).count();
    let antes = titulos(&t);
    assert!(antes > 2);
    let (x, y) = t.meio("Mudar a largura");
    for para in [x - 30.0, x + 50.0, 10.0, 10.0] {
        let x = t.meio("Mudar a largura").0;
        t.mandar(&format!("arrasta {x} {y} {para} {y}; assenta"));
        assert_eq!(titulos(&t), antes, "até {para}");
    }
}
/// Um download abandonado redesenhava a janela para sempre.
#[test]
fn so_o_download_vivo_se_mexe() {
    let mut t = Tela::nova("download", &[("velho.zip.crdownload", "x"), ("a.txt", "")]);
    let p = t.pasta.join("velho.zip.crdownload");
    t.p.ap.movimento = true;
    t.mandar("passa 3000");
    assert!(t.p.animando());
    let ontem = std::time::SystemTime::now() - std::time::Duration::from_secs(86400);
    fs::File::options().write(true).open(&p).unwrap().set_modified(ontem).unwrap();
    t.esperar("a data chegar", |a| a.a().vista.lista.itens.iter().any(|i| i.baixando() && i.modif < agora() - DIA / 2));
    t.mandar("passa 3000");
    assert!(!t.p.animando());
}
/// ".gitignore" é todo terminação para um lado e não tem nenhuma para o outro: o menu perguntava os programas sem parar.
#[test]
fn o_menu_de_um_arquivo_que_comeca_com_ponto() {
    let mut t = Tela::nova("com ponto", &[(".gitignore", "alvo"), ("sem nada", "")]);
    t.mandar("direito_em .gitignore");
    t.esperar("os programas chegarem", |a| a.programas.contains_key("gitignore"));
    t.mandar("rato_em Abrir com; passa 600");
    assert!(t.p.tem("Leitor"), "{:?}", t.p.nomes());
    t.mandar("tecla esc; tecla esc; direito_em sem nada");
    t.esperar("os programas de quem não tem terminação chegarem", |a| a.programas.contains_key(""));
    t.mandar("assenta");
    assert!(t.p.tem("Abrir com"), "{:?}", t.p.nomes());
}
/// "1 item copiado" aparecia por cima do aviso de que não deu para copiar.
#[test]
fn so_diz_que_copiou_quando_copiou() {
    let mut t = Tela::nova("copiado", &[("a.txt", ""), ("b.txt", "")]);
    t.mandar("clique_em a.txt; tecla ctrl+a; passa 1000; clique_em Copiar; passa 40");
    assert_eq!(t.aviso(), "2 itens copiados");
    transferencia::RECUSA.set(true);
    t.mandar("passa 4000; clique_em Copiar; passa 40");
    transferencia::RECUSA.set(false);
    assert!(t.aviso().starts_with("Não consegui copiar"), "{}", t.aviso());
}
/// Agrupar por tipo em um álbum não fazia nada, e o menu o mostrava marcado.
#[test]
fn so_oferece_os_grupos_que_valem() {
    let mut t = Tela::nova("grupos", &[("a.txt", "")]);
    let oferece = |t: &mut Tela, lugar: &str| {
        t.mandar(&format!("clique_em {lugar}"));
        t.chegar();
        t.mandar("direito 700 700; passa 40");
        let tem = t.p.tem("Agrupar");
        if tem {
            t.mandar("rato_em Agrupar; passa 600");
        }
        let v = ["Sem grupos", "Grupos por data", "Grupos por tipo", "Grupos por tamanho"].map(|n| t.p.tem(n));
        t.mandar("tecla esc; tecla esc; tecla esc");
        (tem, v)
    };
    assert_eq!(oferece(&mut t, "Documentos"), (true, [true; 4]));
    assert_eq!(oferece(&mut t, "Imagens"), (true, [true, true, false, false]));
    assert_eq!(oferece(&mut t, "Músicas"), (false, [false; 4]));
    assert_eq!(oferece(&mut t, "Vídeos"), (false, [false; 4]));
}
/// "Mostrar na pasta" de outro programa do winshell chega assim, e o arquivo tem de ficar escolhido.
#[test]
fn mostrar_na_pasta_escolhe_o_arquivo() {
    let pedido = |p: &Path| format!("/select,\"{}\"", p.join("b.txt").display());
    let t = Tela::abrir("mostrar", &[("a.txt", ""), ("b.txt", ""), ("c.txt", "")], pedido);
    assert_eq!((t.local(), t.escolhidos()), ("mostrar".to_string(), vec!["b.txt".to_string()]));
}
/// Um atalho de pasta abre a pasta aqui mesmo; o de um arquivo vai para o programa dele.
#[test]
fn atalhos_abrem_o_que_apontam() {
    let mut t = Tela::nova("atalhos", &[("a.txt", ""), ("sub/b.txt", "")]);
    for n in ["sub", "a.txt"] {
        crate::nativo::atalho(&operacoes::Alvo::de(&t.pasta.join(n)), &t.pasta).unwrap();
    }
    t.esperar("os atalhos aparecerem", |a| a.a().vista.lista.itens.iter().filter(|i| i.atalho()).count() == 2);
    let (da_pasta, do_arquivo) = {
        let v: Vec<String> = t.lista().into_iter().filter(|n| n.ends_with(".lnk")).collect();
        (v.iter().find(|n| n.contains("sub")).unwrap().clone(), v.iter().find(|n| n.contains("a.")).unwrap().clone())
    };
    let visivel = |n: &str| n.trim_end_matches(".lnk").to_string();
    t.mandar(&format!("clique_em {}; tecla enter", visivel(&do_arquivo)));
    t.esperar("abrir o arquivo", |_| SAIU.with_borrow(|v| !v.is_empty()));
    assert_eq!((t.saiu(), t.a().abas.len()), (vec![format!("abrir {do_arquivo}")], 1));
    t.mandar(&format!("clique_em {}; tecla enter", visivel(&da_pasta)));
    t.esperar("abrir a pasta", |a| a.abas.len() == 2);
    t.chegar();
    assert_eq!((t.local(), t.lista(), t.saiu()), ("sub".to_string(), vec!["b.txt".to_string()], vec![]));
}

// Andar ------------------------------------------------------------------------------------------------------------------------
#[test]
fn voltar_e_avancar_devolvem_o_lugar() {
    let pastas: Vec<String> = (10..70).map(|n| format!("pasta {n}/")).chain(["pasta 45/dentro/fundo.txt".into()]).collect();
    let mut t = Tela::nova("andar", &pastas.iter().map(|n| (n.as_str(), "")).collect::<Vec<_>>());
    let y = |t: &Tela| t.a().a().vista.y;
    t.mandar("texto pasta 45; assenta");
    let antes = y(&t);
    assert!(antes > 500.0 && t.escolhidos() == ["pasta 45"]);
    t.mandar("tecla enter");
    t.chegar();
    t.mandar("duplo_em dentro");
    t.chegar();
    assert_eq!((t.local(), t.lista()), ("dentro".into(), vec!["fundo.txt".to_string()]));
    // Por onde se volta: a tecla, o botão da janela e o do lado do mouse dão no mesmo.
    t.mandar("tecla apaga");
    t.chegar();
    assert_eq!((t.local(), t.escolhidos()), ("pasta 45".into(), vec!["dentro".to_string()]));
    t.mandar("clique_em Voltar");
    t.chegar();
    t.mandar("assenta");
    assert_eq!((t.local(), t.escolhidos(), y(&t)), ("andar".into(), vec!["pasta 45".to_string()], antes));
    t.mandar("clique_em Avançar");
    t.chegar();
    t.mandar("tecla alt+dir");
    t.chegar();
    assert_eq!(t.local(), "dentro");
    assert!(!t.p.tem("Avançar"), "não há mais para onde ir");
    // Subir mostra de onde se veio, e ir para um lugar novo esquece o que havia adiante.
    t.mandar("tecla alt+cima");
    t.chegar();
    assert_eq!((t.local(), t.escolhidos()), ("pasta 45".into(), vec!["dentro".to_string()]));
    t.mandar("clique_em andar");
    t.chegar();
    assert_eq!((t.local(), t.p.tem("Avançar")), ("andar".into(), false));
    t.mandar("tecla alt+esq; tecla alt+esq; tecla alt+esq; tecla alt+esq; tecla alt+esq; tecla alt+esq; tecla alt+esq");
    t.chegar();
    assert_eq!((t.local(), t.p.tem("Voltar")), ("andar".into(), false));
}
#[test]
fn o_endereco_digitado_leva_ao_lugar() {
    let mut t = Tela::nova("digitado", &[("sub/a.txt", ""), ("sub/b.txt", "")]);
    let (sub, a) = (t.pasta.join("sub").display().to_string(), t.pasta.join("sub").join("b.txt").display().to_string());
    let (x, y) = t.vazio("Editar o caminho");
    t.mandar(&format!("clique {x} {y}; assenta; texto \"{sub}\"; tecla enter"));
    t.esperar("ir ao endereço", |a| a.a().local.nome() == "sub");
    t.chegar();
    assert!(!t.p.tem("Digite um caminho, como C:\\ ou %APPDATA%"));
    // Esc desiste, e em uma pasta que não existe a tela diz isso, com a volta à mão.
    t.mandar("tecla ctrl+l; assenta; texto isto some; tecla esc; assenta");
    assert_eq!((t.local(), t.p.tem("Editar o caminho")), ("sub".into(), true));
    t.mandar("tecla ctrl+l; assenta; texto nao existe aqui; tecla enter");
    t.esperar("dizer que não existe", |a| !matches!(a.a().vista.estado, Estado::Carregando | Estado::Pronta));
    assert!(t.p.tem("Ir para a sua pasta") && t.p.defeitos().is_empty());
    t.mandar("clique_em Voltar");
    t.chegar();
    assert_eq!((t.local(), t.lista().len()), ("sub".into(), 2));
    // O endereço de um arquivo abre o arquivo.
    t.mandar(&format!("tecla ctrl+l; assenta; texto {a}; tecla enter"));
    t.esperar("abrir", |_| SAIU.with_borrow(|v| !v.is_empty()));
    assert_eq!((t.saiu(), t.local()), (vec!["abrir b.txt".to_string()], "sub".into()));
}
#[test]
fn abas() {
    let mut t = Tela::nova("abas", &[("um/1.txt", ""), ("dois/2.txt", ""), ("tres/3.txt", ""), ("solto.txt", "")]);
    let nomes = |t: &Tela| t.a().abas.iter().map(|a| a.local.nome()).collect::<Vec<_>>();
    let atual = |t: &Tela| (t.a().aba, t.a().a().local.nome());
    // O botão do meio abre atrás, e Ctrl+Enter também.
    t.mandar("meio_em um; clique_em dois; tecla ctrl+enter; passa 400");
    assert_eq!((nomes(&t), atual(&t)), (["abas", "um", "dois"].map(String::from).to_vec(), (0, "abas".into())));
    assert_eq!(t.escolhidos(), ["dois"]);
    t.mandar("tecla ctrl+tab");
    t.chegar();
    assert_eq!((atual(&t), t.lista()), ((1, "um".into()), vec!["1.txt".to_string()]));
    // Fechar uma aba antes ou depois não muda o que está à vista.
    t.mandar("tecla ctrl+shift+tab; tecla ctrl+shift+tab; passa 40");
    assert_eq!(atual(&t), (2, "dois".into()));
    let meio = |t: &Tela, i: usize| t.a().rets_abas[i].meio();
    let (x, y) = meio(&t, 1);
    t.mandar(&format!("meio {x} {y}; assenta"));
    assert_eq!((nomes(&t), atual(&t)), (["abas", "dois"].map(String::from).to_vec(), (1, "dois".into())));
    t.mandar("tecla ctrl+shift+t");
    t.chegar();
    assert_eq!((nomes(&t), atual(&t)), (["abas", "dois", "um"].map(String::from).to_vec(), (2, "um".into())));
    // Arrastar troca de lugar, e a aba segue sendo a que está à vista.
    let (de, para) = (meio(&t, 2), meio(&t, 0));
    t.mandar(&format!("arrasta {} {} {} {}; assenta", de.0, de.1, para.0, para.1));
    assert_eq!((nomes(&t), atual(&t)), (["um", "abas", "dois"].map(String::from).to_vec(), (0, "um".into())));
    let (x, y) = meio(&t, 2);
    t.mandar(&format!("direito {x} {y}; assenta; clique_em Fechar as outras; assenta"));
    assert_eq!((nomes(&t), atual(&t)), (vec!["dois".to_string()], (0, "dois".into())));
    assert_eq!(t.lista(), ["2.txt"]);
    // A última não se fecha: aí quem fecha é a janela.
    t.mandar("tecla ctrl+w");
    assert_eq!(nomes(&t), ["dois"]);
}
/// Cada aba guarda a escolha, a busca e o jeito dela.
#[test]
fn uma_aba_nao_mexe_na_outra() {
    let mut t = Tela::nova("duas abas", &[("a.txt", ""), ("b.txt", ""), ("sub/c.txt", "")]);
    t.mandar("clique_em b.txt; meio_em sub; tecla ctrl+tab");
    t.chegar();
    t.mandar("clique_em c.txt; tecla ctrl+3; passa 40");
    assert_eq!((t.escolhidos(), t.a().a().forma()), (vec!["c.txt".to_string()], Forma::Grade));
    t.mandar("tecla ctrl+f; assenta; texto c; passa 500; tecla ctrl+tab; passa 40");
    assert_eq!((t.escolhidos(), t.a().a().forma(), t.a().a().busca.is_some()), (vec!["b.txt".to_string()], Forma::Detalhes, false));
    t.mandar("tecla ctrl+tab; passa 40");
    assert!(t.a().a().busca.is_some());
    assert_eq!((t.pedidas(), t.saiu()), (vec![], vec![]));
}

// Teclado ------------------------------------------------------------------------------------------------------------------------
#[test]
fn o_teclado_escolhe_do_jeito_do_windows() {
    let v: Vec<String> = ["ana", "bia", "caio", "davi", "eva", "gil", "ines"].iter().map(|n| format!("{n}.txt")).collect();
    let mut t = Tela::nova("teclado", &v.iter().map(|n| (n.as_str(), "")).collect::<Vec<_>>());
    let mut ve = |teclas: &str, quais: &str| {
        t.mandar(&teclas.split(' ').map(|k| format!("tecla {k}; ")).collect::<String>());
        let e: Vec<String> = t.escolhidos().iter().map(|n| n.replace(".txt", "")).collect();
        assert_eq!(e.join(" "), quais, "depois de {teclas}");
    };
    ve("baixo", "ana");
    ve("baixo", "bia");
    ve("shift+baixo shift+baixo", "bia caio davi");
    ve("shift+cima", "bia caio");
    ve("shift+cima shift+cima", "ana bia");
    ve("fim", "ines");
    ve("baixo", "ines");
    ve("shift+inicio", "ana bia caio davi eva gil ines");
    ve("inicio", "ana");
    // Ctrl anda sem escolher, e Ctrl+Espaço soma quem está ali.
    ve("ctrl+baixo ctrl+baixo", "ana");
    ve("ctrl+espaco", "ana caio");
    ve("ctrl+espaco", "ana");
    ve("ctrl+a", "ana bia caio davi eva gil ines");
    ve("esc", "");
    t.mandar("passa 2000; texto e");
    assert_eq!(t.escolhidos(), ["eva.txt"]);
    t.mandar("passa 2000; texto in");
    assert_eq!(t.escolhidos(), ["ines.txt"]);
    // Sem nada com esse nome, fica onde estava.
    t.mandar("passa 2000; texto zz");
    assert_eq!(t.escolhidos(), ["ines.txt"]);
    t.mandar("tecla enter");
    assert_eq!(t.saiu(), ["abrir ines.txt"]);
}
/// Só com o teclado: entrar, criar, renomear, copiar, colar e excluir.
#[test]
fn um_passeio_sem_mouse() {
    let mut t = Tela::nova("sem mouse", &[("a.txt", "a"), ("sub/", "")]);
    t.mandar("tecla baixo; tecla baixo; tecla ctrl+c; tecla cima; tecla enter");
    t.chegar();
    t.mandar("tecla ctrl+v");
    assert_eq!(t.pedidas(), ["copiar a.txt para sub"]);
    t.fazer();
    t.esperar("o que foi copiado ficar escolhido", |a| a.a().v().lista.resumo().0 == 1);
    t.mandar("tecla f2; assenta; texto b; tecla enter");
    assert_eq!(t.pedidas(), ["renomear a.txt para b.txt"]);
    t.fazer();
    t.esperar_lista(&["b.txt"]);
    assert_eq!(t.escolhidos(), ["b.txt"]);
    t.mandar("tecla del");
    assert_eq!(t.pedidas(), ["excluir b.txt"]);
    t.fazer();
    t.esperar_lista(&[]);
    t.mandar("tecla apaga");
    t.chegar();
    assert_eq!((t.lista(), fs::read_to_string(t.pasta.join("a.txt")).unwrap()), (vec!["sub".to_string(), "a.txt".into()], "a".into()));
}
/// O Tab passa por tudo que dá para usar, e a lista inteira é uma parada só.
#[test]
fn o_tab_da_a_volta() {
    let v: Vec<String> = (10..30).map(|n| format!("{n}.txt")).collect();
    let mut t = Tela::nova("tab", &v.iter().map(|n| (n.as_str(), "")).collect::<Vec<_>>());
    let mut volta = |tecla: &str| {
        let mut vistos: Vec<String> = vec![];
        for _ in 0..80 {
            t.mandar(&format!("tecla {tecla}; passa 20"));
            let f = t.p.foco().unwrap_or_default().to_string();
            if vistos.len() > 3 && vistos[0] == f {
                break;
            }
            vistos.push(f);
        }
        vistos
    };
    let (ida, vem) = (volta("tab"), volta("shift+tab"));
    for v in [&ida, &vem] {
        assert!(v.len() < 80, "não deu a volta: {v:?}");
        assert_eq!(v.iter().filter(|n| n.ends_with(".txt")).count(), 1, "{v:?}");
        for n in ["Buscar (Ctrl+F)", "Visão: Automático", "Documentos", "Ordenar por Nome"] {
            assert!(v.iter().any(|x| x == n), "{n} ficou de fora: {v:?}");
        }
    }
}

// Buscar, ordenar, agrupar e ver -------------------------------------------------------------------------------------------------
#[test]
fn buscar_acha_nas_pastas_de_dentro() {
    let arquivos = [("barco.txt", ""), ("sub/o barco.bmp", "foto 9 9"), ("sub/fundo/Barcos.txt", ""), ("outro.txt", "nada"), ("z.txt", "")];
    let mut t = Tela::nova("buscar", &arquivos);
    let ordenada = |t: &Tela| {
        let mut v = t.lista();
        v.sort();
        v.join(", ")
    };
    t.mandar("clique_em z.txt; tecla ctrl+f; assenta; texto BARCO; passa 500");
    t.esperar("achar os três", |a| a.a().v().estado == Estado::Pronta && a.a().v().lista.len() == 3);
    assert_eq!(ordenada(&t), "Barcos.txt, barco.txt, o barco.bmp");
    assert!(t.p.textos().contains(&"3 resultados"), "{:?}", t.p.textos());
    // Um filtro vale na hora, e se junta ao nome.
    t.mandar("clique_em Qualquer tipo; passa 400; clique_em Imagens; passa 400");
    t.esperar("filtrar", |a| a.a().v().estado == Estado::Pronta && a.a().v().lista.len() == 1);
    assert_eq!(t.lista(), ["o barco.bmp"]);
    // Do resultado dá para ir à pasta dele, com ele escolhido, e Voltar fecha a busca.
    t.mandar("direito_em o barco.bmp; passa 400; clique_em Abrir a pasta dele");
    t.chegar();
    assert_eq!((t.local(), t.escolhidos()), ("sub".into(), vec!["o barco.bmp".to_string()]));
    t.mandar("tecla alt+esq");
    t.chegar();
    t.mandar("tecla esc; tecla esc; passa 40");
    assert_eq!((t.local(), t.a().a().busca.is_some(), t.lista().len()), ("buscar".into(), false, 4));
}
#[test]
fn a_busca_sem_resultado_diz_isso_e_fecha_com_esc() {
    let mut t = Tela::nova("busca vazia", &[("a.txt", ""), ("b.txt", "")]);
    t.mandar("clique_em b.txt; clique_em Buscar (Ctrl+F); assenta; texto naotem; passa 500");
    t.esperar("acabar", |a| a.a().buscando() && a.a().v().estado == Estado::Pronta);
    assert_eq!((t.lista(), t.p.defeitos()), (vec![], vec![]));
    // Sem texto, o que se vê é a pasta.
    t.mandar("tecla ctrl+a; tecla apaga; passa 500");
    assert_eq!(t.lista(), ["a.txt", "b.txt"]);
    t.mandar("tecla esc; passa 40");
    assert_eq!((t.a().a().busca.is_some(), t.escolhidos()), (false, vec!["b.txt".to_string()]));
}
#[test]
fn ordenar_pelos_titulos() {
    let mut t = Tela::nova("ordenar", &[("item 10.txt", "333"), ("item 9.txt", "1"), ("Ítem 2.txt", "22"), ("pasta/", "")]);
    assert_eq!(t.lista(), ["pasta", "Ítem 2.txt", "item 9.txt", "item 10.txt"]);
    t.mandar("clique_em item 9.txt; clique_em Ordenar por Tamanho; passa 40");
    assert_eq!(t.lista(), ["pasta", "item 10.txt", "Ítem 2.txt", "item 9.txt"]);
    t.mandar("clique_em Ordenar por Tamanho; passa 40");
    assert_eq!(t.lista(), ["pasta", "item 9.txt", "Ítem 2.txt", "item 10.txt"]);
    t.mandar("clique_em Ordenar por Nome; clique_em Ordenar por Nome; passa 40");
    assert_eq!(t.lista(), ["pasta", "item 10.txt", "item 9.txt", "Ítem 2.txt"]);
    // Quem estava escolhido continua, e o jeito da pasta é o mesmo na volta.
    assert_eq!(t.escolhidos(), ["item 9.txt"]);
    t.mandar("duplo_em pasta");
    t.chegar();
    assert_eq!(t.a().a().ordem(), (Ordem::Nome, false));
    t.mandar("tecla apaga");
    t.chegar();
    assert_eq!(t.lista(), ["pasta", "item 10.txt", "item 9.txt", "Ítem 2.txt"]);
}
#[test]
fn agrupar_pelo_menu() {
    let mut t = Tela::nova("agrupar", &[("a.txt", "1"), ("b.zip", ""), ("c.txt", ""), ("pasta/", "")]);
    let titulos = |t: &Tela| t.a().a().v().lista.grupos.iter().map(|g| (g.titulo.clone(), g.n)).filter(|g| !g.0.is_empty()).collect::<Vec<_>>();
    t.mandar("direito 500 650; passa 400; rato_em Agrupar; passa 600; clique_em Grupos por tipo; passa 40");
    let v = titulos(&t);
    assert_eq!(v.iter().map(|g| g.1).sum::<usize>(), 4, "{v:?}");
    assert!(v.len() == 3 && v.iter().any(|g| g.1 == 2), "{v:?}");
    // Um clique no título escolhe o grupo inteiro.
    let dois = v.iter().find(|g| g.1 == 2).unwrap().0.clone();
    t.mandar(&format!("clique_em {dois}"));
    assert_eq!(t.escolhidos(), ["a.txt", "c.txt"]);
    t.mandar("direito 500 650; passa 400; rato_em Agrupar; passa 600; clique_em Sem grupos; passa 40");
    assert_eq!((titulos(&t), t.lista()), (vec![], ["pasta", "a.txt", "b.zip", "c.txt"].map(String::from).to_vec()));
}
#[test]
fn os_jeitos_de_ver() {
    let mut t = Tela::nova("ver", &[("a.txt", ""), ("b.bmp", "foto 40 30"), ("escondido.txt", ""), ("pasta/", "")]);
    let forma = |t: &Tela| t.a().a().forma();
    let escondido = windows::core::HSTRING::from(t.pasta.join("escondido.txt").as_path());
    unsafe { windows::Win32::Storage::FileSystem::SetFileAttributesW(&escondido, windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN) }.unwrap();
    t.esperar("sumir o escondido", |a| a.a().vista.lista.len() == 3);
    // As três visões, pelo teclado e pela janelinha.
    for (tecla, nome, f) in [("2", "Lista", Forma::Detalhes), ("3", "Grade", Forma::Grade), ("1", "Automático", Forma::Detalhes)] {
        t.mandar(&format!("tecla ctrl+{tecla}; passa 40"));
        assert_eq!((forma(&t), t.p.tem(&format!("Visão: {nome}"))), (f, true));
    }
    t.mandar("clique_em Visão: Automático; passa 400; clique_em Grade; passa 400");
    assert_eq!(forma(&t), Forma::Grade);
    // O tamanho muda sem sair da janelinha, e a célula acompanha.
    let altura = |t: &Tela| t.p.peca("a.txt").unwrap().0.a;
    let antes = altura(&t);
    t.mandar("tecla esc; passa 400; tecla ctrl+mais; tecla ctrl+mais; passa 400");
    assert!(altura(&t) > antes, "{antes} {}", altura(&t));
    t.mandar("tecla ctrl+0; passa 400");
    assert_eq!(altura(&t), antes);
    // Os escondidos e as extensões.
    t.mandar("tecla ctrl+h; passa 40");
    assert_eq!((t.lista().len(), t.aviso()), (4, "Mostrando arquivos ocultos"));
    t.mandar("tecla ctrl+h; tecla ctrl+shift+h; passa 40");
    assert_eq!((t.lista().len(), t.p.tem("a.txt"), t.p.tem("a")), (3, false, true));
    t.mandar("tecla ctrl+shift+h; passa 40");
    assert!(t.p.tem("a.txt"));
}
/// O jeito automático depende do que há na pasta, e todo lugar abre inteiro em qualquer tamanho de janela e em qualquer jeito.
#[test]
fn todo_lugar_abre_em_toda_janela() {
    let lugares = [
        ("Documentos", Forma::Detalhes, "carta.txt"),
        ("Downloads", Forma::Datas, "nota.pdf"),
        ("Imagens", Forma::Fotos, "a.bmp"),
        ("Músicas", Forma::Album, "faixa 1.mp3"),
        ("Vídeos", Forma::Videos, "filme.mp4"),
        ("Este computador", Forma::Discos, ""),
        ("Rede", Forma::Rede, ""),
        ("Lixeira", Forma::Lixeira, ""),
    ];
    std::thread::scope(|s| {
        for (l, a) in [(1152, 752), (720, 560), (480, 360)] {
            s.spawn(move || {
                let mut t = Tela::nova(&format!("lugares {l}"), &[]);
                t.mandar(&format!("tamanho {l} {a}; assenta"));
                let mut defeitos = std::collections::BTreeSet::new();
                for (nome, forma, um) in lugares {
                    let local = t.a().linhas_da_lateral().into_iter().find(|x| x.0 == nome).unwrap().1;
                    t.am().ir(local);
                    t.chegar();
                    assert_eq!((t.local(), t.a().a().forma()), (nome.to_string(), forma));
                    for passo in ["tecla ctrl+2", "tecla ctrl+3", "tecla ctrl+1; tecla ctrl+a", "tecla esc", "tecla fim", "direito 300 300", "tecla esc; tecla esc; tecla inicio"] {
                        t.mandar(&format!("{passo}; passa 400"));
                        defeitos.extend(t.p.defeitos().into_iter().map(|d| format!("{nome}, {passo}: {d}")));
                        assert!(um.is_empty() || t.p.tem(um), "{l}, {nome}, {passo}: {um} não está à vista em {:?}", t.p.nomes());
                    }
                }
                assert!(defeitos.is_empty(), "{l}: {defeitos:#?}");
                assert_eq!((t.pedidas(), t.saiu()), (vec![], vec![]));
            });
        }
    });
}

// Menus e prévia ------------------------------------------------------------------------------------------------------------------
#[test]
fn os_menus_valem_para_quem_foi_clicado() {
    let mut t = Tela::nova("menus", &[("a.txt", ""), ("b.txt", ""), ("c.zip", ""), ("pasta/", "")]);
    // Em quem não estava escolhido, o botão direito o escolhe; em um dos escolhidos, vale para todos.
    t.mandar("clique_em a.txt; direito_em b.txt; passa 400");
    assert_eq!(t.escolhidos(), ["b.txt"]);
    t.mandar("tecla esc; tecla ctrl+a; direito_em b.txt; passa 400");
    assert_eq!(t.escolhidos().len(), 4);
    // Esc fecha só o menu.
    t.mandar("tecla esc; passa 400");
    assert_eq!((t.p.tem("Menu"), t.escolhidos().len()), (false, 4));
    t.mandar("clique_em a.txt; direito_em a.txt; passa 400; clique_em Renomear; assenta");
    assert_eq!(t.nome_aberto(), Some("a.txt"));
    t.mandar("tecla esc; direito_em c.zip; passa 400");
    assert!(t.p.tem("Extrair aqui") && !t.p.tem("Abrir em nova aba"));
    t.mandar("tecla esc; direito_em pasta; passa 400; clique_em Abrir em nova aba; passa 400");
    assert_eq!(t.a().abas.len(), 2);
    t.mandar("tecla ctrl+tab; tecla ctrl+w; passa 400; direito_em b.txt; passa 400; clique_em Excluir; passa 400");
    assert_eq!(t.pedidas(), ["excluir b.txt"]);
    // Um clique fora fecha o menu, sem fazer nada nem trocar a escolha.
    t.mandar("direito_em c.zip; passa 400; clique 500 650; passa 400");
    assert_eq!((t.p.tem("Menu"), t.pedidas().len(), t.saiu()), (false, 1, vec![]));
}
#[test]
fn o_menu_pelo_teclado() {
    let mut t = Tela::nova("menu teclado", &[("a.txt", ""), ("b.txt", "")]);
    t.mandar("tecla baixo; tecla baixo; tecla menu; passa 400");
    assert!(t.p.tem("Abrir com"));
    // As setas andam no menu, e não na lista.
    t.mandar("tecla baixo; tecla enter; passa 400");
    assert_eq!((t.saiu(), t.escolhidos()), (vec!["abrir b.txt".to_string()], vec!["b.txt".to_string()]));
    t.mandar("tecla esc; tecla menu; passa 400");
    assert!(t.p.tem("Nova pasta"), "sem nada escolhido, o menu é o da pasta");
}
#[test]
fn fixar_e_tirar_da_lateral() {
    let mut t = Tela::nova("fixar", &[("minha/a.txt", ""), ("outra/", "")]);
    t.mandar("direito_em minha; passa 400; clique_em Fixar na lateral; passa 400");
    assert_eq!(t.a().fixadas, [t.pasta.join("minha")]);
    t.mandar("tecla esc; duplo_em outra");
    t.chegar();
    t.mandar("clique_em minha");
    t.chegar();
    assert_eq!((t.local(), t.lista()), ("minha".into(), vec!["a.txt".to_string()]));
    t.mandar("direito_em minha; passa 400; clique_em Desafixar; passa 400");
    assert!(t.a().fixadas.is_empty() && !t.p.tem("minha"));
}
#[test]
fn a_previa_acompanha_a_escolha() {
    let mut t = Tela::nova("previa", &[("a.txt", "texto"), ("foto.bmp", "foto 40 30"), ("outra.bmp", "foto 30 50"), ("pasta/x.txt", "123")]);
    let diz = |t: &Tela, x: &str| t.p.textos().contains(&x);
    assert!(diz(&t, "Nada selecionado"));
    t.mandar("clique_em a.txt; passa 400");
    assert!(diz(&t, "Documento · TXT") && diz(&t, "5 bytes"));
    t.mandar("clique_em foto.bmp");
    t.esperar("as medidas", |a| a.a().v().lista.itens.iter().any(|i| i.nome == "foto.bmp" && i.ex().dim == Some((40, 30))));
    t.mandar("passa 400");
    assert!(diz(&t, "40 × 30"), "{:?}", t.p.textos());
    t.mandar("tecla ctrl+a; passa 400");
    assert!(diz(&t, "4 selecionados"));
    t.mandar("tecla alt+p; passa 400");
    assert!(!t.p.tem("Prévia"));
    // A visão rápida anda pelas imagens, e Esc a fecha sem mexer na escolha.
    t.mandar("clique_em foto.bmp; tecla espaco; passa 400");
    assert!(t.p.tem("Visão rápida") && diz(&t, "foto.bmp"));
    t.mandar("tecla dir; passa 400");
    assert!(diz(&t, "outra.bmp") && t.p.tem("Anterior (←)"));
    t.mandar("tecla esc; passa 400");
    assert_eq!((t.p.tem("Visão rápida"), t.escolhidos()), (false, vec!["outra.bmp".to_string()]));
    t.mandar("clique_em a.txt; tecla espaco; passa 40");
    assert_eq!(t.aviso(), "A visão rápida mostra só imagens");
    t.mandar("tecla alt+p; passa 400");
    assert!(t.p.tem("Prévia"));
}

/// Cada lugar oferece só o que dá para fazer nele.
#[test]
fn o_menu_de_cada_lugar() {
    let mut t = Tela::nova("menu do lugar", &[("a.txt", "")]);
    let menu = |t: &mut Tela, onde: &str| -> Vec<String> {
        t.mandar(&format!("{onde}; passa 400"));
        let v: Vec<String> = t.p.nomes().iter().skip_while(|n| **n != "Menu").skip(1).map(|n| n.to_string()).collect();
        t.mandar("tecla esc; passa 400");
        assert!(!v.is_empty(), "{onde} não abriu um menu");
        v
    };
    let tem = |v: &[String], sim: &[&str], nao: &[&str]| {
        assert!(sim.iter().all(|n| v.iter().any(|x| x == n)) && !nao.iter().any(|n| v.iter().any(|x| x == n)), "{v:?}, com {sim:?} e sem {nao:?}");
    };
    let criar = ["Nova pasta", "Novo arquivo de texto", "Colar"];
    tem(&menu(&mut t, "direito 500 650"), &criar, &["Excluir", "Esvaziar a Lixeira"]);
    t.mandar("clique_em Lixeira");
    t.chegar();
    t.chega(Novidade::Tudo(t.carga(), Ok(["velho.txt", "outro.txt"].map(item).into())));
    tem(&menu(&mut t, "direito 500 650"), &["Esvaziar a Lixeira", "Ordenar por"], &criar);
    tem(&menu(&mut t, "direito_em velho.txt"), &["Restaurar", "Propriedades", "Excluir de vez"], &["Abrir", "Renomear", "Recortar", "Copiar", "Excluir"]);
    t.mandar("clique_em Este computador");
    t.chegar();
    let (fixo, solto) = (t.lista()[0].clone(), t.lista()[1].clone());
    tem(&menu(&mut t, &format!("direito_em {fixo}")), &["Abrir", "Propriedades"], &["Ejetar", "Excluir", "Renomear", "Recortar"]);
    tem(&menu(&mut t, &format!("direito_em {solto}")), &["Abrir", "Ejetar"], &["Excluir", "Renomear", "Recortar"]);
    tem(&menu(&mut t, "direito 500 650"), &["Atualizar"], &criar);
    // Del em um disco não pede nada.
    t.mandar(&format!("clique_em {fixo}; tecla del; tecla shift+del; tecla f2; tecla ctrl+x; passa 40"));
    assert_eq!((t.pedidas(), t.a().dialogo.is_some(), t.nome_aberto(), transferencia::ler()), (vec![], false, None, None));
}
/// Abrir, fechar, trocar e arrastar abas ao acaso, ao lado de uma conta simples do que devia acontecer.
#[test]
fn abas_ao_acaso() {
    let pastas: Vec<String> = (0..6).map(|n| format!("p{n}/")).collect();
    let mut t = Tela::nova("abas ao acaso", &pastas.iter().map(|n| (n.as_str(), "")).collect::<Vec<_>>());
    let mut s = 0x1234_5677u32;
    let mut sorte = |n: usize| {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        (s >> 3) as usize % n
    };
    let raiz = t.pasta.clone();
    let (mut certas, mut atual, mut fechadas) = (vec!["abas ao acaso".to_string()], 0, vec![]);
    for passo in 0..250 {
        let (i, k) = (sorte(certas.len()), sorte(6));
        let fazer = if certas.len() > 7 { 3 } else { sorte(7) };
        match fazer {
            0 | 1 => {
                let na_frente = fazer == 0;
                t.am().nova_aba(Local::Pasta(raiz.join(format!("p{k}"))), na_frente);
                certas.push(format!("p{k}"));
                if na_frente {
                    atual = certas.len() - 1;
                }
            }
            2 | 3 if certas.len() > 1 => {
                assert!(t.am().fechar_aba(i));
                fechadas.push(certas.remove(i));
                // Quem fecha a que está vendo fica na vizinha.
                atual = if i < atual { atual - 1 } else { atual.min(certas.len() - 1) };
            }
            2 | 3 => assert!(!t.am().fechar_aba(i), "a última não se fecha"),
            4 => {
                t.mandar("tecla ctrl+tab");
                atual = (atual + 1) % certas.len();
            }
            5 => {
                t.mandar("tecla ctrl+shift+t");
                if let Some(n) = fechadas.pop() {
                    certas.push(n);
                    atual = certas.len() - 1;
                }
            }
            _ if certas.len() > 1 => {
                t.mandar("assenta");
                let para = sorte(certas.len());
                let (a, b) = (t.a().rets_abas[i].meio(), t.a().rets_abas[para].meio());
                t.mandar(&format!("arrasta {} {} {} {}", a.0, a.1, b.0, b.1));
                let n = certas.remove(i);
                certas.insert(para, n);
                atual = para;
            }
            _ => {}
        }
        let la: Vec<String> = t.a().abas.iter().map(|a| a.local.nome()).collect();
        assert_eq!((la, t.a().aba), (certas.clone(), atual), "no passo {passo}, {fazer}");
    }
}

// O macaco ---------------------------------------------------------------------------------------------------------------------------
/// Gestos ao acaso em todos os lugares. Nada é feito de verdade: cada operação pedida recebe uma resposta inventada, e quem muda a pasta
/// é o teste. Ele só não toca música, não digita endereços e não vai à casa: de lá o caminho leva às pastas de verdade.
#[test]
fn o_macaco_nao_derruba_o_arquivos() {
    let casa = casa().nome();
    let nao = [&casa, "Subir um nível", "Pastas acima", "Ir para a sua pasta", "Nova aba (Ctrl+T)", "Editar o caminho", "Digite um caminho, como C:\\ ou %APPDATA%", "Tocar", "Pausar", "Aleatório"];
    let pode = |n: &str| !nao.contains(&n) && !n.starts_with("faixa");
    std::thread::scope(|s| {
        for semente in 0..8u32 {
            s.spawn(move || {
                let arquivos = ["a.txt", "b.bmp", "c.zip", ".d", "É o nome.de.um arquivo.txt", "sub/dentro.txt", "sub/mais/fundo.txt", "vazia/"];
                let mut t = Tela::nova(&format!("macaco {semente}"), &arquivos.map(|n| (n, if n.ends_with("bmp") { "foto 30 20" } else { "x" })));
                t.p.ap.movimento = semente % 2 == 0;
                let mut sorte = semente.wrapping_mul(0x9E37_79B9) | 1;
                let mut sorteia = |n: u32| {
                    sorte ^= sorte << 13;
                    sorte ^= sorte >> 17;
                    sorte ^= sorte << 5;
                    (sorte >> 3) % n
                };
                for volta in 0..10 {
                    // De vez em quando volta à pasta cheia, para não passar o tempo todo em lugares vazios.
                    if sorteia(3) > 0 && t.a().dialogo.is_none() {
                        while t.a().abas.len() > 3 {
                            t.am().fechar_aba(0);
                        }
                        let l = [t.pasta.clone(), t.pasta.clone(), t.pasta.join("sub"), casa_de_mentira().join("Downloads"), casa_de_mentira().join("Imagens")];
                        t.am().ir(Local::Pasta(l[sorteia(5) as usize].clone()));
                        t.mandar("mods; tecla esc; tecla esc; espera 2; passa 40");
                        // Ao acaso ele quase nunca chega a estes estados: começa neles.
                        t.mandar([
                            "tecla baixo; tecla f2; assenta",
                            "tecla ctrl+f; assenta; texto o; passa 500; espera 90",
                            "tecla fim; tecla espaco; passa 40",
                            "tecla ctrl+a; tecla shift+del; passa 40",
                            "tecla ctrl+a; tecla f2; assenta; texto n",
                            "tecla baixo; tecla baixo; tecla ctrl+x; tecla ctrl+v; passa 40",
                            "tecla ctrl+3",
                            "tecla baixo; tecla menu; passa 40",
                        ][sorteia(8) as usize]);
                    }
                    t.p.macaco_em(&mut t.j, semente * 1000 + volta, 20, pode);
                    t.responder_algumas(&mut sorteia);
                    t.mexer_na_pasta(&mut sorteia);
                    t.conferir();
                }
                // Depois de tudo, a pasta ainda se abre e mostra o que está no disco.
                t.mandar("mods; tecla esc; tecla esc; tecla esc; tecla esc; passa 400");
                t.responder(|_| Resultado::default());
                t.mandar("tecla esc; tecla esc; passa 400");
                let p = Local::Pasta(t.pasta.clone());
                t.am().dialogo = None;
                t.am().mudar_gosto(|g| g.ocultos = true);
                t.am().ir(p);
                t.am().atualizar();
                t.chegar();
                let mut la: Vec<String> = fs::read_dir(&t.pasta).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
                la.sort();
                t.esperar("a lista ser a do disco", |a| {
                    let mut v: Vec<&str> = a.a().v().lista.itens.iter().map(|i| &*i.nome).collect();
                    v.sort();
                    v == la
                });
                t.conferir();
            });
        }
    });
}
impl Tela {
    /// Na casa do teste, ou em um dos discos que não existem.
    fn de_mentira(&self, p: &Path) -> bool {
        dentro(casa_de_mentira(), p) || self.a().discos.iter().any(|d| dentro(Path::new(&d.raiz), p))
    }
    fn responder_algumas(&mut self, sorteia: &mut impl FnMut(u32) -> u32) {
        for p in PEDIDAS.with_borrow_mut(|v| v.as_mut().map(std::mem::take)).unwrap_or_default() {
            let daqui = |x: &Path| assert!(self.de_mentira(x), "{} mexeria em {x:?}", dizer(&p.p));
            let (n, criados) = match &p.p {
                Pedido::Levar { itens, para, .. } => {
                    daqui(para);
                    itens.iter().for_each(|i| daqui(&i.caminho));
                    (itens.len(), itens.iter().map(|i| para.join(&i.nome)).collect())
                }
                Pedido::Excluir { itens, .. } | Pedido::Compactar { itens, .. } => {
                    itens.iter().for_each(|i| daqui(&i.caminho));
                    (itens.len(), vec![])
                }
                Pedido::Renomear(v) => {
                    v.iter().for_each(|i| daqui(&i.0.caminho));
                    (v.len(), v.iter().map(|(a, n)| a.caminho.with_file_name(n)).collect())
                }
                Pedido::Criar { em, nome, .. } => {
                    daqui(em);
                    (1, vec![em.join(nome)])
                }
                _ => (1, vec![]),
            };
            let r = match sorteia(6) {
                // Esta ainda está correndo na próxima volta.
                0 => {
                    PEDIDAS.with_borrow_mut(|v| v.get_or_insert_default().push(p));
                    continue;
                }
                1 => Resultado { erros: vec![("a.txt".into(), "sem permissão".into())], ..Default::default() },
                2 => Resultado { cancelado: true, ..Default::default() },
                _ => Resultado { feitos: n, criados, ..Default::default() },
            };
            p.canal.mandar(Novidade::Operacao(p.id, r));
        }
        self.mandar("passa 40");
    }
    /// Outro programa cria, troca o nome e apaga na pasta do teste.
    fn mexer_na_pasta(&mut self, sorteia: &mut impl FnMut(u32) -> u32) {
        let la: Vec<PathBuf> = fs::read_dir(&self.pasta).unwrap().map(|e| e.unwrap().path()).collect();
        let n = sorteia(1000);
        let _ = match la.get(sorteia(12) as usize) {
            Some(p) if sorteia(2) == 0 => fs::rename(p, self.pasta.join(format!("novo nome {n}.txt"))),
            Some(p) if p.is_dir() => fs::remove_dir_all(p),
            Some(p) => fs::remove_file(p),
            None => fs::write(self.pasta.join(format!("criado {n}.txt")), ""),
        };
        self.mandar("espera 2");
    }
    /// O que tem de valer em qualquer instante.
    #[track_caller]
    fn conferir(&self) {
        let a = self.a();
        assert!(a.aba < a.abas.len() && !a.gesto.apertado() && a.arrastando.is_none() && a.laco.is_none(), "sobrou um gesto");
        for aba in &a.abas {
            if let Local::Pasta(p) = &aba.local {
                assert!(self.de_mentira(p), "saiu da casa: {p:?}");
            }
            for l in [Some(&aba.vista.lista), aba.busca.as_ref().map(|b| &b.vista.lista)].into_iter().flatten() {
                let unicos = |v: Vec<String>| v.iter().collect::<std::collections::HashSet<_>>().len() == v.len();
                assert!(unicos(l.itens.iter().map(|i| i.id.to_string()).collect()), "dois itens com o mesmo número");
                if aba.local.pasta().is_some() {
                    let nomes: Vec<String> = l.itens.iter().map(|i| igualado(&i.onde(aba.local.pasta().unwrap()))).collect();
                    assert!(unicos(nomes.clone()), "o mesmo arquivo duas vezes: {nomes:?}");
                }
                assert!(l.ordem.iter().all(|i| (*i as usize) < l.itens.len()) && unicos(l.ordem.iter().map(u32::to_string).collect()));
                assert_eq!(l.resumo().0, l.escolhidos().len());
                assert!(aba.vista.sujo || l.grupos.iter().map(|g| g.n).sum::<usize>() == l.len() || l.grupos.is_empty(), "os grupos não somam a lista, {:?}: {:?}", aba.local, l.grupos.iter().map(|g| (&g.titulo, g.n)).collect::<Vec<_>>());
            }
        }
    }
}
