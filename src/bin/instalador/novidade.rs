//! `--update`: a mesma janela do instalador, com uma pergunta só. Procura a última versão, conta qual é e, se você quiser, baixa, confere
//! e entrega ao instalador novo, que segue sozinho com as escolhas de antes. Sem `unsafe`.
use crate::{tela::Tela, trabalho::Fase};
use std::sync::{Arc, Mutex};
use winshell::{
    atualizacao::{self, Versao},
    ui::{janela::Avisador, *},
};

/// O instalador novo começa sem perguntar de novo: você já respondeu aqui.
pub const JA: &str = "--update-now";

#[derive(Clone, Debug, Default, PartialEq)]
enum Passo {
    #[default]
    Procurando,
    EmDia,
    Achou(Versao),
    Baixando(f32),
    /// O instalador novo já está aberto.
    Entregue,
    Falhou(String),
}
#[derive(Default)]
pub struct Novidade {
    passo: Arc<Mutex<Passo>>,
    comecou: bool,
}
fn por(onde: &Mutex<Passo>, tela: Avisador, p: Passo) {
    if let Ok(mut x) = onde.lock() {
        *x = p;
    }
    tela.avisar();
}
impl Novidade {
    pub fn nova(args: &[String]) -> Novidade {
        let mut n = Novidade::default();
        // Para as fotos: `--caso achou`, `baixando`, `em-dia`, `procurando` e `falhou`. Não entra na versão final.
        if cfg!(debug_assertions) {
            if let Some(c) = args.iter().position(|a| a == "--caso").and_then(|i| args.get(i + 1)) {
                n.comecou = true;
                n.passo = Arc::new(Mutex::new(match c.as_str() {
                    "achou" => Passo::Achou(Versao(9, 0, 0)),
                    "baixando" => Passo::Baixando(0.62),
                    "em-dia" => Passo::EmDia,
                    "falhou" => Passo::Falhou(t!("Couldn't download it from GitHub. Check your connection and try again.").into()),
                    _ => Passo::Procurando,
                }));
            }
        }
        n
    }
    fn passo(&self) -> Passo {
        self.passo.lock().map(|p| p.clone()).unwrap_or_default()
    }
    fn procurar(&self, tela: Avisador) {
        #[cfg(test)]
        if true {
            return crate::tela::provas::anotar("procurar");
        }
        let p = self.passo.clone();
        por(&p, tela, Passo::Procurando);
        std::thread::spawn(move || {
            let r = match atualizacao::procurar() {
                Some(v) if v > Versao::atual() => Passo::Achou(v),
                Some(_) => Passo::EmDia,
                None => Passo::Falhou(t!("Couldn't reach GitHub. Check your connection and try again.").into()),
            };
            por(&p, tela, r);
        });
    }
    fn baixar(&self, v: Versao, tela: Avisador) {
        #[cfg(test)]
        if true {
            return crate::tela::provas::anotar(format!("baixar {v}"));
        }
        let p = self.passo.clone();
        por(&p, tela, Passo::Baixando(0.0));
        std::thread::spawn(move || {
            let r = atualizacao::baixar(v, &|q| por(&p, tela, Passo::Baixando(q)))
                .and_then(|exe| std::process::Command::new(exe).arg(JA).spawn().map_err(|e| e.to_string()));
            por(&p, tela, r.map_or_else(Passo::Falhou, |_| Passo::Entregue));
        });
    }
}
impl App for Novidade {
    fn quadro(&mut self, q: &mut Quadro) {
        if !std::mem::replace(&mut self.comecou, true) {
            self.procurar(q.punho.avisador());
        }
        let p = self.passo();
        let fase = match &p {
            Passo::Baixando(v) => Fase::Fazendo(*v, String::new()),
            Passo::EmDia => Fase::Pronto(vec![]),
            _ => Fase::Perguntando,
        };
        let (mut r, pe) = Tela::moldura(q, &fase);
        match p {
            Passo::Procurando => Tela::titulo(q, &mut r, t!("Looking for a new version"), t!("Asking GitHub which one is the latest.")),
            Passo::EmDia => {
                Tela::titulo(q, &mut r, t!("You have the latest version"), &tf!("winshell {} is the newest one there is."; Versao::atual()));
                if Tela::botoes(q, pe, &[(t!("Close"), Botao::Principal)]).is_some() {
                    q.punho.fechar();
                }
            }
            Passo::Achou(v) => {
                let como = tf!("You have {}. The new one comes from GitHub and is checked before it opens. Windows then asks for your permission to install it."; Versao::atual());
                Tela::titulo(q, &mut r, &tf!("winshell {v} is here", v), &format!("{como}\n\n{}", t!("Your settings stay, and open windows keep working until you close them. The bar goes away for a moment and comes back.")));
                match Tela::botoes(q, pe, &[(t!("Update"), Botao::Principal), (t!("What's new"), Botao::Comum), (t!("Skip this version"), Botao::Leve)]) {
                    Some(0) => self.baixar(v, q.punho.avisador()),
                    Some(1) => q.depois("o que mudou", move |_| {
                        let _ = std::process::Command::new(winshell::arquivo::expandir(r"%SystemRoot%\explorer.exe")).arg(v.pagina()).spawn();
                    }),
                    Some(_) => q.depois("pular a versão", move |p| {
                        atualizacao::pular(v);
                        p.fechar();
                    }),
                    None => {}
                }
            }
            Passo::Baixando(v) => {
                Tela::titulo(q, &mut r, t!("Downloading"), &tf!("{}% so far. Closing this window cancels it."; (v * 100.0) as u32));
            }
            // A janela nova toma o lugar desta.
            Passo::Entregue => {
                Tela::titulo(q, &mut r, t!("Almost there"), t!("Opening the new installer."));
                q.punho.fechar();
            }
            Passo::Falhou(e) => {
                Tela::titulo(q, &mut r, t!("It didn't work"), &e);
                match Tela::botoes(q, pe, &[(t!("Try again"), Botao::Principal), (t!("Close"), Botao::Comum)]) {
                    Some(0) => self.procurar(q.punho.avisador()),
                    Some(_) => q.punho.fechar(),
                    None => {}
                }
            }
        }
    }
}
