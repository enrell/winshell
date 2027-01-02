//! O trabalho pesado fica em outras linhas de execução. Elas mandam novidades por um canal só e acordam a janela.
use super::{enderecos::*, itens::*, miniaturas, operacoes};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc, Condvar, Mutex,
    },
};
use windows::Win32::System::Ole::*;
use winshell::ui::Avisador;

/// Por que um lugar não abriu.
#[derive(Clone, Debug, PartialEq)]
pub enum Falha {
    NaoExiste,
    SemPermissao,
    /// O disco ou o computador da rede não respondeu.
    Desligado,
    Outra(String),
}

pub enum Novidade {
    /// Um pedaço da lista. O número é o da carga: respostas de um lugar que você já deixou são ignoradas.
    Itens(u32, Vec<Item>),
    /// Acabou de listar.
    Fim(u32, Option<Falha>),
    /// Lista inteira de novo, para comparar com a atual.
    Tudo(u32, Result<Vec<Item>, Falha>),
    Mudou(u32, Vec<(String, Option<Item>)>),
    /// Destes já não há nada no disco: o resultado de uma busca pode ainda mostrá-los.
    Sumiram(Vec<PathBuf>),
    /// Muita coisa mudou de uma vez: listar de novo.
    Refazer(u32),
    Extras(Vec<(PathBuf, i64, Extra)>),
    Tamanho(PathBuf, super::tamanhos::Ocupa),
    Miniatura(miniaturas::Chave, Option<winshell::ui::imagem::Pixels>),
    Destino {
        nova_aba: bool,
        destino: Destino,
        /// A aba que pediu e a carga dela na hora.
        de: (u32, u32),
    },
    Lateral {
        discos: Vec<Disco>,
        lixeira: Option<(u64, u64)>,
    },
    Fixadas(Vec<PathBuf>),
    Recentes(Vec<Item>),
    Previa(u32, Result<winshell::ui::imagem::Pixels, String>),
    Som(super::som::Estado),
    Operacao(u32, operacoes::Resultado),
    Conflito(u32, operacoes::Conflitos),
    Uso(String, super::discos::Uso),
    Programas(PathBuf, Vec<super::nativo::Programa>),
    /// Dos atalhos abertos, as pastas a que alguns levam, e os arquivos.
    Apontam { pastas: Vec<PathBuf>, resto: Vec<operacoes::Alvo>, na_frente: bool },
    Aviso(String),
    /// O que foi escolhido no menu do Windows.
    Escolha(super::nativo::Escolha),
    /// Caiu algo aqui vindo de outro programa.
    Solto(super::arraste::Solto),
    /// Pastas soltas entre as fixadas, nesta posição.
    Fixar(Vec<PathBuf>, usize),
    Arrastou(super::arraste::Fora),
}

#[derive(Clone)]
pub struct Canal {
    pub tx: Sender<Novidade>,
    pub av: Avisador,
}
impl Canal {
    /// Devolve `false` quando a janela já foi embora: hora de parar.
    pub fn mandar(&self, n: Novidade) -> bool {
        let foi = self.tx.send(n).is_ok();
        self.av.avisar();
        foi
    }
}

/// Sinal de "pode parar", compartilhado com quem trabalha.
#[derive(Clone, Default)]
pub struct Parar(Arc<AtomicBool>);
impl Parar {
    pub fn parar(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn parou(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Roda `f` em uma linha própria, com COM pronto para os objetos do shell.
pub fn trabalhar(nome: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(nome.into()).spawn(move || {
        // SAFETY: inicia e encerra o COM desta linha; tudo criado em `f` morre antes de encerrar.
        let com = unsafe { OleInitialize(None).is_ok() };
        f();
        if com {
            unsafe { OleUninitialize() }
        }
    });
}
/// Para trabalho que não pode atrapalhar o resto do PC.
pub fn baixa_prioridade() {
    use windows::Win32::System::Threading::*;
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

/// Fila em que só vale o último pedido: o que saiu da tela não precisa mais ser lido.
pub struct Fila<T> {
    dados: Mutex<Dados<T>>,
    chegou: Condvar,
}
struct Dados<T> {
    fila: Vec<T>,
    /// Já nas mãos de alguém: pedir de novo não faz duas vezes.
    curso: Vec<T>,
    fechada: bool,
}
impl<T: PartialEq + Clone> Fila<T> {
    pub fn nova() -> Arc<Fila<T>> {
        Arc::new(Fila { dados: Mutex::new(Dados { fila: vec![], curso: vec![], fechada: false }), chegou: Condvar::new() })
    }
    fn abrir(&self) -> std::sync::MutexGuard<'_, Dados<T>> {
        self.dados.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Troca a fila inteira. O primeiro da lista sai primeiro.
    pub fn por(&self, mut v: Vec<T>) {
        v.reverse();
        let mut d = self.abrir();
        v.retain(|x| !d.curso.contains(x));
        if d.fila == v {
            return;
        }
        d.fila = v;
        drop(d);
        self.chegou.notify_all();
    }
    pub fn fechar(&self) {
        self.abrir().fechada = true;
        self.chegou.notify_all();
    }
    /// O próximo, se já houver um.
    pub fn tirar_ja(&self) -> Option<T> {
        let mut d = self.abrir();
        let x = d.fila.pop().filter(|_| !d.fechada)?;
        d.curso.push(x.clone());
        Some(x)
    }
    /// Espera o próximo. `None` quando fechou. Chame `acabou` depois de entregar o resultado.
    pub fn tirar(&self) -> Option<T> {
        let mut d = self.abrir();
        loop {
            if d.fechada {
                return None;
            }
            if let Some(x) = d.fila.pop() {
                d.curso.push(x.clone());
                return Some(x);
            }
            d = self.chegou.wait(d).unwrap_or_else(|e| e.into_inner());
        }
    }
    pub fn acabou(&self, x: &T) {
        self.abrir().curso.retain(|c| c != x);
    }
    #[cfg(test)]
    pub fn vazia(&self) -> bool {
        self.abrir().fila.is_empty()
    }
}

/// A mensagem de um erro do Windows, sem o código e sem ponto final.
pub fn texto_do_erro(e: &windows::core::Error) -> String {
    use windows::Win32::Foundation::*;
    let c = e.code();
    let w = |x: WIN32_ERROR| x.to_hresult();
    if c == E_ACCESSDENIED || c == w(ERROR_ACCESS_DENIED) {
        return t!("No permission").into();
    }
    if c == w(ERROR_SHARING_VIOLATION) || c == w(ERROR_LOCK_VIOLATION) {
        return t!("Another program is using the file").into();
    }
    if c == w(ERROR_DISK_FULL) || c == w(ERROR_HANDLE_DISK_FULL) {
        return t!("The disk is full").into();
    }
    if c == w(ERROR_FILE_NOT_FOUND) || c == w(ERROR_PATH_NOT_FOUND) {
        return t!("The file no longer exists").into();
    }
    let m = e.message();
    let m = m.trim().trim_end_matches('.').to_string();
    if m.is_empty() {
        tf!("Error {}"; format_args!("{:#010x}", c.0))
    } else {
        m
    }
}
impl Falha {
    pub fn de(e: &windows::core::Error) -> Falha {
        // Os códigos do Windows vêm embrulhados: a parte baixa é o número do erro comum.
        match e.code().0 as u32 & 0xffff {
            2 | 3 | 123 | 161 => Falha::NaoExiste,
            5 | 1314 => Falha::SemPermissao,
            15 | 21 | 31 | 53 | 54 | 55 | 59 | 64 | 67 | 121 | 433 | 1112 | 1117 | 1167 | 1203 | 1222 | 1231 | 1232 | 1450 => Falha::Desligado,
            _ => Falha::Outra(texto_do_erro(e)),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use windows::Win32::Foundation::*;
    #[test]
    fn fila_so_guarda_o_ultimo_pedido() {
        let f = Fila::nova();
        f.por(vec![1, 2, 3]);
        assert_eq!(f.tirar(), Some(1));
        f.por(vec![9, 8]);
        assert_eq!((f.tirar(), f.tirar()), (Some(9), Some(8)));
        assert!(f.vazia());
        f.por(vec![9, 7]);
        assert_eq!(f.tirar(), Some(7));
        f.acabou(&9);
        f.por(vec![9]);
        assert_eq!(f.tirar(), Some(9));
        let g = f.clone();
        let t = std::thread::spawn(move || g.tirar());
        f.fechar();
        assert_eq!(t.join().unwrap(), None);
    }
    #[test]
    fn falhas() {
        let e = |x: WIN32_ERROR| Falha::de(&windows::core::Error::from_hresult(x.to_hresult()));
        assert_eq!(e(ERROR_PATH_NOT_FOUND), Falha::NaoExiste);
        assert_eq!(e(ERROR_ACCESS_DENIED), Falha::SemPermissao);
        assert_eq!(e(ERROR_NOT_READY), Falha::Desligado);
        assert_eq!(texto_do_erro(&windows::core::Error::from_hresult(ERROR_SHARING_VIOLATION.to_hresult())), "Outro programa está usando o arquivo");
    }

    /// Com vários trabalhando na mesma fila, ninguém faz o que já está nas mãos de outro, e o último pedido é todo atendido.
    #[test]
    fn fila_com_varios() {
        use std::{collections::HashSet, sync::mpsc};
        let f = Fila::nova();
        let (tx, rx) = mpsc::channel();
        let maos = Arc::new(Mutex::new(HashSet::new()));
        let linhas: Vec<_> = (0..4)
            .map(|_| {
                let (f, tx, maos) = (f.clone(), tx.clone(), maos.clone());
                std::thread::spawn(move || {
                    while let Some(x) = f.tirar() {
                        assert!(maos.lock().unwrap().insert(x), "{x} com dois ao mesmo tempo");
                        std::thread::yield_now();
                        maos.lock().unwrap().remove(&x);
                        f.acabou(&x);
                        tx.send(x).unwrap();
                    }
                })
            })
            .collect();
        for k in 0..200u32 {
            f.por((0..k % 7 + 2).collect());
        }
        // O último pedido: cada um destes sai uma vez, depois de tudo o que já estava em curso.
        f.por((1000..1020).collect());
        let mut vistos = vec![];
        while vistos.len() < 20 {
            vistos.extend(Some(rx.recv_timeout(std::time::Duration::from_secs(30)).expect("a fila parou")).filter(|x| *x >= 1000));
        }
        vistos.sort();
        assert!(vistos == (1000..1020).collect::<Vec<u32>>() && f.vazia());
        f.fechar();
        linhas.into_iter().for_each(|l| l.join().unwrap());
        assert_eq!((f.tirar(), f.tirar_ja()), (None, None));
    }
}
