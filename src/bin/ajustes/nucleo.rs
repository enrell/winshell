//! Conversa entre a janela e as linhas de execução que falam com o Windows. A janela nunca espera por elas.
use crate::*;
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Receiver, Sender},
    Arc,
};
use winshell::ui::{Avisador, Pixels};

/// Notícias que chegam à janela.
pub enum Novidade {
    Som(som::Estado),
    Niveis(Vec<(som::Alvo, f32)>),
    Telas(Vec<monitor::Monitor>),
    Confirmar(Option<u32>),
    /// O brilho de cada monitor. `true`: um deles acabou de recusar o que foi pedido, e vale o que está aqui.
    Brilhos(Vec<(String, brilho::Brilho)>, bool),
    Rede(Box<rede::Estado>),
    Trafego(rede::Amostra),
    Wifi(wifi::Estado),
    Radios(radios::Estado),
    Partida(partida::Estado),
    Contagem(usize),
    Pc(Box<pc::Estado>),
    Uso(ocupacao::Estado),
    Visual(visual::Estado),
    Padroes(Vec<padroes::Tipo>),
    Windows(Box<janelas::Estado>),
    Figura(String, Option<Pixels>),
    /// O papel de parede e a versão desfocada dele, para o vidro da miniatura.
    Papel(String, Option<Box<(Pixels, Pixels)>>),
    /// Imagem escolhida para o papel de parede.
    Escolhido(String),
    /// A combinação que você apertou; `None` se desistiu.
    Teclas(Option<winshell::atalhos::Combo>),
    AlvoDeAtalho(String),
    /// Programa escolhido à mão para um tipo de arquivo.
    Programa(&'static str, String),
    /// Deu certo: frase curta e, se houver, como voltar atrás.
    Feito(String, Option<Acao>),
    /// Não deu: a frase explica; o estado certo chega junto e a chave volta sozinha.
    Falhou(String),
    /// A placa foi testada. `None`: não respondeu, e nada mudou.
    Placa(winshell::ui::gpu::Uso, Option<String>),
    /// O download do modelo de voz andou ou acabou.
    Voz(voz_tela::Passo),
    /// Os plugins que estão na pasta.
    Plugins(Vec<winshell::plugins::Plugin>),
}

/// Por onde cada linha de execução manda notícias. Barato de clonar.
#[derive(Clone)]
pub struct Canal {
    pub tx: Sender<Novidade>,
    pub av: Avisador,
    /// A janela está aberta em uma página que mostra algo ao vivo.
    pub vivo: Arc<AtomicBool>,
}
impl Canal {
    /// `false` quando a janela já fechou: hora de a linha de execução terminar.
    pub fn mandar(&self, n: Novidade) -> bool {
        let ok = self.tx.send(n).is_ok();
        if ok {
            self.av.avisar();
        }
        ok
    }
    pub fn falhou(&self, t: impl Into<String>) {
        self.mandar(Novidade::Falhou(t.into()));
    }
    pub fn vivo(&self) -> bool {
        self.vivo.load(Relaxed)
    }
    /// Trabalho único, fora da janela, com COM pronto para uso.
    pub fn rodar(&self, f: impl FnOnce(&Canal) + Send + 'static) {
        let c = self.clone();
        std::thread::spawn(move || {
            let _com = winshell::sistema::Com::iniciar();
            f(&c);
        });
    }
}

/// Quem cuida de um assunto do Windows. O laço é o mesmo para todos: `servir`.
pub trait Servico {
    type Pedido: PartialEq;
    /// Faz o que foi pedido. Devolve, se vale a pena contar, a frase e como desfazer; ou por que não deu.
    fn atender(&mut self, p: Self::Pedido) -> Result<Option<(String, Option<Acao>)>, String>;
    /// O estado de agora, lido do Windows.
    fn estado(&mut self) -> Option<Novidade>;
}
/// Publica o estado, espera pedidos, atende e publica de novo. Pedidos iguais que se acumularam viram um só.
pub fn servir<S: Servico>(s: &mut S, rx: &Receiver<S::Pedido>, canal: &Canal) {
    loop {
        if let Some(n) = s.estado() {
            if !canal.mandar(n) {
                return;
            }
        }
        let Ok(p) = rx.recv() else { return };
        let mut fila = vec![p];
        while let Ok(p) = rx.try_recv() {
            if fila.last() != Some(&p) {
                fila.push(p);
            }
        }
        for p in fila {
            match s.atender(p) {
                Ok(Some((t, d))) => {
                    canal.mandar(Novidade::Feito(t, d));
                }
                Ok(None) => {}
                Err(t) => canal.falhou(t),
            }
        }
    }
}

/// O sistema de verdade ou o de mentira, para conferir telas e ações sem mexer no PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Real,
    Exemplo,
}

/// Tudo que o usuário pode pedir. Menus, botões e "Desfazer" usam o mesmo caminho.
#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Ir(Pagina, String),
    Abrir(String),
    Copiar(String, &'static str),
    MostrarNaPasta(String),
    Reler,
    Som(som::Pedido),
    Tela(monitor::Pedido),
    Brilho(String, u32),
    LerBrilho(Vec<brilho::Tela>),
    LerPc,
    LerPadroes,
    LerWindows,
    Atalho(atalhos_tela::Pedido),
    Barra(barra_tela::Pedido),
    Voz(voz_tela::Pedido),
    /// Quem abre um tipo de arquivo dentro do winshell.
    Padrao(&'static str, winshell::padroes::Escolha),
    EscolherPrograma(&'static str),
    Rede(rede::Pedido),
    Wifi(wifi::Pedido),
    Radio(radios::Pedido),
    Partida(partida::Pedido),
    Visual(visual::Pedido),
    EscolherPapel,
    /// Mede o disco da letra; `None` para no meio.
    Medir(Option<(String, bool)>),
    Aparencia(winshell::ui::Aparencia),
    /// Qual placa de vídeo desenha. `None`: automática.
    Placa(winshell::ui::gpu::Uso, Option<String>),
    /// Olhar uma vez por dia se saiu uma versão do winshell.
    AvisarVersao(bool),
    ProcurarVersao,
    /// `None`: o do Windows.
    Idioma(Option<winshell::idioma::Idioma>),
    /// Pede confirmação antes de fazer: título, texto, botão e o que fazer.
    Confirmar(Box<(String, String, &'static str, Acao)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Pagina {
    #[default]
    Aparencia,
    Barra,
    Janelas,
    Som,
    Tela,
    Rede,
    Partida,
    Pc,
    Aplicativos,
    Atalhos,
    Voz,
    Windows,
}
impl Pagina {
    pub const TODAS: [Pagina; 12] = [
        Pagina::Aparencia,
        Pagina::Barra,
        Pagina::Janelas,
        Pagina::Som,
        Pagina::Tela,
        Pagina::Rede,
        Pagina::Partida,
        Pagina::Pc,
        Pagina::Aplicativos,
        Pagina::Atalhos,
        Pagina::Voz,
        Pagina::Windows,
    ];
    pub fn nome(self) -> &'static str {
        [t!("Appearance"), t!("Bar"), t!("Window layout"), t!("Sound"), t!("Display"), t!("Network"), t!("Startup"), t!("System"), t!("Default apps|short"), t!("Shortcuts"), t!("Voice typing"), "Windows"][self as usize]
    }
    /// Nome aceito na linha de comando e pela barra.
    pub fn chave(self) -> &'static str {
        ["aparencia", "barra", "janelas", "som", "tela", "rede", "inicializacao", "sistema", "aplicativos", "atalhos", "voz", "windows"][self as usize]
    }
    pub fn de(t: &str) -> Option<Pagina> {
        let t = busca::simples(t);
        Pagina::TODAS.into_iter().find(|p| p.chave() == t)
    }
    /// Cor do palco. O amarelo é a cor de destaque de fábrica, por isso as linhas ficam sempre sobre o fundo escuro.
    pub fn cor(self) -> winshell::ui::Cor {
        use winshell::ui::*;
        [VIOLETA, Cor::hex(0x7fdcff), Cor::hex(0x5ee0c0), CORAL, AZUL, VERDE, AMARELO, LARANJA, Cor::hex(0xf4f4f8), Cor::hex(0xff9ad5), Cor::hex(0xb9ee5a), MARINHO][self as usize]
    }
}

#[cfg(test)]
pub fn canal_de_teste() -> (Canal, std::sync::mpsc::Receiver<Novidade>) {
    let (tx, rx) = std::sync::mpsc::channel();
    (Canal { tx, av: winshell::ui::Punho { h: Default::default() }.avisador(), vivo: Arc::new(AtomicBool::new(true)) }, rx)
}
