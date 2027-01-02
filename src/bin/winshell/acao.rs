//! Tudo o que mexe no Windows, em um lugar só. As telas só pedem; `executar` roda depois do quadro, com o estado livre, e nunca nos
//! testes com roteiro.
use crate::{
    estado::{self, Estado},
    motor::{
        aparelhos, apps, areas, avisos, janelas, midia,
        paginas::Pagina,
        plugins,
        sistema::{self, Energia},
        som,
    },
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};
use winshell::{
    atalhos::Fixo,
    ui::{Aparencia, Punho},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Abrir {
        alvo: String,
        admin: bool,
    },
    AbrirCom(String, String),
    Pasta(String),
    Pagina(Pagina),
    Copiar(String),
    /// Abre ou fecha o painel do histórico de cópias.
    Copias,
    Trazer(isize),
    Minimizar(isize),
    Fechar(Vec<isize>),
    Energia(Energia),
    Gerenciador,
    Ajustes(&'static str),
    /// A janela que conta da versão nova e pergunta.
    Atualizar,
    AreaDeTrabalho,
    Sair,
    /// Esconder a barra sozinha, ou deixá-la fixa.
    Esconder(bool),
    Vidro(bool),
    Volume(f32),
    Mudo(bool),
    Canal(String, Option<f32>, Option<bool>),
    Saida(String),
    Brilho(f32),
    Bluetooth(bool),
    Midia(midia::Comando),
    Icone {
        dono: isize,
        id: u32,
        direito: bool,
    },
    /// Da área de trabalho atual para outra.
    Area(usize, usize),
    NovaArea,
    /// O mesmo que o atalho faria nas janelas roláveis.
    Faixa(Fixo),
    /// Outro jeito de usar as janelas, na hora.
    Jeito(winshell::rolagem::Modo),
    FecharArea,
    /// Um clique em um plugin: quem e o comando.
    Plugin(String, String),
    PluginJa(String),
    TirarAvisos(Vec<u32>),
    Guardar(&'static str, String),
    /// Leva o teclado de volta à janela de antes.
    Devolver,
}
impl Acao {
    /// Aparece nos testes, no lugar do que seria feito.
    pub fn nome(&self) -> &'static str {
        match self {
            Acao::Abrir { admin: true, .. } => "abrir como administrador",
            Acao::Abrir { .. } => "abrir",
            Acao::AbrirCom(..) => "abrir com argumento",
            Acao::Pasta(_) => "mostrar na pasta",
            Acao::Pagina(_) => "abrir página de ajustes",
            Acao::Copiar(_) => "copiar",
            Acao::Copias => "o que você copiou",
            Acao::Trazer(_) => "trazer janela",
            Acao::Minimizar(_) => "minimizar",
            Acao::Fechar(_) => "fechar janelas",
            Acao::Energia(e) => e.nome(),
            Acao::Gerenciador => "gerenciador de tarefas",
            Acao::Ajustes(_) => "ajustes",
            Acao::Atualizar => "janela de atualização",
            Acao::AreaDeTrabalho => "área de trabalho",
            Acao::Sair => "sair do winshell",
            Acao::Esconder(_) => "esconder sozinha",
            Acao::Vidro(_) => "vidro",
            Acao::Volume(_) => "volume",
            Acao::Mudo(_) => "mudo",
            Acao::Canal(..) => "volume do programa",
            Acao::Saida(_) => "trocar saída de som",
            Acao::Brilho(_) => "brilho",
            Acao::Bluetooth(_) => "bluetooth",
            Acao::Midia(_) => "música",
            Acao::Icone { .. } => "clique na bandeja",
            Acao::Area(..) => "trocar de área",
            Acao::NovaArea => "nova área",
            Acao::Faixa(f) => f.nome(),
            Acao::Jeito(m) => m.nome(),
            Acao::FecharArea => "fechar área",
            Acao::Plugin(..) => "clique no plugin",
            Acao::PluginJa(_) => "atualizar plugin",
            Acao::TirarAvisos(_) => "tirar avisos",
            Acao::Guardar(..) => "guardar escolha",
            Acao::Devolver => "devolver o teclado",
        }
    }
}

/// Brilho pedido e ainda não mandado ao monitor.
static PEDIDO: AtomicU32 = AtomicU32::new(NENHUM);
const NENHUM: u32 = u32::MAX;
fn aparencia(f: impl FnOnce(&mut Aparencia)) {
    let mut a = Aparencia::ler();
    f(&mut a);
    a.gravar();
}
/// `de`: a janela que pediu.
pub fn executar(e: &Rc<RefCell<Estado>>, a: Acao, de: Punho) {
    // As linhas de trabalho são clonadas antes: nenhuma ação roda com o estado emprestado.
    let Ok(s) = e.try_borrow() else { return };
    if !s.real {
        return;
    }
    let (som, aparelhos, brilho, rede) = (s.oficinas.som.clone(), s.oficinas.aparelhos.clone(), s.oficinas.brilho.clone(), s.oficinas.rede.clone());
    let correio = s.correio.clone();
    drop(s);
    match a {
        Acao::Abrir { alvo, admin } => {
            crate::central::preparar_abertura(&alvo);
            apps::abrir(&alvo, None, admin);
        }
        Acao::AbrirCom(alvo, arg) => apps::abrir(&alvo, Some(&arg), false),
        Acao::Pasta(c) => apps::mostrar_na_pasta(&c),
        Acao::Pagina(p) => {
            if p.nossa {
                apps::ajustes(p.alvo)
            } else {
                apps::abrir(p.alvo, None, false)
            }
        }
        Acao::Copiar(t) => {
            let deu = winshell::ui::janela::copiar(&t);
            if let Ok(mut s) = e.try_borrow_mut() {
                s.copiou(deu);
            }
            de.redesenhar();
        }
        Acao::Copias => crate::central::copias(),
        Acao::Trazer(h) => janelas::trazer(h),
        Acao::Minimizar(h) => janelas::minimizar(h),
        Acao::Fechar(l) => l.into_iter().for_each(janelas::fechar),
        Acao::Energia(x) => sistema::energia(x),
        Acao::Gerenciador => apps::gerenciador(),
        Acao::Ajustes(p) => apps::ajustes(p),
        Acao::Atualizar => {
            winshell::atualizacao::abrir_janela();
        }
        Acao::AreaDeTrabalho => sistema::area_de_trabalho(),
        Acao::Sair => crate::central::sair(),
        Acao::Esconder(sim) => aparencia(|a| a.barra_esconde = sim),
        Acao::Vidro(sim) => aparencia(|a| a.vidro = sim),
        Acao::Volume(v) => som.fazer(move || som::por_volume(v)),
        Acao::Mudo(m) => som.fazer(move || som::por_mudo(m)),
        Acao::Canal(c, v, m) => som.fazer(move || som::por_canal(&c, v, m)),
        Acao::Saida(id) => som.fazer(move || som::trocar_saida(&id)),
        Acao::Brilho(v) => {
            if let Some(b) = brilho {
                // O monitor leva quase um décimo de segundo para obedecer: enquanto se arrasta, só o último valor interessa.
                if PEDIDO.swap(v.to_bits(), Relaxed) == NENHUM {
                    b.fazer(|| {
                        let v = PEDIDO.swap(NENHUM, Relaxed);
                        if v != NENHUM {
                            aparelhos::por_brilho(f32::from_bits(v));
                        }
                    });
                }
            }
        }
        Acao::Bluetooth(sim) => {
            if let Some(a) = aparelhos {
                a.fazer(move || {
                    aparelhos::ligar_bluetooth(sim);
                    correio.mandar(crate::motor::correio::Novidade::Radios(aparelhos::radios()));
                });
            }
        }
        Acao::Midia(c) => {
            if let Some(a) = aparelhos {
                a.fazer(move || midia::mandar(c));
            }
        }
        Acao::Icone { dono, id, direito } => crate::central::clicar_icone(dono, id, direito),
        Acao::Faixa(f) => crate::central::faixa(f),
        Acao::Jeito(m) => {
            let mut c = winshell::rolagem::Rolagem::ler();
            c.escolher(m);
            c.gravar();
            winshell::rolagem::avisar();
        }
        // Com as roláveis ligadas, as áreas são nossas.
        Acao::Area(_, para) if crate::central::ir_area(para) => {}
        Acao::Area(de, para) => areas::ir(de, para),
        Acao::NovaArea => areas::criar(),
        Acao::FecharArea => areas::fechar_atual(),
        Acao::Plugin(chave, linha) => {
            plugins::clicar(&linha);
            // O clique costuma mudar o que ele mostra.
            if let Ok(s) = e.try_borrow() {
                s.rodando.ja(&chave);
            }
        }
        Acao::PluginJa(chave) => {
            if let Ok(s) = e.try_borrow() {
                s.rodando.ja(&chave);
            }
        }
        Acao::TirarAvisos(l) => rede.fazer(move || {
            avisos::tirar(&l);
            avisos::contar(&correio);
        }),
        Acao::Guardar(n, v) => estado::gravar(n, &v),
        Acao::Devolver => crate::central::devolver_teclado(),
    }
}
