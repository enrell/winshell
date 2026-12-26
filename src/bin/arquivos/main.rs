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
mod deflate;
mod detalhes;
mod dialogos;
mod discos;
mod enderecos;
mod fundo;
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
mod rapida;
mod rodape;
mod som;
mod tamanhos;
mod teclas;
mod transferencia;
mod vigia;

use app::{Arquivos, Dialogo};
use std::process::ExitCode;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::*,
        System::{Ole::*, Threading::*},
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
        let Some(a) = &mut self.dentro else { return true };
        if !a.trabalhos.is_empty() && !a.pode_fechar {
            a.dialogo = Some(Dialogo::Fechar);
            a.punho.redesenhar();
            return false;
        }
        a.encerrar();
        true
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
        let cabe = d.l - self.gosto.painel_l - 8.0 >= 400.0;
        self.painel_a_vista = self.gosto.painel && cabe && !(self.a().local == enderecos::Local::Computador && !self.a().buscando());
        if self.painel_a_vista {
            let p = d.dir(self.gosto.painel_l + 8.0);
            self.painel(q, p);
        }
        if self.a().busca.is_some() {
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
        if self.arrastando.is_none() {
            return;
        }
        let Some(p) = q.rato() else {
            self.arrastando = None;
            return;
        };
        if self.soltou_agora {
            return self.soltou(p, q.mods());
        }
        if !q.area.recuar(1.0).contem(p) {
            if let Some(a) = self.arrastando.take() {
                self.aperto = None;
                let c = self.canal.clone();
                q.depois("arrastar para fora", move |punho| {
                    c.mandar(fundo::Novidade::Arrastou(arraste::levar_para_fora(punho, &a.itens)));
                });
            }
        }
    }
}

/// Um explorador elevado passaria os poderes de administrador para tudo que você abrisse a partir dele.
/// Se alguém o abriu assim, ele se abre de novo como você, pelo Explorer do Windows, e este sai.
fn reabrir_sem_administrador(pedido: &str) -> bool {
    fn elevado() -> bool {
        // SAFETY: a leitura cabe em `e`, com o tamanho informado, e o identificador é fechado em seguida.
        unsafe {
            let mut t = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
                return false;
            }
            let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
            let ok = GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_ok();
            let _ = CloseHandle(t);
            ok && e.TokenIsElevated != 0
        }
    }
    if !elevado() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    // O Explorer não repassa argumentos: o destino fica guardado por alguns segundos.
    if let Some(p) = Preferencias::abrir("Arquivos") {
        p.gravar_texto("Pendente", &format!("{}|{pedido}", itens::agora() / itens::SEGUNDO));
    }
    std::process::Command::new("explorer.exe").arg(exe).spawn().is_ok()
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
