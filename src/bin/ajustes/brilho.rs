//! Brilho dos monitores, em linha própria porque cada conversa pelo cabo (DDC/CI) demora. Telas de notebook usam o WMI.
//! `unsafe` aqui: punhos de monitor abertos e fechados na mesma função e objetos COM do WMI.
use crate::{
    escrita::permitido,
    nucleo::{Canal, Novidade},
    wmi,
};
use std::sync::mpsc::Receiver;
use windows::{
    core::*,
    Win32::{
        Devices::Display::*,
        Foundation::HANDLE,
        Graphics::Gdi::HMONITOR,
        System::{Variant::*, Wmi::*},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brilho {
    /// Em %.
    Valor(u32),
    /// O monitor não responde a esse pedido.
    NaoAceita,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tela {
    pub saida: String,
    pub punho: isize,
    pub interna: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Ler(Vec<Tela>),
    Por(String, u32),
}
pub trait Lampadas {
    fn ler(&mut self, t: &Tela) -> Brilho;
    fn por(&mut self, t: &Tela, v: u32) -> std::result::Result<(), String>;
}

pub fn laco(l: &mut dyn Lampadas, rx: &Receiver<Pedido>, canal: &Canal) {
    let mut telas: Vec<Tela> = vec![];
    while let Ok(p) = rx.recv() {
        // Durante um arraste chegam muitos valores: só o último de cada monitor vale a viagem pelo cabo.
        let (mut ler, mut por): (bool, Vec<(String, u32)>) = (false, vec![]);
        for p in std::iter::once(p).chain(rx.try_iter()) {
            match p {
                Pedido::Ler(t) => {
                    ler = true;
                    telas = t;
                }
                Pedido::Por(s, v) => {
                    por.retain(|x| x.0 != s);
                    por.push((s, v));
                }
            }
        }
        let mut recusou = false;
        for (s, v) in por {
            if let Some(t) = telas.iter().find(|t| t.saida == s) {
                if let Err(e) = l.por(t, v.min(100)) {
                    recusou = true;
                    canal.falhou(e);
                }
            }
        }
        if (ler || recusou) && !canal.mandar(Novidade::Brilhos(telas.iter().map(|t| (t.saida.clone(), l.ler(t))).collect(), recusou)) {
            return;
        }
    }
}
/// O monitor diz os próprios limites; aqui tudo vira 0 a 100.
fn para_cem(min: u32, v: u32, max: u32) -> Option<u32> {
    (max > min).then(|| ((v.clamp(min, max) - min) * 100 + (max - min) / 2) / (max - min))
}
fn de_cem(min: u32, p: u32, max: u32) -> u32 {
    min + ((max - min) * p.min(100) + 50) / 100
}

pub struct Reais;
fn com_monitor<T>(punho: isize, f: impl Fn(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let h = HMONITOR(punho as _);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).ok()?;
        if n == 0 || n > 16 {
            return None;
        }
        let mut v = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(h, &mut v).ok()?;
        let r = v.iter().find_map(|m| f(m.hPhysicalMonitor));
        let _ = DestroyPhysicalMonitors(&v);
        r
    }
}
fn limites(m: HANDLE) -> Option<(u32, u32, u32)> {
    let (mut a, mut b, mut c) = (0, 0, 0);
    (unsafe { GetMonitorBrightness(m, &mut a, &mut b, &mut c) } != 0 && c > a).then_some((a, b, c))
}

fn interna_ler() -> Option<u32> {
    let s = wmi::ligar("root\\wmi").ok()?;
    let o = wmi::objetos(&s, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE").ok()?.into_iter().next()?;
    wmi::numero(&o, "CurrentBrightness").map(|v| v.min(100) as u32)
}
fn interna_por(p: u32) -> Result<()> {
    unsafe {
        let s = wmi::ligar("root\\wmi")?;
        let falta = || Error::from_hresult(HRESULT(0x80041002u32 as i32));
        let o = wmi::objetos(&s, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active = TRUE")?.into_iter().next().ok_or_else(falta)?;
        let caminho = wmi::texto(&o, "__PATH").ok_or_else(falta)?;
        let mut classe = None;
        s.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut classe), None)?;
        let mut entrada = None;
        classe.ok_or_else(falta)?.GetMethod(w!("WmiSetBrightness"), 0, &mut entrada, std::ptr::null_mut())?;
        let i = entrada.ok_or_else(falta)?.SpawnInstance(0)?;
        i.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        i.Put(w!("Brightness"), 0, &VARIANT::from(p as u8), 0)?;
        s.ExecMethod(&BSTR::from(caminho), &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &i, None, None)
    }
}
impl Lampadas for Reais {
    fn ler(&mut self, t: &Tela) -> Brilho {
        if t.interna {
            if let Some(v) = interna_ler() {
                return Brilho::Valor(v);
            }
        }
        com_monitor(t.punho, |m| {
            let (a, b, c) = limites(m)?;
            para_cem(a, b, c)
        })
        .map_or(Brilho::NaoAceita, Brilho::Valor)
    }
    fn por(&mut self, t: &Tela, v: u32) -> std::result::Result<(), String> {
        permitido()?;
        let nao = t!("The monitor didn't accept the brightness change.");
        if t.interna && interna_por(v).is_ok() {
            return Ok(());
        }
        com_monitor(t.punho, |m| {
            let (a, _, c) = limites(m)?;
            (unsafe { SetMonitorBrightness(m, de_cem(a, v, c)) } != 0).then_some(())
        })
        .ok_or(nao.to_string())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc;
    #[test]
    fn escala_do_monitor() {
        assert_eq!(para_cem(0, 50, 100), Some(50));
        assert_eq!(para_cem(20, 20, 80), Some(0));
        assert_eq!(para_cem(20, 95, 80), Some(100));
        assert_eq!(para_cem(5, 5, 5), None);
        for p in 0..=100 {
            assert_eq!(para_cem(0, de_cem(0, p, 255), 255), Some(p));
        }
    }
    struct Falsa(Vec<u32>, bool);
    impl Lampadas for Falsa {
        fn ler(&mut self, _: &Tela) -> Brilho {
            self.0.last().map_or(Brilho::NaoAceita, |v| Brilho::Valor(*v))
        }
        fn por(&mut self, _: &Tela, v: u32) -> std::result::Result<(), String> {
            if self.1 {
                return Err("não".into());
            }
            self.0.push(v);
            Ok(())
        }
    }
    #[test]
    fn arraste_manda_so_o_ultimo_e_falha_rele() {
        let t = vec![Tela { saida: "A".into(), punho: 0, interna: false }];
        let rodar = |falha: bool| {
            let (tx, rx) = mpsc::channel();
            let (c, r) = crate::nucleo::canal_de_teste();
            tx.send(Pedido::Ler(t.clone())).unwrap();
            for v in [10, 20, 30, 250] {
                tx.send(Pedido::Por("A".into(), v)).unwrap();
            }
            drop(tx);
            let mut f = Falsa(vec![40], falha);
            laco(&mut f, &rx, &c);
            drop(c);
            (f.0, r.iter().collect::<Vec<_>>())
        };
        assert_eq!(rodar(false).0, [40, 100]);
        let (v, n) = rodar(true);
        assert_eq!(v, [40]);
        assert!(n.iter().any(|x| matches!(x, Novidade::Falhou(_))));
        assert!(matches!(n.last(), Some(Novidade::Brilhos(_, true))), "a janela precisa saber que é a resposta de uma recusa");
    }
    /// Um monitor que não responde não atrapalha os outros, e um que saiu da lista é ignorado.
    #[test]
    fn cada_monitor_por_si() {
        struct Duas(HashMap<String, u32>);
        use std::collections::HashMap;
        impl Lampadas for Duas {
            fn ler(&mut self, t: &Tela) -> Brilho {
                self.0.get(&t.saida).map_or(Brilho::NaoAceita, |v| Brilho::Valor(*v))
            }
            fn por(&mut self, t: &Tela, v: u32) -> std::result::Result<(), String> {
                *self.0.get_mut(&t.saida).ok_or("não")? = v;
                Ok(())
            }
        }
        let tela = |s: &str| Tela { saida: s.into(), punho: 0, interna: false };
        let (tx, rx) = mpsc::channel();
        let (c, r) = crate::nucleo::canal_de_teste();
        for p in [Pedido::Ler(vec![tela("A"), tela("B")]), Pedido::Por("B".into(), 5), Pedido::Por("sumiu".into(), 5), Pedido::Por("A".into(), 70)] {
            tx.send(p).unwrap();
        }
        drop(tx);
        laco(&mut Duas(HashMap::from([("A".to_string(), 40)])), &rx, &c);
        drop(c);
        let n: Vec<_> = r.iter().collect();
        assert_eq!(n.iter().filter(|x| matches!(x, Novidade::Falhou(_))).count(), 1, "só o que recusou reclama");
        let Some(Novidade::Brilhos(v, true)) = n.last() else { panic!() };
        assert_eq!(*v, [("A".to_string(), Brilho::Valor(70)), ("B".to_string(), Brilho::NaoAceita)]);
    }
}
