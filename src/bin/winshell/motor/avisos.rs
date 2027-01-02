//! Avisos que os programas mandaram e continuam na central do Windows. Precisa da sua permissão em Privacidade › Notificações.
use super::{
    correio::{Correio, Novidade},
    oficina::Linha,
    tempo::{self, Momento},
};
use windows::{
    core::*,
    UI::Notifications::{Management::*, *},
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Aviso {
    pub id: u32,
    /// O nome de quem mandou.
    pub programa: String,
    /// Para abrir o programa que mandou.
    pub app: String,
    pub titulo: String,
    pub texto: String,
    pub quando: Option<Momento>,
    /// A hora de `quando` do jeito que você escolheu no Windows, pronta para a tela.
    pub hora: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Acesso {
    #[default]
    Lendo,
    Sim,
    /// O Windows ou você não deixou ler.
    Nao,
}
const MAXIMO: usize = 60;

pub fn ler() -> (Acesso, Vec<Aviso>) {
    let Ok(o) = UserNotificationListener::Current() else { return (Acesso::Nao, vec![]) };
    if o.GetAccessStatus() != Ok(UserNotificationListenerAccessStatus::Allowed) {
        return (Acesso::Nao, vec![]);
    }
    let Ok(l) = o.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()) else { return (Acesso::Nao, vec![]) };
    let mut v: Vec<(i64, Aviso)> = l.into_iter().filter_map(|n| um(&n).ok()).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.truncate(MAXIMO);
    (Acesso::Sim, v.into_iter().map(|a| a.1).collect())
}
fn um(n: &UserNotification) -> Result<(i64, Aviso)> {
    let i = n.AppInfo();
    let programa = i.as_ref().ok().and_then(|i| i.DisplayInfo().and_then(|d| d.DisplayName()).ok()).map(|n| n.to_string_lossy()).unwrap_or_default();
    let app = i.ok().and_then(|i| i.AppUserModelId().ok()).map(|n| n.to_string_lossy()).unwrap_or_default();
    let mut linhas = n
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?
        .GetTextElements()?
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|t| t.to_string_lossy().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty());
    let t = n.CreationTime()?.universal_time;
    let quando = tempo::de_filetime(t.max(0) as u64);
    Ok((
        t,
        Aviso {
            id: n.Id()?,
            programa,
            app,
            titulo: linhas.next().unwrap_or_default(),
            texto: linhas.collect::<Vec<_>>().join(" "),
            quando,
            hora: quando.map(super::sistema::hora_de).unwrap_or_default(),
        },
    ))
}
/// Pede ao Windows para avisar quando chegar outro. Alguns só aceitam isso de programas da Loja: aí devolve `false` e a barra relê uma vez por minuto.
pub fn vigiar(correio: Correio, linha: Linha) -> bool {
    UserNotificationListener::Current()
        .and_then(|o| {
            o.NotificationChanged(&windows::Foundation::TypedEventHandler::new(move |_, _| {
                let c = correio.clone();
                linha.fazer(move || contar(&c));
                Ok(())
            }))
        })
        .is_ok()
}
pub fn contar(c: &Correio) {
    let (a, l) = ler();
    c.mandar(Novidade::Avisos(a, l));
}
/// Tira da central, como o X do Windows.
pub fn tirar(ids: &[u32]) {
    if let Ok(o) = UserNotificationListener::Current() {
        for i in ids {
            let _ = o.RemoveNotification(*i);
        }
    }
}
