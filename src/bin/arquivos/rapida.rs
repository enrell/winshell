//! Visão rápida: Espaço abre a imagem grande por cima de tudo, as setas passam para a próxima foto, Espaço ou Esc fecha.
use super::{
    acoes::*,
    app::{Arquivos, Pronto},
    enderecos::*,
    itens::*,
    pecas::*,
    previa::tem_previa,
};
use winshell::ui::*;

impl Arquivos {
    pub fn visao_rapida(&mut self, q: &mut Quadro) {
        if !self.rapida {
            return;
        }
        let l = &self.a().v().lista;
        // As setas pulam o que não é imagem.
        let fotos: Vec<usize> = (0..l.len()).filter(|p| l.em(*p).is_some_and(tem_previa)).collect();
        let achou = l.atual().and_then(|p| Some((fotos.binary_search(&p).ok()?, l.em(p)?.clone())));
        let (Some((pos, i)), n) = (achou, fotos.len()) else {
            self.rapida = false;
            self.rapida_de = 0;
            return;
        };
        let chave = id("rapida");
        let fora = q.modal(chave);
        let v = q.mola_de(id((chave, "v")), 0.0, 1.0, SALTO);
        q.d.ret(q.area, Cor::hex(0x000000).alfa(0.62 * v.clamp(0.0, 1.0)));
        let alvo = self.tamanho_da_rapida(q, &i);
        // Nasce de cima do próprio arquivo.
        let de = self.rets.iter().find(|r| r.0 == i.id).map_or(alvo.escalar(0.8), |r| r.1);
        let r = if v < 0.995 && self.rapida_de != 1 { de.misturar(&alvo, v) } else { alvo };
        let r = if (v - 1.0).abs() < 0.005 {
            self.rapida_de = 1;
            // Entre um arquivo e outro, a moldura se ajeita sem pular.
            let c = |q: &mut Quadro, n: &str, a: f32| q.mola(id((chave, n)), a, FIRME);
            let (l, a) = (c(q, "l", alvo.l), c(q, "a", alvo.a));
            q.area.centro(l, a)
        } else {
            r
        };
        let raio = q.t.raio(14.0);
        q.tocar(id((chave, "caixa")), r, Papel::Area, t!("Quick look"));
        q.d.caixa(r, raio, q.t.solido);
        q.d.contorno(r, raio, q.t.borda, 1.0);
        q.recortar(r);
        let mut d = r;
        let mut topo = d.topo(52.0).recuar_xy(8.0, 8.0);
        let mut acao = None;
        let x = topo.dir(36.0);
        let fechar = q.botao_icone(id((chave, "fechar")), x, ic::FECHAR, t!("Close (Space)"), false).clicou;
        topo.dir(4.0);
        let lixo = self.a().local == Local::Lixeira && !self.a().buscando();
        if !lixo && topo.l > 260.0 {
            let b = topo.dir(76.0);
            if q.botao(id((chave, "abrir")), b, t!("Open"), Botao::Principal) {
                acao = Some(Acao::Abrir);
            }
            topo.dir(10.0);
        }
        let mut anda = 0i32;
        if n > 1 && topo.l > 200.0 {
            let b = topo.dir(36.0);
            anda += q.botao_icone(id((chave, "proximo")), b, ic::AVANCAR, t!("Next (→)"), false).clicou as i32;
            let b = topo.dir(36.0);
            anda -= q.botao_icone(id((chave, "anterior")), b, ic::VOLTAR, t!("Previous (←)"), false).clicou as i32;
            topo.dir(8.0);
        }
        topo.esq(10.0);
        let ie = topo.esq(22.0).centro(22.0, 22.0);
        i.tipo.desenhar(q.d, ie, None, 0.0);
        topo.esq(10.0);
        let info = tf!("{} · {} of {}"; tamanho(i.tam), milhar(pos as u64 + 1), milhar(n as u64));
        let li = q.d.largura(&info, &E13) + 2.0;
        let nome = i.visivel(self.gosto.extensoes);
        let e = E14.forte();
        let ln = q.d.largura(nome, &e).min((topo.l - if topo.l > li + 120.0 { li + 12.0 } else { 0.0 }).max(20.0));
        let nr = topo.esq(ln + 1.0);
        q.d.texto(nr, &encurtar(q.d, nome, &e, ln + 0.5), &e, q.t.texto);
        topo.esq(12.0);
        if topo.l >= li {
            q.d.texto(topo, &info, &E13, q.t.fraco);
        }
        self.conteudo_grande(q, d.recuar_xy(12.0, 0.0), &i);
        q.soltar();
        // Teclas ---------------------------------------------------------------------------------------------------
        for (t, k) in [(Tecla::DIR, 1), (Tecla::BAIXO, 1), (Tecla::ESQ, -1), (Tecla::CIMA, -1)] {
            if q.tecla_crua(t, Mods::NADA) {
                anda += k;
            }
        }
        if q.tecla_crua(Tecla::ENTER, Mods::NADA) {
            acao = Some(Acao::Abrir);
        }
        if q.tecla_crua(Tecla::DELETE, Mods::NADA) {
            acao = Some(Acao::Excluir);
        }
        if anda != 0 {
            let p = (pos as i64 + anda as i64).clamp(0, n as i64 - 1) as usize;
            let v = self.am().vm();
            v.lista.so(fotos[p]);
            v.mostrar = true;
        }
        let sair = fechar || fora || q.tecla_crua(Tecla::ESPACO, Mods::NADA) || q.tecla_crua(Tecla::ESC, Mods::NADA);
        if sair || acao.is_some() {
            self.rapida = false;
            self.rapida_de = 0;
            self.focar_conteudo(q);
        }
        if let Some(a) = acao {
            self.fazer(q, a);
        }
    }
    /// A moldura tem a proporção da foto, sem passar da janela nem esticar demais uma imagem pequena.
    fn tamanho_da_rapida(&self, q: &Quadro, i: &Item) -> Ret {
        let max = q.area.recuar_xy(32.0f32.min(q.area.l * 0.04), 28.0f32.min(q.area.a * 0.04));
        let lida = match &self.mostra.pronto {
            Some(Pronto::Imagem(m)) => Some((m.l, m.a)),
            _ => None,
        };
        let (l, a) = match i.ex().dim.filter(|d| d.0 > 0 && d.1 > 0).map(|d| (d.0 as f32, d.1 as f32)).or(lida) {
            Some((lm, am)) => {
                let e = ((max.l - 24.0) / lm.max(1.0)).min((max.a - 64.0) / am.max(1.0)).min(1.6);
                (lm * e + 24.0, am * e + 64.0)
            }
            None => (560.0, 420.0),
        };
        q.area.centro(l.clamp(460.0f32.min(max.l), max.l), a.clamp(240.0f32.min(max.a), max.a))
    }
    fn conteudo_grande(&mut self, q: &mut Quadro, mut d: Ret, i: &Item) {
        d.baixo(12.0);
        let raio = q.t.raio(8.0);
        let caminho = i.onde(&self.base());
        let mini = self.mini(i, caminho, 256.0);
        if let Some(Pronto::Imagem(m)) = &self.mostra.pronto {
            q.d.imagem(m, d, Ajuste::Caber, raio, 1.0);
            return;
        }
        let motivo = match &self.mostra.pronto {
            _ if i.na_nuvem() => Some(t!("It's only in the cloud. Open it to download.").to_string()),
            Some(Pronto::Nada(t)) => Some(t.clone()),
            _ => None,
        };
        match (motivo, mini) {
            (None, Some(m)) => {
                q.d.imagem(&m, d, Ajuste::Caber, raio, 1.0);
            }
            (None, None) => {
                let e = q.entrada(id(("rapida espera", self.mostra.id)), 0.2);
                espera(q, d, 34.0, q.t.destaque.alfa(e.clamp(0.0, 1.0)));
            }
            (Some(t), _) => {
                let r = ret(d.x, d.y, d.l, d.a - 40.0).centro(140.0, 140.0);
                i.tipo.desenhar(q.d, r, None, 0.0);
                q.d.texto(d.baixo(56.0), &t, &E14.centro().linhas(), q.t.fraco);
            }
        }
    }
}
