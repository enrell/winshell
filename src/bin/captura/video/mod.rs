//! A gravação de tela: um monitor ou um pedaço dele, com o som do PC e o do microfone, num MP4 que dá para mandar pelo WhatsApp,
//! Telegram, Instagram e X.
pub mod codificador;
pub mod cor;
pub mod fonte;
pub mod gravador;
pub mod medidas;
pub mod mistura;
pub mod mp4;
pub mod som;

use crate::guardar;
use gravador::{Comando, Gravacao, Recado};
use som::Aparelho;
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
};
use windows::Win32::Graphics::Gdi::HMONITOR;

/// O que gravar e onde guardar.
pub struct Pedido {
    pub monitor: isize,
    /// Canto (contado do canto do monitor) e tamanho, em pixels de verdade.
    pub area: (u32, u32, u32, u32),
    pub som_do_pc: bool,
    pub microfone: bool,
    pub destino: PathBuf,
}

/// O codificador falhou no meio ou no fim, ou não obedeceu ao pedido (quadros fora de ordem, outro perfil): não é usado de novo.
fn desobedeceu(r: &Recado) -> bool {
    let falhou = |m: &str| m == t!("The video file couldn't be written") || m == t!("Couldn't finish the video file");
    match r {
        Recado::Falhou(m) => falhou(m),
        Recado::Pronto(v) => {
            v.parou_sozinho.is_some_and(falhou) || mp4::resumo(&v.arquivo).ok().and_then(|r| r.video).is_some_and(|v| v.fora_de_ordem || !matches!(v.perfil, 66 | 77))
        }
        _ => false,
    }
}

/// Começa a gravar em outra linha de execução. Os recados chegam por `avisar`, o último é `Pronto`, `Falhou` ou `Descartado`.
pub fn iniciar(p: Pedido, comandos: Receiver<Comando>, mut avisar: impl FnMut(Recado) + Send + 'static) {
    let r = std::thread::Builder::new().name("gravação".into()).spawn(move || {
        let _com = winshell::sistema::Com::iniciar();
        if let Err(m) = gravar(p, comandos, &mut avisar) {
            avisar(Recado::Falhou(m));
        }
    });
    // Sem a linha nada acontece, e quem espera o recado final precisa saber: o aviso some junto com o canal.
    drop(r);
}

fn gravar(p: Pedido, comandos: Receiver<Comando>, avisar: &mut dyn FnMut(Recado)) -> Result<(), &'static str> {
    if !codificador::disponivel() {
        return Err(t!("Recording needs the Windows Media Feature Pack"));
    }
    let (x, y, l, a) = p.area;
    let m = medidas::medidas(l, a);
    let falha = |_| t!("Couldn't start recording");
    let fonte = fonte::Monitor::abrir(HMONITOR(p.monitor as _), (x, y, m.ol, m.oa)).map_err(falha)?;
    let provisorio = gravador::provisorio(&p.destino);
    // A placa de vídeo grava quase sem gastar processador. Em um PC onde ela já saiu fora das regras, o Windows grava pelo processador.
    let placa = guardar::lembrado("Codificador", 0) != 1;
    let criar = |placa| codificador::Codificador::criar(&provisorio, m, placa);
    let (cod, placa) = match criar(placa) {
        Ok(c) => (c, placa),
        Err(_) if placa => (criar(false).map_err(falha)?, false),
        Err(e) => return Err(falha(e)),
    };
    let (manda, sons) = channel();
    let _ouvidos = [p.som_do_pc.then(|| som::ouvir(Aparelho::Pc, manda.clone())), p.microfone.then(|| som::ouvir(Aparelho::Microfone, manda.clone()))];
    drop(manda);
    let mut g = Gravacao::nova(fonte, m, cod, p.destino, comandos, sons);
    if placa {
        // Se a placa só reclamar na hora de escrever o primeiro quadro, o processador assume.
        let (provisorio, m2) = (provisorio.clone(), m);
        g.reserva(move || {
            guardar::lembrar("Codificador", 1);
            codificador::Codificador::criar(&provisorio, m2, false)
        });
    }
    gravador::rodar(g, &mut |r| {
        if placa && desobedeceu(&r) {
            guardar::lembrar("Codificador", 1);
        }
        avisar(r);
    });
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use gravador::Pronto;

    #[test]
    fn so_o_codificador_que_falha_perde_a_vez() {
        let pronto = |parou| Recado::Pronto(Box::new(Pronto { arquivo: r"C:\nao\existe.mp4".into(), segundos: 1.0, bytes: 1, miniatura: winshell::ui::Pixels { l: 1, a: 1, dados: vec![0; 4] }, parou_sozinho: parou }));
        assert!(desobedeceu(&Recado::Falhou(t!("Couldn't finish the video file"))));
        assert!(desobedeceu(&pronto(Some(t!("The video file couldn't be written")))));
        // Parar sem nada, disco cheio ou monitor desligado não são culpa dele.
        for r in [Recado::Falhou(t!("Nothing was recorded")), pronto(Some(t!("The disk is almost full"))), pronto(None), Recado::Descartado] {
            assert!(!desobedeceu(&r));
        }
    }
}
