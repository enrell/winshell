//! O cartão que aparece depois da foto, no canto da tela: já copiou, e daqui você marca, abre a pasta ou apaga. Some sozinho.
use crate::{
    editor,
    guardar::{self, Pronta},
    tela,
};
use std::{path::PathBuf, sync::mpsc::*};
use winshell::ui::*;

const L: f32 = 340.0;
const FOTO: f32 = 190.0;
const A: f32 = FOTO + 112.0;
const MARGEM: f32 = 16.0;
/// Quanto tempo fica na tela sem o ponteiro em cima.
const DURA: f64 = 6.0;
pub const OPCOES: Opcoes =
    Opcoes { classe: "WinshellCapturaCartao", titulo: "winshell", l: L, a: A, min: (0.0, 0.0), tipo: Tipo::Flutuante { foco: false }, lembrar: None, encerra: false, oculta: true, marca: None };

pub struct Cartao {
    px: Pixels,
    imagem: Option<Imagem>,
    chegou: Receiver<Pronta>,
    mandar: Option<Sender<Pronta>>,
    arquivo: Option<PathBuf>,
    /// O que já aconteceu com a foto. `None` enquanto prepara.
    dito: Option<&'static str>,
    copiado: bool,
    some: Option<f64>,
    /// Pediram para fechar antes de acabar.
    vai: bool,
    editando: bool,
}

pub fn abrir(px: Pixels, em: (f32, f32)) -> windows::core::Result<()> {
    let p = winshell::ui::abrir(OPCOES, Cartao::novo(px, Some(guardar::salva_sozinho())))?;
    tela::fora_da_foto(p.h);
    let (area, e) = tela::livre(em);
    let (l, a) = (L * e, A * e);
    p.por(tela::para_rect(ret(area.direita() - l - MARGEM * e, area.base() - a - MARGEM * e, l, a)));
    p.mostrar(true);
    Ok(())
}

impl Cartao {
    /// `salvar`: copia e, se `true`, guarda na pasta. `None` só mostra.
    pub fn novo(px: Pixels, salvar: Option<bool>) -> Cartao {
        let (mandar, chegou) = channel();
        let exemplo = salvar.is_none();
        Cartao { px, imagem: None, chegou, mandar: (!exemplo).then_some(mandar), arquivo: exemplo.then(PathBuf::new), dito: exemplo.then(|| t!("Copied and saved")), copiado: exemplo, some: None, vai: false, editando: false }
    }
    fn marcar(&mut self, q: &mut Quadro) {
        let (px, arquivo) = (self.px.clone(), self.arquivo.clone());
        self.editando = true;
        q.depois("marcar", move |p| {
            p.mostrar(false);
            if editor::abrir(px, arquivo).is_err() {
                tela::sair();
            }
            p.fechar();
        });
    }
}

impl App for Cartao {
    fn quadro(&mut self, q: &mut Quadro) {
        // Copiar e gravar demoram: vão para outra linha, e a cópia volta para cá porque precisa da janela.
        if let Some(m) = self.mandar.take() {
            let (px, avisa, salvar) = (self.px.clone(), q.punho.avisador(), guardar::salva_sozinho());
            std::thread::spawn(move || {
                let _ = m.send(guardar::preparar(&px, salvar));
                avisa.avisar();
            });
        }
        if let Ok(p) = self.chegou.try_recv() {
            self.copiado = p.copia.is_some_and(|c| winshell::transferencia::copiar_imagem(q.punho.h, &c));
            self.dito = Some(match (self.copiado, p.arquivo.is_some(), p.falhou) {
                (true, true, _) => t!("Copied and saved"),
                (true, _, true) => t!("Copied, but couldn't save the file"),
                (true, ..) => t!("Copied"),
                (false, true, _) => t!("Saved, but couldn't copy"),
                (false, ..) => t!("Couldn't copy or save"),
            });
            self.arquivo = p.arquivo;
        }
        let t = q.t;
        let dentro = q.rato().is_some_and(|p| q.area.contem(p));
        let fim = *self.some.get_or_insert(q.agora + DURA);
        let sai = !dentro && self.dito.is_some() && q.agora >= fim;
        if dentro || self.dito.is_none() {
            self.some = None;
        } else if !sai {
            q.acordar_em(fim - q.agora);
        }
        // Desce e sai.
        let saindo = q.mola(id("sai"), sai as u8 as f32, LENTA);
        if sai && saindo > 0.98 || self.vai && self.dito.is_some() {
            q.punho.fechar();
        }
        let v = q.mola_de(id("entra"), 0.0, 1.0, LENTA);
        q.d.transformar(q.area.meio(), 1.0, 0.0, ((L + MARGEM) * (1.0 - v), (A + MARGEM) * saindo));

        let mut r = q.area;
        let raio = t.raio(16.0);
        q.vidro(r, raio);
        q.d.caixa(r, raio, t.solido);
        if self.imagem.is_none() {
            self.imagem = self.px.para_tela().ok();
        }
        let foto = r.topo(FOTO).recuar(8.0);
        let s = q.tocar(id("foto"), foto, Papel::Botao, t!("Mark up the picture"));
        q.d.caixa(foto, t.raio(10.0), t.campo);
        if let Some(i) = &self.imagem {
            // Um recorte pequeno aparece no tamanho dele; os grandes encolhem.
            let e = (foto.l / i.l).min(foto.a / i.a).min(1.0);
            q.d.imagem(i, foto.centro(i.l * e, i.a * e), Ajuste::Caber, if e < 1.0 { t.raio(10.0) } else { 0.0 }, 1.0);
        }
        q.d.contorno(foto, t.raio(10.0), t.borda, 1.0);
        let mut linha = r.topo(44.0).recuar_xy(16.0, 0.0);
        let x = linha.dir(36.0).centro(36.0, 36.0).mover(8.0, 0.0);
        if q.botao_icone(id("fechar"), x, ic::FECHAR, t!("Close"), false).clicou {
            q.punho.fechar();
        }
        if self.copiado {
            let k = q.mola_de(id("certo"), 0.0, 1.0, LENTA);
            q.d.icone_em(ic::CERTO, linha.esq(26.0), 18.0, VERDE.sobre(t.solido), 2.6, k);
        }
        q.d.texto(linha, self.dito.unwrap_or(""), &Estilo::novo(14.0).forte(), t.texto);
        let mut b = r.recuar_xy(12.0, 0.0);
        b.a = 40.0;
        b.y += 8.0;
        let tem = self.arquivo.is_some();
        let marcar = if tem { b.esq(b.l - 88.0) } else { b };
        if (q.botao(id("marcar"), marcar, t!("Mark up"), Botao::Principal) || s.clicou) && self.dito.is_some() {
            self.marcar(q);
        }
        if let (true, Some(c)) = (tem, self.arquivo.clone()) {
            let c2 = c.clone();
            b.esq(8.0);
            if q.botao_icone(id("pasta"), b.esq(40.0), ic::PASTA, t!("Open the folder"), false).clicou {
                q.depois("pasta", move |_| guardar::mostrar(&c));
            }
            if q.botao_icone(id("apagar"), b.esq(40.0), ic::LIXEIRA, t!("Move to the Recycle Bin"), false).clicou {
                q.depois("apagar", move |p| {
                    if guardar::apagar(&c2) {
                        p.fechar();
                    }
                });
            }
        }
        q.d.fim_transformar();
    }
    fn dispositivo_novo(&mut self) {
        self.imagem = None;
    }
    /// Uma foto nova pede para este cartão sair. Se a foto dele ainda está sendo gravada, espera acabar.
    fn fechar(&mut self, p: Punho) -> bool {
        if self.dito.is_none() {
            self.vai = true;
            p.mostrar(false);
            return false;
        }
        // O editor continua no mesmo programa.
        if !self.editando {
            tela::sair();
        }
        true
    }
}
