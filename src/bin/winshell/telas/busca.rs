//! O que o lançador lista: contas, janelas abertas, aplicativos, ajustes e energia, e o que dá para fazer com cada um.
use super::{chapados, icone_app, Tam};
use crate::{
    acao::Acao,
    estado::{Estado, Modo},
    motor::{
        apps,
        contas::{self, Resultado},
        tempo,
        janelas::Janela,
        paginas::{self, Pagina},
        sistema::Energia,
        Entrada,
    },
};
use winshell::ui::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Conta(Resultado),
    App(Entrada),
    Ajuste(Pagina),
    /// A janela e o nome do programa dela.
    Janela(Janela, Entrada),
    Energia(Energia),
}
impl Item {
    pub fn chave(&self) -> String {
        match self {
            Item::Conta(_) => "conta".into(),
            Item::App(a) => a.abrir.clone(),
            Item::Ajuste(p) => p.alvo.into(),
            Item::Janela(j, _) => format!("janela {}", j.h),
            Item::Energia(x) => format!("energia {}", x.nome()),
        }
    }
    pub fn nome(&self) -> &str {
        match self {
            Item::Conta(r) => &r.mostra,
            Item::App(a) => &a.nome,
            Item::Ajuste(p) => t!(p.nome),
            Item::Janela(j, _) => &j.titulo,
            Item::Energia(x) => x.nome(),
        }
    }
    /// O que é, em poucas palavras.
    pub fn tipo(&self) -> String {
        match self {
            Item::Conta(r) => r.descricao.clone(),
            Item::App(_) => t!("App").into(),
            Item::Janela(_, a) => tf!("Open · {}"; a.nome),
            Item::Energia(_) => t!("Power").into(),
            Item::Ajuste(p) => if p.nossa { t!("Setting") } else { t!("Windows setting") }.into(),
        }
    }
}
/// O que dá para fazer com um item, no detalhe, no menu do botão direito ou pelo teclado.
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Abrir(Entrada, bool),
    Barra(Entrada, bool),
    Menu(Entrada, bool),
    Pasta(String),
    Pagina(Pagina),
    Copiar(String),
    Energia(Energia),
    Trazer(isize),
    Fechar(isize),
}

/// Além disso é ruído: quem não achou escreve mais uma letra.
const RESULTADOS: usize = 24;
pub const ENERGIA: [Energia; 5] = [Energia::Bloquear, Energia::Suspender, Energia::Sair, Energia::Reiniciar, Energia::Desligar];
/// Da usada há menos tempo para a mais antiga: a segunda é a de antes, e Enter volta para ela.
fn janelas(e: &Estado) -> Vec<Item> {
    let mut l: Vec<&Janela> = e.janelas.iter().collect();
    l.sort_by_key(|j| j.z);
    l.into_iter().filter_map(|j| Some(Item::Janela(j.clone(), e.vaga(&j.chave)?.app.clone()))).collect()
}
/// Sem nada escrito: os fixados e depois todos os aplicativos, dos mais usados para os menos.
fn aplicativos(e: &Estado) -> Vec<Item> {
    let f = e.do_menu();
    let resto = e.mais_usados().into_iter().map(|x| x.1).filter(|a| f.iter().all(|x| x.chave != a.chave));
    f.iter().chain(resto).map(|a| Item::App(a.clone())).collect()
}
/// Quanto o hábito soma: as primeiras vezes contam muito, e nunca passa de `teto`.
fn habito(vezes: f32, teto: f32) -> f32 {
    teto * (1.0 - 0.75f32.powf(vezes))
}
/// Junta tudo do mais provável para o menos: quanto o nome combina, quanto você usa e o que já escolheu com esse texto. Um ajuste só passa na
/// frente de um programa quando o nome dele combina bem mais, ou quando é o que você costuma abrir.
pub fn juntar(e: &Estado) -> Vec<Item> {
    let t = e.iniciar.campo.texto().trim();
    let q = apps::simples(t);
    let combina = |i: &Item| match i {
        Item::Janela(j, a) => apps::pontos(&j.titulo, &q).max(apps::pontos(&a.nome, &q)),
        i => apps::pontos(i.nome(), &q),
    };
    let so = |l: Vec<Item>| {
        if t.is_empty() {
            return l;
        }
        let mut v: Vec<(u32, Item)> = l.into_iter().map(|i| (combina(&i), i)).filter(|x| x.0 > 0).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|x| x.1).collect()
    };
    match e.iniciar.modo {
        Modo::Janelas => return so(janelas(e)),
        Modo::Energia => return so(ENERGIA.map(Item::Energia).to_vec()),
        Modo::Tudo if t.is_empty() => return aplicativos(e),
        Modo::Tudo => {}
    }
    let hoje = tempo::agora().data.dias();
    let escolha = |i: &Item| habito(e.habito.escolha(&q, &i.chave(), hoje) * 1.5, 60.0);
    let mut v: Vec<(f32, Item)> = vec![];
    if let Some(r) = contas::calcular(t) {
        v.push((1000.0, Item::Conta(r)));
    }
    for a in &e.catalogo {
        let n = apps::combina(&a.nome, &q);
        if n > 0 {
            let i = Item::App(a.clone());
            // Achado só no meio de uma palavra, o uso pesa menos: "t" é Terminal antes de Settings.
            let p = n as f32 + habito(e.habito.uso(&a.abrir, hoje), if n > 40 { 45.0 } else { 25.0 }) + escolha(&i);
            v.push((if apps::acessorio(a) { p * 0.4 } else { p }, i));
        }
    }
    let mut p: Vec<_> = paginas::TODAS.iter().map(|p| (paginas::pontos(p, &q), p)).filter(|x| x.0 > 0).collect();
    p.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.extend(p.into_iter().take(6).map(|(n, p)| {
        let i = Item::Ajuste(*p);
        (n as f32 - if p.nossa { 15.0 } else { 30.0 } + escolha(&i), i)
    }));
    // Uma letra só combina com quase todo título e quase toda ordem.
    if q.chars().count() >= 3 {
        let j = janelas(e).into_iter().filter_map(|i| {
            let Item::Janela(j, a) = &i else { return None };
            let (t, n) = (apps::pontos(&j.titulo, &q) as f32 - 35.0, apps::combina(&a.nome, &q) as f32 - 15.0);
            Some((t.max(n), i))
        });
        v.extend(j.filter(|x| x.0 > 0.0).take(5));
        v.extend(ENERGIA.map(Item::Energia).into_iter().map(|i| (combina(&i) as f32 - 5.0, i)).filter(|x| x.0 > 0.0));
    }
    // Na mesma pontuação fica a ordem de cima: programas, ajustes, janelas e energia.
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.truncate(RESULTADOS);
    v.into_iter().map(|x| x.1).collect()
}
/// Nome, atalho e pedido de cada ação. A primeira é a do Enter; a segunda, quando tem atalho, a do Ctrl+Enter.
pub fn acoes(e: &Estado, i: &Item) -> Vec<(String, &'static str, Pedido)> {
    match i {
        Item::Conta(r) => vec![(t!("Copy result").into(), "Enter", Pedido::Copiar(r.copia.clone()))],
        Item::Ajuste(p) => vec![(t!("Open").into(), "Enter", Pedido::Pagina(*p))],
        Item::Janela(j, _) => vec![(t!("Bring to front").into(), "Enter", Pedido::Trazer(j.h)), (t!("Close").into(), "Shift+Delete", Pedido::Fechar(j.h))],
        Item::Energia(x) => vec![(x.nome().into(), "Enter", Pedido::Energia(*x))],
        Item::App(a) => {
            let mut v = vec![(t!("Open").to_string(), "Enter", Pedido::Abrir(a.clone(), false))];
            if pode_admin(a) {
                v.push((t!("As administrator").into(), "Ctrl+Enter", Pedido::Abrir(a.clone(), true)));
            }
            if a.chave.contains(r":\") {
                v.push((t!("File location").into(), "", Pedido::Pasta(a.chave.clone())));
            }
            let (b, m) = (e.e_fixo(&a.chave), e.no_menu(&a.chave));
            v.push((if b { t!("Unpin from bar") } else { t!("Pin to bar") }.into(), "", Pedido::Barra(a.clone(), !b)));
            v.push((if m { t!("Remove from top of list") } else { t!("Put at top of list") }.into(), "", Pedido::Menu(a.clone(), !m)));
            v
        }
    }
}
/// Aplicativos da loja não rodam como administrador.
pub fn pode_admin(a: &Entrada) -> bool {
    !a.abrir.contains('!') && !a.chave.contains('!')
}
/// Faz o pedido. O que abre algo fecha o menu; fixar deixa aberto.
pub fn pedir(e: &mut Estado, p: Pedido) {
    // O texto que levou até aqui: da próxima vez, este vem primeiro.
    let q = apps::simples(e.iniciar.campo.texto().trim());
    let item = match &p {
        Pedido::Abrir(a, _) => Some(a.abrir.clone()),
        Pedido::Pagina(p) => Some(p.alvo.to_string()),
        _ => None,
    };
    if let Some(i) = item.filter(|_| !q.is_empty() && e.iniciar.modo == Modo::Tudo) {
        e.habito.escolheu(&q, &i, tempo::agora().data.dias());
        e.guardar_habito();
    }
    let fecha = !matches!(p, Pedido::Barra(..) | Pedido::Menu(..) | Pedido::Copiar(_) | Pedido::Energia(_) | Pedido::Fechar(_));
    match p {
        Pedido::Abrir(a, admin) => e.abrir_app(&a, admin),
        Pedido::Barra(a, sim) => e.fixar(&a, sim),
        Pedido::Menu(a, sim) => {
            e.fixar_no_menu(&a, sim);
            e.juntar_busca();
        }
        Pedido::Trazer(h) => e.agir(Acao::Trazer(h)),
        Pedido::Fechar(h) => e.agir(Acao::Fechar(vec![h])),
        Pedido::Pasta(c) => e.agir(Acao::Pasta(c)),
        Pedido::Pagina(p) => e.agir(Acao::Pagina(p)),
        Pedido::Copiar(t) => {
            e.agir(Acao::Copiar(t));
            e.iniciar.copiou = Some(e.agora);
        }
        Pedido::Energia(x) => {
            if x.fecha_programas() {
                e.iniciar.confirmar = Some(x);
            } else {
                e.agir(Acao::Energia(x));
                e.fechar_painel();
            }
        }
    }
    if fecha {
        e.fechar_painel();
    }
}

/// Ícone de um item.
pub fn icone(q: &mut Quadro, e: &mut Estado, i: &Item, r: Ret) {
    match i {
        Item::App(a) | Item::Janela(_, a) => icone_app(q, e, a, r, Tam::Grade),
        Item::Conta(_) => chapados::desenhar(q.d, &q.t, &chapados::CONTA, r),
        Item::Ajuste(p) => chapados::desenhar(q.d, &q.t, if p.nossa { &chapados::AJUSTE } else { &chapados::AJUSTES }, r),
        Item::Energia(x) => {
            let (d, c) = match x {
                Energia::Bloquear => (ic::CADEADO, AMARELO),
                Energia::Suspender => (ic::LUA, VIOLETA),
                Energia::Sair => (ic::SAIR, AZUL),
                Energia::Reiniciar => (ic::ATUALIZAR, VERDE),
                Energia::Desligar => (ic::ENERGIA, CORAL),
            };
            q.d.caixa(r, q.t.raio(r.l * 0.25), c);
            q.d.icone(d, r, r.l * 0.6, TINTA);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn nomes(t: &str) -> Vec<String> {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        e.iniciar.campo.por(t);
        e.rebuscar();
        e.iniciar.itens.iter().map(|i| i.nome().to_string()).collect()
    }
    #[test]
    fn mistura_na_ordem_certa() {
        let v = nomes("t");
        assert_eq!(v[..2], ["Terminal", "Tasks"].map(String::from));
        assert!(v.contains(&"Tela".to_string()));
        assert_eq!(nomes("12*3,5")[0], "42");
        assert_eq!(nomes("calc")[0], "Calculator");
        // Arquivos se procuram no explorador.
        assert!(nomes("mount").is_empty());
        assert!(nomes("qqqq").is_empty());
    }
    fn com_mouse() -> Estado {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        for n in ["Lan Mouse", "Uninstall Mouse Tool"] {
            e.catalogo.push(Entrada { chave: n.to_lowercase(), nome: n.into(), abrir: n.into() });
        }
        e
    }
    fn com(e: &mut Estado, t: &str) -> Vec<String> {
        e.iniciar.campo.por(t);
        e.rebuscar();
        e.iniciar.itens.iter().map(|i| i.nome().to_string()).collect()
    }
    /// O programa que você abre vem antes da página do Windows que tem o nome igual ao que foi digitado.
    #[test]
    fn o_que_voce_usa_vem_primeiro() {
        let mut e = com_mouse();
        assert_eq!(com(&mut e, "mouse")[0], "Mouse");
        e.contar_uso("Lan Mouse");
        assert_eq!(com(&mut e, "mouse"), ["Lan Mouse", "Mouse", "Uninstall Mouse Tool"]);
        assert_eq!(com(&mut e, "lanmouse")[0], "Lan Mouse");
        // E nem muito uso esconde o que você digitou por inteiro.
        assert_eq!(com(&mut e, "som")[0], "Som");
    }
    /// Escolher a página ensina: com o mesmo texto ela passa a vir primeiro, e volta a perder se você mudar de ideia.
    #[test]
    fn aprende_com_a_escolha() {
        let mut e = com_mouse();
        e.contar_uso("Lan Mouse");
        com(&mut e, "mouse");
        let p = *paginas::TODAS.iter().find(|p| p.alvo == "ms-settings:mousetouchpad").unwrap();
        pedir(&mut e, Pedido::Pagina(p));
        assert_eq!(com(&mut e, "mouse")[0], "Mouse");
        assert_eq!(com(&mut e, "lan")[0], "Lan Mouse");
        let a = e.catalogo.iter().find(|a| a.nome == "Lan Mouse").unwrap().clone();
        for _ in 0..2 {
            com(&mut e, "mouse");
            pedir(&mut e, Pedido::Abrir(a.clone(), false));
        }
        assert_eq!(com(&mut e, "mouse")[0], "Lan Mouse");
    }
    #[test]
    fn modos_do_lancador() {
        use crate::estado::Modo;
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        e.abrir_lancador(Modo::Janelas);
        assert!(e.iniciar.itens.len() == 6 && e.iniciar.itens.iter().all(|i| matches!(i, Item::Janela(..))));
        // Também pelo nome do programa.
        e.iniciar.campo.por("brows");
        e.rebuscar();
        assert_eq!(e.iniciar.itens.len(), 3);
        e.abrir_lancador(Modo::Energia);
        assert_eq!(e.iniciar.itens.len(), 5);
        // Vazio: todos os aplicativos, sem repetir.
        e.abrir_lancador(Modo::Tudo);
        let mut c: Vec<_> = e.iniciar.itens.iter().map(Item::chave).collect();
        c.sort();
        let n = c.len();
        c.dedup();
        assert!(n >= e.catalogo.len() && n == c.len());
        assert!(nomes("desl").contains(&"Desligar".to_string()));
        assert!(!nomes("de").contains(&"Desligar".to_string()));
    }
}
