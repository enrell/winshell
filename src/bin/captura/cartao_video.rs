//! O cartão do vídeo gravado: já está salvo e copiado, pronto para colar numa conversa. Daqui dá para abrir, mostrar a pasta ou apagar.
use crate::{guardar, tela, video::gravador::Pronto, video::medidas};
use winshell::ui::*;

const L: f32 = 340.0;
const FOTO: f32 = 190.0;
const A: f32 = FOTO + 132.0;
const MARGEM: f32 = 16.0;
/// Quanto tempo fica na tela sem o ponteiro em cima.
const DURA: f64 = 10.0;

/// A mesma janela do cartão das fotos: uma captura nova fecha o que estiver na tela, seja qual for.
pub const OPCOES: Opcoes =
    Opcoes { classe: "WinshellCapturaCartao", titulo: "winshell", l: L, a: A, min: (0.0, 0.0), tipo: Tipo::Flutuante { foco: false }, lembrar: None, encerra: false, oculta: true, marca: None };

pub enum Conteudo {
    Video(Box<Pronto>),
    /// Não há vídeo: só o motivo.
    Erro(&'static str),
}

pub struct CartaoVideo {
    conteudo: Conteudo,
    imagem: Option<Imagem>,
    /// `None` até a primeira tentativa.
    copiado: Option<bool>,
    some: Option<f64>,
}

pub fn abrir(c: Conteudo, em: (f32, f32)) -> windows::core::Result<()> {
    let p = winshell::ui::abrir(OPCOES, CartaoVideo::novo(c))?;
    tela::fora_da_foto(p.h);
    let (area, e) = tela::livre(em);
    let (l, a) = (L * e, A * e);
    p.por(tela::para_rect(ret(area.direita() - l - MARGEM * e, area.base() - a - MARGEM * e, l, a)));
    p.mostrar(true);
    Ok(())
}

impl CartaoVideo {
    pub fn novo(conteudo: Conteudo) -> CartaoVideo {
        CartaoVideo { conteudo, imagem: None, copiado: None, some: None }
    }
    fn titulo(&self) -> &'static str {
        match &self.conteudo {
            Conteudo::Erro(_) => t!("Couldn't record"),
            Conteudo::Video(v) if v.parou_sozinho.is_some() => t!("Saved, but the recording stopped"),
            Conteudo::Video(_) if self.copiado == Some(true) => t!("Saved and copied"),
            Conteudo::Video(_) => t!("Saved"),
        }
    }
}

impl App for CartaoVideo {
    fn quadro(&mut self, q: &mut Quadro) {
        if let (Conteudo::Video(v), None) = (&self.conteudo, self.copiado) {
            self.copiado = Some(winshell::transferencia::copiar_arquivo(q.punho.h, &v.arquivo));
        }
        let t = q.t;
        let dentro = q.rato().is_some_and(|p| q.area.contem(p));
        let fim = *self.some.get_or_insert(q.agora + DURA);
        let sai = !dentro && q.agora >= fim;
        if dentro {
            self.some = None;
        } else if !sai {
            q.acordar_em(fim - q.agora);
        }
        let saindo = q.mola(id("sai"), sai as u8 as f32, LENTA);
        if sai && saindo > 0.98 {
            q.punho.fechar();
        }
        let v = q.mola_de(id("entra"), 0.0, 1.0, LENTA);
        q.d.transformar(q.area.meio(), 1.0, 0.0, ((L + MARGEM) * (1.0 - v), (A + MARGEM) * saindo));

        let mut r = q.area;
        let raio = t.raio(16.0);
        q.vidro(r, raio);
        q.d.caixa(r, raio, t.solido);
        let titulo = self.titulo();
        let foto = r.topo(FOTO).recuar(8.0);
        q.d.caixa(foto, t.raio(10.0), t.campo);
        let video = match &self.conteudo {
            Conteudo::Video(v) => Some((v.arquivo.clone(), v.segundos, v.bytes)),
            Conteudo::Erro(_) => None,
        };
        let abrir = match (&self.conteudo, &video) {
            (Conteudo::Video(v), Some(_)) => {
                if self.imagem.is_none() {
                    self.imagem = v.miniatura.para_tela().ok();
                }
                let s = q.tocar(id("foto"), foto, Papel::Botao, t!("Play the video"));
                if let Some(i) = &self.imagem {
                    let e = (foto.l / i.l).min(foto.a / i.a);
                    q.d.imagem(i, foto.centro(i.l * e, i.a * e), Ajuste::Caber, 0.0, 1.0);
                }
                // O botão de tocar no meio, como nos vídeos das conversas.
                let g = q.liga(id("toca"), s.sobre, SALTO);
                q.d.circulo(foto.meio(), 24.0 + 3.0 * g, Cor::hex(0x000000).fixa().alfa(0.55));
                q.d.icone(ic::TOCAR, foto.centro(22.0, 22.0), 22.0, BRANCO.fixa());
                q.marca_foco(&s, t.raio(10.0));
                s.clicou
            }
            _ => {
                q.d.icone(ic::ALERTA, foto.centro(40.0, 40.0), 40.0, t.fraco);
                false
            }
        };
        q.d.contorno(foto, t.raio(10.0), t.borda, 1.0);

        let mut linha = r.topo(40.0).recuar_xy(16.0, 0.0);
        let x = linha.dir(36.0).centro(36.0, 36.0).mover(8.0, 0.0);
        if q.botao_icone(id("fechar"), x, ic::FECHAR, t!("Close"), false).clicou {
            q.punho.fechar();
        }
        let certo = matches!(&self.conteudo, Conteudo::Video(v) if v.parou_sozinho.is_none());
        if certo {
            let k = q.mola_de(id("certo"), 0.0, 1.0, LENTA);
            q.d.icone_em(ic::CERTO, linha.esq(26.0), 18.0, VERDE.sobre(t.solido), 2.6, k);
        }
        q.d.texto(linha, titulo, &Estilo::novo(14.0).forte(), t.texto);

        let detalhe = r.topo(20.0).recuar_xy(16.0, 0.0);
        // Se parou sem você pedir, o motivo vale mais que o tamanho.
        let sobre = match (&self.conteudo, &video) {
            (Conteudo::Erro(m), _) => m.to_string(),
            (Conteudo::Video(v), _) if v.parou_sozinho.is_some() => v.parou_sozinho.unwrap_or("").to_string(),
            (_, Some((_, segundos, bytes))) => format!("{} · {}", medidas::duracao(*segundos as u64), winshell::processos::tamanho(*bytes as f64)),
            _ => String::new(),
        };
        q.d.texto(detalhe, &sobre, &Estilo::novo(12.0), t.fraco);

        let mut b = r.recuar_xy(12.0, 0.0);
        b.a = 40.0;
        b.y += 6.0;
        let Some((arquivo, ..)) = video else {
            if q.botao(id("entendi"), b, t!("Close"), Botao::Principal) {
                q.punho.fechar();
            }
            q.d.fim_transformar();
            return;
        };
        let principal = b.esq(b.l - 3.0 * 40.0 - 8.0);
        b.esq(8.0);
        if q.botao(id("abrir"), principal, t!("Open"), Botao::Principal) || abrir {
            let a = arquivo.clone();
            q.depois("abrir", move |_| winshell::programas::abrir(&a.to_string_lossy(), None, false));
        }
        if q.botao_icone(id("copiar"), b.esq(40.0), ic::COPIAR, t!("Copy the video"), false).clicou {
            self.copiado = Some(winshell::transferencia::copiar_arquivo(q.punho.h, &arquivo));
        }
        if q.botao_icone(id("pasta"), b.esq(40.0), ic::PASTA, t!("Open the folder"), false).clicou {
            let a = arquivo.clone();
            q.depois("pasta", move |_| guardar::mostrar(&a));
        }
        if q.botao_icone(id("apagar"), b.esq(40.0), ic::LIXEIRA, t!("Move to the Recycle Bin"), false).clicou {
            q.depois("apagar", move |p| {
                if guardar::apagar(&arquivo) {
                    p.fechar();
                }
            });
        }
        q.d.fim_transformar();
    }
    fn dispositivo_novo(&mut self) {
        self.imagem = None;
    }
    fn fechar(&mut self, _: Punho) -> bool {
        tela::sair();
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use winshell::{
        transferencia::ensaio::{self, Copiado},
        ui::roteiro::Palco,
    };

    struct Cena {
        c: CartaoVideo,
        p: Palco,
    }
    impl Cena {
        fn nova(c: Conteudo) -> Cena {
            let p = Palco::novo(OPCOES);
            let mut c = Cena { c: CartaoVideo::novo(c), p };
            c.mandar("assenta");
            c
        }
        #[track_caller]
        fn mandar(&mut self, r: &str) {
            self.p.mandar(&mut self.c, r);
        }
        fn pedidos(&self, nome: &str) -> usize {
            self.p.pedidos.iter().filter(|p| **p == nome).count()
        }
    }
    fn video(parou: Option<&'static str>) -> Conteudo {
        let m = Pixels { l: 320, a: 180, dados: vec![120; 320 * 180 * 4] };
        Conteudo::Video(Box::new(Pronto { arquivo: r"C:\Videos\Screen Recordings\a.mp4".into(), segundos: 72.4, bytes: 3_565_158, miniatura: m, parou_sozinho: parou }))
    }
    #[track_caller]
    fn limpa(c: &Cena) {
        assert!(c.p.defeitos().is_empty() && c.p.cortados().is_empty(), "{:#?} {:?}", c.p.defeitos(), c.p.cortados());
    }

    #[test]
    fn copia_o_arquivo_e_mostra_o_tamanho() {
        let mut c = Cena::nova(video(None));
        assert_eq!(ensaio::tem(), Copiado::Arquivo(r"C:\Videos\Screen Recordings\a.mp4".into()));
        assert!(c.p.textos().contains(&t!("Saved and copied")), "{:?}", c.p.textos());
        assert!(c.p.textos().contains(&"1:12 · 3,4 MB"), "{:?}", c.p.textos());
        limpa(&c);
        c.mandar(&format!("clique_em {}; clique_em {}; clique_em {}; clique_em {}", t!("Open"), t!("Play the video"), t!("Open the folder"), t!("Move to the Recycle Bin")));
        assert_eq!((c.pedidos("abrir"), c.pedidos("pasta"), c.pedidos("apagar")), (2, 1, 1));
        ensaio::com(None);
        c.mandar(&format!("clique_em {}", t!("Copy the video")));
        assert!(matches!(ensaio::tem(), Copiado::Arquivo(_)));
    }
    #[test]
    fn os_avisos_cabem_no_cartao() {
        for motivo in [t!("The screen couldn't be read anymore"), t!("The video file couldn't be written"), t!("The screen being recorded is gone"), t!("The disk is almost full")] {
            let c = Cena::nova(video(Some(motivo)));
            assert!(c.p.textos().contains(&motivo) && c.p.textos().contains(&t!("Saved, but the recording stopped")), "{:?}", c.p.textos());
            limpa(&c);
        }
        for motivo in [t!("Recording needs the Windows Media Feature Pack"), t!("Couldn't start recording"), t!("Nothing was recorded"), t!("Couldn't finish the video file")] {
            let mut c = Cena::nova(Conteudo::Erro(motivo));
            assert!(c.p.textos().contains(&motivo), "{:?}", c.p.textos());
            limpa(&c);
            assert!(c.p.peca(t!("Open")).is_none());
            c.mandar(&format!("clique_em {}", t!("Close")));
        }
    }
    #[test]
    fn com_a_area_de_transferencia_presa_diz_so_que_salvou() {
        let p = Palco::novo(OPCOES);
        ensaio::presa();
        let mut c = Cena { c: CartaoVideo::novo(video(None)), p };
        c.mandar("assenta");
        assert!(c.p.textos().contains(&t!("Saved")), "{:?}", c.p.textos());
        limpa(&c);
    }
}
