//! Perguntas e formulários por cima da foto: salvar, renomear, atalhos e confirmações. Sem `unsafe`.
use std::{path::PathBuf, sync::Arc};
use winshell::ui::{quadro::{Mods, Papel, Tecla}, *};

use crate::{
    acoes, gravar::{self, nome_livre, Formato, Pedido}, historico::Dono, lista::Foto, painel::em_pixels, pecinhas::*, prefs::mesmo, visor::{Gravacao, Modo, Recado, Visor},
};

/// O que foi aberto para uma foto vale só para ela: se a da tela mudar por baixo, fecha.
#[derive(Default)]
pub enum Janela { #[default] Nenhuma, Salvar(Salvar), PorCima(u64), Renomear { foto: Arc<Foto>, campo: Campo, ext: String, erro: Option<String> }, Atalhos, Papel(Arc<Foto>), Sair }
pub struct Salvar { pub chave: u64, nome: Campo, /// Enquanto ninguém mexe no nome, um igual ao de outro arquivo ganha um número sozinho.
    automatico: bool, pub pasta: PathBuf, formato: Formato, qualidade: u32, alfa: bool, medida: (u32, u32),
    /// Tem mais quadros ou páginas do que a cópia vai levar.
    varios: bool, pub erro: Option<String> }

impl Janela {
    pub fn aberta(&self) -> bool { !matches!(self, Janela::Nenhuma) }
    pub fn renomear(foto: Arc<Foto>) -> Janela {
        let nome = foto.nome.as_str();
        let (base, ext) = match nome.rfind('.').filter(|i| *i > 0) { Some(i) => nome.split_at(i), None => (nome, "") };
        let mut campo = Campo::novo(base);
        campo.selecionar_tudo();
        Janela::Renomear { campo, ext: ext.into(), erro: None, foto }
    }
}
impl Salvar {
    pub fn novo(chave: u64, base: String, pasta: PathBuf, formato: Formato, qualidade: u32, alfa: bool, medida: (u32, u32), varios: bool) -> Salvar {
        let mut nome = Campo::novo(&base);
        nome.selecionar_tudo();
        Salvar { chave, nome, automatico: true, pasta, formato, qualidade, alfa, medida, varios, erro: None }
    }
}

/// Lista de atalhos, em grupos.
const ATALHOS: [(&str, &[(&str, &str)]); 5] = [
    (marca!("Browse"), &[
        ("← →", marca!("Previous and next")), ("Home End", marca!("First and last")), (marca!("Space"), marca!("Next, or pause the GIF")), ("PgUp PgDn", marca!("Page of the file")),
        (", .", marca!("Frame of the GIF")), ("F5", marca!("Slideshow"))
    ]),
    (marca!("View"), &[
        (marca!("Wheel"), marca!("Zoom at the mouse pointer")), ("+ −", marca!("Zoom in and out")), ("0", marca!("Fit to window")), ("1", marca!("Actual size")),
        (marca!("Double-click"), marca!("Switch between the two")), (marca!("Ctrl+arrows"), marca!("Move the zoomed photo")), ("F11", marca!("Full screen")), ("I", marca!("Information"))
    ]),
    (marca!("Edit"), &[
        ("R", marca!("Rotate right")), ("Shift+R", marca!("Rotate left")), ("H V", marca!("Flip")), ("C", marca!("Crop and straighten")), ("L", marca!("Light and color")),
        ("T", marca!("Resize")), ("Ctrl+Z", marca!("Undo")), ("Ctrl+Y", marca!("Redo")), ("Ctrl+S", marca!("Save a copy")), ("Ctrl+Shift+S", marca!("Save over original"))
    ]),
    (marca!("File"), &[
        ("Ctrl+O", marca!("Open images")), ("Ctrl+Shift+O", marca!("Open folder")), ("Ctrl+V", marca!("Paste an image or file")), ("Ctrl+C", marca!("Copy image")),
        ("Ctrl+Shift+C", marca!("Copy file")), ("F2", marca!("Rename")), ("Del", marca!("Move to the Recycle Bin")), ("Ctrl+E", marca!("Show in folder")),
        ("Ctrl+P", marca!("Print"))
    ]),
    (marca!("Mark"), &[("F", marca!("Add to favorites")), ("Shift+F", marca!("Favorites only")), ("Esc", marca!("Go back one step")), ("?", marca!("This list"))]),
];

impl Visor {
    pub fn janelas(&mut self, q: &mut Quadro) {
        // Sai do lugar enquanto desenha, para poder chamar o resto do programa.
        let mut j = std::mem::take(&mut self.janela);
        if j.aberta() { if let Some(i) = self.focar.take() { q.focar(i); } }
        let fica = match &mut j {
            Janela::Nenhuma => return,
            Janela::Salvar(s) => self.janela_salvar(q, s),
            Janela::Renomear { campo, ext, erro, .. } => self.janela_renomear(q, campo, ext, erro),
            Janela::Atalhos => janela_atalhos(q),
            Janela::PorCima(_) => {
                let nome = self.foto().map(|f| f.nome.clone()).unwrap_or_default();
                match q.dialogo(
                    id("por cima"), t!("Replace the original file?"),
                    &tf!("“{nome}” becomes the edited version. The original can't be recovered.", nome),
                    &[(t!("Save a copy"), Botao::Principal), (t!("Replace original"), Botao::Perigo), (t!("Cancel"), Botao::Leve)]
                ) {
                    Some(0) => { self.fazer(q, crate::comandos::Acao::SalvarCopia); return; }
                    Some(1) => { self.salvar_por_cima(); false }
                    Some(_) => false,
                    None => true,
                }
            }
            Janela::Papel(f) => {
                let nome = &f.nome;
                let mut t = tf!("The desktop background becomes “{nome}”.", nome);
                if !self.edicao().nenhuma() { t.push_str(t!(" Changes you haven't saved yet aren't included.")); }
                match q.dialogo(id("papel de parede"), t!("Use as wallpaper?"), &t, &[(t!("Use"), Botao::Principal), (t!("Cancel"), Botao::Leve)]) {
                    Some(0) => {
                        let (c, f) = (self.correio(), f.clone());
                        q.depois("papel de parede", move |_| acoes::no_shell(move || c.mandar(Recado::Disse(match acoes::papel_de_parede(&f.caminho) {
                            Ok(()) => t!("Wallpaper changed").into(),
                            Err(e) => e
                        }))));
                        false
                    }
                    Some(_) => false,
                    None => true,
                }
            }
            // O que faltava salvar pode ter sido apagado com a pergunta aberta.
            Janela::Sair if self.por_salvar() == 0 => false,
            Janela::Sair => {
                let n = self.por_salvar();
                let t = if n == 1 {
                    t!("One photo has changes you haven't saved yet.").to_string()
                } else {
                    tf!("{n} photos have changes you haven't saved yet.", n)
                };
                match q.dialogo(id("sair"), t!("Close without saving?"), &t, &[
                    (t!("See changes"), Botao::Principal), (t!("Close without saving"), Botao::Perigo), (t!("Cancel"), Botao::Leve)
                ]) {
                    Some(0) => { self.ir_para_editada(q); false }
                    Some(1) => { self.fechar_mesmo = true; q.depois("fechar", |p| p.fechar()); false }
                    Some(_) => false,
                    None => true,
                }
            }
        };
        // Uma ação de dentro pode ter aberto outra janela; ela vale mais.
        if fica && !self.janela.aberta() { self.janela = j; } else { q.animar(); }
    }

    /// Outro programa pode regravar, apagar ou renomear a foto com uma pergunta aberta: o sim que viesse depois valeria para outra.
    pub fn conferir_alvo(&mut self) {
        let (k, foto) = (self.chave(), self.foto());
        let mesma = |f: &Foto| foto.as_ref().is_some_and(|a| mesmo(&a.caminho, &f.caminho));
        let janela = match &self.janela {
            Janela::Salvar(s) => k == Some(s.chave),
            Janela::PorCima(c) => k == Some(*c),
            Janela::Renomear { foto: f, .. } | Janela::Papel(f) => mesma(f),
            Janela::Nenhuma | Janela::Atalhos | Janela::Sair => true,
        };
        let mesa = matches!(self.modo, Modo::Ver | Modo::Apresentar) || self.mesa.de() == k;
        if janela && mesa { return; }
        if !janela { self.janela = Janela::Nenhuma; }
        if !mesa { self.sair_dos_modos(); }
        self.dizer(t!("The photo on screen changed, so nothing was done"));
    }

    fn janela_salvar(&mut self, q: &mut Quadro, s: &mut Salvar) -> bool {
        let so_giro = self.edicao().so_giro() && !self.edicao().nenhuma();
        let mut notas = vec![];
        if s.alfa && matches!(s.formato, Formato::Jpeg | Formato::Bmp) {
            notas.push(tf!("{} doesn't keep transparency: the background turns white."; s.formato.nome()));
        }
        if s.varios { notas.push(t!("Only the frame or page on screen is saved.").to_string()); }
        if so_giro && s.formato == Formato::Jpeg && self.formato_original() == Some(Formato::Jpeg) { notas.push(t!("Just rotating doesn't lose quality.").to_string()); }
        let jpeg = s.formato == Formato::Jpeg;
        let nota = notas.join(" ");
        let en = Estilo::novo(13.0).linhas();
        let l = 480.0f32.min(q.area.l - 32.0);
        let ln = l - 48.0;
        let an = if nota.is_empty() { 0.0 } else { q.d.altura(&nota, &en, ln) + 14.0 };
        let ae = s.erro.as_ref().map_or(0.0, |e| q.d.altura(e, &en, ln) + 12.0);
        let (mut d, mut fora) = moldura(
            q, "janela salvar", t!("Save a copy"), l,
            48.0 + 46.0 + 40.0 + 8.0 + 36.0 + 18.0 + 40.0 + if jpeg { 54.0 } else { 0.0 } + an + ae + 22.0 + 40.0
        );
        let t = q.t;
        let e = Estilo::novo(14.0);
        let mut li = d.topo(40.0);
        let ext = format!(".{}", s.formato.extensao());
        let x = li.dir(q.d.largura(&ext, &e) + 10.0);
        let r = q.campo(id("nome da cópia"), li, &mut s.nome, &OpcoesCampo { dica: t!("Name of the copy"), ..Default::default() });
        q.d.texto(x, &ext, &e.direita(), t.fraco);
        if r.mudou { s.automatico = false; s.erro = None; }
        let mut salvar = r.enter;
        if r.esc { fora = true; }
        d.topo(8.0);
        let mut li = d.topo(36.0);
        let b = li.dir(96.0);
        let pasta = acoes::nome_da_pasta(&s.pasta);
        q.d.icone_em(ic::PASTA, li.esq(20.0), 18.0, t.fraco, 2.0, 1.0);
        li.esq(8.0);
        q.d.texto(li, &pasta, &e, t.fraco);
        let sp = q.tocar(id("pasta da cópia"), li, Papel::Area, &tf!("Folder: {pasta}", pasta));
        q.dica(&sp, &s.pasta.to_string_lossy());
        if q.botao(id("mudar a pasta"), b, t!("Change…"), Botao::Comum) {
            let (c, p) = (self.correio(), s.pasta.clone());
            q.depois("escolher a pasta", move |w| {
                let h = w.h.0 as isize;
                acoes::no_shell(move || if let Some(p) = acoes::escolher(h, true, Some(&p)).into_iter().next() { c.mandar(Recado::PastaParaSalvar(p)); })
            });
        }
        d.topo(18.0);
        let nomes = Formato::TODOS.map(Formato::nome);
        if let Some(i) = q.segmentos(id("formato"), d.topo(40.0), &nomes, Formato::TODOS.iter().position(|f| *f == s.formato).unwrap_or(0)) {
            s.formato = Formato::TODOS[i];
        }
        if jpeg {
            d.topo(14.0);
            let mut li = d.topo(40.0);
            q.d.texto(li.esq(84.0), t!("Quality"), &e, t.texto);
            let n = li.dir(40.0);
            q.d.texto(n, &format!("{}", s.qualidade), &e.forte().direita(), t.texto);
            if let Some(v) = regua(q, id("qualidade"), li, t!("Quality"), (s.qualidade as f32 - 10.0) / 90.0, false) {
                s.qualidade = (10.0 + v * 90.0).round() as u32;
            }
        }
        if !nota.is_empty() { d.topo(14.0); q.d.texto(d.topo(an - 14.0), &nota, &en, t.fraco); }
        if let Some(e) = &s.erro { d.topo(12.0); q.d.texto(d.topo(ae - 12.0), e, &en, t.erro); }
        let mut li = d.baixo(40.0);
        if self.gravando.iter().any(|g| g.chave == s.chave) { let p = li.dir(180.0); q.progresso(p.centro(p.l, 8.0), -1.0); q.d.texto(li, t!("Saving…"), &e, t.fraco); return !fora; }
        if q.botao(id("salvar a cópia"), li.dir(130.0), t!("Save a copy"), Botao::Principal) { salvar = true; }
        li.dir(8.0);
        if q.botao(id("cancelar a cópia"), li.dir(100.0), t!("Cancel"), Botao::Leve) { fora = true; }
        q.d.texto(li, &em_pixels(s.medida), &e, t.fraco);
        if salvar && !fora { self.salvar_copia(s); }
        !fora
    }
    fn salvar_copia(&mut self, s: &mut Salvar) {
        let nome = s.nome.texto().trim().to_string();
        if let Some(e) = acoes::nome_ruim(&nome, &format!(".{}", s.formato.extensao())) { s.erro = Some(e.into()); return; }
        let (Some(origem), Some(chave)) = (self.origem(), self.chave()) else { return };
        s.erro = None;
        (self.prefs.formato, self.prefs.qualidade) = (s.formato, s.qualidade);
        self.prefs.gravar_simples();
        let (edicao, pasta, formato, qualidade, auto) = (self.edicao(), s.pasta.clone(), s.formato, s.qualidade, s.automatico);
        self.gravar(Gravacao { chave, edicao, por_cima: false }, move || {
            let arquivo = if auto { nome_livre(&pasta, &nome, formato.extensao()) } else { format!("{nome}.{}", formato.extensao()) };
            Pedido { origem, edicao, destino: pasta.join(arquivo), formato, qualidade, por_cima: None }
        });
    }
    /// Grava em outra linha. A janela não fecha enquanto há gravação em curso, então a resposta vem sempre, mesmo se algo quebrar no caminho.
    fn gravar(&mut self, g: Gravacao, pedido: impl FnOnce() -> Pedido + Send + 'static) {
        self.gravando.push(g.clone());
        let c = self.correio();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gravar::gravar(&pedido())));
            c.mandar(Recado::Salvou { g, r: r.unwrap_or_else(|_| Err(t!("Windows couldn't save in this format.").into())) });
        });
    }
    fn salvar_por_cima(&mut self) {
        let (Some(origem), Some(chave), Some(f), Some(formato)) = (self.origem(), self.chave(), self.foto(), self.formato_original()) else { return };
        self.dizer(t!("Saving…"));
        let (edicao, qualidade) = (self.edicao(), self.prefs.qualidade.max(90));
        self.gravar(Gravacao { chave, edicao, por_cima: true }, move || Pedido { origem, edicao, destino: f.caminho.clone(), formato, qualidade, por_cima: Some(f.chave()) });
    }

    fn janela_renomear(&mut self, q: &mut Quadro, campo: &mut Campo, ext: &str, erro: &mut Option<String>) -> bool {
        let l = 440.0f32.min(q.area.l - 32.0);
        let en = Estilo::novo(13.0).linhas();
        let ae = erro.as_ref().map_or(0.0, |e| q.d.altura(e, &en, l - 48.0) + 12.0);
        let (mut d, mut fora) = moldura(q, "janela renomear", t!("Rename"), l, 48.0 + 46.0 + 40.0 + ae + 22.0 + 40.0);
        let t = q.t;
        let e = Estilo::novo(14.0);
        let mut li = d.topo(40.0);
        let x = li.dir(q.d.largura(ext, &e) + 10.0);
        let r = q.campo(id("nome novo"), li, campo, &OpcoesCampo { dica: t!("Name of the photo"), ..Default::default() });
        q.d.texto(x, ext, &e.direita(), t.fraco);
        if r.mudou { *erro = None; }
        let mut vai = r.enter;
        if r.esc { fora = true; }
        if let Some(e) = &*erro { d.topo(12.0); q.d.texto(d.topo(ae - 12.0), e, &en, t.erro); }
        let mut li = d.baixo(40.0);
        if q.botao(id("renomear"), li.dir(110.0), t!("Rename"), Botao::Principal) { vai = true; }
        li.dir(8.0);
        if q.botao(id("cancelar nome"), li.dir(100.0), t!("Cancel"), Botao::Leve) { fora = true; }
        if vai && !fora {
            let novo = campo.texto().trim().to_string();
            if let Some(e) = acoes::nome_ruim(&novo, ext) { *erro = Some(e.into()); return true; }
            let Some(f) = self.foto() else { return false };
            let novo = format!("{novo}{ext}");
            if novo == f.nome { return false; }
            let c = self.correio();
            q.depois("renomear", move |_| {
                std::thread::spawn(move || { let r = acoes::renomear(&f.caminho, &novo); c.mandar(Recado::Renomeou { de: f, r }); });
            });
        }
        !fora
    }
    /// Leva a uma foto com mudanças por salvar: a da tela, a primeira da lista ou, se ela não está aqui, abre de onde ela é.
    fn ir_para_editada(&mut self, q: &mut Quadro) {
        if self.modo == Modo::Apresentar { self.terminar_apresentacao(q); }
        if self.editadas().any(|(k, _)| self.chave() == Some(k)) { return; }
        let onde = |d: &Dono| self.fotos.iter().position(|f| f.chave() == d.foto.chave());
        let Some(d) = self.editadas().filter_map(|(_, h)| h.dono.clone()).min_by_key(|d| onde(d).unwrap_or(usize::MAX)) else { return };
        let i = onde(&d);
        self.direcao_livre();
        self.pagina_de(&d.foto, d.pagina);
        match i { Some(i) => self.ir(i), None => self.abrir(vec![d.foto.caminho.clone()]) }
    }
}

fn janela_atalhos(q: &mut Quadro) -> bool {
    let duas = q.area.l >= 760.0;
    let l = if duas { 780.0 } else { 420.0 };
    // Duas colunas de altura parecida.
    let colunas: &[&[usize]] = if duas { &[&[0, 1, 4], &[2, 3]] } else { &[&[0, 1, 2, 3, 4]] };
    let alto = colunas.iter().map(|c| c.iter().map(|g| 40.0 + ATALHOS[*g].1.len() as f32 * 28.0 + 10.0).sum::<f32>()).fold(0.0, f32::max);
    let (d, mut fora) = moldura(q, "janela atalhos", t!("Keyboard shortcuts"), l, 48.0 + 46.0 + alto);
    if q.tecla_crua(Tecla::f(1), Mods::NADA) { fora = true; }
    let t = q.t;
    let k = id("rolagem atalhos");
    let rola = q.rolar(k, d, alto);
    q.recortar(d);
    let vao = 32.0;
    let lc = (d.l - vao * (colunas.len() - 1) as f32) / colunas.len() as f32;
    let e = Estilo::novo(14.0);
    for (i, c) in colunas.iter().enumerate() {
        let (x, mut y) = (d.x + (lc + vao) * i as f32, d.y - rola);
        for g in c.iter() {
            let (nome, itens) = ATALHOS[*g];
            q.d.texto(ret(x, y, lc, 32.0), t!(nome), &e.forte(), t.destaque);
            y += 36.0;
            for (tecla, o_que) in itens {
                q.d.texto(ret(x, y, 116.0, 28.0), t!(*tecla), &e.forte(), t.texto);
                q.d.texto(ret(x + 122.0, y, lc - 122.0, 28.0), t!(*o_que), &e, t.fraco);
                y += 28.0;
            }
            y += 14.0;
        }
    }
    q.soltar();
    q.barra_rolagem(k, ret(d.x, d.y, d.l + 18.0, d.a));
    !fora
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn renomear_separa_a_extensao() {
        for (n, b, x) in [("Foto.jpg", "Foto", ".jpg"), ("a.b.png", "a.b", ".png"), ("sem", "sem", ""), (".oculto", ".oculto", "")] {
            let Janela::Renomear { campo, ext, .. } = Janela::renomear(Foto::talvez(n.as_ref()).into()) else { panic!() };
            assert_eq!((campo.texto(), ext.as_str()), (b, x));
        }
    }
}
