//! Linhas de trabalho: tudo o que demora acontece em uma delas, na ordem em que foi pedido, e nunca na linha da tela.
use std::sync::mpsc::{channel, Sender};
use windows::Win32::System::Com::*;

type Tarefa = Box<dyn FnOnce() + Send>;
/// Termina sozinha quando o último dono solta.
#[derive(Clone)]
pub struct Linha {
    tx: Sender<Tarefa>,
}
impl Linha {
    /// `concha`: para objetos do Explorer (ícones, atalhos, aplicativos), que pedem uma linha com regras antigas de COM.
    pub fn nova(nome: &str, concha: bool) -> Linha {
        let (tx, rx) = channel::<Tarefa>();
        let modo = if concha { COINIT_APARTMENTTHREADED } else { COINIT_MULTITHREADED };
        // Se o Windows não puder criar a linha, os pedidos se perdem e a tela mostra só o que já sabe.
        let _ = std::thread::Builder::new().name(nome.into()).stack_size(512 * 1024).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, modo);
            }
            for t in rx {
                t();
            }
            unsafe {
                CoUninitialize();
            }
        });
        Linha { tx }
    }
    pub fn fazer(&self, f: impl FnOnce() + Send + 'static) {
        let _ = self.tx.send(Box::new(f));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn na_ordem() {
        let (t, r) = channel();
        let l = Linha::nova("teste", false);
        for i in 0..20 {
            let t = t.clone();
            l.fazer(move || {
                let _ = t.send(i);
            });
        }
        drop((l, t));
        assert_eq!(r.iter().collect::<Vec<_>>(), (0..20).collect::<Vec<_>>());
    }
}
