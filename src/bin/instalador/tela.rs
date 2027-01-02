//! A janela do instalador: o sinal do winshell à esquerda, que cresce com o andamento, e uma pergunta de cada vez à direita.
//! Sem `unsafe`.
use crate::{
    passos::{Escolhas, Obra},
    trabalho::{self, Andamento, Fase, Pedido},
};
use winshell::{
    idioma::{self, Idioma},
    pacote,
    ui::*,
};

#[cfg(test)]
#[path = "provas.rs"]
pub mod provas;

pub struct Tela {
    pedido: Pedido,
    /// Este executável traz os programas dentro. O que fica instalado não traz.
    completo: bool,
    antes: Option<String>,
    escolhas: Escolhas,
    andamento: Andamento,
    serve: bool,
    /// Você já disse sim na janela da versão anterior: começa sozinho.
    ja: bool,
}
impl Tela {
    pub fn nova(remover: bool, args: &[String]) -> Tela {
        let o = Obra::deste_pc();
        let completo = std::env::current_exe().and_then(std::fs::read).is_ok_and(|t| pacote::tem(&t));
        let instalado = o.instalado();
        let mut t = Tela {
            pedido: if remover { Pedido::Remover } else if completo { Pedido::Instalar } else { Pedido::Mudar },
            completo,
            antes: instalado.then(|| o.versao().unwrap_or_default()),
            escolhas: if instalado { o.escolhas() } else { Escolhas::default() },
            andamento: Default::default(),
            serve: crate::windows_serve(),
            ja: false,
        };
        t.ja = t.serve && t.completo && instalado && !remover && args.iter().any(|a| a == crate::novidade::JA);
        // Para as fotos: `--caso novo`, `fazendo`, `pronto`, `aviso`, `falhou`, `removido` e `antigo`. Não entra na versão final.
        if cfg!(debug_assertions) {
            if let Some(c) = args.iter().position(|a| a == "--caso").and_then(|i| args.get(i + 1)) {
                t.exemplo(c);
            }
        }
        t
    }
    fn exemplo(&mut self, caso: &str) {
        (self.completo, self.antes, self.escolhas, self.serve) = (true, None, Escolhas::default(), caso != "antigo");
        self.pedido = Pedido::Instalar;
        let f = match caso {
            "fazendo" => Fase::Fazendo(0.55, t!("Setting up the two helpers").into()),
            "pronto" => Fase::Pronto(vec![]),
            "aviso" => Fase::Pronto(vec!["taskmgr.exe already opens another program, so it was left alone.".into()]),
            "falhou" => Fase::Falhou(r"C:\Program Files\winshell\winshell.exe: There is not enough space on the disk. (os error 112)".into()),
            "recusado" => Fase::Recusado,
            _ => Fase::Perguntando,
        };
        match caso {
            "atualizar" => self.antes = Some("0.0.9".into()),
            "mudar" => (self.pedido, self.antes, self.completo) = (Pedido::Mudar, Some("0.1.0".into()), false),
            "remover" => self.pedido = Pedido::Remover,
            "removido" => (self.pedido, self.andamento) = (Pedido::Remover, std::sync::Arc::new(std::sync::Mutex::new(Fase::Pronto(vec![])))),
            _ => {}
        }
        if caso != "removido" {
            self.andamento = std::sync::Arc::new(std::sync::Mutex::new(f));
        }
    }
    fn fase(&self) -> Fase {
        self.andamento.lock().map(|f| f.clone()).unwrap_or_default()
    }
    fn comecar(&self, q: &Quadro) {
        // Nas provas nada é instalado: o pedido só fica anotado.
        #[cfg(test)]
        if true {
            return provas::pedir(self.pedido, self.escolhas);
        }
        trabalho::comecar(self.pedido, self.escolhas, self.andamento.clone(), q.punho.avisador());
    }

    /// A seta e o cursor. Parado, o cursor espera; trabalhando, ele é a barra de andamento; pronto, fica verde.
    fn sinal(q: &mut Quadro, r: Ret, f: &Fase) {
        q.d.ret(r, MARINHO);
        let cheio = r.l - 72.0;
        let (l, cor) = match f {
            Fase::Fazendo(a, _) => (36.0 + (cheio - 36.0) * a, CORAL),
            Fase::Pronto(_) => (cheio, VERDE),
            _ => (64.0, CORAL),
        };
        let l = q.mola(id("cursor"), l, FIRME);
        let v = q.mola(id("verde"), (cor == VERDE) as u8 as f32, FIRME);
        let entra = q.entrada(id("seta"), 0.0);
        let (x, y) = (r.x + 36.0, r.meio().1 - 24.0);
        let s = 58.0;
        q.d.pontos(&[(x + 8.0, y - s), (x + 8.0 + s * entra, y), (x + 8.0, y + s)], AMARELO, 24.0);
        let b = y + s + 58.0;
        q.d.linha((x + 8.0, b), (x + 8.0 + (l - 16.0).max(1.0), b), CORAL.misturar(VERDE, v), 24.0);
        q.d.texto(ret(x, r.base() - 58.0, cheio, 22.0), concat!("winshell ", env!("CARGO_PKG_VERSION")), &Estilo::novo(14.0).forte(), BRANCO);
    }
    pub fn titulo(q: &Quadro, r: &mut Ret, titulo: &str, texto: &str) {
        let t = q.t;
        let e = Estilo::novo(28.0).negrito().linhas();
        let a = q.d.altura(titulo, &e, r.l);
        q.d.texto(r.topo(a), titulo, &e, t.texto);
        r.topo(8.0);
        let e = Estilo::novo(15.0).linhas();
        let a = q.d.altura(texto, &e, r.l);
        q.d.texto(r.topo(a), texto, &e, t.fraco);
        r.topo(22.0);
    }
    fn escolha(q: &mut Quadro, r: &mut Ret, nome: &'static str, sobre: &str, ligada: &mut bool) {
        let t = q.t;
        let largura = r.l - 78.0;
        let e = Estilo::novo(13.0).linhas();
        let a = q.d.altura(sobre, &e, largura);
        // Em outro idioma o nome pode precisar de duas linhas.
        let do_nome = Estilo::novo(15.0).forte().linhas();
        let n = q.d.altura(nome, &do_nome, largura).max(21.0);
        let l = r.topo(a + n + 23.0);
        q.d.ret(ret(l.x, l.y, l.l, 1.0), t.divisa);
        q.d.texto(ret(l.x, l.y + 11.0, largura, n), nome, &do_nome, t.texto);
        q.d.texto(ret(l.x, l.y + 12.0 + n, largura, a), sobre, &e, t.fraco);
        if q.chave(id(nome), l, nome, *ligada) {
            *ligada = !*ligada;
        }
    }
    /// Os botões, da direita para a esquerda. Devolve o que foi clicado.
    pub fn botoes(q: &mut Quadro, r: Ret, nomes: &[(&str, Botao)]) -> Option<usize> {
        let mut d = r.x + r.l;
        let mut c = None;
        for (i, (n, tipo)) in nomes.iter().enumerate() {
            let l = (q.d.largura(n, &Estilo::novo(14.0).forte()) + 40.0).max(110.0);
            d -= l;
            if q.botao(id(("botao", *n)), ret(d, r.y, l, 40.0), n, *tipo) {
                c = Some(i);
            }
            d -= 10.0;
        }
        c
    }

    /// O sinal, a faixa da janela e o que sobra: o lugar do texto e o dos botões.
    pub fn moldura(q: &mut Quadro, f: &Fase) -> (Ret, Ret) {
        let mut area = q.area;
        Self::sinal(q, area.esq(290.0), f);
        let topo = area.topo(44.0);
        q.titulo(ret(0.0, 0.0, q.area.l, 44.0));
        q.botoes_janela(topo.recuar_xy(6.0, 0.0), q.t.texto);
        let mut r = area.recuar_xy(36.0, 0.0);
        let pe = r.baixo(72.0);
        r.topo(18.0);
        (r, ret(pe.x, pe.y + 8.0, pe.l, 40.0))
    }

    fn perguntar(&mut self, q: &mut Quadro, mut r: Ret, mut pe: Ret) {
        if !self.serve && self.pedido == Pedido::Instalar {
            Self::titulo(q, &mut r, t!("winshell needs Windows 11"), t!("This PC has an older version of Windows, where winshell was never tested. Nothing was changed."));
            if Self::botoes(q, pe, &[(t!("Close"), Botao::Principal)]).is_some() {
                q.punho.fechar();
            }
            return;
        }
        if self.pedido == Pedido::Remover {
            Self::titulo(q, &mut r, t!("Remove winshell?"), t!("The Windows bar, folders, Task Manager and Notepad go back to how they were. Your settings and what you copied stay in your user folder, in case you come back."));
            match Self::botoes(q, pe, &[(t!("Remove"), Botao::Perigo), (t!("Cancel"), Botao::Comum)]) {
                Some(0) => self.comecar(q),
                Some(_) => q.punho.fechar(),
                None => {}
            }
            return;
        }
        let nova = env!("CARGO_PKG_VERSION");
        let (titulo, texto, botao) = match &self.antes {
            None => (t!("Your desktop, with color"), t!("A bar at the top, a launcher on the Windows key and tiling windows. Windows stays underneath: removing winshell brings everything back.").to_string(), t!("Install")),
            Some(_) if !self.completo => (t!("Change winshell"), t!("Choose what winshell takes care of on this PC.").into(), t!("Apply")),
            Some(v) if v == env!("CARGO_PKG_VERSION") => (t!("winshell is already here"), t!("This version is installed. You can put the files back or change the choices.").into(), t!("Reinstall")),
            Some(v) => (t!("Update winshell"), if v.is_empty() { t!("Your settings stay. Open windows keep working until you close them.").into() } else { tf!("From {v} to {nova}. Your settings stay. Open windows keep working until you close them.", v, nova) }, t!("Update")),
        };
        Self::titulo(q, &mut r, titulo, &texto);
        let e = &mut self.escolhas;
        Self::escolha(q, &mut r, t!("Start with Windows"), t!("The bar and the launcher open when you sign in"), &mut e.iniciar);
        Self::escolha(q, &mut r, t!("Open folders in winshell"), t!("Folders and drives you double-click open in winshell Files"), &mut e.pastas);
        Self::escolha(q, &mut r, t!("Replace Task Manager and Notepad"), t!("Anything that opens them gets the winshell ones. The originals stay on the PC."), &mut e.nativos);
        // Idiomas pelo nome deles: quem precisa trocar não lê o atual.
        let nomes = Idioma::TODOS.map(Idioma::nome);
        let atual = Idioma::TODOS.iter().position(|i| *i == idioma::atual()).unwrap_or(0);
        if let Some(i) = q.segmentos(id("idioma"), pe.esq(196.0).centro(196.0, 40.0), &nomes, atual) {
            q.depois("idioma", move |p| {
                idioma::escolher(Some(Idioma::TODOS[i]));
                p.redesenhar();
            });
        }
        let lista: &[(&str, Botao)] = if self.antes.is_some() { &[(botao, Botao::Principal), (t!("Remove"), Botao::Leve)] } else { &[(botao, Botao::Principal)] };
        match Self::botoes(q, pe, lista) {
            Some(0) => self.comecar(q),
            Some(_) => self.pedido = Pedido::Remover,
            None => {}
        }
    }
    fn pronto(&self, q: &mut Quadro, mut r: Ret, pe: Ret, avisos: &[String]) {
        let t = q.t;
        if self.pedido == Pedido::Remover {
            Self::titulo(q, &mut r, t!("winshell was removed"), t!("Windows is back to how it was. If something was open, its file goes away the next time the PC starts."));
        } else {
            Self::titulo(q, &mut r, t!("Ready"), t!("Three keys to get started. The rest is in Settings, Shortcuts."));
            for (i, (tecla, faz)) in [("Win", t!("Search and open anything")), ("Win + E", t!("Your files")), ("Win + I", t!("Settings, colors and shortcuts"))].into_iter().enumerate() {
                let v = q.entrada(id(("tecla", i)), i as f32 * 0.07);
                let l = r.topo(52.0).mover(24.0 * (1.0 - v), 0.0);
                let e = Estilo::novo(14.0).forte();
                let b = ret(l.x, l.y + 6.0, q.d.largura(tecla, &e) + 28.0, 36.0);
                q.d.caixa(b, t.raio(8.0), [AMARELO, AZUL, VERDE][i].alfa(v));
                q.d.texto(b, tecla, &e.centro(), TINTA.alfa(v));
                q.d.texto(ret(l.x + 112.0, l.y + 6.0, l.l - 112.0, 36.0), faz, &Estilo::novo(15.0), t.texto.alfa(v));
            }
            r.topo(14.0);
        }
        let e = Estilo::novo(14.0).linhas();
        for a in avisos {
            let h = q.d.altura(a, &e, r.l);
            q.d.texto(r.topo(h + 8.0), a, &e, AMARELO);
        }
        if Self::botoes(q, pe, &[(t!("Close"), Botao::Principal)]).is_some() {
            q.punho.fechar();
        }
    }
}
impl App for Tela {
    fn fechar(&mut self, _: Punho) -> bool {
        // No meio da troca o trabalho termina primeiro; depois a janela fecha.
        !matches!(self.fase(), Fase::Fazendo(..))
    }
    fn quadro(&mut self, q: &mut Quadro) {
        if std::mem::take(&mut self.ja) {
            self.comecar(q);
        }
        let f = self.fase();
        let (mut r, pe) = Self::moldura(q, &f);
        match &f {
            Fase::Perguntando | Fase::Recusado => self.perguntar(q, r, pe),
            Fase::Fazendo(_, t) => Self::titulo(q, &mut r, if self.pedido == Pedido::Remover { t!("Removing") } else { t!("Almost there") }, t),
            Fase::Pronto(a) => self.pronto(q, r, pe, a),
            Fase::Falhou(e) => {
                Self::titulo(q, &mut r, t!("It didn't work"), e);
                match Self::botoes(q, pe, &[(t!("Try again"), Botao::Principal), (t!("Close"), Botao::Comum)]) {
                    Some(0) => self.comecar(q),
                    Some(_) => q.punho.fechar(),
                    None => {}
                }
            }
        }
        // Some quando você tenta de novo.
        let recusou = f == Fase::Recusado;
        q.aviso(id("recusado"), recusou.then_some((t!("Nothing changed: Windows needs your permission to continue."), None)));
    }
}
