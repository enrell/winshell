//! Tela inicial: últimas vistas, favoritas e as portas de entrada. Sem `unsafe`.
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Arc};
use winshell::ui::{quadro::{Mods, Papel, Tecla}, *};

use crate::{acoes::de_outro_pc, comandos::Acao, lista::Foto, prefs::{mesmo, Listas}, visor::{Recado, Visor}};

/// O que ainda existe das últimas vistas e das favoritas. Conferido em outra linha de execução.
#[derive(Default)]
pub struct Inicial { pub recentes: Vec<Arc<Foto>>, pub favoritas: Vec<Arc<Foto>>, /// Tudo conferido, até o que fica em outro computador.
    pub leu: bool, pub pediu: bool, /// Qual pedido vale, e como estavam as listas quando ele foi feito.
    pedido: (u64, u64), aba: usize }

/// O que existe de cada lista, na ordem dela. Um computador desligado leva até meio minuto para não responder: os discos daqui vêm antes, sem esperar
/// por ele. `diz` recebe as últimas vistas, as favoritas e se acabou.
fn conferir(l: &Listas, longe: impl Fn(&Path) -> bool, ver: impl Fn(&Path) -> Option<Foto>, mut diz: impl FnMut(Vec<Arc<Foto>>, Vec<Arc<Foto>>, bool)) {
    let (de_la, daqui): (Vec<&PathBuf>, Vec<&PathBuf>) = l.recentes.iter().chain(&l.favoritas).partition(|p| longe(p));
    let mut ha: HashMap<&PathBuf, Option<Arc<Foto>>> = HashMap::new();
    for (parte, acabou) in [(daqui, de_la.is_empty()), (de_la, true)] {
        for p in parte { ha.entry(p).or_insert_with(|| ver(p).map(Arc::new)); }
        let as_de = |v: &[PathBuf]| v.iter().filter_map(|p| ha.get(p).cloned().flatten()).collect();
        diz(as_de(&l.recentes), as_de(&l.favoritas), acabou);
        if acabou { return; }
    }
}

const VAO: f32 = 16.0;

impl Visor {
    /// Lê as listas de novo, com o que outras janelas mudaram, e confere no disco o que ainda existe.
    pub fn reler_inicial(&mut self) {
        let i = &mut self.inicio;
        (i.pediu, i.pedido) = (true, (i.pedido.0 + 1, self.prefs.vez));
        let (n, c) = (i.pedido.0, self.correio());
        self.prefs.reler(move |l| { std::thread::spawn(move || conferir(&l, de_outro_pc, |p| Foto::de(p).ok(), |recentes, favoritas, acabou| {
            c.mandar(Recado::Inicial { pedido: n, listas: l.clone(), recentes, favoritas, acabou });
        })); });
    }
    pub fn chegou_inicial(&mut self, pedido: u64, listas: Listas, recentes: Vec<Arc<Foto>>, mut favoritas: Vec<Arc<Foto>>, acabou: bool) {
        if pedido != self.inicio.pedido.0 { return; }
        // Algo mudou aqui depois do pedido: o que está na memória é mais novo.
        if self.prefs.vez == self.inicio.pedido.1 { self.prefs.listas = listas; } else { self.inicio.pediu = false; }
        // A última marcada vem primeiro.
        favoritas.reverse();
        self.inicio.recentes = recentes;
        self.inicio.favoritas = favoritas;
        self.inicio.leu = acabou;
    }
    pub fn inicial(&mut self, q: &mut Quadro) {
        if !self.inicio.pediu { self.reler_inicial(); }
        let t = q.t;
        q.titulo(ret(0.0, 0.0, q.area.l, 58.0));
        let topo = ret(0.0, 11.0, q.area.l - 16.0, 36.0);
        q.botoes_janela(topo, t.texto);
        let margem = if q.area.l < 800.0 { 24.0 } else { 48.0 };
        q.d.icone_em(ic::IMAGEM, ret(margem - 2.0, 18.0, 22.0, 22.0), 20.0, CORAL, 2.2, 1.0);
        q.d.texto(ret(margem + 28.0, 9.0, 300.0, 40.0), t!("Images"), &Estilo::novo(14.0).forte(), t.texto);
        // Uma foto que não abriu ao gerar a miniatura também não tem lugar aqui.
        let (nr, nf) = (self.inicio.recentes.len(), self.inicio.favoritas.len());
        let (sem_vistas, sem_favoritas) = (self.prefs.listas.recentes.is_empty(), self.prefs.listas.favoritas.is_empty());
        let nada = nr + nf == 0;
        if nada && (self.inicio.leu || sem_vistas && sem_favoritas) { return self.boas_vindas(q); }
        // Enquanto confere, a página já está lá, com as portas de entrada.
        let aba = if nada { sem_vistas as usize } else if nr == 0 { 1 } else if nf == 0 { 0 } else { self.inicio.aba };
        let mut d = q.area.recuar_xy(margem, 0.0);
        d.topo(74.0);
        let mut linha = d.topo(40.0);
        let estreita = d.l < 720.0;
        if estreita { d.topo(12.0); }
        let mut botoes = if estreita { d.topo(40.0) } else { linha };
        let la = if estreita { (botoes.l - 8.0) / 2.0 } else { 140.0 };
        if q.botao(id("abrir imagens"), botoes.dir(la), t!("Open images"), Botao::Principal) { self.fazer(q, Acao::Abrir); }
        botoes.dir(8.0);
        if q.botao(id("abrir pasta"), botoes.dir(la.min(124.0f32.max(if estreita { la } else { 0.0 }))), t!("Open folder"), Botao::Comum) {
            self.fazer(q, Acao::AbrirPasta);
        }
        if nr > 0 && nf > 0 {
            if let Some(i) = q.segmentos(id("aba do início"), linha.esq(260.0), &[t!("Last viewed"), t!("Favorites")], aba) {
                self.inicio.aba = i;
                q.por_rolagem(id("início"), 0.0);
            }
        }
        else { q.d.texto(linha.esq(260.0), if aba == 0 { t!("Last viewed") } else { t!("Favorites") }, &Estilo::novo(24.0).negrito(), t.texto); }
        if nada { return; }
        d.topo(22.0);
        let fotos = if aba == 0 { self.inicio.recentes.clone() } else { self.inicio.favoritas.clone() };
        self.grade(q, d, &fotos, aba);
    }
    fn grade(&mut self, q: &mut Quadro, r: Ret, fotos: &[Arc<Foto>], aba: usize) {
        let t = q.t;
        let colunas = ((r.l + VAO) / (212.0 + VAO)).floor().max(1.0) as usize;
        let l = (r.l - VAO * (colunas - 1) as f32) / colunas as f32;
        let ai = (l * 0.66).round();
        let a = ai + 34.0;
        let linhas = fotos.len().div_ceil(colunas);
        let rodape = 56.0;
        let k = id("início");
        let alto = linhas as f32 * (a + 10.0) + rodape;
        // Sobra uma beirada para o contorno de foco não ser cortado.
        let v = r.recuar_xy(-6.0, 0.0);
        let rola = q.rolar(k, v, alto + 6.0);
        q.recortar(v);
        let de = (rola / (a + 10.0)).floor().max(0.0) as usize * colunas;
        let ate = (((rola + r.a) / (a + 10.0)).ceil() as usize * colunas).min(fotos.len());
        let mut vistas = vec![];
        let mut abre = None;
        let chave = |i: usize| id(("início", aba, i));
        let foco = (0..fotos.len()).find(|i| q.foco() == chave(*i));
        for (i, f) in fotos.iter().enumerate().take(ate).skip(de.min(ate)) {
            let c = ret(r.x + (i % colunas) as f32 * (l + VAO), r.y + 6.0 + (i / colunas) as f32 * (a + 10.0) - rola, l, a);
            let s = q.tocar(chave(i), c, Papel::Item, &f.nome);
            let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
            let e = q.mola(id((s.id, "e")), if s.segura { 0.97 } else { 1.0 }, SALTO);
            let img = ret(c.x, c.y, l, ai).escalar(e);
            let raio = t.raio(12.0);
            q.d.caixa(img, raio, t.campo);
            vistas.push(f.chave());
            if let Some(m) = self.mini(f, i as i32) {
                q.d.imagem(&m, img, Ajuste::Cobrir, raio, 1.0);
            } else if self.falhas.contains_key(&f.chave()) {
                q.d.icone_em(ic::ALERTA, img, 26.0, t.apagado, 2.0, 1.0);
            }
            q.d.contorno(img, raio, BRANCO.alfa(g), 3.0);
            q.d.texto(ret(c.x + 2.0, c.y + ai + 5.0, l - 4.0, 24.0), &f.nome, &Estilo::novo(14.0), t.fraco.misturar(t.texto, g));
            q.marca_foco(&Resposta { ret: img, ..s }, raio);
            q.dica(&s, &f.caminho.to_string_lossy());
            if s.clicou { abre = Some(i); }
        }
        // As setas andam pela grade quando uma foto dela tem o foco.
        if let Some(i) = foco {
            for (tecla, d) in [(Tecla::DIR, 1), (Tecla::ESQ, -1), (Tecla::BAIXO, colunas as isize), (Tecla::CIMA, -(colunas as isize))] {
                if q.tecla(tecla, Mods::NADA) {
                    let n = i as isize + d;
                    if n >= 0 && (n as usize) < fotos.len() {
                        q.focar(chave(n as usize));
                        q.mostrar_na_rolagem(k, (n as usize / colunas) as f32 * (a + 10.0), a + 12.0);
                    }
                }
            }
        }
        let y = r.y + 14.0 + linhas as f32 * (a + 10.0) - rola;
        if aba == 0 {
            if q.botao(id("limpar últimas"), ret(r.x - 16.0, y, 170.0, 36.0), t!("Clear last viewed"), Botao::Leve) { self.fazer(q, Acao::LimparRecentes); }
        }
        else if q.botao(id("ver favoritas"), ret(r.x - 16.0, y, 150.0, 36.0), t!("View in sequence"), Botao::Leve) { self.fazer(q, Acao::Favoritas); }
        q.soltar();
        q.barra_rolagem(k, ret(q.area.x, r.y, q.area.l - 2.0, r.a));
        self.manter_minis(&vistas);
        if let Some(i) = abre { let p = fotos[i].caminho.clone(); if aba == 1 { self.abrir_favoritas(); self.quer = Some(p); } else { self.abrir(vec![p]); } }
    }
    fn boas_vindas(&mut self, q: &mut Quadro) {
        let t = q.t;
        let c = q.area.centro((q.area.l - 48.0).min(520.0), 300.0);
        // Três fotos empilhadas em cores chapadas, como as da prévia.
        let e = q.mola_de(id("pilha"), 0.0, 1.0, SALTO);
        let (mx, y) = (c.meio().0, c.y + 62.0);
        for (g, x, cor) in [(-0.035, -46.0, AZUL), (0.03, 46.0, AMARELO), (0.0, 0.0, CORAL)] {
            let r = ret(mx - 60.0, y - 45.0, 120.0, 90.0);
            q.d.transformar(r.meio(), 1.0, g * e, (x * e, 0.0));
            q.d.caixa(r.recuar(-4.0), t.raio(16.0), t.fundo);
            q.d.caixa(r, t.raio(12.0), cor);
            if g == 0.0 {
                q.d.circulo((r.x + 88.0, r.y + 28.0), 11.0, AMARELO);
                q.d.poligono(&[(r.x + 14.0, r.base() - 12.0), (r.x + 46.0, r.y + 34.0), (r.x + 78.0, r.base() - 12.0)], MARINHO);
                q.d.poligono(&[(r.x + 52.0, r.base() - 12.0), (r.x + 80.0, r.y + 48.0), (r.x + 106.0, r.base() - 12.0)], AZUL);
            }
            q.d.fim_transformar();
        }
        q.d.texto(ret(c.x, c.y + 136.0, c.l, 36.0), t!("Open an image to start"), &Estilo::novo(26.0).negrito().centro(), t.texto);
        q.d.texto(ret(c.x, c.y + 178.0, c.l, 24.0), t!("Or drag a file here, or paste with Ctrl+V."), &Estilo::novo(14.0).centro(), t.fraco);
        if q.botao(id("abrir imagens"), ret(mx - 148.0, c.y + 226.0, 144.0, 42.0), t!("Open images"), Botao::Principal) { self.fazer(q, Acao::Abrir); }
        if q.botao(id("abrir pasta"), ret(mx + 4.0, c.y + 226.0, 144.0, 42.0), t!("Open folder"), Botao::Comum) { self.fazer(q, Acao::AbrirPasta); }
    }
    /// Tira da tela inicial uma foto que sumiu ou mudou de lugar.
    pub fn esquecer_do_inicio(&mut self) {
        self.inicio.pediu = false;
        let p = &self.prefs.listas;
        self.inicio.recentes.retain(|f| p.recentes.iter().any(|r| mesmo(r, &f.caminho)));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    /// Com o outro computador desligado, as fotos daqui não esperam por ele.
    #[test]
    fn os_discos_daqui_vem_antes_dos_de_rede() {
        let p = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        let l = Listas { recentes: p(&["a", "rede1", "b", "sumiu"]), favoritas: p(&["b", "rede2"]) };
        let (tx, rx) = std::sync::mpsc::channel();
        let (solta, preso) = std::sync::mpsc::channel::<()>();
        let t = std::thread::spawn(move || {
            let ver = |p: &Path| { if p.starts_with("rede1") { preso.recv().unwrap(); } (!p.starts_with("sumiu")).then(|| Foto::talvez(p)) };
            conferir(&l, |p| p.to_string_lossy().starts_with("rede"), ver, |r, f, acabou| {
                let n = |v: Vec<Arc<Foto>>| v.iter().map(|f| f.nome.clone()).collect::<Vec<_>>().join(" ");
                tx.send((n(r), n(f), acabou)).unwrap();
            });
        });
        assert_eq!(rx.recv().unwrap(), ("a b".into(), "b".into(), false));
        solta.send(()).unwrap();
        assert_eq!(rx.recv().unwrap(), ("a rede1 b".into(), "b rede2".into(), true));
        t.join().unwrap();
        // Sem nada de longe, uma resposta só.
        let mut vezes = 0;
        conferir(&Listas { recentes: p(&["a"]), favoritas: vec![] }, |_| false, |p| Some(Foto::talvez(p)), |r, f, acabou| { vezes += 1; assert!(r.len() == 1 && f.is_empty() && acabou); });
        assert_eq!(vezes, 1);
    }
}
