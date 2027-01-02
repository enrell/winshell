//! Um quadro: o programa desenha e, na mesma chamada, descobre o que o mouse e o teclado fizeram. Só lógica, sem `unsafe`.
use std::{collections::HashMap, rc::Rc};
use super::{aparencia::Tema, base::*, desenho::{Desenho, Estilo}, janela::Punho, mola::*};

/// Teclas pelo código do Windows. Letras e números: `Tecla::de('N')`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tecla(pub u16);
impl Tecla {
    pub const fn de(c: char) -> Tecla { Tecla(c.to_ascii_uppercase() as u16) }
    pub const ENTER: Tecla = Tecla(13); pub const ESC: Tecla = Tecla(27); pub const ESPACO: Tecla = Tecla(32); pub const TAB: Tecla = Tecla(9); pub const APAGA: Tecla = Tecla(8); pub const DELETE: Tecla = Tecla(46); pub const INSERT: Tecla = Tecla(45);
    pub const PGUP: Tecla = Tecla(33); pub const PGDN: Tecla = Tecla(34); pub const FIM: Tecla = Tecla(35); pub const INICIO: Tecla = Tecla(36); pub const ESQ: Tecla = Tecla(37); pub const CIMA: Tecla = Tecla(38); pub const DIR: Tecla = Tecla(39); pub const BAIXO: Tecla = Tecla(40);
    pub const MENU: Tecla = Tecla(93); pub const MAIS: Tecla = Tecla(187); pub const MENOS: Tecla = Tecla(189);
    /// `Tecla::f(5)` é F5.
    pub const fn f(n: u16) -> Tecla { Tecla(111 + n) }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods { pub ctrl: bool, pub shift: bool, pub alt: bool }
impl Mods { pub const NADA: Mods = Mods { ctrl: false, shift: false, alt: false }; pub const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false }; pub const SHIFT: Mods = Mods { ctrl: false, shift: true, alt: false }; pub const ALT: Mods = Mods { ctrl: false, shift: false, alt: true }; pub const CTRL_SHIFT: Mods = Mods { ctrl: true, shift: true, alt: false }; }

/// O que aconteceu nesta passagem. No máximo um por vez.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Evento { /// Botão do mouse: 0 esquerdo, 1 direito, 2 do meio, 3 voltar, 4 avançar.
    Aperta { botao: u8, duplo: bool }, Solta { botao: u8 }, /// Roda, em "cliques": positivo para cima.
    Roda(f32), /// Roda lateral: positivo para a direita.
    RodaLado(f32), Tecla { tecla: Tecla, repete: bool }, Letra(char) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor { #[default] Seta, Mao, Texto, Mover, Lados, Altura, Diagonal, DiagonalInversa, Mira, Proibido, Nenhum }

/// O que uma peça é, para o teclado, os testes e leitores de tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Papel { /// Só recebe o mouse; o Tab passa direto.
    Area, Botao, Item, Campo, Chave, Deslizador, Aba, Titulo, Minimizar, Maximizar, Fechar }

/// Como a peça está agora, para leitores de tela.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Estado { #[default] Nenhum, Ligado(bool), /// De 0 a 1.
    Valor(f32), Texto(Rc<str>), Escolhido(bool) }

#[derive(Clone, Debug)]
pub struct Zona { pub id: Id, pub ret: Ret, pub papel: Papel, pub nome: Rc<str>, pub estado: Estado }

/// Resposta de uma peça tocável.
#[derive(Clone, Copy, Debug, Default)]
pub struct Resposta {
    pub id: Id, pub ret: Ret, /// O mouse está em cima e nada por cima dela.
    pub sobre: bool, /// Está sendo segurada com o botão esquerdo.
    pub segura: bool, /// O botão esquerdo acabou de descer.
    pub apertou: bool, /// Clique completo, ou Enter/Espaço com o foco nela.
    pub clicou: bool, pub duplo: bool, /// Clique com o botão direito.
    pub direito: bool, pub do_meio: bool, /// O botão esquerdo foi solto depois de ser apertado aqui, em qualquer lugar.
    pub soltou: bool, /// Quanto o mouse andou desde que apertou, depois de passar de 4 pixels.
    pub arrasta: Option<(f32, f32)>, pub foco: bool,
}

pub(super) type Tarefa = Box<dyn FnOnce(Punho)>;
#[derive(Clone, Copy, Default)] struct Rolagem { alvo: f32, x: f32, pegou: Option<f32>, area: f32, conteudo: f32 }

/// O que a janela lembra entre os quadros.
#[derive(Default)]
pub struct Nucleo {
    pub(super) molas: HashMap<Id, (Mola, u32)>, pub(super) zonas: Vec<Zona>, pub(super) novas: Vec<Zona>, rolagens: HashMap<Id, (Rolagem, u32)>, recortes: Vec<Ret>,
    pub(super) rato: Option<(f32, f32)>, pub(super) mods: Mods, pub(super) evento: Option<Evento>, pub(super) segurando: bool, pub(super) quente: Id, ativo: Id, inicio: (f32, f32), arrastando: bool,
    pub(super) foco: Id, pub(super) pedir_foco: Option<Id>, foco_espera: u8, foco_visivel: bool, campo: bool, campo_novo: bool, modal: bool, modal_novo: bool, na_modal: bool,
    /// Onde começam as peças do menu ou diálogo aberto, neste quadro e no que está sendo feito. Zero sem nenhum.
    da_frente: usize, da_frente_nova: usize,
    /// O próximo Tab é do programa, e não da troca de foco. Vale por um quadro.
    tab_livre: bool,
    pub(super) consumiu: bool, pub(super) animando: bool, pub(super) acordar: Option<f64>, pub(super) cursor: Cursor, pub(super) ime: Option<Ret>, pub(super) vidros: Vec<(Ret, f32)>, pub(super) tarefas: Vec<(&'static str, Tarefa)>,
    pub(super) n: u32, pub(super) agora: f64, pub(super) dt: f32, dica: Option<(Id, f64, Ret, Rc<str>)>, dica_vista: Id, pub(super) maximizada: bool, pub(super) ativa: bool, pub(super) barra_nc: Option<Papel>,
    /// Valores que um leitor de tela pediu para pôr em um deslizador ou em um campo.
    pub(super) valor_pedido: Option<(Id, f32)>, pub(super) texto_pedido: Option<(Id, Rc<str>)>,
}

pub struct Quadro<'a> {
    /// Para desenhar.
    pub d: &'a Desenho, /// Cores e preferências.
    pub t: Tema, /// A área da janela.
    pub area: Ret, /// Segundos desde que a janela abriu.
    pub agora: f64, pub punho: Punho, pub(super) n: &'a mut Nucleo,
}

impl Nucleo {
    pub(super) fn comecar(&mut self, ev: Option<Evento>, agora: f64, desenha: bool, movimento: bool) {
        self.evento = ev; self.consumiu = false; self.novas.clear(); self.recortes.clear(); self.cursor = Cursor::Seta; self.ime = None; self.vidros.clear(); self.campo_novo = false; self.modal_novo = false; self.na_modal = false; self.da_frente_nova = 0; self.acordar = None;
        self.quente = self.rato.and_then(|p| self.zonas.iter().rev().find(|z| z.ret.contem(p))).map_or(0, |z| z.id);
        match ev {
            Some(Evento::Aperta { botao: 0, .. }) => { self.pedir_foco = None; self.ativo = self.quente; self.inicio = self.rato.unwrap_or_default(); self.arrastando = false; self.segurando = true; self.foco_visivel = false; self.dica_vista = self.quente; let tem = self.zonas.iter().find(|z| z.id == self.quente).is_some_and(|z| z.papel != Papel::Area && z.papel != Papel::Titulo); self.foco = if tem { self.quente } else { 0 }; }
            Some(Evento::Tecla { tecla: Tecla::TAB, .. }) if !self.tab_livre && !self.mods.ctrl && !self.mods.alt => { self.tabular(); self.consumiu = true; }
            _ => {}
        }
        self.tab_livre = false;
        if self.segurando && !self.arrastando { if let Some(p) = self.rato { self.arrastando = (p.0 - self.inicio.0).hypot(p.1 - self.inicio.1) > 4.0; } }
        if desenha {
            self.n = self.n.wrapping_add(1); let n = self.n; self.dt = (agora - self.agora).clamp(0.0, 0.05) as f32; self.agora = agora; self.animando = false; let mut vivo = false;
            self.molas.retain(|_, (m, visto)| { if n.wrapping_sub(*visto) > 2 { return false; } if !movimento { m.x = m.alvo; m.v = 0.0; } else { vivo |= m.passo(self.dt); } true }); self.rolagens.retain(|_, (_, v)| n.wrapping_sub(*v) < 600); self.animando = vivo;
        }
    }
    pub(super) fn acabar(&mut self) {
        std::mem::swap(&mut self.zonas, &mut self.novas); self.campo = self.campo_novo; self.modal = self.modal_novo; self.da_frente = self.da_frente_nova;
        // Quem pediu o foco pode ainda estar entrando na área visível, por uma rolagem: espera até meio segundo por ele. Zero não é peça: é largar o teclado, na hora.
        if let Some(f) = self.pedir_foco { if f == 0 || self.zonas.iter().any(|z| z.id == f) { self.foco = f; self.pedir_foco = None; self.foco_espera = 0; } else if self.foco_espera >= 30 { self.pedir_foco = None; self.foco_espera = 0; } else { self.foco_espera += 1; self.animando = true; } } if self.foco != 0 && !self.zonas.iter().any(|z| z.id == self.foco) { self.foco = 0; }
        if matches!(self.evento, Some(Evento::Solta { botao: 0 })) { self.ativo = 0; self.segurando = false; self.arrastando = false; }
    }
    /// As peças ao alcance do teclado e dos leitores de tela: com um menu ou diálogo aberto, só as dele.
    pub(super) fn ao_alcance(&self) -> &[Zona] { self.zonas.get(self.da_frente..).unwrap_or_default() }
    /// O Tab anda na ordem em que as peças foram pedidas.
    fn tabular(&mut self) { self.pedir_foco = None;
        let l: Vec<Id> = self.ao_alcance().iter().filter(|z| !matches!(z.papel, Papel::Area | Papel::Titulo | Papel::Minimizar | Papel::Maximizar | Papel::Fechar)).map(|z| z.id).collect(); if l.is_empty() { return; }
        let i = l.iter().position(|i| *i == self.foco); self.foco = match (i, self.mods.shift) { (Some(i), false) => l[(i + 1) % l.len()], (Some(i), true) => l[(i + l.len() - 1) % l.len()], (None, false) => l[0], (None, true) => l[l.len() - 1] }; self.foco_visivel = true;
    }
    /// A peça sob um ponto, para a moldura da janela decidir o que é título, borda ou botão.
    pub(super) fn papel_em(&self, p: (f32, f32)) -> Option<Papel> { self.zonas.iter().rev().find(|z| z.ret.contem(p)).map(|z| z.papel) }
}

impl<'a> Quadro<'a> {
    // Toque ----------------------------------------------------------------------------------------------------------
    /// Torna `ret` tocável. O que é pedido depois fica por cima. `nome` descreve a peça para o teclado, os testes e leitores de tela.
    pub fn tocar(&mut self, id: Id, r: Ret, papel: Papel, nome: &str) -> Resposta {
        let visivel = match self.n.recortes.last() { Some(c) => r.cruza(c), None => Some(r) }; let Some(v) = visivel else { return Resposta { id, ret: r, ..Default::default() } };
        self.n.novas.push(Zona { id, ret: v, papel, nome: nome.into(), estado: Estado::Nenhum });
        let n = &mut *self.n; let (ativo, quente) = (n.ativo == id, n.quente == id); let sobre = quente && (n.ativo == 0 || ativo); let foco = n.foco == id; let mut s = Resposta { id, ret: r, sobre, segura: ativo && n.segurando, foco, ..Default::default() };
        if ativo && n.arrastando { if let Some(p) = n.rato { s.arrasta = Some((p.0 - n.inicio.0, p.1 - n.inicio.1)); } }
        match n.evento {
            Some(Evento::Aperta { botao: 0, duplo }) if ativo && !n.consumiu => { s.apertou = true; s.duplo = duplo; n.consumiu = true; }
            Some(Evento::Solta { botao: 0 }) if ativo && !n.consumiu => { s.soltou = true; s.clicou = quente && !(n.arrastando && papel == Papel::Area); n.consumiu = true; }
            Some(Evento::Solta { botao: 1 }) if quente && !n.consumiu => { s.direito = true; n.consumiu = true; }
            Some(Evento::Solta { botao: 2 }) if quente && !n.consumiu => { s.do_meio = true; n.consumiu = true; }
            Some(Evento::Tecla { tecla: Tecla::ENTER | Tecla::ESPACO, repete: false }) if foco && !n.consumiu && n.mods == Mods::NADA && !matches!(papel, Papel::Campo | Papel::Area) && (!n.modal || n.na_modal) => { s.clicou = true; n.consumiu = true; }
            _ => {}
        }
        s
    }
    /// Diz aos leitores de tela como a peça está. As peças prontas já dizem.
    pub fn estado(&mut self, id: Id, e: Estado) { if let Some(z) = self.n.novas.iter_mut().rev().find(|z| z.id == id) { z.estado = e; } }
    /// Valor de 0 a 1 que um leitor de tela pediu para um deslizador feito por você. As peças prontas já atendem.
    pub fn valor_pedido(&mut self, id: Id) -> Option<f32> { let (i, v) = self.n.valor_pedido?; if i == id { self.n.valor_pedido = None; Some(v) } else { None } }
    /// Contorno de quem está com o foco do teclado. As peças prontas já chamam.
    pub fn marca_foco(&mut self, s: &Resposta, raio: f32) { if s.foco && self.n.foco_visivel { self.d.contorno(s.ret.recuar(-3.0), raio + 3.0, self.t.texto, 2.0); } }
    /// Leva o foco do teclado a uma peça. Ela pode aparecer só daqui a alguns quadros, como depois de `mostrar_na_rolagem`. Zero tira o foco de quem o tem.
    pub fn focar(&mut self, id: Id) { self.n.pedir_foco = Some(id); self.n.foco_espera = 0; self.n.animando = true; }
    pub fn tem_foco(&self, id: Id) -> bool { self.n.foco == id }
    pub fn foco(&self) -> Id { self.n.foco }
    /// Onde está a peça em que o teclado pôs o foco, se ela já foi pedida neste quadro. O foco de um clique não conta: o ponteiro já está lá.
    pub fn lugar_do_foco(&self) -> Option<Ret> { self.n.novas.iter().find(|z| self.n.foco_visivel && z.id == self.n.foco).map(|z| z.ret) }
    /// Para onde o foco vai: o que se pediu, mesmo que a peça ainda esteja rolando para dentro da tela.
    pub fn foco_pedido(&self) -> Id { self.n.pedir_foco.unwrap_or(self.n.foco) }
    /// O contorno do foco está à mostra: o usuário está andando com o teclado.
    pub fn foco_visivel(&self) -> bool { self.n.foco_visivel }

    // Mouse e teclado -------------------------------------------------------------------------------------------------
    pub fn rato(&self) -> Option<(f32, f32)> { self.n.rato }
    pub fn mods(&self) -> Mods { self.n.mods }
    pub fn evento(&self) -> Option<Evento> { if self.n.consumiu { None } else { self.n.evento } }
    /// Marca o evento como resolvido, para mais ninguém usar.
    pub fn consumir(&mut self) { self.n.consumiu = true; }
    /// Atalho do programa. Não dispara com menu ou diálogo aberto, nem rouba letras de um campo de texto.
    pub fn tecla(&mut self, t: Tecla, m: Mods) -> bool {
        if self.n.modal && !self.n.na_modal { return false; } let de_funcao = (112..=123).contains(&t.0) || t == Tecla::ESC; if self.n.campo && !m.ctrl && !m.alt && !de_funcao { return false; } self.tecla_crua(t, m)
    }
    /// Sem as proteções de `tecla`. Para menus, diálogos e campos.
    /// Pede para receber o Tab em vez de trocar o foco. Precisa ser dito a cada quadro.
    pub fn quer_tab(&mut self) { self.n.tab_livre = true; }
    pub fn tecla_crua(&mut self, t: Tecla, m: Mods) -> bool { let sim = !self.n.consumiu && self.n.mods == m && matches!(self.n.evento, Some(Evento::Tecla { tecla, .. }) if tecla == t); if sim { self.n.consumiu = true; } sim }
    /// Letra digitada fora de um campo, para buscar digitando.
    pub fn letra(&mut self) -> Option<char> { if self.n.campo || (self.n.modal && !self.n.na_modal) || self.n.consumiu { return None; } match self.n.evento { Some(Evento::Letra(c)) if !c.is_control() => { self.n.consumiu = true; Some(c) } _ => None } }
    /// Há um campo de texto com o foco.
    pub fn digitando(&self) -> bool { self.n.campo }
    /// Quanto a roda girou com o mouse sobre `r`. Use para zoom; para listas há `rolar`.
    pub fn roda(&mut self, r: Ret) -> Option<f32> { if self.n.consumiu || (self.n.modal && !self.n.na_modal) || !self.n.rato.is_some_and(|p| r.contem(p)) { return None; } match self.n.evento { Some(Evento::Roda(v)) => { self.n.consumiu = true; Some(v) } _ => None } }
    pub fn cursor(&mut self, c: Cursor) { self.n.cursor = c; }
    pub(super) fn campo_ativo(&mut self, cursor: Ret) { self.n.campo_novo = true; self.n.ime = Some(cursor); }
    /// Daqui até o fim do quadro, tudo é de um menu ou diálogo: o resto da janela não recebe mouse nem teclado.
    /// Devolve `true` se clicaram fora. Chame no fim do seu quadro.
    pub fn modal(&mut self, chave: Id) -> bool { self.n.modal_novo = true; self.n.na_modal = true; self.n.da_frente_nova = self.n.novas.len(); let r = self.area; let s = self.tocar(id((chave, "fora")), r, Papel::Area, ""); s.apertou || s.direito || s.do_meio }
    /// Um menu ou diálogo estava aberto no quadro anterior.
    pub fn em_modal(&self) -> bool { self.n.modal }

    // Movimento ------------------------------------------------------------------------------------------------------
    /// Valor que persegue `alvo` com a mola `j`. No primeiro quadro já nasce no destino.
    pub fn mola(&mut self, id: Id, alvo: f32, j: Jeito) -> f32 { self.mola_de(id, alvo, alvo, j) }
    /// O mesmo, nascendo em `inicio`: use para algo que entra na tela.
    pub fn mola_de(&mut self, id: Id, inicio: f32, alvo: f32, j: Jeito) -> f32 {
        let n = self.n.n; /* Um alvo que não é número prenderia a mola para sempre. */ let alvo = if alvo.is_finite() { alvo } else { self.n.molas.get(&id).map_or(0.0, |(m, _)| m.alvo) }; let inicio = if self.t.ap.movimento && inicio.is_finite() { inicio } else { alvo }; let (m, visto) = self.n.molas.entry(id).or_insert((Mola::parada(inicio), n)); *visto = n; m.jeito = j; if (m.alvo - alvo).abs() > 1e-4 { m.alvo = alvo; } if m.x != m.alvo { self.n.animando = true; } m.x
    }
    /// 0 ou 1 com transição: `q.liga(id, sobre, FIRME)`.
    pub fn liga(&mut self, id: Id, sim: bool, j: Jeito) -> f32 { self.mola(id, sim as u8 as f32, j) }
    /// De 0 a 1 ao aparecer, com atraso em segundos: serve para listas que entram em cascata.
    pub fn entrada(&mut self, chave: Id, atraso: f32) -> f32 { let k = super::base::id((chave, "nasceu")); let agora = self.agora as f32; let n = self.n.n; let (m, visto) = self.n.molas.entry(k).or_insert((Mola::parada(agora), n)); *visto = n; let nasceu = m.x; let pronto = agora - nasceu >= atraso; if !pronto { self.acordar_em((atraso - (agora - nasceu)) as f64); } self.mola_de(chave, 0.0, pronto as u8 as f32, SALTO) }
    /// Pede o próximo quadro já: só para movimento contínuo, enquanto ele estiver visível.
    pub fn animar(&mut self) { self.n.animando = true; }
    /// Pede um quadro daqui a tantos segundos: relógio, cursor piscando, espera.
    pub fn acordar_em(&mut self, s: f64) { let s = s.max(0.001); self.n.acordar = Some(self.n.acordar.map_or(s, |a| a.min(s))); }
    /// Segundos desde o quadro anterior.
    pub fn dt(&self) -> f32 { self.n.dt }

    // Área rolável ---------------------------------------------------------------------------------------------------
    /// Rola o conteúdo de altura `conteudo` dentro de `r`. Devolve quanto já rolou: desenhe tudo em `y - rolado`,
    /// entre `recortar(r)` e `soltar`. Desenhe só o que aparece quando a lista for grande.
    pub fn rolar(&mut self, chave: Id, r: Ret, conteudo: f32) -> f32 {
        let n = self.n.n; let max = (conteudo - r.a).max(0.0); let (mut o, _) = self.n.rolagens.get(&chave).copied().unwrap_or_default(); o.area = r.a; o.conteudo = conteudo;
        if max > 0.0 { if let Some(v) = self.roda(r) { o.alvo -= v * 96.0; } } o.alvo = o.alvo.clamp(0.0, max);
        // Se o conteúdo encolheu, não fica mostrando vazio.
        let x = self.mola(id((chave, "rolagem")), o.alvo, FIRME).clamp(0.0, max); o.x = x;
        self.n.rolagens.insert(chave, (o, n)); x
    }
    /// A barra fina de `rolar`. Chame depois de desenhar o conteúdo, já fora do recorte.
    pub fn barra_rolagem(&mut self, chave: Id, r: Ret) {
        let Some((mut o, v)) = self.n.rolagens.get(&chave).copied() else { return }; let max = o.conteudo - o.area; if max <= 0.5 { return; }
        let trilho = ret(r.direita() - 12.0, r.y + 2.0, 12.0, r.a - 4.0); let s = self.tocar(id((chave, "barra")), trilho, Papel::Area, t!("Scroll bar")); let tam = (trilho.a * o.area / o.conteudo).max(32.0); let curso = trilho.a - tam;
        if s.apertou { let y = self.n.rato.map_or(0.0, |p| p.1) - trilho.y; let topo = curso * o.x / max; if y < topo || y > topo + tam { o.alvo = ((y - tam / 2.0) / curso * max).clamp(0.0, max); } o.pegou = Some(o.alvo); } if !s.segura { o.pegou = None; }
        if let (Some(p), Some((_, dy))) = (o.pegou, s.arrasta) { o.alvo = (p + dy / curso.max(1.0) * max).clamp(0.0, max); } self.n.rolagens.insert(chave, (o, v));
        let g = self.liga(id((chave, "grossa")), s.sobre || s.segura, FIRME); let l = 3.0 + 5.0 * g; let c = self.t.apagado.misturar(self.t.texto, g * 0.6); self.d.caixa(ret(trilho.direita() - l - 2.0, trilho.y + curso * o.x / max, l, tam), l / 2.0, c);
    }
    /// Rola o mínimo para a faixa `y..y+a` (em relação ao topo do conteúdo) aparecer.
    pub fn mostrar_na_rolagem(&mut self, chave: Id, y: f32, a: f32) { if let Some((o, _)) = self.n.rolagens.get_mut(&chave) { if y < o.alvo { o.alvo = y.max(0.0); } else if y + a > o.alvo + o.area { o.alvo = y + a - o.area; } self.n.animando = true; } }
    /// Vai direto para uma posição, sem animar: ao trocar de pasta ou de página.
    pub fn por_rolagem(&mut self, chave: Id, y: f32) { let n = self.n.n; let (o, _) = self.n.rolagens.entry(chave).or_insert((Rolagem::default(), n)); o.alvo = y; o.x = y; self.n.molas.insert(id((chave, "rolagem")), (Mola::parada(y), n)); self.n.animando = true; }
    /// Tudo até `soltar` só aparece, e só recebe o mouse, dentro de `r`.
    pub fn recortar(&mut self, r: Ret) { let c = match self.n.recortes.last() { Some(a) => a.cruza(&r).unwrap_or_default(), None => r }; self.n.recortes.push(c); self.d.recortar(c); }
    pub fn soltar(&mut self) { self.n.recortes.pop(); self.d.soltar_recorte(); }

    // Janela ---------------------------------------------------------------------------------------------------------
    /// Vidro neste lugar, quando a opção está ligada. Janelas comuns já têm no fundo inteiro; use em painéis flutuantes.
    pub fn vidro(&mut self, r: Ret, raio: f32) { if self.t.vidro { self.n.vidros.push((r, raio)); } }
    /// Faz algo depois do quadro, com o programa livre: abrir diálogo do Windows, menu nativo, arrastar para fora, mover a janela.
    /// Mande o resultado por um canal e chame `punho.redesenhar()`. O nome aparece nos testes.
    pub fn depois(&mut self, nome: &'static str, f: impl FnOnce(Punho) + 'static) { self.n.tarefas.push((nome, Box::new(f))); }
    pub fn maximizada(&self) -> bool { self.n.maximizada }
    /// A janela é a que está em uso.
    pub fn janela_ativa(&self) -> bool { self.n.ativa }
    /// Segurar aqui move a janela; duplo clique maximiza. Peça antes dos botões que ficam em cima.
    pub fn titulo(&mut self, r: Ret) { self.tocar(id("titulo da janela"), r, Papel::Titulo, t!("Title")); }
    /// Texto que aparece quando o mouse para sobre a peça.
    pub fn dica(&mut self, s: &Resposta, t: &str) {
        if !s.sobre || s.segura || self.n.dica_vista == s.id { if self.n.dica.as_ref().is_some_and(|d| d.0 == s.id) { self.n.dica = None; } if !s.sobre && self.n.dica_vista == s.id && self.n.quente != s.id { self.n.dica_vista = 0; } return; }
        match &mut self.n.dica { Some(d) if d.0 == s.id => { d.2 = s.ret; if *d.3 != *t { d.3 = t.into(); } } o => *o = Some((s.id, self.agora, s.ret, t.into())) }
    }
    pub(super) fn por_dica(&mut self) {
        let Some((i, desde, r, t)) = self.n.dica.clone() else { return }; if self.n.quente != i { self.n.dica = None; return; } let falta = 0.45 - (self.agora - desde); if falta > 0.0 { self.acordar_em(falta); return; }
        let e = Estilo::novo(13.0).centro(); let l = self.d.largura(&t, &e) + 20.0; let mut c = ret(r.meio().0 - l / 2.0, r.base() + 6.0, l, 30.0); if c.base() > self.area.base() - 4.0 { c.y = r.y - 36.0; } let c = c.prender(&self.area.recuar(4.0)); let v = self.mola_de(id((i, "dica")), 0.0, 1.0, FIRME);
        self.d.camada(c.recuar(-8.0), 0.0, v); self.d.transformar(c.meio(), 0.92 + 0.08 * v, 0.0, (0.0, 0.0)); self.d.caixa(c, self.t.raio(7.0), BRANCO); self.d.texto(c, &t, &e, TINTA); self.d.fim_transformar(); self.d.fim_camada();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn zona(i: Id, r: Ret, p: Papel) -> Zona { Zona { id: i, ret: r, papel: p, nome: "".into(), estado: Estado::Nenhum } }
    #[test] fn a_de_cima_recebe_o_mouse_e_o_tab_anda_em_ordem() {
        let mut n = Nucleo { zonas: vec![zona(1, ret(0.0, 0.0, 100.0, 100.0), Papel::Area), zona(2, ret(0.0, 0.0, 50.0, 50.0), Papel::Botao), zona(3, ret(20.0, 20.0, 50.0, 50.0), Papel::Botao)], rato: Some((30.0, 30.0)), ..Default::default() };
        n.comecar(None, 0.0, true, true); assert_eq!(n.quente, 3); n.rato = Some((5.0, 5.0)); n.comecar(None, 0.0, true, true); assert_eq!(n.quente, 2); n.rato = Some((90.0, 90.0)); n.comecar(None, 0.0, true, true); assert_eq!(n.quente, 1);
        let tab = Some(Evento::Tecla { tecla: Tecla::TAB, repete: false }); let z = n.zonas.clone(); for esperado in [2, 3, 2] { n.comecar(tab, 0.0, false, true); n.novas = z.clone(); n.acabar(); assert_eq!(n.foco, esperado); }
        // Quem tinha o foco sumiu da tela.
        n.comecar(None, 0.0, true, true); n.acabar(); assert_eq!(n.foco, 0);
    }
    #[test] fn o_foco_espera_a_peca_aparecer_mas_nao_para_sempre() {
        let mut n = Nucleo { pedir_foco: Some(7), ..Default::default() }; for _ in 0..5 { n.comecar(None, 0.0, true, true); n.acabar(); assert_eq!(n.foco, 0); assert!(n.animando); }
        n.comecar(None, 0.0, true, true); n.novas = vec![zona(7, ret(0.0, 0.0, 9.0, 9.0), Papel::Botao)]; n.acabar(); assert_eq!((n.foco, n.pedir_foco), (7, None));
        // Zero larga o teclado na hora, mesmo com a peça ainda ali.
        n.pedir_foco = Some(0); n.comecar(None, 0.0, true, true); n.novas = vec![zona(7, ret(0.0, 0.0, 9.0, 9.0), Papel::Botao)]; n.acabar(); assert_eq!((n.foco, n.pedir_foco), (0, None));
        n.pedir_foco = Some(8); for _ in 0..40 { n.comecar(None, 0.0, true, true); n.acabar(); } assert_eq!(n.pedir_foco, None); assert!(!n.animando);
        // Clicar em outro lugar desiste do pedido.
        n.pedir_foco = Some(9); n.comecar(Some(Evento::Aperta { botao: 0, duplo: false }), 0.0, false, true); assert_eq!(n.pedir_foco, None);
    }
}
