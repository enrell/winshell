//! Bluetooth, rádio do Wi-Fi e modo avião. Ligar e desligar usa a mesma função pública da tela do Windows.
use crate::{
    escrita::permitido,
    nucleo::{servir, Acao, Canal, Novidade, Servico},
};
use std::sync::mpsc::{Receiver, Sender};
use windows::{
    core::*,
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::DeviceInformation,
        Radios::*,
    },
    Foundation::TypedEventHandler,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Qual {
    Bluetooth,
    Wifi,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Situacao {
    #[default]
    NaoTem,
    Desligado,
    Ligado,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Aparelho {
    pub nome: String,
    pub conectado: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Estado {
    pub bluetooth: Situacao,
    pub wifi: Situacao,
    /// Modo avião; `None` se o Windows não informa.
    pub aviao: Option<bool>,
    pub aparelhos: Vec<Aparelho>,
    /// O Windows não contou todos os aparelhos: pode haver um conectado que não está na lista.
    pub faltam: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Reler,
    Ligar(Qual, bool),
}

/// Objetos com aviso de mudança registrado: soltar o objeto solta o aviso.
#[derive(Default)]
pub struct Antenas {
    tx: Option<Sender<Pedido>>,
    radios: Vec<Radio>,
    classicos: Vec<BluetoothDevice>,
    baixos: Vec<BluetoothLEDevice>,
}
fn nossa(k: RadioKind) -> Option<Qual> {
    if k == RadioKind::Bluetooth {
        Some(Qual::Bluetooth)
    } else if k == RadioKind::WiFi {
        Some(Qual::Wifi)
    } else {
        None
    }
}
impl Antenas {
    fn listar(&mut self) -> Result<()> {
        self.radios = Radio::GetRadiosAsync()?.join()?.into_iter().filter(|r| r.Kind().ok().and_then(nossa).is_some()).collect();
        if let Some(tx) = &self.tx {
            for r in &self.radios {
                let tx = tx.clone();
                let _ = r.StateChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = tx.send(Pedido::Reler);
                    Ok(())
                }));
            }
        }
        Ok(())
    }
    /// Só os já emparelhados: procurar novos é com a tela do Windows. Um aparelho que dá erro não esconde os outros; `true` se algum ficou de fora.
    fn aparelhos(&mut self) -> (Vec<Aparelho>, bool) {
        self.classicos.clear();
        self.baixos.clear();
        let mut lidos = vec![];
        let classicos = BluetoothDevice::GetDeviceSelectorFromPairingState(true).and_then(|s| emparelhados(&s));
        let baixos = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).and_then(|s| emparelhados(&s));
        let mut faltam = classicos.is_err() || baixos.is_err();
        for d in classicos.unwrap_or_default() {
            lidos.push((|| {
                let b = BluetoothDevice::FromIdAsync(&d.Id()?)?.join()?;
                let a = Aparelho { nome: d.Name()?.to_string_lossy(), conectado: b.ConnectionStatus()? == BluetoothConnectionStatus::Connected };
                if let Some(tx) = self.tx.clone() {
                    let _ = b.ConnectionStatusChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = tx.send(Pedido::Reler);
                        Ok(())
                    }));
                }
                self.classicos.push(b);
                Ok(a)
            })());
        }
        for d in baixos.unwrap_or_default() {
            lidos.push((|| {
                let b = BluetoothLEDevice::FromIdAsync(&d.Id()?)?.join()?;
                let a = Aparelho { nome: d.Name()?.to_string_lossy(), conectado: b.ConnectionStatus()? == BluetoothConnectionStatus::Connected };
                if let Some(tx) = self.tx.clone() {
                    let _ = b.ConnectionStatusChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = tx.send(Pedido::Reler);
                        Ok(())
                    }));
                }
                self.baixos.push(b);
                Ok(a)
            })());
        }
        let (v, f) = juntar(lidos);
        faltam |= f;
        (v, faltam)
    }
}
fn emparelhados(seletor: &HSTRING) -> Result<Vec<DeviceInformation>> {
    Ok(DeviceInformation::FindAllAsyncAqsFilter(seletor)?.join()?.into_iter().collect())
}
/// Um aparelho que fala dos dois jeitos aparece uma vez só. Os conectados vêm primeiro.
fn juntar(lidos: Vec<Result<Aparelho>>) -> (Vec<Aparelho>, bool) {
    let mut v: Vec<Aparelho> = vec![];
    let mut faltam = false;
    for a in lidos {
        match a {
            Err(_) => faltam = true,
            Ok(a) if a.nome.trim().is_empty() => faltam |= a.conectado,
            Ok(a) => match v.iter_mut().find(|x| x.nome == a.nome) {
                Some(x) => x.conectado |= a.conectado,
                None => v.push(a),
            },
        }
    }
    v.sort_by_key(|a| (!a.conectado, a.nome.to_lowercase()));
    (v, faltam)
}
fn aviao() -> Option<bool> {
    winshell::registro::Chave::maquina().abrir(r"SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState").ok()?.numero("").map(|v| v != 0)
}
impl Servico for Antenas {
    type Pedido = Pedido;
    fn atender(&mut self, p: Pedido) -> std::result::Result<Option<(String, Option<Acao>)>, String> {
        let Pedido::Ligar(q, liga) = p else { return Ok(None) };
        permitido()?;
        let nome = if q == Qual::Bluetooth { "Bluetooth" } else { "Wi-Fi" };
        let nao = |porque: &str| tf!("Couldn't turn {} {nome}{porque}.", nome, porque; if liga { t!("on") } else { t!("off") });
        if self.radios.is_empty() {
            let _ = self.listar();
        }
        let r = self.radios.iter().find(|r| r.Kind().ok().and_then(nossa) == Some(q)).ok_or_else(|| nao(t!(": the device is no longer on this PC")))?;
        let pedido = || -> Result<RadioAccessStatus> {
            let a = Radio::RequestAccessAsync()?.join()?;
            if a != RadioAccessStatus::Allowed {
                return Ok(a);
            }
            r.SetStateAsync(if liga { RadioState::On } else { RadioState::Off })?.join()
        };
        match pedido() {
            Ok(RadioAccessStatus::Allowed) => Ok(None),
            Ok(RadioAccessStatus::DeniedByUser) => Err(nao(t!(": radio permission is turned off in Windows"))),
            Ok(_) => Err(nao(t!(": Windows didn't allow it"))),
            Err(e) => Err(crate::escrita::explicar(nao("").trim_end_matches('.'), &e)),
        }
    }
    fn estado(&mut self) -> Option<Novidade> {
        let _ = self.listar();
        let de = |q: Qual| {
            self.radios.iter().find(|r| r.Kind().ok().and_then(nossa) == Some(q)).map_or(Situacao::NaoTem, |r| {
                if r.State() == Ok(RadioState::On) {
                    Situacao::Ligado
                } else {
                    Situacao::Desligado
                }
            })
        };
        let (bluetooth, wifi) = (de(Qual::Bluetooth), de(Qual::Wifi));
        let aviao = if self.radios.is_empty() { None } else { aviao() };
        let (aparelhos, faltam) = if bluetooth == Situacao::Ligado { self.aparelhos() } else { Default::default() };
        Some(Novidade::Radios(Estado { bluetooth, wifi, aviao, aparelhos, faltam }))
    }
}
pub fn iniciar(canal: &Canal, tx: Sender<Pedido>, rx: Receiver<Pedido>) {
    canal.rodar(move |c| servir(&mut Antenas { tx: Some(tx), ..Default::default() }, &rx, c));
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn um_aparelho_com_erro_nao_esconde_os_outros() {
        let a = |n: &str, c| Ok(Aparelho { nome: n.into(), conectado: c });
        let falha = || Err(Error::from_hresult(HRESULT(0x8007001fu32 as i32)));
        let nomes = |l| {
            let (v, f) = juntar(l);
            (v.iter().map(|a| format!("{}{}", if a.conectado { "*" } else { "" }, a.nome)).collect::<Vec<_>>().join(" "), f)
        };
        assert_eq!(nomes(vec![a("Mouse", false), falha(), a("fone", true), a("Mouse", true), a("Caixa", false)]), ("*fone *Mouse Caixa".into(), true));
        assert_eq!(nomes(vec![a("Mouse", true)]), ("*Mouse".into(), false));
        // Sem nome não dá para mostrar; conectado, conta como faltando.
        assert_eq!(nomes(vec![a(" ", true)]), (String::new(), true));
        assert_eq!(nomes(vec![a("", false)]), (String::new(), false));
        assert_eq!(nomes(vec![]), (String::new(), false));
    }
}
