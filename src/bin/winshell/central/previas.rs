//! A janela das miniaturas. As imagens vivas são do próprio Windows (DWM), por cima do nosso desenho: não copiamos nada.
//! `unsafe` aqui: chamadas do DWM com a nossa janela e números de miniatura que só este arquivo guarda.
use super::{lugares, Central};
use crate::{
    motor::janelas,
    telas::{
        previas::{self, Vivo},
        VAO,
    },
};
use std::rc::Rc;
use windows::Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*};
use winshell::ui::*;

struct Miniatura {
    fonte: isize,
    t: isize,
    feito: (RECT, u8),
}
/// As imagens vivas de uma janela nossa. A última da lista fica por cima.
#[derive(Default)]
pub struct Miniaturas(Vec<Miniatura>);
impl Drop for Miniatura {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.t);
        }
    }
}
pub struct Previas {
    c: Rc<Central>,
    corte: RECT,
    lugar: RECT,
    minis: Miniaturas,
}
impl Previas {
    pub fn nova(c: Rc<Central>) -> Previas {
        Previas { c, corte: RECT::default(), lugar: RECT::default(), minis: Miniaturas::default() }
    }
}
impl Miniaturas {
    pub fn soltar(&mut self) {
        self.0.clear();
    }
    /// Põe cada imagem no lugar. Devolve as janelas de que o Windows não tem imagem.
    pub fn por(&mut self, p: Punho, l: &[Vivo], escala: f32) -> Vec<isize> {
        let mut sem = vec![];
        self.0.retain(|m| l.iter().any(|v| v.h == m.fonte));
        // Quem foi registrada depois fica por cima: se a ordem mudou, registra de novo.
        if self.0.iter().map(|m| l.iter().position(|v| v.h == m.fonte)).is_sorted() {
        } else {
            self.0.clear();
        }
        if !p.existe() {
            return sem;
        }
        for v in l {
            let i = match self.0.iter().position(|m| m.fonte == v.h) {
                Some(i) => i,
                None => match unsafe { DwmRegisterThumbnail(p.h, HWND(v.h as _)) } {
                    Ok(t) => {
                        self.0.push(Miniatura { fonte: v.h, t, feito: (RECT::default(), 0) });
                        self.0.len() - 1
                    }
                    Err(_) => {
                        sem.push(v.h);
                        continue;
                    }
                },
            };
            let tam = unsafe { DwmQueryThumbnailSourceSize(self.0[i].t) }.unwrap_or_default();
            // De uma janela que já nasceu minimizada o Windows só tem a barra de título.
            if tam.cx <= 0 || tam.cy <= 0 || janelas::minimizada(v.h) && tam.cy < 80 {
                self.0.remove(i);
                sem.push(v.h);
                continue;
            }
            let de = v.fonte.map_or((tam.cx as f32, tam.cy as f32), |f| ((f.right - f.left) as f32, (f.bottom - f.top) as f32));
            let r = caber(de, v.r, escala);
            let feito = (r, (v.alfa * 255.0) as u8);
            if self.0[i].feito == feito {
                continue;
            }
            self.0[i].feito = feito;
            let d = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | if v.fonte.is_some() { DWM_TNP_RECTSOURCE } else { 0 },
                rcDestination: r,
                rcSource: v.fonte.unwrap_or_default(),
                opacity: feito.1,
                fVisible: true.into(),
                ..Default::default()
            };
            if unsafe { DwmUpdateThumbnailProperties(self.0[i].t, &d) }.is_err() {
                self.0.remove(i);
                sem.push(v.h);
            }
        }
        sem
    }
}
/// Inteira dentro do lugar dela, sem esticar nem aumentar.
fn caber((l, a): (f32, f32), r: Ret, escala: f32) -> RECT {
    let k = (r.l * escala / l).min(r.a * escala / a).min(1.0);
    let (l, a) = ((l * k).round(), (a * k).round());
    let (x, y) = r.meio();
    let (x, y) = ((x * escala - l / 2.0).round() as i32, (y * escala - a / 2.0).round() as i32);
    RECT { left: x, top: y, right: x + l as i32, bottom: y + a as i32 }
}

impl App for Previas {
    fn quadro(&mut self, q: &mut Quadro) {
        let c = self.c.clone();
        let Ok(mut e) = c.e.try_borrow_mut() else {
            q.animar();
            return;
        };
        e.agora = e.passou();
        let a = previas::altura(&e).min(e.monitor.1 - previas::SOBRA) + VAO;
        let y = if e.previa.da_doca { crate::telas::doca::acima(&e, true) - a + VAO } else { e.dock.a };
        let j = c.tela.get().na_tela(ret(0.0, y, e.monitor.0, a));
        let anda = j != self.lugar;
        if anda {
            self.lugar = j;
            let c = c.clone();
            q.depois("lugar", move |p| c.por(p, j));
        }
        let corte = match previas::desenhar(q, &mut e, c.origem(q.punho)) {
            Some((r, vivos)) => {
                let sem = self.minis.por(q.punho, &vivos, c.escala());
                if !sem.is_empty() {
                    e.sem_previa.extend(sem);
                    q.animar();
                }
                lugares::caber(ret(r.x, r.y - VAO, r.l, r.a + 2.0 * VAO), c.escala())
            }
            None => {
                self.minis.soltar();
                RECT::default()
            }
        };
        if corte != self.corte && !anda {
            self.corte = corte;
            q.depois("recorte", move |p| lugares::recortar(p, corte));
        }
        c.terminar(q, &mut e);
    }
    fn dispositivo_novo(&mut self) {
        if let Ok(mut e) = self.c.e.try_borrow_mut() {
            e.sem_imagens();
        }
    }
    fn mensagem(&mut self, p: Punho, m: u32, w: usize, _: isize) -> Option<isize> {
        match m {
            WM_SHOWWINDOW if w == 0 => self.minis.soltar(),
            WM_DPICHANGED => {
                self.c.soube(p, w);
                self.lugar = RECT::default();
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn proporcao() {
        let r = caber((1920.0, 1080.0), ret(10.0, 10.0, 184.0, 106.0), 1.0);
        assert_eq!((r.right - r.left, r.bottom - r.top), (184, 104));
        let r = caber((100.0, 50.0), ret(0.0, 0.0, 200.0, 200.0), 1.0);
        assert_eq!((r.left, r.top, r.right, r.bottom), (50, 75, 150, 125));
        let r = caber((500.0, 2000.0), ret(0.0, 0.0, 100.0, 100.0), 2.0);
        assert_eq!((r.right - r.left, r.bottom - r.top), (50, 200));
    }
}
