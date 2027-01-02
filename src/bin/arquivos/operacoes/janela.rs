//! O que a janela faz com as operações: avisos, perguntas, desfazer, fechar. É o aplicativo inteiro na memória, com uma pasta temporária aberta.
use super::{
    provas::{preso, Mesa},
    *,
};
use crate::{app::*, arraste, nativo, som, transferencia};
use std::{sync::atomic::AtomicBool, time::Duration};
use windows::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION, WM_TIMER};
use winshell::ui::{roteiro::Palco, App, Opcoes, Punho, Ret};

const NULO: Punho = Punho { h: HWND(std::ptr::null_mut()) };

/// O palco vem por último porque a placa de vídeo sai depois do programa.
struct Tela {
    j: crate::Janela,
    m: Mesa,
    p: Palco,
}
impl Tela {
    fn nova(nome: &str, arquivos: &[(&str, &str)]) -> Tela {
        let m = Mesa::nova(nome, arquivos);
        let p = Palco::novo(Opcoes { l: 1152.0, a: 752.0, ..Default::default() });
        let mut t = Tela { j: crate::Janela { pedido: Some(m.to_string_lossy().into()), dentro: None }, m, p };
        t.mandar("assenta");
        t.esperar("abrir a pasta", |a| !a.a().vista.lista.itens.is_empty());
        t
    }
    #[track_caller]
    fn mandar(&mut self, r: &str) {
        self.p.mandar(&mut self.j, r);
    }
    fn a(&mut self) -> &mut Arquivos {
        self.j.dentro.as_mut().unwrap()
    }
    /// Espera o que corre em outras linhas, com folga para um PC ocupado.
    #[track_caller]
    fn esperar(&mut self, o_que: &str, f: impl Fn(&Arquivos) -> bool) {
        for _ in 0..2000 {
            if f(self.a()) {
                return self.mandar("assenta");
            }
            self.mandar("espera 5");
        }
        panic!("não aconteceu: {o_que}");
    }
    #[track_caller]
    fn operar(&mut self, p: Pedido, f: Feito) {
        self.a().operar(p, f);
        self.terminar();
    }
    #[track_caller]
    fn terminar(&mut self) {
        self.esperar("terminar as operações", |a| a.trabalhos.is_empty());
    }
    fn aviso(&mut self) -> String {
        self.a().aviso.as_ref().map(|a| a.texto.clone()).unwrap_or_default()
    }
    /// Uma operação de mentira: está em andamento enquanto o teste segurar o que recebe.
    fn fingir(&mut self, feito: Feito) -> (u32, Arc<Andamento>) {
        let (a, id) = (Arc::new(Andamento::default()), 900_000 + self.a().trabalhos.len() as u32);
        self.a().trabalhos.push(Trabalho { id, a: a.clone(), titulo: "Copiando 3 itens".into(), desde: -1.0, feito });
        (id, a)
    }
    fn acabar(&mut self, (id, a): (u32, Arc<Andamento>), r: Resultado) {
        drop(a);
        self.a().canal.mandar(Novidade::Operacao(id, r));
        self.mandar("passa 1");
    }
    /// A pergunta à vista fala deste arquivo?
    fn pergunta(&self, n: &str) -> bool {
        self.p.textos().iter().any(|t| t.contains(&format!("“{n}”")))
    }
    fn mensagem(&mut self, m: u32, w: usize) -> Option<isize> {
        self.j.mensagem(NULO, m, w, 0)
    }
}

/// Duas operações acabam com uma pergunta cada. A segunda tomava o lugar da primeira, que sumia sem resposta.
#[test]
fn uma_pergunta_nao_apaga_a_outra() {
    let mut t = Tela::nova("janela fila", &[("a.txt", "a"), ("b.txt", "b")]);
    let antes = t.m.ver();
    for n in ["a.txt", "b.txt"] {
        let (x, sem_lixeira) = (t.fingir(Feito::Excluiu), t.m.alvos(&[n]));
        t.acabar(x, Resultado { sem_lixeira, ..Default::default() });
    }
    assert!(t.pergunta("a.txt") && !t.pergunta("b.txt"));
    // Pedir para fechar passa na frente, e quem desiste de fechar volta ao que estava respondendo.
    let x = t.fingir(Feito::Copiou);
    assert!(!t.j.fechar(NULO));
    t.mandar("assenta; clique_em Continuar aqui; assenta");
    assert!(t.pergunta("a.txt"));
    drop(x);
    t.a().trabalhos.clear();
    t.mandar("passa 600; clique_em Manter; assenta");
    assert!(t.pergunta("b.txt") && !t.pergunta("a.txt"));
    t.mandar("passa 600; clique_em Manter; assenta");
    assert!(t.a().dialogo.is_none() && t.m.ver() == antes);
}
/// Quem estava digitando ou clicando não pode responder, sem ver, a uma pergunta que apaga um arquivo para sempre.
#[test]
fn o_enter_que_ja_vinha_nao_responde() {
    for gesto in ["tecla enter", "tecla espaco", "clique_em Excluir de vez"] {
        let mut t = Tela::nova("janela enter", &[("a.txt", "a")]);
        let (x, sem_lixeira) = (t.fingir(Feito::Excluiu), t.m.alvos(&["a.txt"]));
        t.acabar(x, Resultado { sem_lixeira, ..Default::default() });
        t.mandar(&format!("{gesto}; passa 50"));
        t.terminar();
        assert!(t.pergunta("a.txt") && t.m.join("a.txt").exists(), "{gesto}");
        // Depois de dar tempo de ler, responde.
        t.mandar("passa 600; clique_em Excluir de vez");
        t.terminar();
        assert!(t.a().dialogo.is_none() && !t.m.join("a.txt").exists(), "{gesto}");
    }
}
/// "Fechar mesmo assim" matava o programa com o arquivo pela metade no disco. Agora ele para, desfaz o que estava no meio e só então fecha.
#[test]
fn fechar_espera_o_que_estava_no_meio() {
    let mut t = Tela::nova("janela fecha", &[("a.txt", "a")]);
    let x = t.fingir(Feito::Copiou);
    assert!(!t.j.fechar(NULO));
    t.mandar("assenta; clique_em Fechar mesmo assim; assenta");
    assert!(x.1.parar.parou());
    t.mensagem(WM_TIMER, nativo::SAIR);
    assert!(!t.a().pode_fechar && !t.j.fechar(NULO) && t.a().dialogo.is_none());
    drop(x);
    t.mensagem(WM_TIMER, nativo::SAIR);
    assert!(t.a().pode_fechar && t.j.fechar(NULO));
}
/// Um disco que não responde não segura a janela para sempre.
#[test]
fn fechar_tem_um_limite() {
    let mut t = Tela::nova("janela limite", &[("a.txt", "a")]);
    let _x = t.fingir(Feito::Copiou);
    t.a().sair_em(Duration::ZERO);
    t.mensagem(WM_TIMER, nativo::SAIR);
    assert!(t.a().pode_fechar && t.j.fechar(NULO));
}
/// Terminou com a pergunta de fechar na tela: fecha sozinha, a não ser que haja um erro para ler.
#[test]
fn com_erro_a_janela_fica() {
    let mut t = Tela::nova("janela erro", &[("a.txt", "a")]);
    let x = t.fingir(Feito::Copiou);
    assert!(!t.j.fechar(NULO));
    t.mandar("assenta");
    t.acabar(x, Resultado { erros: vec![("a.txt".into(), "outro programa está usando".into())], ..Default::default() });
    t.mandar("assenta");
    assert!(!t.a().pode_fechar && t.a().dialogo.is_none());
    assert_eq!(t.aviso(), "a.txt: outro programa está usando");
    let x = t.fingir(Feito::Copiou);
    assert!(!t.j.fechar(NULO));
    t.mandar("assenta");
    t.acabar(x, Resultado { feitos: 1, ..Default::default() });
    assert!(t.a().pode_fechar);
}
/// Desligar o PC no meio de uma cópia pede que o Windows espere; sem nada no meio, não atrapalha.
#[test]
fn desligar_espera_a_copia() {
    let mut t = Tela::nova("janela desliga", &[("a.txt", "a")]);
    assert_eq!(t.mensagem(WM_QUERYENDSESSION, 0), None);
    let x = t.fingir(Feito::Copiou);
    assert_eq!(t.mensagem(WM_QUERYENDSESSION, 0), Some(0));
    // A pessoa desistiu de desligar: a cópia segue, e a janela não some quando ela acabar.
    t.mensagem(WM_ENDSESSION, 0);
    assert!(!x.1.parar.parou());
    drop(x);
    t.mensagem(WM_TIMER, nativo::SAIR);
    assert!(!t.a().pode_fechar);
    // Já acabou, mas o resultado ainda não foi lido (é o que acontece com a janela minimizada): não há por que segurar.
    assert_eq!(t.mensagem(WM_QUERYENDSESSION, 0), None);
    let x = t.fingir(Feito::Copiou);
    assert_eq!(t.mensagem(WM_QUERYENDSESSION, 0), Some(0));
    drop(x);
    t.mensagem(WM_TIMER, nativo::SAIR);
    assert!(t.a().pode_fechar);
}
#[test]
fn desligar_a_forca_da_tempo_de_limpar() {
    let mut t = Tela::nova("janela forca", &[("a.txt", "a")]);
    let (_, a) = t.fingir(Feito::Copiou);
    let limpou = Arc::new(AtomicBool::new(false));
    let l = limpou.clone();
    std::thread::spawn(move || {
        while !a.parar.parou() {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(60));
        l.store(true, Relaxed);
        drop(a);
    });
    t.mensagem(WM_ENDSESSION, 1);
    assert!(limpou.load(Relaxed));
}

/// Um Desfazer que não terminou continua na pilha: desfazer de novo completa.
#[test]
fn desfazer_pela_metade_pode_ser_repetido() {
    let mut t = Tela::nova("janela desfaz", &[("a.txt", "a"), ("para/z.txt", "z")]);
    let antes = t.m.ver();
    let (itens, para) = (t.m.alvos(&["a.txt"]), t.m.join("para"));
    t.operar(Pedido::Levar { itens, para, mover: true, conflito: None }, Feito::Moveu);
    let aberto = preso(t.m.join("para/a.txt"));
    t.a().desfazer();
    t.terminar();
    assert_eq!((t.aviso(), t.a().voltas.len()), ("a.txt: outro programa está usando".into(), 1));
    drop(aberto);
    t.a().desfazer();
    t.terminar();
    assert_eq!((t.aviso(), t.a().voltas.len(), t.m.ver()), ("Desfeito".into(), 0, antes));
}
/// Ler os dados de cada arquivo é trabalho de outra linha: com mil deles em uma pasta de rede, a janela parava de responder.
#[test]
fn a_janela_nao_le_os_arquivos() {
    let mut t = Tela::nova("janela leitura", &[("a.txt", "a"), ("pasta/b.txt", "b"), ("para/pasta/c.txt", "c")]);
    let (itens, para) = (vec![t.m.caminho("a.txt"), t.m.caminho("pasta")], t.m.caminho("para"));
    let cair = |lugar| arraste::Solto { itens: itens.clone(), lugar, mover: false, perguntar: false, em: (0.0, 0.0) };
    let chegou = ["para/", "para/a.txt=a", "para/pasta/", "para/pasta/b.txt=b", "para/pasta/c.txt=c", "pasta/", "pasta/b.txt=b"];
    LIDOS.set(0);
    t.a().caiu(cair(arraste::Lugar::Pasta(para.clone())));
    t.terminar();
    assert_eq!((LIDOS.get(), &t.m.ver()[1..]), (0, &chegou.map(String::from)[..]), "solto de outro programa");
    t.a().desfazer();
    t.terminar();
    t.a().caiu(cair(arraste::Lugar::Lixeira));
    t.terminar();
    assert_eq!((LIDOS.get(), t.m.ver().len(), t.aviso()), (0, 3, "2 itens foram para a Lixeira".into()), "solto na Lixeira");
    t.a().desfazer();
    t.terminar();
    transferencia::copiar(&t.m.alvos(&["a.txt", "pasta"]), false).unwrap();
    t.a().ir(Local::Pasta(para));
    t.esperar("abrir a outra", |a| a.a().vista.lista.itens.len() == 1);
    LIDOS.set(0);
    t.mandar("tecla ctrl+v");
    t.terminar();
    assert_eq!((LIDOS.get(), &t.m.ver()[1..]), (0, &chegou.map(String::from)[..]), "colado");
    t.a().desfazer();
    t.terminar();
    // O atalho de uma pasta não perde o que vem depois do ponto, como o de um arquivo.
    std::fs::create_dir(t.m.join("v1.2")).unwrap();
    transferencia::copiar(&t.m.alvos(&["a.txt", "v1.2"]), false).unwrap();
    LIDOS.set(0);
    t.mandar("direito 700 600; assenta; clique_em Colar atalho; assenta");
    t.terminar();
    let atalhos = ["para/a.lnk", "para/v1.2.lnk"].map(|n| t.m.caminho(n));
    t.esperar("criar os atalhos", |_| atalhos.iter().all(|p| p.exists()));
    assert_eq!(LIDOS.get(), 0, "atalhos");
    t.a().desfazer();
    t.terminar();
    assert!(atalhos.iter().all(|p| !p.exists()));
}
/// Colar só gasta o recorte quando tudo chegou. Antes, desistir na pergunta ou um arquivo preso já o perdia.
#[test]
fn o_recorte_so_se_gasta_quando_chega() {
    let mut t = Tela::nova("janela recorte", &[("a.txt", "novo"), ("para/a.txt", "velho")]);
    let (de, para) = (t.m.caminho("a.txt"), t.m.caminho("para"));
    t.mandar("clique_em a.txt; tecla ctrl+x");
    assert!(t.a().recorte.1.contains(&de));
    t.a().ir(Local::Pasta(para));
    t.esperar("abrir a outra", |a| a.a().local.nome() == "para" && a.a().vista.lista.itens.len() == 1);
    let guardado = || transferencia::ler().is_some_and(|(v, mover)| v.len() == 1 && mover);
    let colar = |t: &mut Tela, resposta: &str| {
        t.mandar("tecla ctrl+v");
        t.terminar();
        assert!(t.pergunta("a.txt"));
        t.mandar(&format!("passa 600; clique_em {resposta}; assenta"));
        t.terminar();
    };
    colar(&mut t, "Cancelar");
    assert!(guardado() && t.a().dialogo.is_none());
    let aberto = preso(t.m.join("a.txt"));
    colar(&mut t, "Manter os dois");
    assert_eq!((guardado(), t.aviso()), (true, "a.txt: outro programa está usando".into()));
    drop(aberto);
    colar(&mut t, "Manter os dois");
    assert_eq!(t.m.ver(), ["para/", "para/a (2).txt=novo", "para/a.txt=velho"]);
    assert!(!transferencia::tem_arquivos() && t.a().recorte.1.is_empty());
}
/// Dois Ctrl+V seguidos colam uma vez só; e o que foi copiado enquanto os arquivos iam não se perde.
#[test]
fn o_recorte_vale_uma_vez() {
    let mut t = Tela::nova("janela recorte 2", &[("a.txt", "a"), ("b.txt", "b"), ("para/c.txt", "c")]);
    let para = t.m.caminho("para");
    t.a().ir(Local::Pasta(para));
    t.esperar("abrir a outra", |a| a.a().vista.lista.itens.len() == 1);
    transferencia::copiar(&t.m.alvos(&["a.txt"]), true).unwrap();
    let x = t.fingir(Feito::Colou(transferencia::numero()));
    t.mandar("tecla ctrl+v");
    assert_eq!(t.a().trabalhos.len(), 1);
    transferencia::copiar(&t.m.alvos(&["b.txt"]), false).unwrap();
    t.acabar(x, Resultado { feitos: 1, ..Default::default() });
    assert_eq!(transferencia::ler(), Some((vec![t.m.caminho("b.txt")], false)));
}
/// Uma unidade de rede também tem letra, e também pode não contar o que mudou.
#[test]
fn unidade_de_rede_e_lida_de_novo() {
    let discos = [(r"Z:\", TipoDisco::Rede), (r"D:\", TipoDisco::Pendrive)].map(|(raiz, tipo)| Disco { raiz: raiz.into(), nome: String::new(), tipo, solto: false, total: 0, livre: 0 });
    let sem = |p: &str| sem_aviso(&Local::Pasta(p.into()), &discos);
    assert!(sem(r"z:\fotos") && sem(r"Z:\") && sem(r"\\casa\fotos") && sem_aviso(&Local::Lixeira, &discos));
    assert!(!sem(r"D:\fotos") && !sem(r"C:\fotos") && !sem_aviso(&Local::Inicio, &discos));
}
/// Em Início, "Documentos" e as outras pastas não vão embora junto com os arquivos escolhidos: nem com Delete, nem arrastadas.
#[test]
fn do_inicio_so_saem_arquivos() {
    let mut t = Tela::nova("janela inicio", &[("a.txt", "a"), ("Documentos/b.txt", "b")]);
    t.a().am().local = Local::Inicio;
    t.mandar("tecla ctrl+a");
    assert_eq!(t.a().escolhidos().len(), 2);
    let (x, y) = t.p.peca("a.txt").unwrap().0.meio();
    t.mandar(&format!("aperta {x} {y}; rato {} {}; rato {} {}", x + 20.0, y + 20.0, x + 40.0, y + 30.0));
    let v: Vec<_> = t.a().arrastando.as_ref().expect("não começou a arrastar").itens.iter().map(|a| a.nome.clone()).collect();
    assert_eq!(v, ["a.txt"]);
}
/// A música que toca segura o arquivo dela, e com ele as pastas de cima: a operação só começa depois de ela soltar.
#[test]
fn a_musica_solta_o_arquivo_antes() {
    if !som::provas::ha_saida() {
        return println!("sem saída de som neste PC");
    }
    let mut t = Tela::nova("janela som", &[("0/z.txt", "z")]);
    std::fs::write(t.m.join("0/a.wav"), som::provas::silencio(3000)).unwrap();
    for k in 0..3 {
        let p = t.m.caminho("0/a.wav");
        t.a().tocar(p.clone());
        t.esperar("tocar", |a| a.som.tocando || a.som.erro.is_some());
        if let Some(e) = &t.a().som.erro {
            return println!("sem som neste PC: {e}");
        }
        t.operar(Pedido::Excluir { itens: t.m.alvos(&["0"]), de_vez: false }, Feito::Excluiu);
        assert!(!t.m.join("0").exists() && t.a().erros.is_empty(), "{k}: {}", t.aviso());
        t.a().desfazer();
        t.terminar();
        assert!(p.exists());
    }
}

/// O que a pessoa lê no fim de cada operação, e o que o aviso oferece: com um item o nome dele, com vários a conta certa.
#[test]
fn o_aviso_diz_o_que_aconteceu() {
    let mut t = Tela::nova("janela avisos", &[("a.txt", "a")]);
    let certo = |feitos, criados: &[&str]| Resultado { feitos, criados: criados.iter().map(|n| Path::new(r"C:\outra").join(n)).collect(), ..Default::default() };
    let (um, dois, tres) = (|| certo(1, &["b.txt"]), || certo(2, &["b.txt", "c.txt"]), || certo(3, &[]));
    let erros = |v: &[&str]| v.iter().map(|n| (n.to_string(), "sem permissão".to_string())).collect::<Vec<_>>();
    let volta = || vec![Volta::Tirar(r"C:\outra\b.txt".into())];
    for (feito, r, texto, oferta) in [
        (Feito::Copiou, um(), "b.txt: copiado", Oferta::Nada),
        (Feito::Copiou, Resultado { voltas: volta(), ..dois() }, "2 itens copiados", Oferta::Desfazer),
        // Um só que entrou em uma pasta que já existia não tem nome para dizer.
        (Feito::Copiou, certo(1, &[]), "1 item copiado", Oferta::Nada),
        (Feito::Moveu, um(), "b.txt: movido", Oferta::Nada),
        (Feito::Colou(u32::MAX), dois(), "2 itens movidos", Oferta::Nada),
        (Feito::Excluiu, certo(1, &[]), "1 item foi para a Lixeira", Oferta::Nada),
        (Feito::Excluiu, certo(1234, &[]), "1.234 itens foram para a Lixeira", Oferta::Nada),
        (Feito::Apagou, certo(1, &[]), "1 item excluído", Oferta::Nada),
        (Feito::Apagou, tres(), "3 itens excluídos", Oferta::Nada),
        (Feito::Renomeou, um(), "Renomeado", Oferta::Nada),
        (Feito::Renomeou, dois(), "2 itens renomeados", Oferta::Nada),
        (Feito::Restaurou, um(), "b.txt: restaurado", Oferta::Nada),
        (Feito::Restaurou, dois(), "2 itens restaurados", Oferta::Nada),
        (Feito::Esvaziou, certo(0, &[]), "A Lixeira está vazia", Oferta::Nada),
        (Feito::Compactou, certo(7, &["fotos.zip"]), "fotos.zip está pronto", Oferta::Nada),
        (Feito::Extraiu, certo(7, &["fotos"]), "Extraído para fotos", Oferta::Nada),
        (Feito::Trocou, dois(), "2 itens substituídos", Oferta::Nada),
        (Feito::Desfez, tres(), "Desfeito", Oferta::Nada),
        // Cancelar também conta o que já tinha ido, para poder desfazer.
        (Feito::Copiou, Resultado { cancelado: true, voltas: volta(), ..um() }, "Cancelado", Oferta::Desfazer),
        (Feito::Copiou, Resultado { erros: erros(&["a.txt"]), voltas: volta(), ..um() }, "a.txt: sem permissão", Oferta::Desfazer),
        (Feito::Extraiu, Resultado { erros: erros(&[""]), ..Default::default() }, "Não deu certo: sem permissão", Oferta::Nada),
        (Feito::Moveu, Resultado { erros: erros(&["a", "b", "c"]), ..um() }, "3 itens ficaram de fora", Oferta::Erros),
        // Nada aconteceu, e quem clicou sabe: pulou todos, criou (o campo do nome já abre), fez um atalho.
        (Feito::Copiou, certo(0, &[]), "", Oferta::Nada),
        (Feito::Criou, um(), "", Oferta::Nada),
        (Feito::Atalho, um(), "", Oferta::Nada),
    ] {
        t.a().aviso = None;
        let x = t.fingir(feito);
        t.acabar(x, r);
        let a = t.a().aviso.as_ref().map(|a| (a.texto.clone(), a.oferta));
        assert_eq!(a.unwrap_or((String::new(), Oferta::Nada)), (texto.to_string(), oferta), "{feito:?}");
        t.mandar("assenta");
        assert_eq!(t.p.defeitos(), Vec::<String>::new());
    }
}
/// Um nome que não serve deixa o campo aberto, dizendo por quê, e nada muda no disco.
#[test]
fn nome_que_nao_serve_deixa_o_campo_aberto() {
    let mut t = Tela::nova("janela nome", &[("a.txt", "a"), ("B.txt", "b"), ("v1/z.txt", "z")]);
    let antes = t.m.ver();
    let digitar = |t: &mut Tela, de: &str, nome: &str| t.mandar(&format!("clique_em {de}; tecla f2; assenta; tecla ctrl+a; texto {nome}; tecla enter; passa 1"));
    for (nome, motivo) in [
        ("b.TXT", "Já existe um com esse nome"),
        ("V1", "Já existe um com esse nome"),
        ("a/b", "Um nome não pode ter \\ / : * ? \" < > |"),
        ("con.txt", "Esse nome é reservado pelo Windows."),
    ] {
        digitar(&mut t, "a.txt", nome);
        let r = t.a().renomeando.as_ref().unwrap_or_else(|| panic!("aceitou {nome}"));
        assert_eq!((r.erro, r.campo.texto()), (Some(motivo), nome));
        t.mandar("assenta");
        assert!(t.p.textos().contains(&motivo) && t.p.defeitos().is_empty(), "{nome}");
        t.mandar("tecla esc; assenta");
        assert!(t.a().renomeando.is_none() && t.a().trabalhos.is_empty() && t.m.ver() == antes, "{nome}");
    }
    // O mesmo nome, ou nenhum, é desistir.
    for nome in ["a.txt", "a.txt...", "."] {
        digitar(&mut t, "a.txt", nome);
        assert!(t.a().renomeando.is_none() && t.a().trabalhos.is_empty(), "{nome}");
    }
    // O Windows não guarda os pontos do fim. E trocar só as maiúsculas também é renomear.
    for (de, nome, fica) in [("a.txt", "ção 😀.txt..", "ção 😀.txt"), ("v1", "v1.2", "v1.2"), ("B.txt", "b.TXT", "b.TXT")] {
        digitar(&mut t, de, nome);
        t.terminar();
        assert!(t.a().renomeando.is_none() && t.a().erros.is_empty());
        t.esperar(fica, |a| a.a().vista.lista.itens.iter().any(|i| i.nome == fica));
    }
    assert_eq!(t.m.ver(), ["b.TXT=b", "v1.2/", "v1.2/z.txt=z", "ção 😀.txt=a"]);
}
/// Renomear vários numera na ordem em que eles aparecem, com a prévia igual ao que fica no disco, e um Desfazer volta todos.
#[test]
fn renomear_varios_na_ordem_da_lista() {
    let nomes: Vec<String> = (1..=11).map(|k| format!("nota {k}.md")).collect();
    let mut v: Vec<(&str, &str)> = nomes.iter().map(|n| (n.as_str(), n.as_str())).collect();
    v.extend([("álbum.antigo/x.txt", "x"), ("zebra", "sem ponto")]);
    let mut t = Tela::nova("janela varios", &v);
    let antes = t.m.ver();
    t.mandar("tecla ctrl+a; tecla f2; assenta; texto Praia; assenta");
    let previa: Vec<_> = t.p.textos().into_iter().filter(|x| x.starts_with("Praia (")).map(String::from).collect();
    assert_eq!(previa, ["Praia (01)", "Praia (02).md", "Praia (03).md", "Praia (04).md"]);
    assert!(t.p.textos().contains(&"e mais 9") && t.p.defeitos().is_empty());
    t.mandar("tecla enter");
    t.terminar();
    let mut certo: Vec<_> = nomes.iter().enumerate().map(|(k, n)| format!("Praia ({:02}).md={n}", k + 2)).collect();
    certo.extend(["Praia (01)/", "Praia (01)/x.txt=x", "Praia (13)=sem ponto"].map(String::from));
    certo.sort();
    assert_eq!((t.m.ver(), t.aviso()), (certo, "13 itens renomeados".into()));
    t.a().desfazer();
    t.terminar();
    assert_eq!(t.m.ver(), antes);
    // Sem nome, ou com um que não serve, não dá para confirmar.
    for (nome, motivo) in [("tecla delete", "Escreva um nome"), ("texto a?", "Um nome não pode ter \\ / : * ? \" < > |")] {
        t.esperar("ver os nomes de antes", |a| a.a().vista.lista.itens.iter().filter(|i| i.nome.starts_with("nota")).count() == 11);
        t.mandar(&format!("tecla ctrl+a; tecla f2; assenta; {nome}; tecla enter; assenta"));
        assert!(t.p.textos().contains(&motivo) && t.a().trabalhos.is_empty() && matches!(t.a().dialogo, Some(Dialogo::Renomear { .. })));
        t.mandar("tecla esc; assenta");
        assert!(t.a().dialogo.is_none() && t.m.ver() == antes);
    }
}
fn bmp(l: u32, a: u32) -> Vec<u8> {
    let mut v = b"BM".to_vec();
    for x in [54 + l * a * 4, 0, 54, 40, l, a, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] {
        v.extend(x.to_le_bytes());
    }
    v.resize(v.len() + (l * a * 4) as usize, 0x80);
    v
}
/// Espaço abre a imagem grande; as setas pulam o que não é imagem e param nas pontas; Delete vale só para a que está à vista.
#[test]
fn visao_rapida_anda_so_pelas_imagens() {
    let mut t = Tela::nova("janela rapida", &[("a.txt", "a"), ("c.txt", "c"), ("pasta.bmp/x.txt", "x")]);
    for n in ["b.bmp", "d.bmp", "e.bmp"] {
        std::fs::write(t.m.join(n), bmp(40, 30)).unwrap();
    }
    t.esperar("ver as imagens", |a| a.a().vista.lista.itens.len() == 6);
    let ver = |t: &mut Tela| {
        let info = t.p.textos().into_iter().find(|x| x.ends_with(" de 3")).map(|x| x.rsplit(" · ").next().unwrap().to_string());
        (t.a().escolhidos().iter().map(|i| i.nome.clone()).collect::<Vec<_>>().join("+"), info.unwrap_or_default())
    };
    t.mandar("clique_em b.bmp; tecla espaco; assenta");
    assert!(t.a().rapida);
    for (tecla, nome, info) in [("esq", "b.bmp", "1 de 3"), ("dir", "d.bmp", "2 de 3"), ("baixo", "e.bmp", "3 de 3"), ("dir", "e.bmp", "3 de 3"), ("cima", "d.bmp", "2 de 3")] {
        t.mandar(&format!("tecla {tecla}; assenta"));
        assert_eq!(ver(&mut t), (nome.into(), info.into()), "{tecla}");
    }
    t.esperar("ler a imagem", |a| matches!(&a.mostra.pronto, Some(Pronto::Imagem(m)) if (m.l, m.a) == (40.0, 30.0)));
    // Os nomes dos discos são deste PC.
    t.p.da_pessoa = t.a().discos.iter().map(|d| d.nome.clone()).collect();
    assert_eq!((t.p.defeitos(), t.p.cortados()), (vec![], vec![]));
    let antes = t.m.ver();
    t.mandar("tecla delete");
    t.terminar();
    assert!(!t.a().rapida && !t.m.join("d.bmp").exists() && t.m.ver().len() == antes.len() - 1);
    t.a().desfazer();
    t.terminar();
    assert_eq!(t.m.ver(), antes);
    // Um texto não tem o que mostrar, e uma pasta com nome de imagem também não.
    for n in ["a.txt", "pasta.bmp"] {
        t.mandar(&format!("clique_em {n}; tecla espaco; assenta"));
        assert!(!t.a().rapida, "{n}");
    }
}
/// Nomes enormes e uma janela pequena não empurram os botões de uma pergunta para fora da tela.
#[test]
fn as_perguntas_cabem_na_janela() {
    let mut t = Tela::nova("janela perguntas", &[("a.txt", "a")]);
    let comprido = |k: usize| format!("{k} {}.txt", "um nome bem comprido ".repeat(11).trim_end());
    let nomes: Vec<String> = (0..9).map(comprido).collect();
    let alvos = |n: usize| nomes[..n].iter().map(|n| Alvo::so(&Path::new(r"C:\outra").join(n))).collect::<Vec<_>>();
    let conflito = |quantos: usize, sem_lixeira| {
        let pedido = Pedido::Levar { itens: alvos(quantos), para: r"C:\outra".into(), mover: false, conflito: None };
        Dialogo::Conflito(Conflitos { pedido, nomes: nomes[..quantos.min(5)].to_vec(), quantos, sem_lixeira }, Feito::Copiou)
    };
    let trocas = |n: usize| Dialogo::Trocar(nomes[..n].iter().map(|n| Troca { novo: r"C:\outra\novo".into(), antigo: Path::new(r"C:\outra").join(n) }).collect());
    let erros = |m: &str| Dialogo::Erros(nomes.iter().map(|n| (n.clone(), m.into())).collect());
    let windows = "O processo não pode acessar o arquivo porque outro processo está usando uma parte do arquivo.";
    for (l, a) in [(1152, 752), (560, 380)] {
        t.mandar(&format!("tamanho {l} {a}; assenta"));
        for d in [Dialogo::Excluir(alvos(1)), Dialogo::SemLixeira(alvos(1)), Dialogo::Esvaziar(3, 1 << 30), conflito(1, true), conflito(9, false), trocas(1), trocas(2), erros("outro programa está usando"), erros(windows), Dialogo::Fechar] {
            let fecha = matches!(d, Dialogo::Fechar).then(|| t.fingir(Feito::Copiou));
            t.a().perguntar(d);
            t.mandar("passa 600; assenta");
            // A caixa fica no meio da janela: com os botões de baixo inteiros, o resto também está.
            let botoes: Vec<_> = ["Excluir de vez", "Cancelar", "Manter", "Esvaziar", "Manter os dois", "Substituir", "Pular", "Entendi", "Continuar aqui", "Fechar mesmo assim", "Voltar"]
                .into_iter()
                .filter(|n| t.p.tem(n))
                .map(|n| (n, t.p.peca(n).unwrap().0))
                .collect();
            let inteiro = |r: &Ret| r.x >= 0.0 && r.y >= 0.0 && r.x + r.l <= l as f32 && r.y + r.a <= a as f32;
            assert!(!botoes.is_empty() && botoes.iter().all(|b| inteiro(&b.1)), "{l}x{a}: {botoes:?}");
            assert_eq!(t.p.defeitos(), Vec::<String>::new());
            t.a().dialogo = None;
            t.a().trabalhos.clear();
            drop(fecha);
            t.mandar("assenta");
        }
    }
}
