//! O painel à direita: a imagem ou o ícone do que está escolhido, os detalhes e o botão de abrir.
use super::{
    acoes::*,
    app::{Arquivos, Estado, Mostra, Pronto},
    celulas::*,
    enderecos::*,
    itens::{Tipo, *},
    pecas::*,
    previa::{self, tem_previa},
};
use std::path::PathBuf;
use winshell::ui::*;

/// Espera a seleção parar: segurar a seta não abre cem arquivos.
const CALMA: f64 = 0.09;

/// A largura que a prévia quer, ou a que cabe sem deixar os arquivos com menos de 400. Sem lugar nem para a menor, ela sai.
pub fn largura(livre: f32, quer: f32) -> Option<f32> {
    let cabe = (livre - 408.0).floor();
    (cabe >= 220.0).then(|| quer.clamp(220.0, cabe.min(560.0)))
}

impl Arquivos {
    /// O item que a prévia mostra: com vários escolhidos, nenhum.
    pub fn item_da_previa(&self) -> Option<&Item> {
        let l = &self.a().v().lista;
        if l.resumo().0 > 1 && !self.rapida {
            return None;
        }
        l.atual().and_then(|p| l.em(p))
    }
    /// Pede o conteúdo quando o item muda ou quando a visão rápida precisa dele maior.
    pub fn cuidar_da_previa(&mut self, q: &mut Quadro, painel: bool) {
        if !painel && !self.rapida {
            return;
        }
        let base = self.base();
        let dados = self.item_da_previa().filter(|i| tem_previa(i) && !i.na_nuvem()).map(|i| (i.onde(&base), i.modif, i.tam));
        let chave = dados.clone();
        if chave != self.mostra.chave {
            let id = self.numero();
            self.mostra = Mostra { chave, id, pedir_em: Some(q.agora + if self.rapida { 0.03 } else { CALMA }), ..Default::default() };
        }
        let e = self.punho.escala().max(1.0);
        let quer = if self.rapida { (q.area.l.max(q.area.a) * e) as u32 } else { ((self.gosto.painel_l * e * 1.4) as u32).max(400) };
        let m = &mut self.mostra;
        if m.lado > 0 && quer > m.lado * 5 / 4 && m.pedir_em.is_none() && !matches!(m.pronto, Some(Pronto::Nada(_))) {
            m.pedir_em = Some(q.agora);
        }
        let Some(t) = m.pedir_em else { return };
        if q.agora < t {
            return q.acordar_em(t - q.agora);
        }
        m.pedir_em = None;
        m.lado = quer;
        let id = m.id;
        if let Some((caminho, modif, _)) = dados {
            self.previas.pedir(previa::Pedido { id, caminho, modif, lado: quer });
        }
    }
    pub fn previa_pronta(&mut self, id: u32, r: Result<imagem::Pixels, String>) {
        if id == self.mostra.id {
            let erro = || Pronto::Nada(t!("This image couldn't be opened.").into());
            self.mostra.pronto = Some(r.map_or_else(Pronto::Nada, |p| p.para_tela().map_or_else(|_| erro(), Pronto::Imagem)));
        }
    }

    /// `livre` é o que o painel divide com os arquivos.
    pub fn painel(&mut self, q: &mut Quadro, fora: Ret, livre: f32) {
        let r = ret(fora.x, fora.y + 4.0, fora.l - 8.0, fora.a - 12.0);
        let raio = q.t.raio(10.0);
        q.tocar(id("painel fundo"), r, Papel::Area, t!("Preview"));
        q.d.caixa(r, raio, q.t.campo);
        let miolo = r.recuar_xy(14.0, 0.0);
        let chave = id("painel rola");
        let rola = q.rolar(chave, r, self.painel_alt);
        q.recortar(r);
        let mut d = ret(miolo.x, miolo.y + 14.0 - rola, miolo.l, 100_000.0);
        let ini = d.y;
        let l = &self.a().v().lista;
        let (n, bytes) = l.resumo();
        match self.item_da_previa().cloned() {
            _ if n > 1 && !self.rapida => self.painel_varios(q, &mut d, n, bytes),
            Some(i) => self.painel_um(q, &mut d, &i),
            None => self.painel_nenhum(q, &mut d),
        }
        self.painel_alt = d.y - ini + 28.0;
        q.soltar();
        q.barra_rolagem(chave, r);
        // A beirada esquerda muda a largura. Do lado de dentro: do outro fica a barra de rolagem da lista.
        let b = ret(r.x, r.y, 8.0, r.a);
        let s = q.tocar(id("painel largura"), b, Papel::Area, t!("Preview width"));
        let g = q.liga(id("painel largura g"), s.sobre || s.segura, FIRME);
        q.d.caixa(ret(r.x + 2.0, r.y + 12.0, 2.0, r.a - 24.0), 1.0, q.t.destaque.alfa(g));
        if s.sobre || s.segura {
            q.cursor(Cursor::Lados);
        }
        if s.apertou {
            self.coluna = Some((99, fora.l - 8.0));
        }
        if let (Some((dx, _)), Some((99, de))) = (s.arrasta, self.coluna) {
            let nova = largura(livre, de - dx).unwrap_or(de);
            if s.soltou {
                self.gosto.painel_l = de;
                self.mudar_gosto(|g| g.painel_l = nova.round());
            } else {
                self.gosto.painel_l = nova;
            }
        }
    }
    fn painel_nenhum(&mut self, q: &mut Quadro, d: &mut Ret) {
        let a = self.a();
        let l = &a.v().lista;
        let (local, n) = (a.local.clone(), l.len() as u64);
        let k = local.pasta().and_then(conhecida);
        let f = d.topo(120.0).centro(110.0, 86.0);
        match local {
            Local::Lixeira | Local::Rede | Local::Inicio => {
                let (i, cor) = super::barra::icone_do_local(&local);
                q.d.icone(i, f, 76.0, cor);
            }
            _ => pasta_grande(q.d, f, k.map_or(AMARELO, |k| k.cor), k.map_or(Cor::hex(0xd6ac00), |k| k.escura), 0.0),
        }
        d.topo(12.0);
        titulo(q, d, &if a.buscando() { t!("Results").into() } else { local.nome() });
        let t = d.topo(20.0);
        q.d.texto(t, t!("Nothing selected"), &E14, q.t.fraco);
        d.topo(12.0);
        if a.v().estado == Estado::Pronta && local != Local::Inicio {
            detalhe(q, d, t!("Items"), &milhar(n));
            let (pastas, bytes) = (l.conta().pastas as u64, l.conta().bytes_todos);
            if pastas > 0 && pastas < n {
                detalhe(q, d, t!("Folders"), &milhar(pastas));
            }
            if bytes > 0 && !matches!(local, Local::Computador | Local::Rede) {
                detalhe(q, d, t!("Files add up to"), &tamanho(bytes));
            }
        }
    }
    fn painel_varios(&mut self, q: &mut Quadro, d: &mut Ret, n: usize, bytes: u64) {
        let l = &self.a().v().lista;
        let tipos: Vec<Tipo> = l.itens.iter().filter(|i| i.sel).take(3).map(|i| i.tipo).collect();
        let (pastas, falta) = (l.conta().pastas_escolhidas, l.conta().sem_medida > 0);
        let f = d.topo(130.0);
        for (k, t) in tipos.iter().enumerate().rev() {
            let k = k as f32;
            let c = f.centro(78.0, 78.0).mover(-16.0 + k * 17.0, 8.0 - k * 11.0);
            t.desenhar(q.d, c, None, 0.0);
        }
        d.topo(12.0);
        titulo(q, d, &tf!("{} selected"; milhar(n as u64)));
        d.topo(8.0);
        if bytes > 0 {
            detalhe(q, d, if falta { t!("Measured so far") } else { t!("Size") }, &tamanho(bytes));
        }
        if pastas > 0 {
            detalhe(q, d, t!("Folders"), &milhar(pastas as u64));
        }
        if n > pastas && pastas > 0 {
            detalhe(q, d, t!("Files"), &milhar((n - pastas) as u64));
        }
    }
    fn painel_um(&mut self, q: &mut Quadro, d: &mut Ret, i: &Item) {
        let l = d.l;
        let pronto = self.mostra.pronto.take();
        let caminho = i.onde(&self.base());
        let mini = self.mini(i, caminho.clone(), 112.0);
        match (&pronto, &mini) {
            // Enquanto a foto grande não chega, a miniatura já ocupa o lugar dela: o painel não pula.
            (Some(Pronto::Imagem(m)), _) => {
                let r = d.topo((l * m.a / m.l.max(1.0)).clamp(90.0, 300.0));
                if let Some(p) = &mini {
                    q.d.imagem(p, r, Ajuste::Caber, q.t.raio(8.0), 1.0);
                }
                q.d.imagem(m, r, Ajuste::Caber, q.t.raio(8.0), self.surge(q));
            }
            (None, Some(p)) if tem_previa(i) => {
                let r = d.topo((l * p.a / p.l.max(1.0)).clamp(90.0, 300.0));
                q.d.imagem(p, r, Ajuste::Caber, q.t.raio(8.0), 1.0);
            }
            _ => {
                let r = d.topo(148.0).centro(112.0, 112.0);
                match &mini {
                    _ if i.pasta => {
                        let k = conhecida(&caminho);
                        pasta_grande(q.d, r.centro(112.0, 87.0), k.map_or(AMARELO, |k| k.cor), k.map_or(Cor::hex(0xd6ac00), |k| k.escura), 0.0);
                    }
                    Some(m) if i.tipo == Tipo::App || i.atalho() => {
                        q.d.imagem(m, r.centro(96.0, 96.0), Ajuste::Caber, 0.0, 1.0);
                    }
                    _ => i.tipo.desenhar(q.d, r, None, 0.0),
                }
                if let Some(Pronto::Nada(t)) = &pronto {
                    let e = E13.centro().linhas();
                    let a = q.d.altura(t, &e, l);
                    let r = d.topo(a);
                    q.d.texto(r, t, &e, q.t.fraco);
                }
            }
        }
        self.mostra.pronto = pronto;
        d.topo(12.0);
        titulo(q, d, i.visivel(self.gosto.extensoes));
        let t = d.topo(20.0);
        q.d.texto(t, &i.descricao(), &E14, q.t.fraco);
        d.topo(12.0);
        self.fichas(q, d, i);
        let lixo = self.a().local == Local::Lixeira && !self.a().buscando();
        d.topo(8.0);
        let b = d.topo(38.0);
        if q.botao(id("abrir"), b, if lixo { t!("Restore") } else { t!("Open") }, Botao::Principal) {
            self.fazer(q, if lixo { Acao::Restaurar } else { Acao::Abrir });
        }
    }
    /// Entrada suave da imagem quando fica pronta.
    fn surge(&self, q: &mut Quadro) -> f32 {
        q.entrada(id(("surge", self.mostra.id)), 0.0).clamp(0.0, 1.0)
    }
    fn fichas(&self, q: &mut Quadro, d: &mut Ret, i: &Item) {
        let (x, r) = (i.ex(), &self.relogio);
        let lixo = self.a().local == Local::Lixeira;
        if let Some((total, livre)) = x.espaco {
            detalhe(q, d, t!("Capacity"), &tamanho(total));
            detalhe(q, d, t!("Free"), &tamanho(livre));
            return;
        }
        if i.pasta {
            let t = super::celulas::peso_da_pasta(i);
            if !t.is_empty() && x.itens != Some(0) {
                detalhe(q, d, t!("Takes on disk"), &t);
            }
            if let Some(n) = x.itens {
                detalhe(q, d, t!("Items"), &if n == 0 { t!("Empty").into() } else { milhar(n as u64) });
            }
        } else {
            detalhe(q, d, t!("Size"), &tamanho(i.tam));
        }
        if let Some((l, a)) = x.dim {
            detalhe(q, d, t!("Dimensions"), &format!("{l} × {a}"));
        }
        if let Some(t) = x.dur {
            detalhe(q, d, t!("Length"), &duracao(t));
        }
        for (n, v) in [(t!("Title"), &x.titulo), (t!("Artist"), &x.artista), (t!("Album"), &x.album)] {
            if !v.is_empty() {
                detalhe(q, d, n, v);
            }
        }
        if lixo && x.quando > 0 {
            detalhe(q, d, t!("Deleted"), &r.escrever(x.quando));
        }
        if x.quando > 0 && i.tipo == Tipo::Imagem && !lixo {
            detalhe(q, d, t!("Taken"), &r.escrever(x.quando));
        }
        if i.modif > 0 {
            detalhe(q, d, t!("Modified"), &r.escrever(i.modif));
        }
        if i.criado > 0 && (i.criado - i.modif).abs() > 60 * SEGUNDO {
            detalhe(q, d, t!("Created"), &r.escrever(i.criado));
        }
        if !x.origem.is_empty() {
            detalhe(q, d, t!("Source"), &x.origem);
        }
        if !x.de.is_empty() {
            detalhe(q, d, if lixo { t!("Was in") } else { t!("Folder") }, &Local::Pasta(PathBuf::from(&x.de)).nome());
        }
        if i.na_nuvem() {
            detalhe(q, d, t!("On this PC"), t!("Cloud only"));
        }
    }
}
fn titulo(q: &Quadro, d: &mut Ret, t: &str) {
    let e = Estilo::novo(16.0).forte().linhas();
    let mut nome = t.to_string();
    // Nomes gigantes param em quatro linhas, com o fim à vista.
    if q.d.altura(t, &e, d.l) > 88.0 {
        nome = encurtar(q.d, t, &Estilo { quebra: false, ..e }, d.l * 3.4);
    }
    let a = q.d.altura(&nome, &e, d.l).min(110.0);
    let r = d.topo(a + 2.0);
    q.d.texto(r, &nome, &e, q.t.texto);
}
fn detalhe(q: &Quadro, d: &mut Ret, nome: &str, valor: &str) {
    let l = q.d.largura(nome, &E13) + 14.0;
    let r = d.topo(24.0);
    q.d.texto(r, nome, &E13, q.t.fraco);
    let v = ret(r.x + l, r.y, r.l - l, r.a);
    q.d.texto(v, &encurtar(q.d, valor, &E13, v.l), &E13.direita(), q.t.texto);
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn a_previa_cabe_ou_sai() {
        for livre in 0..2000 {
            let livre = livre as f32 * 0.9;
            for quer in [0.0, 220.0, 276.0, 400.5, 560.0, 9000.0] {
                match largura(livre, quer) {
                    Some(l) => assert!((220.0..=560.0).contains(&l) && livre - l - 8.0 >= 400.0 && (l == quer || quer < 220.0 || l < quer), "{livre} {quer}"),
                    None => assert!(livre < 629.0),
                }
            }
        }
        assert_eq!((largura(900.0, 300.0), largura(900.0, 560.0), largura(627.0, 300.0)), (Some(300.0), Some(492.0), None));
    }
}
