//! Trabalhos em outras linhas de execução e o que fica guardado na memória. Só lógica, sem `unsafe`.
use std::{collections::HashMap, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Condvar, Mutex}};

type Trabalho = Box<dyn FnOnce(&dyn Fn() -> bool) + Send>;
struct Pedido { chave: u64, ordem: i32, faz: Trabalho }
#[derive(Default)]
struct Estado { espera: Vec<Pedido>, correndo: HashMap<u64, Arc<AtomicBool>>, fim: bool }
type Dentro = Arc<(Mutex<Estado>, Condvar)>;

/// Uma fila com prioridade. Trabalhos que deixaram de interessar saem da espera ou são avisados para parar.
pub struct Oficina { d: Dentro }

impl Oficina {
    pub fn nova(linhas: usize) -> Oficina {
        let d: Dentro = Default::default();
        for _ in 0..linhas { let d = d.clone(); std::thread::spawn(move || trabalhar(d)); }
        Oficina { d }
    }
    fn com<R>(&self, f: impl FnOnce(&mut Estado) -> R) -> R { f(&mut self.d.0.lock().unwrap_or_else(|e| e.into_inner())) }
    /// Pede um trabalho. Menor `ordem` sai antes. Se ele já está na fila, só muda a ordem; se já corre, nada acontece.
    /// O trabalho recebe uma função que diz quando desistir.
    pub fn pedir(&self, chave: u64, ordem: i32, faz: impl FnOnce(&dyn Fn() -> bool) + Send + 'static) {
        self.com(|e| {
            if e.correndo.get(&chave).is_some_and(|p| !p.load(Relaxed)) { return; }
            match e.espera.iter_mut().find(|p| p.chave == chave) {
                Some(p) => p.ordem = ordem,
                None => e.espera.push(Pedido { chave, ordem, faz: Box::new(faz) })
            }
        });
        self.d.1.notify_one();
    }
    /// Desiste de tudo que `quer` recusar.
    pub fn manter(&self, quer: impl Fn(u64) -> bool) {
        self.com(|e| { e.espera.retain(|p| quer(p.chave)); for (k, p) in &e.correndo { if !quer(*k) { p.store(true, Relaxed); } } });
    }
    #[cfg(test)]
    pub fn tem(&self, chave: u64) -> bool {
        self.com(|e| e.espera.iter().any(|p| p.chave == chave) || e.correndo.get(&chave).is_some_and(|p| !p.load(Relaxed)))
    }
}
impl Drop for Oficina {
    fn drop(&mut self) { self.com(|e| { e.fim = true; e.espera.clear(); e.correndo.values().for_each(|p| p.store(true, Relaxed)); }); self.d.1.notify_all(); }
}

fn trabalhar(d: Dentro) {
    loop {
        let (p, para) = {
            let mut e = d.0.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if e.fim { return; }
                // Entre iguais, o que foi pedido antes.
                if let Some(i) = (0..e.espera.len()).min_by_key(|i| e.espera[*i].ordem) {
                    let p = e.espera.remove(i);
                    let para = Arc::new(AtomicBool::new(false));
                    e.correndo.insert(p.chave, para.clone());
                    break (p, para);
                }
                e = d.1.wait(e).unwrap_or_else(|e| e.into_inner());
            }
        };
        // Um arquivo malformado que derrube um trabalho não pode levar a linha de execução junto.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (p.faz)(&|| para.load(Relaxed))));
        let mut e = d.0.lock().unwrap_or_else(|e| e.into_inner());
        if e.correndo.get(&p.chave).is_some_and(|x| Arc::ptr_eq(x, &para)) { e.correndo.remove(&p.chave); }
    }
}

/// Guarda por tamanho em bytes: ao passar do limite, sai o que foi usado há mais tempo.
pub struct Guarda<T> { itens: HashMap<u64, (T, usize, u64)>, limite: usize, total: usize, relogio: u64 }
impl<T> Guarda<T> {
    pub fn nova(limite: usize) -> Guarda<T> { Guarda { itens: HashMap::new(), limite, total: 0, relogio: 0 } }
    pub fn por(&mut self, k: u64, v: T, bytes: usize) {
        self.tirar(k);
        self.relogio += 1;
        self.itens.insert(k, (v, bytes, self.relogio));
        self.total += bytes;
        // O recém-chegado fica, mesmo que sozinho passe do limite: é o que está na tela.
        while self.total > self.limite && self.itens.len() > 1 {
            let Some(velho) = self.itens.iter().filter(|(c, _)| **c != k).min_by_key(|(_, v)| v.2).map(|(c, _)| *c) else { break };
            self.tirar(velho);
        }
    }
    pub fn pegar(&mut self, k: u64) -> Option<&T> { self.relogio += 1; let r = self.relogio; self.itens.get_mut(&k).map(|v| { v.2 = r; &v.0 }) }
    pub fn tem(&self, k: u64) -> bool { self.itens.contains_key(&k) }
    pub fn peso(&self, k: u64) -> Option<usize> { self.itens.get(&k).map(|v| v.1) }
    /// Quantos destes, na ordem, cabem juntos aqui; o primeiro vale sempre. Um a mais faria outro sair, que seria pedido de novo, e isso não acabaria.
    pub fn cabem(&self, pesos: &[usize]) -> usize {
        let mut soma = 0;
        pesos.iter().enumerate().take_while(|(i, p)| { soma += **p; *i == 0 || soma <= self.limite }).count()
    }
    pub fn tirar(&mut self, k: u64) -> Option<T> { let (v, b, _) = self.itens.remove(&k)?; self.total -= b; Some(v) }
    pub fn limpar(&mut self) { self.itens.clear(); self.total = 0; }
    #[cfg(test)] pub fn total(&self) -> usize { self.total }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc::channel;
    #[test]
    fn ordem_repetido_e_desistencia() {
        let o = Oficina::nova(1); let (tx, rx) = channel(); let (solta, preso) = channel::<()>(); let (comecou, espera) = channel();
        let t = tx.clone();
        o.pedir(1, 0, move |para| { comecou.send(()).unwrap(); preso.recv().unwrap(); t.send((1, para())).unwrap(); });
        espera.recv().unwrap();
        for (k, ordem) in [(2, 5), (3, 1), (4, 3), (2, 9)] { let t = tx.clone(); o.pedir(k, ordem, move |p| t.send((k, p())).unwrap()); }
        assert!(o.tem(1) && o.tem(4)); o.manter(|k| k == 2 || k == 3); assert!(!o.tem(1) && !o.tem(4)); solta.send(()).unwrap();
        assert_eq!([rx.recv().unwrap(), rx.recv().unwrap(), rx.recv().unwrap()], [(1, true), (3, false), (2, false)]);
    }
    #[test]
    fn um_trabalho_que_quebra_nao_para_a_fila() {
        let o = Oficina::nova(1);
        let (tx, rx) = channel();
        std::panic::set_hook(Box::new(|_| {}));
        o.pedir(1, 0, |_| panic!());
        o.pedir(2, 1, move |_| tx.send(()).unwrap());
        rx.recv().unwrap();
        let _ = std::panic::take_hook();
    }
    #[test]
    fn limite_de_memoria() {
        let mut g = Guarda::nova(100);
        g.por(1, 'a', 40);
        g.por(2, 'b', 40);
        assert!(g.pegar(1).is_some());
        g.por(3, 'c', 40);
        assert!(g.tem(1) && !g.tem(2) && g.tem(3));
        assert_eq!(g.total(), 80);
        g.por(4, 'd', 500);
        assert!(g.tem(4) && !g.tem(1) && !g.tem(3));
        g.por(4, 'e', 10);
        assert_eq!((g.total(), g.pegar(4)), (10, Some(&'e')));
        g.tirar(4);
        g.limpar();
        assert_eq!(g.total(), 0);
    }
    #[test]
    fn so_o_que_cabe_junto() {
        let g: Guarda<()> = Guarda::nova(100);
        for (pesos, n) in [(&[40, 40, 20, 1][..], 3), (&[500, 1], 1), (&[40, 70, 10], 1), (&[0, 0, 0], 3), (&[], 0)] { assert_eq!(g.cabem(pesos), n, "{pesos:?}"); }
    }
}
