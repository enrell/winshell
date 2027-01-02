//! Tudo que se pode mandar fazer, em um lugar só: botões, menu e teclado chamam as mesmas ações. Sem `unsafe`.
use std::{path::PathBuf, sync::Arc};
use winshell::ui::{quadro::{Mods, Tecla}, *};

use crate::{ler::Falha, 
    acoes::{self, Apagada}, edicao::{aplicar_dono, Edicao, Giro}, gravar::{redimensionar, Formato, Origem}, janelas::{Janela, Salvar},
    ler::{abrir, nunca, Codec}, lista::Ordem, prefs::mesmo,
    troca::{self, ParaCopiar}, visor::{Fonte, Modo, Recado, Visor},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Abrir, AbrirPasta, AbrirCaminho(PathBuf), Colar, Inicio, Favoritas, LimparRecentes,
    Proxima, Anterior, Primeira, Ultima, Pagina(i32), Quadro(i32), Tocar,
    Ajustar, Cem, Mais, Menos, TelaCheia, Apresentar, Info, Atalhos,
    Favoritar, SoFavoritas, Ordenar(Ordem),
    GirarDireita, GirarEsquerda, Espelhar, EspelharVertical, Editar(Modo), Desfazer, Refazer, Descartar,
    SalvarCopia, SalvarPorCima, CopiarImagem, CopiarArquivo, Renomear, Excluir, Restaurar(Apagada),
    AbrirCom, MostrarNaPasta, PapelDeParede, Imprimir, Loja(Codec), TentarDeNovo,
}

impl Acao {
    /// Com a tecla segura, só se repete o que anda: pela lista, pelas páginas, pelo zoom e pelo histórico.
    fn se_repete(&self) -> bool {
        use Acao::*;
        matches!(self, Proxima | Anterior | Primeira | Ultima | Pagina(_) | Quadro(_) | Mais | Menos | Desfazer | Refazer)
    }
    /// Mexe no arquivo ou o leva para outro programa: precisa ser o que a pessoa está vendo.
    fn do_arquivo(&self) -> bool { use Acao::*; matches!(self, Excluir | Renomear | CopiarArquivo | MostrarNaPasta | AbrirCom | Imprimir | Favoritar) }
    /// Espera a gravação desta foto terminar. `por_cima`: o próprio arquivo está virando a versão editada, e mexer agora seria mexer na de antes.
    fn espera_gravar(&self, por_cima: bool) -> bool {
        use Acao::*;
        matches!(self, SalvarCopia | SalvarPorCima | Renomear | Excluir)
            || por_cima && matches!(self, GirarDireita | GirarEsquerda | Espelhar | EspelharVertical | Editar(_) | Desfazer | Refazer | Descartar)
    }
    /// Se vale agora. `chegou`: a foto pedida já é a que está na tela.
    fn vale(&self, repetida: bool, chegou: bool) -> bool { (!repetida || self.se_repete()) && (chegou || !self.do_arquivo()) }
}

/// Acima disto, copiar a imagem ocuparia memória demais da área de transferência.
const MAXIMO_COPIAR: u64 = 120_000_000;

pub const DIREITA: Giro = Giro { quartos: 1, espelho: false };
pub const ESQUERDA: Giro = Giro { quartos: 3, espelho: false };
pub const ESPELHO: Giro = Giro { quartos: 0, espelho: true };
/// De cabeça para baixo e espelhada é o mesmo que espelhar na vertical.
pub const VERTICAL: Giro = Giro { quartos: 2, espelho: true };

impl Visor {
    /// De onde sair os pixels em resolução cheia: do arquivo, da imagem colada ou do quadro do GIF que está na tela.
    pub fn origem(&self) -> Option<Origem> {
        if let Some(c) = &self.colada { return Some(Origem::Memoria(c.cheia.clone())); }
        if let Some(p) = self.tocador.as_ref().and_then(|t| t.px.clone()) { return Some(Origem::Memoria(p)); }
        let f = self.foto()?;
        Some(Origem::Arquivo(f.caminho.clone(), self.pagina_pedida()))
    }
    fn girar(&mut self, g: Giro) { if !self.da_para_editar() { return; } let mut e = self.edicao(); e.girar(g); self.editar(e, 0); }
    /// Há uma foto na tela, sem erro.
    pub fn da_para_editar(&self) -> bool { self.chegou() && self.falha().is_none() }
    /// O formato em que o original pode ser gravado de novo, se puder.
    pub fn formato_original(&mut self) -> Option<Formato> {
        let f = self.foto().filter(|_| self.colada.is_none() && self.tocador.is_none())?;
        let p = self.pronta().filter(|p| p.quadros == 1)?;
        Formato::de_extensao(&crate::ler::extensao(&f.caminho)).filter(|x| x.nome() == p.formato)
    }
    /// O que dizer a quem quer trocar um original que não dá para trocar.
    fn so_copia(&mut self) -> Option<&'static str> {
        let sabemos = self.foto().is_some_and(|f| Formato::de_extensao(&crate::ler::extensao(&f.caminho)).is_some());
        let motivo = self.pronta().and_then(|p| p.so_copia).filter(|_| sabemos);
        motivo.or(self.formato_original().is_none().then(|| t!("This format only allows saving a copy")))
    }

    pub fn fazer(&mut self, q: &mut Quadro, a: Acao) {
        let c = self.correio();
        let foto = self.foto();
        // Enquanto a próxima não aparece, o olho ainda está na anterior.
        if foto.is_some() && !a.vale(false, self.chegou()) { return self.dizer(t!("Wait for the photo to open")); }
        if self.gravando_esta().is_some_and(|g| a.espera_gravar(g.por_cima)) { return self.dizer(t!("Saving…")); }
        match a {
            Acao::Abrir | Acao::AbrirPasta => {
                let (pasta, comeca) = (a == Acao::AbrirPasta, foto.and_then(|f| f.caminho.parent().map(PathBuf::from)));
                q.depois("escolher o que abrir", move |p| {
                    let h = p.h.0 as isize;
                    acoes::no_shell(move || { let v = acoes::escolher(h, pasta, comeca.as_deref()); if !v.is_empty() { c.mandar(Recado::Abrir(v)); } })
                });
            }
            Acao::AbrirCaminho(p) => if self.fotos.iter().any(|f| mesmo(&f.caminho, &p)) {
                self.direcao_livre();
                if let Some(i) = self.fotos.iter().position(|f| mesmo(&f.caminho, &p)) { self.ir(i); }
            } else {
                self.abrir(vec![p])
            },
            Acao::Colar => q.depois("colar", move |p| {
                let veio = troca::colar(p.h);
                std::thread::spawn(move || c.mandar(Recado::Colou(veio.abrir(troca::pasta_de_imagens()))));
            }),
            Acao::Inicio => self.voltar_ao_inicio(),
            Acao::Favoritas => self.abrir_favoritas(),
            Acao::LimparRecentes => { self.prefs.limpar_recentes(); self.esquecer_do_inicio(); },
            Acao::Proxima => self.andar(1),
            Acao::Anterior => self.andar(-1),
            Acao::Primeira => self.ir(0),
            Acao::Ultima => self.ir(self.fotos.len().saturating_sub(1)),
            Acao::Pagina(d) => if let Some(p) = self.pronta() {
                if p.quadros > 1 && self.tocador.is_none() {
                    let n = (p.pagina as i64 + d as i64).clamp(0, p.quadros as i64 - 1) as u32;
                    if n != p.pagina { self.por_pagina(n); }
                }
            },
            Acao::Quadro(d) => if let Some(t) = &mut self.tocador { t.andar(d); },
            Acao::Tocar => {
                let agora = self.agora;
                if !self.edicao().nenhuma() {
                    self.dizer(t!("Save or discard your edit to play the animation"));
                } else if let Some(t) = &mut self.tocador {
                    t.alternar(agora);
                }
            }
            Acao::Ajustar => self.vista.ajustar(),
            Acao::Cem => { let z = self.vista.cem(); self.vista.ir_para(z, (0.0, 0.0)); }
            Acao::Mais => self.vista.zoom(1.5, (0.0, 0.0)),
            Acao::Menos => self.vista.zoom(1.0 / 1.5, (0.0, 0.0)),
            Acao::TelaCheia => { let sim = !self.em_tela_cheia; self.por_tela_cheia(q, sim); }
            Acao::Apresentar => if self.modo == Modo::Apresentar { self.terminar_apresentacao(q); } else { self.comecar_apresentacao(q); },
            Acao::Info => { self.info = !self.info; self.sair_dos_modos(); }
            Acao::Atalhos => self.janela = Janela::Atalhos,
            Acao::Favoritar => if let Some(f) = foto {
                let sim = !self.prefs.favorita(&f.caminho);
                self.prefs.favoritar(&f.caminho, sim);
                if self.so_favoritas || self.fonte == Fonte::Favoritas { self.filtrar(None); }
            },
            Acao::SoFavoritas => { self.so_favoritas = !self.so_favoritas; self.direcao_livre(); self.filtrar(None); }
            Acao::Ordenar(o) => { self.prefs.ordem = o; self.prefs.gravar_simples(); self.relistar(); }
            Acao::GirarDireita => self.girar(DIREITA),
            Acao::GirarEsquerda => self.girar(ESQUERDA),
            Acao::Espelhar => self.girar(ESPELHO),
            Acao::EspelharVertical => self.girar(VERTICAL),
            Acao::Editar(m) => if self.da_para_editar() { self.entrar_no_modo(m); },
            Acao::Desfazer => if let Some(h) = self.chave().and_then(|k| self.historicos.get_mut(&k)) { h.desfazer(); },
            Acao::Refazer => if let Some(h) = self.chave().and_then(|k| self.historicos.get_mut(&k)) { h.refazer(); },
            Acao::Descartar => { self.editar(Edicao::default(), 0); self.sair_dos_modos(); }
            Acao::SalvarCopia => if self.da_para_editar() { self.abrir_salvar(); },
            Acao::SalvarPorCima => {
                if !self.da_para_editar() { return; }
                if self.edicao().nenhuma() { return self.dizer(t!("Nothing changed in this photo")); }
                if let Some(m) = self.so_copia() { self.dizer(m); return self.abrir_salvar(); }
                if let Some(k) = self.chave() { self.janela = Janela::PorCima(k); }
            }
            Acao::CopiarImagem => {
                let Some(o) = self.origem().filter(|_| self.da_para_editar()) else { return };
                let (e, m) = (self.edicao(), self.medida());
                if e.medida(m).0 as u64 * e.medida(m).1 as u64 > MAXIMO_COPIAR {
                    return self.dizer(t!("This image is too big to copy. Copy the file."));
                }
                std::thread::spawn(move || c.mandar(Recado::Copiar(inteira(&o, &e, m).as_ref().and_then(ParaCopiar::de).map(Box::new))));
            }
            Acao::CopiarArquivo => if let Some(f) = foto {
                q.depois("copiar arquivo", move |p| c.mandar(Recado::Disse(
                    if troca::copiar_arquivo(p.h, &f.caminho) { t!("File copied") } else { t!("Another program is using the clipboard") }.into()
                )));
            },
            Acao::Renomear => if let Some(f) = foto { self.janela = Janela::renomear(f); self.focar = Some(id("nome novo")); },
            Acao::Excluir => if let Some(f) = foto {
                self.apagando.insert(f.caminho.clone());
                self.direcao_livre();
                self.sair_dos_modos();
                self.filtrar(None);
                q.depois("mover para a Lixeira", move |p| {
                    let h = p.h.0 as isize;
                    acoes::no_shell(move || { let r = acoes::lixeira(h, &f.caminho); c.mandar(Recado::Apagou { foto: f, r }); })
                });
            },
            Acao::Restaurar(a) => q.depois("tirar da Lixeira", move |p| {
                let h = p.h.0 as isize;
                acoes::no_shell(move || { let r = a.desfazer(h); c.mandar(Recado::Voltou { era: a.era, r }); })
            }),
            Acao::AbrirCom => if let Some(f) = foto {
                q.depois("abrir com", move |p| {
                    let h = p.h.0 as isize;
                    acoes::no_shell(move || if let Err(e) = acoes::abrir_com(h, &f.caminho) { c.mandar(Recado::Disse(e)); })
                });
            },
            Acao::MostrarNaPasta => if let Some(f) = foto {
                q.depois("mostrar na pasta", move |_| if let Err(e) = acoes::mostrar_na_pasta(&f.caminho) { c.mandar(Recado::Disse(e)); });
            },
            Acao::PapelDeParede => if let Some(f) = foto.filter(|_| self.da_para_editar()) { self.janela = Janela::Papel(f); },
            Acao::Imprimir => if let Some(f) = foto {
                q.depois("imprimir", move |p| {
                    let h = p.h.0 as isize;
                    acoes::no_shell(move || if let Err(e) = acoes::imprimir(h, &f.caminho) { c.mandar(Recado::Disse(e)); })
                });
            },
            Acao::Loja(l) => q.depois("abrir a Microsoft Store", move |_| acoes::no_shell(
                move || if let Err(e) = acoes::loja(l.loja()) { c.mandar(Recado::Disse(e)); }
            )),
            Acao::TentarDeNovo => self.tentar_de_novo(),
        }
        q.animar();
    }
    pub fn por_tela_cheia(&mut self, q: &mut Quadro, sim: bool) {
        if sim != self.em_tela_cheia { self.em_tela_cheia = sim; q.depois("tela cheia", move |p| p.tela_cheia(sim)); }
    }

    fn abrir_salvar(&mut self) {
        let Some(chave) = self.chave() else { return };
        let e = self.edicao();
        let alfa = self.pronta().is_some_and(|p| p.alfa);
        let (nome, pasta) = match self.foto() {
            Some(f) => {
                let mut base = f.caminho.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // Com o que vem depois, a extensão e um número, ainda tem de caber nas 255 letras de um nome.
                while base.encode_utf16().count() > 225 { base.pop(); }
                (format!("{base} ({})", if e.nenhuma() { t!("copy") } else { t!("edited") }), f.caminho.parent().map(PathBuf::from))
            }
            None => (t!("Pasted image").into(), self.colada.as_ref().and_then(|c| c.pasta.clone()))
        };
        let pasta = pasta.or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from)).unwrap_or_else(|| PathBuf::from(r"C:\"));
        // O formato do original, para a cópia não perder nada à toa; se ele não puder ser gravado, o último usado.
        let formato = self.formato_original().unwrap_or(if alfa { Formato::Png } else { self.prefs.formato });
        self.janela = Janela::Salvar(Salvar::novo(
            chave, nome, pasta, formato, self.prefs.qualidade, alfa, e.medida(self.medida()),
            self.tocador.is_some() || self.pronta().is_some_and(|p| p.quadros > 1)
        ));
        self.focar = Some(id("nome da cópia"));
    }

    // Menu ---------------------------------------------------------------------------------------------------------------
    pub fn menu_da_foto(&mut self, p: (f32, f32)) -> Menu<Acao> { Menu::em(self.itens(false), p) }
    pub fn menu_mais(&mut self, b: Ret) -> Menu<Acao> { Menu::de_botao(self.itens(true), b) }
    fn itens(&mut self, da_barra: bool) -> Vec<ItemMenu<Acao>> {
        let i = ItemMenu::novo;
        let ordem = self.prefs.ordem;
        let ordenar = ItemMenu::com_sub(
            t!("Sort by"),
            [
                (t!("Name"), Ordem::Nome), (t!("Date"), Ordem::Data), (t!("Size"), Ordem::Tamanho)
            ].into_iter().map(|(n, o)| i(n, Acao::Ordenar(o)).marcado(o == ordem)).collect()
        );
        let abrir = [i(t!("Open…"), Acao::Abrir).atalho("Ctrl+O").icone(ic::PASTA), i(t!("Paste"), Acao::Colar).atalho("Ctrl+V").icone(ic::COLAR)];
        let arquivo = self.foto().is_some();
        let boa = self.da_para_editar();
        let sumiu = matches!(self.falha(), Some(Falha::Sumiu));
        let mut v = vec![];
        if !arquivo && self.colada.is_none() || sumiu {
            v.extend(abrir);
            v.push(i(t!("Home screen"), Acao::Inicio).icone(ic::CASA));
            v.push(i(t!("Keyboard shortcuts"), Acao::Atalhos).atalho("?").icone(ic::TECLADO));
            return v;
        }
        let e = self.edicao();
        let favorita = self.foto().is_some_and(|f| self.prefs.favorita(&f.caminho));
        if !da_barra {
            if arquivo { v.push(i(if favorita { t!("Remove from favorites") } else { t!("Add to favorites") }, Acao::Favoritar).atalho("F").icone(ic::CORACAO)); }
            v.push(i(t!("Information"), Acao::Info).atalho("I").icone(ic::INFO).apagado(!boa));
            v.push(i(t!("Slideshow"), Acao::Apresentar).atalho("F5").icone(ic::TOCAR));
        }
        v.push(ItemMenu::com_sub(t!("Edit"), vec![
            i(t!("Crop and straighten"), Acao::Editar(Modo::Cortar)).atalho("C").icone(ic::CORTAR),
            i(t!("Light and color"), Acao::Editar(Modo::Cor)).atalho("L").icone(ic::SOL),
            i(t!("Resize"), Acao::Editar(Modo::Tamanho)).atalho("T").icone(ic::TELA_CHEIA),
            ItemMenu::separador(),
            i(t!("Rotate right"), Acao::GirarDireita).atalho("R").icone(ic::GIRAR),
            i(t!("Rotate left"), Acao::GirarEsquerda).atalho("Shift+R").icone(ic::DESFAZER),
            i(t!("Flip"), Acao::Espelhar).atalho("H").icone(ic::ESPELHAR),
            i(t!("Flip vertically"), Acao::EspelharVertical).atalho("V"),
        ]).icone(ic::EDITAR).apagado(!boa));
        v.push(i(t!("Save a copy…"), Acao::SalvarCopia).atalho("Ctrl+S").icone(ic::BAIXAR).apagado(!boa));
        if arquivo { v.push(i(t!("Save over original…"), Acao::SalvarPorCima).atalho("Ctrl+Shift+S").apagado(!boa || e.nenhuma())); }
        v.push(ItemMenu::separador());
        v.push(i(t!("Copy image"), Acao::CopiarImagem).atalho("Ctrl+C").icone(ic::COPIAR).apagado(!boa));
        if arquivo {
            v.push(i(t!("Copy file"), Acao::CopiarArquivo).atalho("Ctrl+Shift+C"));
            v.push(i(t!("Rename…"), Acao::Renomear).atalho("F2").icone(ic::EDITAR));
            v.push(i(t!("Show in folder"), Acao::MostrarNaPasta).atalho("Ctrl+E").icone(ic::PASTA));
            v.push(i(t!("Open with…"), Acao::AbrirCom).icone(ic::ABRIR_FORA));
            v.push(i(t!("Print…"), Acao::Imprimir).atalho("Ctrl+P").icone(ic::IMPRIMIR));
            v.push(i(t!("Set as wallpaper…"), Acao::PapelDeParede).icone(ic::COMPUTADOR).apagado(!boa));
        }
        v.push(ItemMenu::separador());
        v.push(ItemMenu::com_sub(t!("View|menu"), vec![
            i(t!("Fit to window"), Acao::Ajustar).atalho("0"), i(t!("Actual size"), Acao::Cem).atalho("1"),
            i(t!("Full screen"), Acao::TelaCheia).atalho("F11").marcado(self.em_tela_cheia), ItemMenu::separador(), ordenar,
            i(t!("Favorites only"), Acao::SoFavoritas).atalho("Shift+F").marcado(self.so_favoritas),
        ]).icone(ic::OLHO));
        v.extend(abrir);
        v.push(i(t!("Home screen"), Acao::Inicio).icone(ic::CASA));
        v.push(i(t!("Keyboard shortcuts"), Acao::Atalhos).atalho("?").icone(ic::TECLADO));
        if arquivo && !da_barra {
            v.push(ItemMenu::separador());
            v.push(i(t!("Move to the Recycle Bin"), Acao::Excluir).atalho("Del").icone(ic::LIXEIRA).cor(Cor::hex(0xff8a8e)));
        }
        v
    }

    // Teclado ------------------------------------------------------------------------------------------------------------
    pub fn atalhos(&mut self, q: &mut Quadro) {
        if self.menu.is_some() || self.janela.aberta() || q.em_modal() { return; }
        const C: Mods = Mods::CTRL;
        const N: Mods = Mods::NADA;
        const S: Mods = Mods::SHIFT;
        const CS: Mods = Mods { ctrl: true, shift: true, alt: false };
        let l = Tecla::de;
        let repetida = matches!(q.evento(), Some(quadro::Evento::Tecla { repete: true, .. }));
        let fazer = |v: &mut Visor, q: &mut Quadro, a: Acao| if a.vale(repetida, true) { v.fazer(q, a); };
        if !self.aberta() {
            for (t, m, a) in [
                (l('O'), C, Acao::Abrir), (l('O'), CS, Acao::AbrirPasta), (l('V'), C, Acao::Colar), (Tecla::f(1), N, Acao::Atalhos),
                (Tecla::f(11), N, Acao::TelaCheia)
            ] {
                if q.tecla(t, m) { return fazer(self, q, a); }
            }
            if q.letra() == Some('?') { self.fazer(q, Acao::Atalhos); }
            return;
        }
        if q.tecla(Tecla::ESC, N) { return self.esc(q); }
        if self.modo == Modo::Apresentar { return self.atalhos_da_apresentacao(q); }
        if self.modo != Modo::Ver && self.atalhos_da_mesa(q) { return; }
        let editando = self.modo != Modo::Ver;
        let geral = [
            (l('O'), C, Acao::Abrir), (l('O'), CS, Acao::AbrirPasta), (l('V'), C, Acao::Colar), (l('C'), C, Acao::CopiarImagem),
            (l('C'), CS, Acao::CopiarArquivo), (l('S'), C, Acao::SalvarCopia), (l('S'), CS, Acao::SalvarPorCima),
            (l('Z'), C, Acao::Desfazer), (l('Y'), C, Acao::Refazer), (l('Z'), CS, Acao::Refazer), (l('P'), C, Acao::Imprimir),
            (l('E'), C, Acao::MostrarNaPasta), (Tecla::f(2), N, Acao::Renomear), (Tecla::f(5), N, Acao::Apresentar),
            (Tecla::f(11), N, Acao::TelaCheia), (Tecla::f(1), N, Acao::Atalhos),
            (l('R'), N, Acao::GirarDireita), (l('R'), S, Acao::GirarEsquerda), (l('H'), N, Acao::Espelhar), (l('V'), N, Acao::EspelharVertical),
            (l('C'), N, Acao::Editar(Modo::Cortar)), (l('L'), N, Acao::Editar(Modo::Cor)), (l('T'), N, Acao::Editar(Modo::Tamanho)),
        ];
        for (t, m, a) in geral { if q.tecla(t, m) { return fazer(self, q, a); } }
        if editando { return; }
        let toca = self.tocador.is_some();
        let ver = [
            (Tecla::DIR, N, Acao::Proxima), (Tecla::ESQ, N, Acao::Anterior), (Tecla::BAIXO, N, Acao::Proxima), (Tecla::CIMA, N, Acao::Anterior),
            (Tecla::INICIO, N, Acao::Primeira), (Tecla::FIM, N, Acao::Ultima),
            (Tecla::ESPACO, N, if toca { Acao::Tocar } else { Acao::Proxima }), (Tecla::ESPACO, S, Acao::Anterior), (Tecla::APAGA, N, Acao::Anterior),
            (Tecla::DELETE, N, Acao::Excluir), (Tecla::PGDN, N, Acao::Pagina(1)), (Tecla::PGUP, N, Acao::Pagina(-1)),
            (l('0'), N, Acao::Ajustar), (Tecla(96), N, Acao::Ajustar), (l('0'), C, Acao::Ajustar), (l('1'), N, Acao::Cem), (Tecla(97), N, Acao::Cem),
            (Tecla::MAIS, N, Acao::Mais), (Tecla::MAIS, S, Acao::Mais), (Tecla::MAIS, C, Acao::Mais), (Tecla(107), N, Acao::Mais),
            (Tecla(107), C, Acao::Mais),
            (Tecla::MENOS, N, Acao::Menos), (Tecla::MENOS, C, Acao::Menos), (Tecla(109), N, Acao::Menos), (Tecla(109), C, Acao::Menos),
            (l('I'), N, Acao::Info), (l('F'), N, Acao::Favoritar), (l('F'), S, Acao::SoFavoritas),
            // Vírgula e ponto: um quadro para trás ou para a frente no GIF.
            (Tecla(188), N, Acao::Quadro(-1)), (Tecla(190), N, Acao::Quadro(1)),
        ];
        // Ampliada, a foto anda com Ctrl e as setas.
        for (t, x, y) in [(Tecla::DIR, -1.0, 0.0), (Tecla::ESQ, 1.0, 0.0), (Tecla::BAIXO, 0.0, -1.0), (Tecla::CIMA, 0.0, 1.0)] {
            if q.tecla(t, C) { self.vista.lancar(x * 1400.0, y * 1400.0); q.animar(); return; }
        }
        for (t, m, a) in ver { if q.tecla(t, m) { return fazer(self, q, a); } }
        if q.tecla(Tecla::MENU, N) { let m = q.area.meio(); self.menu = Some(self.menu_da_foto(m)); return; }
        if q.letra() == Some('?') { self.fazer(q, Acao::Atalhos); }
    }
    /// Esc desfaz a última coisa aberta, uma por vez. Nunca fecha a janela.
    fn esc(&mut self, q: &mut Quadro) {
        match self.modo {
            Modo::Apresentar => self.terminar_apresentacao(q),
            Modo::Ver if self.info => self.info = false,
            Modo::Ver if !self.vista.no_ajuste() => self.vista.ajustar(),
            Modo::Ver => self.por_tela_cheia(q, false),
            _ => self.cancelar_mesa(),
        }
        q.animar();
    }
}

/// A imagem em resolução cheia com a edição, para copiar. `None` se algo falhar.
fn inteira(o: &Origem, e: &Edicao, m: (u32, u32)) -> Option<Pixels> {
    let px = match o {
        Origem::Memoria(p) => Arc::unwrap_or_clone(p.clone()),
        Origem::Arquivo(p, pagina) => abrir(p, *pagina).ok()?.para_tela(None, &nunca).ok()?.px
    };
    let px = aplicar_dono(px, e, m, true);
    let t = e.medida(m);
    if t != (px.l, px.a) { redimensionar(px, t, true).ok() } else { Some(px) }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{edicao::Tamanho, ler::testes::{cor, quadrantes}};
    #[test]
    fn apagar_uma_por_toque_e_so_a_que_esta_na_tela() {
        assert!(Acao::Excluir.vale(false, true) && !Acao::Excluir.vale(true, true) && !Acao::Excluir.vale(false, false));
        // Andar e ampliar continuam com a tecla segura, e sem esperar a foto aparecer.
        for a in [Acao::Proxima, Acao::Anterior, Acao::Mais, Acao::Menos, Acao::Pagina(1), Acao::Desfazer] { assert!(a.vale(true, false), "{a:?}"); }
        for a in [Acao::Renomear, Acao::CopiarArquivo, Acao::Imprimir, Acao::AbrirCom, Acao::MostrarNaPasta, Acao::Favoritar] { assert!(a.vale(false, true) && !a.vale(false, false) && !a.vale(true, true), "{a:?}"); }
        for a in [Acao::Abrir, Acao::Colar, Acao::Info, Acao::GirarDireita, Acao::SalvarCopia] { assert!(a.vale(false, false) && !a.vale(true, true), "{a:?}"); }
    }
    #[test]
    fn espelho_vertical() { let p = VERTICAL.aplicar(&quadrantes(4, 4)); assert_eq!((cor(&p, 0, 0), cor(&p, 3, 3)), ([255, 0, 0, 255], [0, 255, 0, 255])); }
    #[test]
    fn copia_leva_a_edicao() {
        let e = Edicao { giro: DIREITA, tamanho: Some(Tamanho { de: (20, 40), para: (10, 20) }), ..Default::default() };
        let p = inteira(&Origem::Memoria(Arc::new(quadrantes(40, 20))), &e, (40, 20)).unwrap();
        assert_eq!((p.l, p.a, cor(&p, 1, 1), cor(&p, 8, 1)), (10, 20, [255, 0, 0, 255], [0, 0, 255, 255]));
        assert!(inteira(&Origem::Arquivo("nada.jpg".into(), None), &e, (1, 1)).is_none());
    }
}
