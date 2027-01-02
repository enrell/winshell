//! A bateria, contada do mesmo jeito na barra e nos Ajustes.
//! `unsafe` aqui: uma pergunta ao Windows, que preenche uma estrutura nossa.
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bateria {
    /// De 0 a 100.
    pub carga: u8,
    /// O carregador está ligado.
    pub tomada: bool,
    /// E a carga está subindo. Cheia, com o limite do fabricante ou com um carregador fraco, ela fica parada.
    pub carregando: bool,
    /// Minutos que ainda dura, quando o Windows estima.
    pub resta: Option<u32>,
}
impl Bateria {
    /// Hora de procurar o carregador.
    pub fn baixa(&self) -> bool {
        self.carga <= 20 && !self.tomada
    }
}

/// `None` em PC sem bateria, ou enquanto o Windows não sabe quanto ela tem.
pub fn bateria() -> Option<Bateria> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    entender(&s)
}
fn entender(s: &SYSTEM_POWER_STATUS) -> Option<Bateria> {
    const CARREGANDO: u8 = 8;
    const SEM_BATERIA: u8 = 128;
    // 255 é "não sei": nenhum dos sinais vale, mas a porcentagem ainda pode valer.
    let sinais = if s.BatteryFlag == u8::MAX { 0 } else { s.BatteryFlag };
    if sinais & SEM_BATERIA != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    let carregando = sinais & CARREGANDO != 0;
    // O sinal da tomada às vezes chega depois do da carga; sem tomada, nada carrega.
    let tomada = s.ACLineStatus == 1 || carregando;
    Some(Bateria { carga: s.BatteryLifePercent, tomada, carregando, resta: (s.BatteryLifeTime != u32::MAX && !tomada).then_some(s.BatteryLifeTime / 60) })
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Tomada, sinais, porcentagem e segundos que restam, como o Windows entrega.
    fn e(tomada: u8, sinais: u8, carga: u8, resta: u32) -> Option<Bateria> {
        entender(&SYSTEM_POWER_STATUS { ACLineStatus: tomada, BatteryFlag: sinais, BatteryLifePercent: carga, BatteryLifeTime: resta, ..Default::default() })
    }
    const NAO_SEI: u32 = u32::MAX;
    #[test]
    fn na_bateria() {
        assert_eq!(e(0, 0, 55, 5400), Some(Bateria { carga: 55, tomada: false, carregando: false, resta: Some(90) }));
        // Baixa (2) e crítica (4) não mudam nada do que é contado.
        assert_eq!(e(0, 2, 16, NAO_SEI), Some(Bateria { carga: 16, tomada: false, carregando: false, resta: None }));
        assert!(e(0, 4, 3, 300).unwrap().baixa() && e(0, 0, 20, 0).unwrap().baixa() && !e(0, 0, 21, 0).unwrap().baixa());
    }
    #[test]
    fn carregando_e_so_ligada_sao_coisas_diferentes() {
        // O caso de quem acabou de ligar o carregador com 16%: pouco, mas já não é hora de alarme.
        let b = e(1, 8 | 2, 16, NAO_SEI).unwrap();
        assert!(b.tomada && b.carregando && !b.baixa() && b.resta.is_none());
        // Cheia, ou parada no limite do fabricante: na tomada, sem carregar.
        for (sinais, carga) in [(1, 100), (0, 80), (2, 9)] {
            let b = e(1, sinais, carga, NAO_SEI).unwrap();
            assert!(b.tomada && !b.carregando && !b.baixa(), "{sinais} {carga}");
        }
        // A carga já sobe e o sinal da tomada ainda não chegou, ou não é conhecido.
        for tomada in [0, 255] {
            let b = e(tomada, 8, 40, 7200).unwrap();
            assert!(b.tomada && b.carregando && b.resta.is_none(), "{tomada}");
        }
    }
    #[test]
    fn sem_bateria_ou_sem_resposta() {
        assert_eq!(e(1, 128, 255, NAO_SEI), None);
        assert_eq!(e(1, 128, 50, NAO_SEI), None);
        assert_eq!(e(1, 255, 255, NAO_SEI), None);
        assert_eq!(e(0, 0, 255, NAO_SEI), None);
        // Os sinais não chegaram, a porcentagem sim: conta o que se sabe, sem inventar que carrega.
        assert_eq!(e(0, 255, 70, NAO_SEI), Some(Bateria { carga: 70, tomada: false, carregando: false, resta: None }));
    }
    #[test]
    fn a_deste_pc_faz_sentido() {
        if let Some(b) = bateria() {
            assert!(b.carga <= 100 && (!b.carregando || b.tomada) && (b.resta.is_none() || !b.tomada));
        }
    }
}
