//! winshell-arquivos: o explorador de arquivos. Uma barra só, uma lista de lugares, e a visão certa para cada pasta.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
extern crate winshell;
mod acoes;
mod app;
mod arranjo;
mod arraste;
mod barra;
mod busca;
mod cabecalhos;
mod celulas;
mod compactar;
mod detalhes;
mod dialogos;
mod discos;
mod enderecos;
mod fundo;
mod gestos;
mod itens;
mod lateral;
mod lista;
mod listar;
mod menus;
mod miniaturas;
mod miolo;
mod nativo;
mod operacoes;
mod painel;
mod pecas;
mod previa;
#[cfg(test)]
mod provas;
mod rapida;
mod rodape;
mod som;
mod tamanhos;
mod teclas;
mod transferencia;
mod vigia;

use app::Arquivos;
use std::process::ExitCode;
use windows::{
    core::*,
    Win32::{
        System::Ole::*,
        UI::WindowsAndMessaging::*,
    },
};
use winshell::{
    tela::{self, Preferencias},
    ui::{ic, rodar, App, Evento, Opcoes, Punho, Quadro, AMARELO},
};

/// O programa nasce no primeiro quadro, quando a janela já existe para receber avisos e arquivos arrastados.
struct Janela {
    pedido: Option<String>,
    dentro: Option<Arquivos>,
}
impl App for Janela {
    fn quadro(&mut self, q: &mut Quadro) {
        let (p, pedido) = (q.punho, &mut self.pedido);
        self.dentro.get_or_insert_with(|| Arquivos::novo(p, pedido.take())).quadro(q);
    }
    fn fechar(&mut self, _: Punho) -> bool {
        self.dentro.as_mut().is_none_or(Arquivos::quer_fechar)
    }
    fn dispositivo_novo(&mut self) {
        if let Some(a) = &mut self.dentro {
            a.minis.limpar();
            a.mostra = Default::default();
        }
    }
    fn mensagem(&mut self, _: Punho, m: u32, w: usize, l: isize) -> Option<isize> {
        if let Some(r) = nativo::mensagem(m, w, l) {
            return Some(r);
        }
        if let Some(a) = &mut self.dentro {
            match m {
                WM_QUERYENDSESSION if a.segurar_o_pc() => return Some(0),
                WM_ENDSESSION => a.fim_da_sessao(w != 0),
                WM_TIMER if w == nativo::SAIR => a.cuidar_da_saida(),
                _ => {}
            }
        }
        if m == nativo::MUDOU || m == WM_DEVICECHANGE {
            if let Some(a) = &mut self.dentro {
                a.sistema_mudou();
            }
            return (m == nativo::MUDOU).then_some(0);
        }
        None
    }
}

impl Arquivos {
    fn quadro(&mut self, q: &mut Quadro) {
        self.soltou_agora = matches!(q.evento(), Some(Evento::Solta { botao: 0 }));
        self.tocou(q);
        match q.evento() {
            Some(Evento::Aperta { botao: 0, duplo }) => {
                self.segundo_clique = duplo;
                self.gesto.desceu();
            }
            Some(Evento::Tecla { .. }) => self.segundo_clique = false,
            // Outro botão no meio de um gesto é para desistir dele, e não abre menu nem volta de pasta.
            Some(Evento::Aperta { .. } | Evento::Solta { botao: 1.. }) if self.gesto.apertado() => {
                q.consumir();
                self.desistir(q);
            }
            _ => {}
        }
        self.cor_erro = q.t.erro;
        self.minis.comecar();
        self.receber(q);
        self.cuidar_do_tempo(q);
        self.teclas(q);
        arraste::mesa(&self.mesa).zonas.clear();
        let titulo = self.a().local.nome();
        if titulo != self.titulo {
            // O nome da janela acompanha a pasta: é ele que aparece na barra de tarefas e no Alt+Tab.
            q.punho.titulo(&titulo);
            self.titulo = titulo;
        }
        let mut d = q.area;
        let topo = d.topo(barra::ALTURA);
        self.barra(q, topo);
        if self.abas.len() > 1 {
            let f = d.topo(40.0);
            self.fila_de_abas(q, f);
        }
        let l = d.esq(if q.area.l < 720.0 { lateral::ESTREITA } else { lateral::LARGURA });
        self.lateral(q, l);
        // O painel só entra quando sobra lugar para os arquivos, e nos discos não teria o que dizer.
        let cabe = painel::largura(d.l, self.gosto.painel_l);
        let quer = self.gosto.painel && !(self.a().local == enderecos::Local::Computador && !self.a().buscando());
        let painel = cabe.filter(|_| quer);
        self.painel_a_vista = painel.is_some();
        if let Some(l) = painel {
            let livre = d.l;
            let p = d.dir(l + 8.0);
            self.painel(q, p, livre);
        }
        if self.a().busca.is_some() && !self.a().na_lista() {
            let f = d.topo(40.0);
            self.filtros(q, winshell::ui::ret(f.x + 8.0, f.y + 2.0, f.l - 24.0, 32.0));
        }
        self.miolo(q, d);
        q.tocar(winshell::ui::id("fim da lista"), winshell::ui::ret(d.x, d.base() - 1.0, 1.0, 1.0), winshell::ui::Papel::Area, "");
        self.rodape(q, d);
        self.arraste_interno(q);
        if let Some(a) = self.depois_de_desenhar.take() {
            self.fazer(q, a);
        }
        self.cuidar_da_previa(q, self.painel_a_vista);
        self.visao_rapida(q);
        self.janela_visao(q);
        self.menus(q);
        self.dialogos(q);
        self.minis.acabar();
        self.pedir_detalhes();
        self.pedir_tamanhos();
    }
    /// O arraste que nasceu aqui: etiqueta, abas que se abrem, e a passagem para o arraste do Windows ao sair da janela.
    fn arraste_interno(&mut self, q: &mut Quadro) {
        self.etiqueta(q);
        self.abrir_aba_pairada(q);
        // Só aqui o botão sobe para os itens: todos os lugares que aceitam algo já foram anotados.
        if self.soltou_agora {
            self.laco = None;
            let f = self.gesto.subiu(self.soltou_em.take());
            self.obedecer(q, f);
            self.arrastando = None;
            return;
        }
        if self.arrastando.is_none() || q.rato().is_some_and(|p| q.area.recuar(1.0).contem(p)) {
            return;
        }
        let a = self.arrastando.take();
        self.desistir(q);
        if let (Some(a), Some(_)) = (a, q.rato()) {
            let c = self.canal.clone();
            q.depois("arrastar para fora", move |punho| {
                c.mandar(fundo::Novidade::Arrastou(arraste::levar_para_fora(punho, &a.itens)));
            });
        }
    }
}

/// Um explorador elevado passaria os poderes de administrador para tudo que você abrisse a partir dele.
/// Se alguém o abriu assim, ele se abre de novo como você, pelo Explorer do Windows, e este sai.
fn reabrir_sem_administrador(pedido: &str) -> bool {
    if !tela::elevado_a_toa() {
        return false;
    }
    // O Explorer não repassa argumentos: o destino fica guardado por alguns segundos.
    if let Some(p) = Preferencias::abrir("Arquivos") {
        p.gravar_texto("Pendente", &format!("{}|{pedido}", itens::agora() / itens::SEGUNDO));
    }
    tela::reabrir_sem_administrador()
}
fn pendente() -> Option<String> {
    let p = Preferencias::abrir("Arquivos")?;
    let t = p.texto("Pendente")?;
    p.apagar("Pendente");
    let (quando, o_que) = t.split_once('|')?;
    let idade = itens::agora() / itens::SEGUNDO - quando.parse::<i64>().ok()?;
    ((0..30).contains(&idade) && !o_que.is_empty()).then(|| o_que.to_string())
}

fn main() -> ExitCode {
    let pedido = winshell::ui::argumentos().join(" ");
    let teste = transferencia::em_teste();
    if !teste && reabrir_sem_administrador(&pedido) {
        return ExitCode::SUCCESS;
    }
    winshell::ui::adiantar();
    let pedido = if pedido.trim().is_empty() && !teste { pendente() } else { Some(pedido) };
    // SAFETY: inicia o COM nesta linha, a mesma que desenha; o arrastar e soltar do Windows exige isto.
    let r = tela::iniciar().and_then(|_| unsafe { OleInitialize(None) }).and_then(|_| {
        rodar(
            Opcoes { classe: "WinshellArquivos", titulo: t!("Files"), lembrar: Some("Arquivos"), marca: Some((ic::PASTA, AMARELO)), ..Default::default() },
            Janela { pedido, dentro: None },
        )
    });
    match r {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            // SAFETY: mensagem simples, sem janela dona.
            unsafe {
                MessageBoxW(None, &HSTRING::from(fundo::texto_do_erro(&e)), &HSTRING::from(t!("Files")), MB_ICONERROR);
            }
            ExitCode::FAILURE
        }
    }
}
