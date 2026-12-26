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
    /// Só os já emparelhados: procurar novos é com a tela do Windows.
    fn aparelhos(&mut self) -> Result<Vec<Aparelho>> {
        let mut v: Vec<Aparelho> = vec![];
        self.classicos.clear();
        self.baixos.clear();
        let mut por = |nome: String, conectado: bool| {
            if nome.trim().is_empty() {
                return;
            }
            match v.iter_mut().find(|a| a.nome == nome) {
                Some(a) => a.conectado |= conectado,
                None => v.push(Aparelho { nome, conectado }),
            }
        };
        for d in DeviceInformation::FindAllAsyncAqsFilter(&BluetoothDevice::GetDeviceSelectorFromPairingState(true)?)?.join()? {
            let Ok(b) = BluetoothDevice::FromIdAsync(&d.Id()?).and_then(|a| a.join()) else { continue };
            por(d.Name()?.to_string_lossy(), b.ConnectionStatus()? == BluetoothConnectionStatus::Connected);
            if let Some(tx) = &self.tx {
                let tx = tx.clone();
                let _ = b.ConnectionStatusChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = tx.send(Pedido::Reler);
                    Ok(())
                }));
            }
            self.classicos.push(b);
        }
        for d in DeviceInformation::FindAllAsyncAqsFilter(&BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?)?.join()? {
            let Ok(b) = BluetoothLEDevice::FromIdAsync(&d.Id()?).and_then(|a| a.join()) else { continue };
            por(d.Name()?.to_string_lossy(), b.ConnectionStatus()? == BluetoothConnectionStatus::Connected);
            if let Some(tx) = &self.tx {
                let tx = tx.clone();
                let _ = b.ConnectionStatusChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = tx.send(Pedido::Reler);
                    Ok(())
                }));
            }
            self.baixos.push(b);
        }
        v.sort_by_key(|a| (!a.conectado, a.nome.to_lowercase()));
        Ok(v)
    }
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
        Some(Novidade::Radios(Estado {
            bluetooth,
            wifi,
            aviao: if self.radios.is_empty() { None } else { aviao() },
            aparelhos: if bluetooth == Situacao::Ligado { self.aparelhos().unwrap_or_default() } else { vec![] },
        }))
    }
}
pub fn iniciar(canal: &Canal, tx: Sender<Pedido>, rx: Receiver<Pedido>) {
    canal.rodar(move |c| servir(&mut Antenas { tx: Some(tx), ..Default::default() }, &rx, c));
}
