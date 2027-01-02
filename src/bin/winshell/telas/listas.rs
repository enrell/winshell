//! Listas curtas que crescem da barra: o menu de um programa, o da barra e os programas que não couberam.
use super::{busca::pode_admin, chapados, icone_app, realce, Tam};
use crate::{
    acao::Acao,
    estado::{Estado, Painel},
    motor::{janelas::Janela, recentes::Recente, sistema::Energia, Entrada},
};
use winshell::ui::*;

#[derive(Clone, Debug, PartialEq)]
enum Fazer {
    Agir(Acao),
    Abrir(Entrada, bool),
    Fixar(Entrada, bool),
    Janela(isize),
    Recente(Entrada, Recente),
    Programa(String),
    Energia(Energia),
    /// Quais ícones da bandeja ficam na barra.
    Bandeja,
}
#[derive(Clone, Debug, PartialEq)]
enum Linha {
    Titulo(&'static str),
    Divisa,
    Item { icone: Option<&'static str>, faixa: Option<Cor>, nome: String, cor: Option<Cor>, marcado: bool, fecha: Option<isize>, faz: Fazer },
    Programa(Entrada, usize),
}
impl Linha {
    fn alto(&self) -> f32 {
        match self {
            Linha::Titulo(_) => 28.0,
            Linha::Divisa => 11.0,
            Linha::Item { .. } => 36.0,
            Linha::Programa(..) => 48.0,
        }
    }
    /// A peça da linha `i`, para quem recebe o foco. Não depende de ela estar à vista.
    fn id(&self, i: usize) -> Option<Id> {
        match self {
            Linha::Titulo(_) | Linha::Divisa => None,
            Linha::Item { nome, .. } => Some(id(("curta", i, nome))),
            Linha::Programa(a, _) => Some(id(("curta", &a.chave))),
        }
    }
}
fn item(icone: &'static str, nome: impl Into<String>, faz: Fazer) -> Linha {
    Linha::Item { icone: Some(icone), faixa: None, nome: nome.into(), cor: None, marcado: false, fecha: None, faz }
}
fn alto(l: &[Linha]) -> f32 {
    l.iter().map(Linha::alto).sum::<f32>() + 16.0
}

// O menu de um programa ----------------------------------------------------------------------------------------------------
fn do_programa(e: &Estado, chave: &str) -> Vec<Linha> {
    let Some(v) = e.vaga(chave) else { return vec![] };
    let a = &v.app;
    // Os recentes chegam de outra linha, com o menu já aberto. Ficam na ponta para onde ele cresce: as outras linhas não saem do lugar.
    let mut recentes = vec![];
    if let Some(r) = e.do_programa.get(chave).filter(|r| !r.is_empty()) {
        recentes.push(Linha::Titulo(t!("Recent")));
        recentes.extend(r.iter().map(|r| Linha::Item {
            icone: None,
            faixa: Some(chapados::cor_do_arquivo(&r.caminho)),
            nome: r.nome.clone(),
            cor: None,
            marcado: false,
            fecha: None,
            faz: Fazer::Recente(a.clone(), r.clone()),
        }));
    }
    let mut l = vec![];
    if e.de_baixo {
        l.append(&mut recentes);
    }
    if v.janelas.len() > 1 {
        l.push(Linha::Titulo(t!("Windows|open")));
        l.extend(v.janelas.iter().take(10).map(|j: &Janela| Linha::Item {
            icone: None,
            faixa: None,
            nome: j.titulo.clone(),
            cor: None,
            marcado: j.h == e.frente,
            fecha: Some(j.h),
            faz: Fazer::Janela(j.h),
        }));
    }
    if !l.is_empty() {
        l.push(Linha::Divisa);
    }
    l.push(item(
        if v.janelas.is_empty() { ic::ABRIR_FORA } else { ic::MAIS },
        if v.janelas.is_empty() { t!("Open") } else { t!("Open another") },
        Fazer::Abrir(a.clone(), false),
    ));
    if pode_admin(a) {
        l.push(item(ic::ESCUDO, t!("Open as administrator"), Fazer::Abrir(a.clone(), true)));
    }
    if a.chave.contains(r":\") {
        l.push(item(ic::PASTA, t!("File location"), Fazer::Agir(Acao::Pasta(a.chave.clone()))));
    }
    let fixo = e.e_fixo(chave);
    l.push(item(ic::FIXAR, if fixo { t!("Unpin from bar") } else { t!("Pin to bar") }, Fazer::Fixar(a.clone(), !fixo)));
    let n = v.janelas.len();
    if n > 0 {
        l.push(Linha::Divisa);
        l.push(Linha::Item {
            icone: Some(ic::FECHAR),
            faixa: None,
            nome: if n == 1 { t!("Close window").into() } else { tf!("Close all {n} windows", n) },
            cor: Some(Cor::hex(0xff8a8e)),
            marcado: false,
            fecha: None,
            faz: Fazer::Agir(Acao::Fechar(v.janelas.iter().map(|j| j.h).collect())),
        });
    }
    if !recentes.is_empty() {
        l.push(Linha::Divisa);
        l.append(&mut recentes);
    }
    l
}
pub fn tamanho_programa(_: &Quadro, e: &Estado, c: &str) -> (f32, f32) {
    (292.0, 52.0 + alto(&do_programa(e, c)))
}
pub fn programa(q: &mut Quadro, e: &mut Estado, r: Ret, chave: &str) {
    // O programa pode ter fechado e sumido da barra com o menu aberto.
    let Some(v) = e.vaga(chave).cloned() else {
        e.fechar_painel();
        return;
    };
    let t = q.t;
    let mut d = r;
    let c = d.topo(52.0);
    icone_app(q, e, &v.app, ret(c.x + 16.0, c.y + 12.0, 32.0, 32.0), Tam::Barra);
    q.d.texto(ret(c.x + 60.0, c.y + 4.0, c.l - 76.0, 48.0), &v.app.nome, &Estilo::novo(15.0).negrito(), t.texto);
    let l = do_programa(e, chave);
    lista(q, e, d, &l);
}
// O da barra -----------------------------------------------------------------------------------------------------------------
fn da_barra(e: &Estado) -> Vec<Linha> {
    let mut l = vec![
        item(ic::ORDENAR, t!("Task manager"), Fazer::Agir(Acao::Gerenciador)),
        item(ic::PAINEL, t!("Arrange the bar"), Fazer::Agir(Acao::Ajustes("barra"))),
        item(ic::AJUSTES, t!("Settings"), Fazer::Agir(Acao::Ajustes("aparencia"))),
        item(ic::COMPUTADOR, t!("Show desktop"), Fazer::Agir(Acao::AreaDeTrabalho)),
    ];
    // Com todos os ícones na barra não há a seta que leva à escolha.
    let (na_barra, escondidos) = e.icones_da_bandeja();
    if na_barra.len() + escondidos.len() > 0 && e.barra.lados.iter().flatten().any(|m| m == "bandeja") {
        l.push(item(ic::EDITAR, t!("Choose which stay on the bar"), Fazer::Bandeja));
    }
    l.extend([
        Linha::Divisa,
        Linha::Item {
            icone: Some(ic::ABAIXO),
            faixa: None,
            nome: t!("Hide the bar automatically").into(),
            cor: None,
            marcado: e.ap.barra_esconde,
            fecha: None,
            faz: Fazer::Agir(Acao::Esconder(!e.ap.barra_esconde)),
        },
        Linha::Titulo(t!("Way of using windows")),
    ]);
    l.extend(winshell::rolagem::Modo::TODOS.into_iter().map(|m| Linha::Item {
        icone: Some(match m {
            winshell::rolagem::Modo::Rolar => ic::LISTA,
            winshell::rolagem::Modo::Lado => ic::GRADE,
            winshell::rolagem::Modo::Mac => ic::PAINEL,
            winshell::rolagem::Modo::Soltas => ic::JANELA,
        }),
        faixa: None,
        nome: m.nome().into(),
        cor: None,
        marcado: e.modo == m,
        fecha: None,
        faz: Fazer::Agir(Acao::Jeito(m)),
    }));
    l.extend([Linha::Divisa, item(ic::SAIR, t!("Quit winshell"), Fazer::Agir(Acao::Sair))]);
    l
}
pub fn tamanho_barra(e: &Estado) -> (f32, f32) {
    (280.0, alto(&da_barra(e)))
}
// O do sistema, no jeito macOS ------------------------------------------------------------------------------------------------
fn do_sistema() -> Vec<Linha> {
    let energia = |i, x: Energia| item(i, x.nome(), Fazer::Energia(x));
    vec![
        item(ic::AJUSTES, t!("Settings"), Fazer::Agir(Acao::Ajustes("aparencia"))),
        item(ic::PAINEL, t!("Dock and windows"), Fazer::Agir(Acao::Ajustes("janelas"))),
        item(ic::ORDENAR, t!("Task manager"), Fazer::Agir(Acao::Gerenciador)),
        Linha::Divisa,
        item(ic::GRADE, t!("Every open window"), Fazer::Agir(Acao::Faixa(winshell::atalhos::Fixo::Todas))),
        item(ic::COMPUTADOR, t!("Show desktop"), Fazer::Agir(Acao::AreaDeTrabalho)),
        Linha::Divisa,
        energia(ic::LUA, Energia::Suspender),
        energia(ic::ATUALIZAR, Energia::Reiniciar),
        energia(ic::ENERGIA, Energia::Desligar),
        Linha::Divisa,
        energia(ic::CADEADO, Energia::Bloquear),
        energia(ic::SAIR, Energia::Sair),
    ]
}
pub fn tamanho_sistema(_: &Estado) -> (f32, f32) {
    (260.0, alto(&do_sistema()))
}
pub fn sistema(q: &mut Quadro, e: &mut Estado, r: Ret) {
    lista(q, e, r, &do_sistema());
}
pub fn barra(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let l = da_barra(e);
    lista(q, e, r, &l);
}
// Os que não couberam ----------------------------------------------------------------------------------------------------------
fn do_excesso(e: &Estado) -> Vec<Linha> {
    e.sobram.iter().filter_map(|c| e.vaga(c)).map(|v| Linha::Programa(v.app.clone(), v.janelas.len())).collect()
}
pub fn tamanho_excesso(e: &Estado) -> (f32, f32) {
    (300.0, alto(&do_excesso(e)))
}
pub fn excesso(q: &mut Quadro, e: &mut Estado, r: Ret) {
    let l = do_excesso(e);
    if l.is_empty() {
        e.fechar_painel();
        return;
    }
    lista(q, e, r, &l);
}

/// Desenha as linhas, com rolagem se não couberem. Setas andam, Enter escolhe.
fn lista(q: &mut Quadro, e: &mut Estado, r: Ret, l: &[Linha]) {
    let t = q.t;
    let k = id("lista curta");
    let r = r.recuar_xy(0.0, 8.0);
    let total = alto(l) - 16.0;
    let y0 = q.rolar(k, r, total);
    q.recortar(r);
    let mut y = r.y - y0;
    let mut feito = None;
    let mut ids = vec![];
    let raio = t.raio(8.0);
    for (i, x) in l.iter().enumerate() {
        let c = ret(r.x + 8.0, y, r.l - 16.0, x.alto());
        y += c.a;
        let k = x.id(i).unwrap_or(0);
        if k != 0 {
            ids.push((k, y0 + c.y - r.y, c.a));
        }
        if c.base() < r.y - 40.0 || c.y > r.base() + 40.0 {
            continue;
        }
        let mut d = c.recuar_xy(12.0, 0.0);
        match x {
            Linha::Titulo(n) => q.d.texto(d, n, &Estilo::novo(12.0).forte(), t.fraco),
            Linha::Divisa => q.d.ret(ret(d.x, c.meio().1, d.l, 1.0), t.divisa),
            Linha::Item { icone, faixa, nome, cor, marcado, fecha, faz } => {
                let s = q.tocar(k, c, Papel::Item, nome);
                realce(q, &s, raio);
                if s.foco && e.por_teclas {
                    super::anel(q, c, raio);
                }
                let tinta = cor.unwrap_or(t.texto);
                if let Some(i) = icone {
                    q.d.icone(i, d.esq(18.0), 18.0, tinta);
                    d.esq(12.0);
                }
                if let Some(f) = faixa {
                    q.d.caixa(d.esq(6.0).centro(6.0, 20.0), 3.0, *f);
                    d.esq(10.0);
                }
                if let Some(h) = fecha {
                    let b = d.dir(28.0).centro(28.0, 28.0).mover(8.0, 0.0);
                    let x = q.tocar(id(("curta fecha", h)), b, Papel::Botao, &tf!("Close {nome}", nome));
                    realce(q, &x, raio);
                    q.d.icone(ic::FECHAR, b, 14.0, t.fraco);
                    if x.clicou || s.do_meio {
                        e.agir(Acao::Fechar(vec![*h]));
                    }
                }
                if *marcado {
                    q.d.icone(ic::CERTO, d.dir(20.0), 16.0, t.destaque);
                }
                q.d.texto(d, nome, &if *marcado && fecha.is_some() { Estilo::novo(14.0).forte() } else { Estilo::novo(14.0) }, tinta);
                if s.clicou {
                    feito = Some(faz.clone());
                }
            }
            Linha::Programa(a, n) => {
                let s = q.tocar(k, c, Papel::Item, &a.nome);
                realce(q, &s, raio);
                if s.foco && e.por_teclas {
                    super::anel(q, c, raio);
                }
                let i = d.esq(32.0).centro(32.0, 32.0);
                icone_app(q, e, a, i, Tam::Barra);
                d.esq(12.0);
                if *n > 0 {
                    let l = (*n).min(4) as f32 * 9.0;
                    let m = d.dir(l + 4.0);
                    for j in 0..(*n).min(4) {
                        q.d.circulo((m.x + 6.0 + j as f32 * 9.0, m.meio().1), 3.0, t.texto);
                    }
                }
                q.d.texto(d, &a.nome, &Estilo::novo(14.0), t.texto);
                if s.clicou {
                    feito = Some(Fazer::Programa(a.chave.clone()));
                }
                if s.do_meio {
                    feito = Some(Fazer::Abrir(a.clone(), false));
                }
                if s.direito {
                    let casa = e.ancoras.get("#mais").copied();
                    if let Some(c) = casa {
                        e.ancoras.insert(a.chave.clone(), c);
                    }
                    e.abrir_painel(Painel::Programa(a.chave.clone()));
                }
            }
        }
    }
    q.soltar();
    q.barra_rolagem(k, r);
    // Com a tecla segurada, a linha pedida por último pode ainda não ter aparecido.
    let i = ids.iter().position(|x| x.0 == q.foco_pedido());
    let n = ids.len();
    let vai = if n == 0 {
        None
    } else if q.tecla(Tecla::BAIXO, Mods::NADA) {
        Some(i.map_or(0, |i| (i + 1) % n))
    } else if q.tecla(Tecla::CIMA, Mods::NADA) {
        Some(i.map_or(n - 1, |i| (i + n - 1) % n))
    } else {
        None
    };
    if let Some((k2, y, a)) = vai.map(|i| ids[i]) {
        q.focar(k2);
        q.mostrar_na_rolagem(k, y, a);
    }
    let Some(f) = feito else { return };
    if f == Fazer::Bandeja {
        e.abrir_painel(Painel::Bandeja);
        e.escolhendo = true;
        return;
    }
    // Desligar e reiniciar pedem confirmação no lançador, que é onde ela já existe.
    if let Fazer::Energia(x) = f {
        if x.fecha_programas() {
            e.abrir_painel(Painel::Iniciar);
            e.iniciar.confirmar = Some(x);
        } else {
            e.agir(Acao::Energia(x));
            e.fechar_painel();
        }
        return;
    }
    let fecha = !matches!(f, Fazer::Agir(Acao::Esconder(_)));
    match f {
        Fazer::Agir(a) => {
            let volta = matches!(a, Acao::Fechar(_));
            e.agir(a);
            if volta {
                e.agir(Acao::Devolver);
            }
        }
        Fazer::Abrir(a, admin) => e.abrir_app(&a, admin),
        Fazer::Fixar(a, sim) => {
            e.fixar(&a, sim);
            e.agir(Acao::Devolver);
        }
        Fazer::Janela(h) => e.agir(Acao::Trazer(h)),
        Fazer::Recente(a, r) => {
            e.contar_entrada(&a);
            e.agir(if a.chave.contains(r":\") {
                Acao::AbrirCom(a.chave, format!("\"{}\"", r.caminho))
            } else {
                Acao::Abrir { alvo: r.caminho, admin: false }
            });
        }
        Fazer::Programa(c) => e.acionar(&c),
        Fazer::Energia(_) | Fazer::Bandeja => {}
    }
    if fecha {
        e.fechar_painel();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn tem(l: &[Linha], n: &str) -> bool {
        l.iter().any(|l| matches!(l, Linha::Item { nome, .. } if nome == n))
    }
    #[test]
    fn menu_do_programa() {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        let l = do_programa(&e, "nav");
        assert!(tem(&l, "Fechar as 3 janelas") && tem(&l, "Abrir outra") && tem(&l, "Tirar da barra"));
        e.janelas.clear();
        e.montar();
        let l = do_programa(&e, "nav");
        assert!(tem(&l, "Abrir") && !tem(&l, "Fechar janela"));
        assert!(do_programa(&e, "nada").is_empty());
    }
    #[test]
    fn menu_da_barra() {
        let e = Estado::novo(false, true);
        assert_eq!(alto(&da_barra(&e)), tamanho_barra(&e).1);
        assert!(tem(&da_barra(&e), "Sair do winshell"));
    }
    /// O que sobrou da barra, na ordem dela. Quem fechou com o menu aberto só some da lista.
    #[test]
    fn o_excesso_lista_o_que_existe() {
        let mut e = Estado::novo(false, true);
        crate::amostra::por(&mut e);
        let chaves: Vec<String> = e.vagas.iter().map(|v| v.app.chave.clone()).collect();
        e.sobram = vec![chaves[2].clone(), "fechou".into(), chaves[0].clone()];
        let l = do_excesso(&e);
        assert_eq!(l.len(), 2);
        for (linha, i) in l.iter().zip([2, 0]) {
            assert!(matches!(linha, Linha::Programa(a, n) if a.chave == chaves[i] && *n == e.vagas[i].janelas.len()));
        }
        assert!(tamanho_excesso(&e).1 > alto(&l[..1]));
        e.sobram.clear();
        assert!(do_excesso(&e).is_empty());
    }
    /// Cada modo de desligar aparece uma vez, longe dos itens comuns.
    #[test]
    fn o_menu_do_sistema_tem_toda_a_energia() {
        let l = do_sistema();
        let energia: Vec<usize> = (0..l.len()).filter(|i| matches!(l[*i], Linha::Item { faz: Fazer::Energia(_), .. })).collect();
        assert_eq!(energia.len(), super::super::busca::ENERGIA.len());
        let primeira = energia[0];
        assert!(matches!(l[primeira - 1], Linha::Divisa) && energia.iter().all(|i| *i >= primeira));
        for x in super::super::busca::ENERGIA {
            assert!(tem(&l, x.nome()), "{}", x.nome());
        }
    }
}
