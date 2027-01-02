//! Página Atalhos: as teclas do winshell e as suas. O palco é um teclado: teclas cheias já fazem alguma coisa.
use crate::{captura::Captura, pecas::*, *};
use windows::{
    core::*,
    Win32::{System::Com::*, UI::Shell::*},
};
use winshell::{
    atalhos::{self, Atalhos, Combo, Fixo, Meu, ALT_DIREITO, CTRL_DIREITO},
    ui::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Qual {
    Fixo(Fixo),
    Meu(usize),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Gravar(Qual),
    Por(Qual, Option<Combo>),
    Remover(usize),
    /// Escolher um programa ou uma pasta e já gravar as teclas.
    Novo {
        pasta: bool,
    },
    Restaurar(Box<Atalhos>),
}
pub struct Mesa {
    pub cfg: Atalhos,
    gravando: Option<(Qual, Option<Captura>)>,
}
impl Default for Mesa {
    fn default() -> Self {
        Mesa { cfg: Atalhos::ler(), gravando: None }
    }
}
impl Mesa {
    fn combo(&self, q: Qual) -> Option<Combo> {
        match q {
            Qual::Fixo(f) => self.cfg.fixos[f as usize],
            Qual::Meu(i) => self.cfg.meus.get(i)?.combo,
        }
    }
    fn nome(&self, q: Qual) -> String {
        match q {
            Qual::Fixo(f) => f.nome().into(),
            Qual::Meu(i) => self.cfg.meus.get(i).map(Meu::nome).unwrap_or_default(),
        }
    }
    fn por(&mut self, q: Qual, c: Option<Combo>) {
        match q {
            Qual::Fixo(f) => self.cfg.fixos[f as usize] = c,
            Qual::Meu(i) => {
                if let Some(m) = self.cfg.meus.get_mut(i) {
                    m.combo = c;
                }
            }
        }
    }
    /// Por que essa combinação não serve para `q`. `None`: pode. `arruma`: o winshell põe cada janela no lugar.
    fn recusa(&self, q: Qual, c: Combo, arruma: bool) -> Option<String> {
        if let Err(t) = c.serve().or_else(|t| if aceita_toque(q) && c.toque() { Ok(()) } else { Err(t) }) {
            return Some(t.into());
        }
        let mut outros = Mesa { cfg: self.cfg.clone(), gravando: None };
        outros.por(q, None);
        // O histórico de cópias fica com esta em todo programa que não é terminal.
        let so_texto = c == (Combo { ctrl: true, shift: true, ..Combo::sozinha(b'V') });
        // Com as janelas soltas, Win e as setas encaixam a janela, como no Windows.
        let encaixe = !arruma && c.win && (0x25..=0x28).contains(&c.tecla);
        let d = outros.cfg.dono(c, arruma).or_else(|| so_texto.then(|| t!("Paste text only").into())).or_else(|| encaixe.then(|| t!("Snap the window").into()));
        if let Some(d) = d {
            return Some(tf!("{} already belongs to \"{d}\".", d; c.nome()));
        }
        c.escreve().map(|l| tf!("On your keyboard, {} types \"{l}\".", l; c.nome()))
    }
}
fn aceita_toque(q: Qual) -> bool {
    matches!(q, Qual::Fixo(f) if f.aceita_toque())
}
/// Onde a linha de cada um está, para a busca e para o teclado do palco.
fn linha(q: Qual) -> String {
    match q {
        Qual::Fixo(f) => format!("atalho-{}", f.chave().to_lowercase()),
        Qual::Meu(i) => format!("meu-{i}"),
    }
}
const FILEIRAS: [(&[u8], f32); 4] = [(b"1234567890", 0.0), (b"QWERTYUIOP", 0.5), (b"ASDFGHJKL\xBA", 0.75), (b"ZXCVBNM", 1.25)];
/// Os que o Windows guarda para si, para consulta.
const DO_WINDOWS: [(&str, &str); 4] = [
    (marca!("Lock the PC"), "Win + L"),
    (marca!("Show the desktop"), "Win + D"),
    (marca!("Switch windows"), "Alt + Tab"),
    (marca!("Emoji and symbols"), "Win + ."),
];
/// Com as janelas soltas, as teclas que eram do encaixe do Windows.
const ENCAIXE: [(&str, &str); 4] = [
    (marca!("To a side, a corner or the whole screen"), marca!("Win + arrows")),
    (marca!("Straight to one of the four halves"), marca!("Win + Alt + arrows")),
    (marca!("Send the window to the other monitor"), marca!("Win + Shift + arrows")),
    (marca!("With the mouse"), marca!("drag to the edge")),
];

impl Ajustes {
    pub fn resumo_atalhos(&self) -> String {
        let c = &self.atalhos.cfg;
        let n = Fixo::TODOS.iter().filter(|f| self.vale(**f) && c.fixos[**f as usize].is_some()).count() + c.meus.iter().filter(|m| m.combo.is_some()).count() + c.menu as usize + c.numeros as usize;
        plural(n, t!("on|one"), t!("on|many"))
    }
    /// Os que arrumam as janelas só contam nos jeitos em que o winshell as arruma.
    fn vale(&self, f: Fixo) -> bool {
        !f.da_rolagem() || self.rolagem.cfg.modo.arruma()
    }
    /// O menu da barra e outra janela destes ajustes também mudam os atalhos.
    pub fn ler_atalhos(&mut self) {
        if self.modo == Modo::Real && self.atalhos.gravando.is_none() {
            self.atalhos.cfg = Atalhos::ler();
        }
    }
    /// Ao voltar para um jeito que arruma as janelas, as teclas dele podem já ter outro dono.
    pub fn avisar_repetida(&mut self, agora: f64) {
        if let Some((fica, perde, c)) = self.atalhos.cfg.repetida() {
            self.dizer(agora, tf!("{} now means \"{fica}\". \"{perde}\" needs other keys.", fica, perde; c.nome()), None);
        }
    }
    fn gravar_atalhos(&self, q: &mut Quadro) {
        let c = self.atalhos.cfg.clone();
        q.depois("gravar atalhos", move |_| {
            if escrita::permitido().is_ok() {
                c.gravar();
                atalhos::avisar();
            }
        });
    }
    pub fn parar_de_gravar(&mut self) {
        self.atalhos.gravando = None;
    }
    /// A combinação chegou, ou você desistiu.
    pub fn teclas(&mut self, q: &mut Quadro, c: Option<Combo>) {
        let Some((qual, _)) = self.atalhos.gravando.take() else { return };
        let Some(c) = c.filter(|c| self.atalhos.combo(qual) != Some(*c)) else { return };
        if let Some(t) = self.atalhos.recusa(qual, c, self.rolagem.cfg.modo.arruma()) {
            return self.dizer(q.agora, t, None);
        }
        if atalhos::ocupada(c) {
            return self.dizer(q.agora, tf!("Another open program already uses {}."; c.nome()), None);
        }
        self.fazer_atalho(q, Pedido::Por(qual, Some(c)));
    }
    pub fn fazer_atalho(&mut self, q: &mut Quadro, p: Pedido) {
        let antes = Acao::Atalho(Pedido::Restaurar(Box::new(self.atalhos.cfg.clone())));
        match p {
            Pedido::Gravar(qual) => {
                let canal = self.motor.as_ref().map(|m| m.canal.clone()).filter(|_| escrita::permitido().is_ok());
                self.atalhos.gravando = Some((qual, canal.map(|c| Captura::comecar(c, aceita_toque(qual)))));
                return;
            }
            Pedido::Por(qual, c) => {
                self.atalhos.por(qual, c);
                let nome = self.atalhos.nome(qual);
                self.dizer(q.agora, c.map_or(tf!("{nome}: no shortcut", nome), |c| format!("{nome}: {}", c.nome())), Some(antes));
            }
            Pedido::Remover(i) => {
                if i >= self.atalhos.cfg.meus.len() {
                    return;
                }
                let m = self.atalhos.cfg.meus.remove(i);
                self.dizer(q.agora, tf!("{} was removed from the shortcuts"; m.nome()), Some(antes));
            }
            Pedido::Novo { pasta } => {
                let Some(c) = self.motor.as_ref().map(|m| m.canal.clone()) else { return };
                q.depois("escolher o que abrir", move |p| {
                    if let Some(a) = escolher(p, pasta, false) {
                        c.mandar(Novidade::AlvoDeAtalho(a));
                    }
                });
                return;
            }
            Pedido::Restaurar(c) => self.atalhos.cfg = *c,
        }
        self.gravar_atalhos(q);
    }
    pub fn novo_atalho(&mut self, q: &mut Quadro, alvo: String) {
        let v = &mut self.atalhos.cfg.meus;
        if v.len() >= atalhos::MAXIMO {
            return self.dizer(q.agora, t!("You already have 40 shortcuts. Remove one to add another."), None);
        }
        v.push(Meu { combo: None, alvo });
        let i = Qual::Meu(v.len() - 1);
        self.gravar_atalhos(q);
        self.ir(Pagina::Atalhos, &linha(i));
        self.fazer_atalho(q, Pedido::Gravar(i));
    }

    // Palco ----------------------------------------------------------------------------------------------------------
    pub fn palco_atalhos(&mut self, q: &mut Quadro, r: Ret) {
        let z = (r.l / 860.0).min(r.a / 318.0);
        let gravando = self.atalhos.gravando.as_ref().map(|g| self.atalhos.nome(g.0));
        let t = q.liga(id("gravando"), gravando.is_some(), FIRME).clamp(0.0, 1.0);
        let (p, v) = (46.0 * z, 6.0 * z);
        let largo = 10.75 * (p + v);
        let (meio, _) = livre(r, largo);
        let (x0, y0) = (meio - largo / 2.0, r.meio().1 - (5.0 * p + 4.0 * v) / 2.0 + 6.0 * z);
        // De quem é cada tecla: a primeira linha que a usa.
        let cfg = self.atalhos.cfg.clone();
        let mut usos: Vec<(u8, String, String)> = vec![];
        let todos = Fixo::TODOS.into_iter().filter(|f| self.vale(*f)).map(Qual::Fixo).chain((0..cfg.meus.len()).map(Qual::Meu));
        for k in todos {
            if let Some(c) = self.atalhos.combo(k) {
                usos.push((c.tecla, format!("{}: {}", c.nome(), self.atalhos.nome(k)), linha(k)));
            }
        }
        if cfg.numeros {
            let com = if self.rolagem.cfg.modo.arruma() { "Win + Ctrl" } else { "Win" };
            usos.extend((b'1'..=b'9').map(|n| (n, tf!("{com} + {}: program {} on the bar", com; n as char, n as char), "numeros".to_string())));
        }
        if self.rolagem.cfg.modo.arruma() {
            // Na frente dos programas: é o que a tecla faz só com Win.
            usos.splice(0..0, (b'1'..=b'9').map(|n| (n, tf!("Win + {}: workspace {}. Add Shift to take the column along"; n as char, n as char), "areas-numeros".to_string())));
        }
        let mut ir = None;
        let mut tecla = |q: &mut Quadro, chave: Id, c: Ret, nome: &str, uso: Option<&(u8, String, String)>, acesa: bool| {
            let s = uso.map(|u| q.tocar(chave, c, Papel::Botao, &u.1));
            let sobre = s.as_ref().is_some_and(|s| s.sobre);
            let g = q.liga(id((chave, "g")), sobre, SALTO);
            let a = q.liga(id((chave, "a")), acesa, FIRME).clamp(0.0, 1.0);
            let b = c.mover(0.0, -4.0 * z * g);
            // A base da tecla dá altura sem sombra.
            q.d.caixa(c.mover(0.0, 3.0 * z), 8.0 * z, TINTA.alfa(0.10 + 0.55 * a));
            q.d.caixa(b, 8.0 * z, TINTA.alfa(0.12).misturar(TINTA, a));
            q.d.texto(b, nome, &Estilo::novo(if nome.chars().count() > 1 { 12.0 } else { 16.0 } * z).forte().centro(), TINTA.misturar(BRANCO, a));
            if let (Some(s), Some(u)) = (s, uso) {
                q.dica(&s, &u.1);
                if s.clicou {
                    ir = Some(u.2.clone());
                }
            }
        };
        if t > 0.01 {
            q.d.camada(r, 0.0, 1.0 - 0.96 * t);
        }
        for (f, (l, desvio)) in FILEIRAS.iter().enumerate() {
            for (i, k) in l.iter().enumerate() {
                let c = ret(x0 + (desvio + i as f32) * (p + v), y0 + f as f32 * (p + v), p, p);
                let u = usos.iter().find(|u| u.0 == *k);
                tecla(q, id(("tecla", *k)), c, &atalhos::nome_da_tecla(*k), u, u.is_some());
            }
        }
        let combos: Vec<Combo> = Fixo::TODOS.into_iter().filter(|f| self.vale(*f)).filter_map(|f| cfg.fixos[f as usize]).chain(cfg.meus.iter().filter_map(|m| m.combo)).collect();
        let menu = (0u8, t!("Win alone: launcher").to_string(), "menu".to_string());
        let mut x = x0;
        for (nome, l, acesa) in [
            ("Ctrl", 1.3, combos.iter().any(|c| c.ctrl || c.tecla == CTRL_DIREITO)),
            ("Shift", 1.3, combos.iter().any(|c| c.shift)),
            ("Win", 1.3, cfg.menu || cfg.numeros || combos.iter().any(|c| c.win)),
            ("Alt", 1.3, combos.iter().any(|c| c.alt || c.tecla == ALT_DIREITO)),
            (t!("Space"), 5.0, combos.iter().any(|c| c.tecla == 0x20)),
        ] {
            let l = l * (p + v) - v;
            tecla(q, id(("tecla", nome)), ret(x, y0 + 4.0 * (p + v), l, p), nome, (nome == "Win" && cfg.menu).then_some(&menu), acesa);
            x += l + v;
        }
        if t > 0.01 {
            q.d.fim_camada();
            let m = r.meio().1;
            q.d.texto(ret(r.x, m - 44.0, r.l, 48.0), t!("Press the keys"), &Estilo::novo(34.0).negrito().centro(), TINTA.alfa(t));
            let sub = gravando.map_or(String::new(), |n| tf!("For \"{n}\". Esc cancels.", n));
            q.d.texto(ret(r.x + 40.0, m + 6.0, r.l - 80.0, 26.0), &sub, &Estilo::novo(16.0).forte().centro(), TINTA.alfa(t));
        }
        if let Some(l) = ir {
            let dela = l == "areas-numeros" || Fixo::TODOS[Fixo::GERAIS..].iter().any(|f| linha(Qual::Fixo(*f)) == l);
            self.ir(if dela { Pagina::Janelas } else { Pagina::Atalhos }, &l);
        }
    }

    // Linhas ---------------------------------------------------------------------------------------------------------
    pub fn linhas_atalhos(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let c = self.atalhos.cfg.clone();
        let rolaveis = self.rolagem.cfg.modo.arruma();
        for (k, n, s, ligado) in [
            ("menu", t!("Launcher"), t!("The Windows key alone opens winshell's launcher. When off, it opens the Windows one"), c.menu),
            ("numeros", t!("Programs on the bar"), if rolaveis { t!("Win + Ctrl + 1 to 9 opens or shows each one, in bar order. Add Shift to open another window") } else { t!("Win + 1 to 9 opens or shows each one, in bar order. Add Shift to open another window") }, c.numeros),
        ] {
            let li = l.linha(q, k, n, s, 54.0);
            if l.chave(q, &li, n, ligado) {
                if k == "menu" {
                    self.atalhos.cfg.menu = !ligado;
                } else {
                    self.atalhos.cfg.numeros = !ligado;
                }
                self.sem_desfazer();
                self.gravar_atalhos(q);
            }
        }
        for f in Fixo::TODOS.into_iter().take(Fixo::GERAIS) {
            let sub = match f {
                Fixo::Arquivos => t!("winshell's file manager"),
                Fixo::Barra => t!("Arrows move along the bar and Enter opens"),
                Fixo::Bandeja => t!("The icons next to the clock"),
                Fixo::Ajustes => t!("This program"),
                Fixo::Tarefas => t!("What's running on the PC"),
                Fixo::Rapido => t!("Sound, brightness, network and music"),
                Fixo::Avisos => t!("The ones under the clock on the bar"),
                Fixo::Todas => t!("Every window side by side. Click one to go to it"),
                Fixo::Gravar => t!("Pick what to record. Press it again to stop"),
                Fixo::Copias => t!("Search and paste again. Ctrl + Shift + V pastes text only in any program"),
                Fixo::Ditar => t!("Hold them to speak and release to write. Works with Voice typing on"),
                Fixo::DitarToque => t!("One tap starts and another writes. Works with Voice typing on"),
                Fixo::FecharJanela => t!("The one in use. The program may still ask if you want to save"),
                _ => t!("The one from winshell"),
            };
            self.linha_atalho(q, l, Qual::Fixo(f), sub);
        }
        let w = q.largura_botao(t!("View"));
        let li = l.linha(q, "das janelas", t!("Windows and workspaces"), t!("Arrows to move between windows, carry them, stack them and switch workspaces"), w);
        if l.botao(q, &li, t!("View")) {
            self.pedir(Acao::Ir(Pagina::Janelas, String::new()));
        }
        l.grupo(q, t!("Your shortcuts"), "");
        for (i, m) in c.meus.iter().enumerate() {
            self.linha_atalho(q, l, Qual::Meu(i), &m.alvo);
        }
        let w = q.largura_botao(t!("Add"));
        let li = l.linha(q, "novo", t!("New shortcut"), t!("Opens a program, a file or a folder with the keys you choose"), w);
        if l.botao(q, &li, t!("Add")) {
            let i = |n: &str, pasta| ItemMenu::novo(n, Acao::Atalho(Pedido::Novo { pasta }));
            self.menu = Some(Menu::de_botao(vec![i(t!("Program or file"), false).icone(ic::DOCUMENTO), i(t!("Folder"), true).icone(ic::PASTA)], li.ctl.centro(li.ctl.l, 40.0)));
        }
        if !rolaveis {
            l.grupo(q, t!("Snap the window"), t!("They replace the ones from Windows while winshell is running"));
            for (n, t) in ENCAIXE {
                let (n, t) = (t!(n), t!(t));
                let w = q.d.largura(t, &Estilo::novo(14.0).forte()) + 4.0;
                let li = l.linha(q, ("encaixe", n), n, "", w);
                l.valor(q, &li, t);
            }
        }
        l.grupo(q, t!("From Windows"), t!("They work as long as you don't use the same keys above"));
        for (n, t) in DO_WINDOWS {
            let n = t!(n);
            let w = q.d.largura(t, &Estilo::novo(14.0).forte()) + 4.0;
            let li = l.linha(q, ("windows", n), n, "", w);
            l.valor(q, &li, t);
        }
    }
    pub fn linha_atalho(&mut self, q: &mut Quadro, l: &mut Linhas, qual: Qual, sub: &str) {
        let (nome, c) = (self.atalhos.nome(qual), self.atalhos.combo(qual));
        let gravando = self.atalhos.gravando.as_ref().is_some_and(|g| g.0 == qual);
        let valor = if gravando { t!("Press the keys…").into() } else { c.map_or(t!("No shortcut").into(), Combo::nome) };
        // As setas das janelas roláveis são várias: a explicação repetida só atrapalha.
        let setas = matches!(qual, Qual::Fixo(f) if f.da_rolagem()) && c.is_some_and(|c| (0x25..=0x28).contains(&c.tecla));
        let sub = match c.filter(|_| !setas).and_then(atalhos::no_windows) {
            Some(w) => tf!("{sub}{}In Windows, {} {w}; now it's yours", sub, w; if sub.is_empty() { "" } else { ". " }, valor.replace(" + ", "+")),
            None => sub.into(),
        };
        let meu = matches!(qual, Qual::Meu(_));
        let w = q.largura_seletor(&valor);
        let li = l.por(q, linha(qual), Ficha { titulo: &nome, sub: &sub, controle: w, recuo: if meu { 46.0 } else { 0.0 }, ..Default::default() });
        if let (Qual::Meu(i), true) = (qual, li.na_tela) {
            let alvo = self.atalhos.cfg.meus[i].alvo.clone();
            let f = ret(li.figura.x, li.figura.meio().1 - 16.0, 32.0, 32.0);
            if !self.figuras.icone(q, &alvo, f) {
                q.d.icone(ic::ABRIR_FORA, f, 20.0, q.t.fraco);
            }
        }
        if !l.seletor(q, &li, &nome, &valor) {
            return;
        }
        if gravando {
            return self.parar_de_gravar();
        }
        let a = |p| Acao::Atalho(p);
        let mut v = vec![ItemMenu::novo(if c.is_some() { t!("Change the keys") } else { t!("Choose the keys") }, a(Pedido::Gravar(qual)))];
        if let Qual::Fixo(f) = qual {
            if let Some(p) = f.padrao().filter(|p| Some(*p) != c) {
                v.push(ItemMenu::novo(tf!("Back to {}"; p.nome()), a(Pedido::Por(qual, Some(p)))).apagado(self.atalhos.recusa(qual, p, self.rolagem.cfg.modo.arruma()).is_some()));
            }
        }
        if c.is_some() {
            v.push(ItemMenu::novo(t!("Leave without a shortcut"), a(Pedido::Por(qual, None))));
        }
        if let Qual::Meu(i) = qual {
            v.push(ItemMenu::separador());
            v.push(ItemMenu::novo(t!("Remove from the list"), a(Pedido::Remover(i))));
        }
        self.menu = Some(Menu::de_botao(v, li.ctl.centro(li.ctl.l, 40.0)));
    }
}

/// A janela do Windows para escolher um arquivo, um programa ou uma pasta.
pub fn escolher(dono: Punho, pasta: bool, so_programas: bool) -> Option<String> {
    // SAFETY: tudo é criado e usado na linha da janela, que já tem COM; o texto recebido é copiado e devolvido.
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        if so_programas {
            let _ = d.SetFileTypes(&[Common::COMDLG_FILTERSPEC { pszName: PCWSTR(HSTRING::from(t!("Programs")).as_ptr()), pszSpec: w!("*.exe") }]);
        }
        let _ = d.SetTitle(&HSTRING::from(if pasta { t!("Choose the folder") } else { t!("Choose what to open") }));
        let o = FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | if pasta { FOS_PICKFOLDERS } else { FILEOPENDIALOGOPTIONS(0) };
        let _ = d.GetOptions().and_then(|a| d.SetOptions(a | o));
        d.Show(Some(dono.h)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn recusa_o_que_ja_tem_dono() {
        let mut m = Mesa { cfg: Atalhos::default(), gravando: None };
        let e = Combo::win(b'E');
        assert!(m.recusa(Qual::Fixo(Fixo::Notas), e, true).unwrap().contains("Abrir os arquivos"));
        // Repetir a própria não é conflito.
        assert_eq!(m.recusa(Qual::Fixo(Fixo::Arquivos), e, true), None);
        m.por(Qual::Fixo(Fixo::Arquivos), None);
        assert_eq!(m.recusa(Qual::Fixo(Fixo::Notas), e, true), None);
        assert!(m.recusa(Qual::Meu(7), Combo::win(b'L'), true).is_some());
        // O Alt direito sozinho só serve para falar com um toque.
        let alt = Combo::sozinha(ALT_DIREITO);
        assert_eq!(m.recusa(Qual::Fixo(Fixo::DitarToque), alt, true), None);
        assert!(m.recusa(Qual::Fixo(Fixo::Ditar), alt, true).is_some() && m.recusa(Qual::Meu(7), alt, true).is_some());
        m.por(Qual::Meu(7), Some(e));
        assert_eq!(linha(Qual::Fixo(Fixo::Arquivos)), "atalho-arquivos");
    }
    /// O que prende uma tecla depende do jeito das janelas: um atalho que não vale nem aparece não pode recusar nada.
    #[test]
    fn recusa_conforme_o_jeito() {
        let m = Mesa { cfg: Atalhos::default(), gravando: None };
        for f in Fixo::TODOS.into_iter().filter(|f| f.da_rolagem()) {
            let Some(c) = f.padrao() else { continue };
            let eu = Qual::Meu(0);
            assert!(m.recusa(eu, c, true).unwrap().contains(f.nome()), "{f:?}");
            let solta = m.recusa(eu, c, false);
            if (0x25..=0x28).contains(&c.tecla) {
                assert!(solta.unwrap().contains(t!("Snap the window")), "{f:?}: as setas encaixam a janela");
            } else if c.serve().is_ok() && Fixo::TODOS.iter().all(|g| g.da_rolagem() || g.padrao() != Some(c)) {
                assert_eq!(solta, None, "{f:?}");
            }
        }
        // Colar só o texto já é disto, em qualquer jeito.
        let v = Combo { ctrl: true, shift: true, ..Combo::sozinha(b'V') };
        for arruma in [true, false] {
            assert!(m.recusa(Qual::Meu(0), v, arruma).unwrap().contains("Ctrl + Shift + V"));
        }
    }
}
