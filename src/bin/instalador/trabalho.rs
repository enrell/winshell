//! A parte com administrador e a conversa com ela. Ela só faz uma das três coisas de `Pedido`, com escolhas de sim ou não; o que
//! instala vem de dentro do próprio executável, conferido. O andamento volta por um canal que só esta tela pode abrir.
//! `unsafe` aqui: o pedido do UAC e a espera do processo.
use crate::{
    maquina,
    passos::{Escolhas, Obra, INSTALADOR},
};
use std::{
    fs::File,
    io::{BufRead, BufReader, Write},
    os::windows::io::FromRawHandle,
    sync::{Arc, Mutex},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
};
use winshell::{
    canal::{self, Lado},
    idioma::{self, Idioma},
    pacote::{self, Item},
    sistema::Com,
    ui::janela::Avisador,
};

pub const PARTE: &str = "--apply";
const CANAL: &str = "winshell-setup";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pedido {
    Instalar,
    Mudar,
    Remover,
}
const PEDIDOS: [(&str, Pedido); 3] = [("install", Pedido::Instalar), ("change", Pedido::Mudar), ("remove", Pedido::Remover)];

fn escrever(p: Pedido, e: Escolhas, calado: bool) -> String {
    let n = PEDIDOS.iter().find(|x| x.1 == p).map_or("", |x| x.0);
    format!("{PARTE} {n} {}{}{} {} {}", e.iniciar as u8, e.pastas as u8, e.nativos as u8, idioma::atual().sigla(), if calado { "quiet" } else { "window" })
}
fn ler(a: &[String]) -> Option<(Pedido, Escolhas, Idioma, bool)> {
    let [p, e, i, c] = a else { return None };
    let p = PEDIDOS.iter().find(|x| x.0 == p)?.1;
    let [iniciar, pastas, nativos] = e.as_bytes().iter().map(|b| matches!(b, b'0' | b'1').then_some(*b == b'1')).collect::<Option<Vec<_>>>()?.try_into().ok()?;
    Some((p, Escolhas { iniciar, pastas, nativos }, Idioma::da_sigla(i)?, c == "quiet"))
}

// Com administrador ------------------------------------------------------------------------------------------------------
/// O pacote deste executável, com uma cópia do instalador sem ele: é a que fica instalada e sabe remover.
fn itens() -> std::result::Result<Vec<Item>, String> {
    let tudo = std::env::current_exe().and_then(std::fs::read).map_err(|e| e.to_string())?;
    let (exe, mut v) = pacote::separar(&tudo).ok_or(t!("This installer is damaged. Download it again."))?;
    v.push(Item { nome: INSTALADOR.into(), dados: exe.to_vec() });
    Ok(v)
}
pub fn fazer(args: &[String]) -> i32 {
    let Some((pedido, escolhas, lingua, calado)) = ler(args) else { return 3 };
    idioma::usar(lingua);
    let _com = Com::iniciar();
    let canal = if calado {
        None
    } else {
        let eu = std::env::current_exe().ok().and_then(|e| Some(e.file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
        let Some(c) = maquina::conta().and_then(|c| canal::atender_a(&c, CANAL, &[&eu], Lado::SoFala).ok()) else { return 4 };
        Some(Mutex::new(unsafe { File::from_raw_handle(c.0) }))
    };
    let falar = |t: String| {
        if let Some(c) = &canal {
            let _ = c.lock().map(|mut c| c.write_all(format!("{}\n", t.replace('\n', "\x1f")).as_bytes()));
        }
    };
    let conta = |q: f32, t: &str| falar(format!("p{q}\t{t}"));
    let o = Obra::deste_pc();
    conta(0.03, t!("Checking the files"));
    let r = match pedido {
        Pedido::Instalar => itens().and_then(|i| o.instalar(&i, escolhas, &conta)),
        Pedido::Mudar => o.instalar(&[], escolhas, &conta),
        Pedido::Remover => o.remover(&conta),
    };
    match r {
        Ok(avisos) => {
            avisos.into_iter().for_each(|a| falar(format!("a{a}")));
            falar("f".into());
            0
        }
        Err(e) => {
            falar(format!("e{e}"));
            1
        }
    }
}

// Sem administrador ------------------------------------------------------------------------------------------------------
/// Abre a outra cópia. O Windows mostra a pergunta dele; a resposta é sua.
fn elevar(args: &str) -> Result<HANDLE> {
    let exe = HSTRING::from(std::env::current_exe().map_err(|_| Error::from_thread())?.as_path());
    let args = HSTRING::from(args);
    let mut s = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut s)? };
    Ok(s.hProcess)
}
fn esperar(h: HANDLE) -> i32 {
    let mut c = 1;
    unsafe {
        WaitForSingleObject(h, INFINITE);
        let _ = GetExitCodeProcess(h, &mut c);
        let _ = CloseHandle(h);
    }
    c as i32
}
pub fn calado(p: Pedido, e: Escolhas) -> i32 {
    elevar(&escrever(p, e, true)).map_or(5, esperar)
}

#[derive(Clone, Default, Debug, PartialEq)]
pub enum Fase {
    #[default]
    Perguntando,
    Fazendo(f32, String),
    Pronto(Vec<String>),
    /// Você respondeu "Não" ao Windows.
    Recusado,
    Falhou(String),
}
pub type Andamento = Arc<Mutex<Fase>>;

/// Lê uma linha da outra parte. `avisos` junta o que não impede o uso.
fn entender(l: &str, avisos: &mut Vec<String>) -> Option<Fase> {
    let l = l.replace('\x1f', "\n");
    match (l.get(..1)?, l.get(1..)?) {
        ("p", r) => {
            let (q, t) = r.split_once('\t')?;
            Some(Fase::Fazendo(q.parse().ok()?, t.into()))
        }
        ("a", r) => {
            avisos.push(r.into());
            None
        }
        ("e", r) => Some(Fase::Falhou(r.into())),
        ("f", _) => Some(Fase::Pronto(std::mem::take(avisos))),
        _ => None,
    }
}
/// Pede, acompanha e conta à tela, em outra linha de execução.
pub fn comecar(p: Pedido, e: Escolhas, a: Andamento, tela: Avisador) {
    let por = move |f: Fase| {
        if let Ok(mut x) = a.lock() {
            *x = f;
        }
        tela.avisar();
    };
    por(Fase::Fazendo(0.0, t!("Waiting for your answer to Windows").into()));
    std::thread::spawn(move || {
        let _com = Com::iniciar();
        let h = match elevar(&escrever(p, e, false)) {
            Ok(h) => h,
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return por(Fase::Recusado),
            Err(e) => return por(Fase::Falhou(e.message())),
        };
        let (mut avisos, mut acabou) = (vec![], false);
        if let Some(f) = canal::ligar(CANAL, Lado::SoFala) {
            for l in BufReader::new(f).lines().map_while(|l| l.ok()) {
                if let Some(f) = entender(&l, &mut avisos) {
                    acabou |= matches!(f, Fase::Pronto(_) | Fase::Falhou(_));
                    por(f);
                }
            }
        }
        let c = esperar(h);
        if !acabou {
            por(Fase::Falhou(tf!("The part that changes Windows stopped halfway (code {c}).", c)));
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn o_pedido_vai_e_volta() {
        for p in PEDIDOS.map(|x| x.1) {
            for i in 0..8 {
                let e = Escolhas { iniciar: i & 1 != 0, pastas: i & 2 != 0, nativos: i & 4 != 0 };
                let a: Vec<String> = escrever(p, e, i > 3).split(' ').skip(1).map(String::from).collect();
                assert_eq!(ler(&a), Some((p, e, idioma::atual(), i > 3)));
            }
        }
        let l = |t: &str| ler(&t.split(' ').map(String::from).collect::<Vec<_>>());
        for ruim in ["", "install", "install 11 en quiet", "install 1111 en quiet", "install 1x1 en quiet", "format 111 en quiet", "install 111 xx quiet", "install 111 en quiet mais"] {
            assert!(l(ruim).is_none(), "{ruim}");
        }
    }
    #[test]
    fn entende_o_andamento() {
        let mut a = vec![];
        assert_eq!(entender("p0.5\tCopiando", &mut a), Some(Fase::Fazendo(0.5, "Copiando".into())));
        assert_eq!(entender("aum\x1fdois", &mut a), None);
        assert_eq!(entender("f", &mut a), Some(Fase::Pronto(vec!["um\ndois".into()])));
        assert_eq!(entender("enão deu", &mut a), Some(Fase::Falhou("não deu".into())));
        assert!(entender("", &mut a).is_none() && entender("é", &mut a).is_none() && entender("px", &mut a).is_none());
    }
}
