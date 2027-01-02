//! A área dos arquivos: rolagem, títulos dos grupos, seleção com o mouse, arrastar e os estados da pasta.
use super::{
    acoes::*,
    app::{Estado, *},
    arranjo::*,
    arraste::*,
    celulas::*,
    enderecos::*,
    fundo::*,
    gestos::*,
    itens::{Tipo, *},
    lista::*,
    menus::*,
    pecas::*,
};
use std::path::PathBuf;
use winshell::ui::*;

/// Espaço livre no fim, para a barra de ações não cobrir o último item.
const SOBRA: f32 = 72.0;
pub const CABECA: f32 = 34.0;

/// Uma coluna de detalhes, com a posição contada a partir da linha.
#[derive(Clone, Debug, PartialEq)]
pub struct Coluna {
    pub qual: Ordem,
    pub nome: &'static str,
    pub x: f32,
    pub l: f32,
    /// Onde a largura fica guardada.
    pub n: usize,
}
/// O nome nunca fica com menos que isto.
const MENOR_NOME: f32 = 200.0;
/// Quais colunas cabem. Quem importa menos sai primeiro.
pub fn colunas(forma: Forma, buscando: bool, largura: f32, l: &[f32; 4]) -> Vec<Coluna> {
    let larga = largura > 820.0;
    let mut v: Vec<(Ordem, &'static str, usize, u8)> = match forma {
        _ if buscando => vec![(Ordem::Origem, t!("Folder"), 1, 1), (Ordem::Data, t!("Modified"), 0, 2), (Ordem::Tamanho, t!("Size"), 2, 3)],
        Forma::Lixeira => vec![(Ordem::Origem, t!("Original folder"), 1, 1), (Ordem::Data, t!("Deleted on"), 0, 2), (Ordem::Tamanho, t!("Size"), 2, 3)],
        Forma::Datas if larga => vec![(Ordem::Origem, t!("Source"), 1, 1), (Ordem::Data, t!("Arrived on"), 0, 3), (Ordem::Tamanho, t!("Size"), 2, 2)],
        Forma::Datas => vec![(Ordem::Origem, t!("Source"), 1, 2), (Ordem::Tamanho, t!("Size"), 2, 1)],
        _ if larga => vec![(Ordem::Data, t!("Modified"), 0, 2), (Ordem::Tipo, t!("Type"), 3, 3), (Ordem::Tamanho, t!("Size"), 2, 1)],
        _ => vec![(Ordem::Data, t!("Modified"), 0, 2), (Ordem::Tamanho, t!("Size"), 2, 1)],
    };
    let soma = |v: &[(Ordem, &str, usize, u8)]| v.iter().map(|c| l[c.2] + 12.0).sum::<f32>();
    while !v.is_empty() && largura - 24.0 - soma(&v) < MENOR_NOME {
        let pior = v.iter().map(|c| c.3).max();
        v.retain(|c| Some(c.3) != pior);
    }
    let mut x = largura - 12.0 - soma(&v) + 12.0;
    v.into_iter()
        .map(|(qual, nome, n, _)| {
            let c = Coluna { qual, nome, x, l: l[n], n };
            x += l[n] + 12.0;
            c
        })
        .collect()
}
/// Até onde uma coluna pode crescer sem que ela mesma, ou outra, tenha de sair. Sem fração, porque a largura é guardada inteira.
fn largura_maxima(nome_l: f32, atual: f32) -> f32 {
    (nome_l + atual - MENOR_NOME).floor().clamp(56.0, 600.0)
}
/// O que o mouse fez em um item. Resolvido depois do desenho, com a lista de volta no lugar.
pub enum Toque {
    Aperta { pos: usize, vazio: bool, duplo: bool },
    /// O botão subiu no mesmo item em que desceu.
    Solta(usize),
    Direito(usize),
    Meio(usize),
    Arrasta(usize),
    Grupo(usize),
    Tocar(PathBuf),
    TocarGrupo(usize, bool),
    Faz(Acao),
    /// Enter no nome, e a saída do campo sem Enter.
    NomePronto,
    NomeLargado,
}

impl Arquivos {
    pub fn miolo(&mut self, q: &mut Quadro, r: Ret) {
        let (forma, (ordem, desc), buscando) = (self.a().forma(), self.a().ordem(), self.a().buscando());
        let medidas = Medidas { tam: self.a().jeito.tam };
        let mut area = r;
        area.esq(8.0);
        let largura = (area.l - 16.0).max(80.0);
        let linhas = matches!(forma, Forma::Detalhes | Forma::Datas | Forma::Lixeira);
        let cols = colunas(forma, buscando, largura, &self.gosto.colunas);
        self.preparar(q, largura, medidas);
        self.cuidar_do_nome();
        if forma == Forma::Lixeira && !self.a().v().lista.vazia() {
            let f = area.topo(44.0);
            self.faixa_da_lixeira(q, ret(f.x, f.y, largura, f.a));
        }
        if linhas && !self.a().v().lista.vazia() {
            let f = area.topo(CABECA);
            self.cabeca(q, ret(f.x, f.y, largura, f.a), &cols, ordem, desc);
        }
        self.altura_miolo = area.a - SOBRA;
        // A lista sai do lugar enquanto é desenhada: assim desenhar pode mexer no resto do programa.
        let mut v = std::mem::take(self.am().vm());
        self.am().vm().carga = v.carga;
        let chave = id(("miolo", v.carga));
        if q.mods().ctrl && v.estado == Estado::Pronta {
            if let Some(n) = q.roda(area) {
                self.mudar_tamanho = Some((medidas.tam + n * 6.0).clamp(0.0, 100.0));
            }
        }
        let topo = if linhas { 0.0 } else { 6.0 };
        let total = topo + v.arranjo.altura + SOBRA;
        if v.rola.is_some_and(|y| v.estado != Estado::Carregando || total - area.a >= y) {
            if let Some(y) = v.rola.take() {
                q.por_rolagem(chave, y);
            }
        }
        if v.mostrar {
            if let Some(p) = v.lista.pos_cursor() {
                let c = v.arranjo.ret(p);
                // O título do grupo aparece junto com o primeiro item dele.
                let t = v.arranjo.blocos.iter().find(|b| b.ini == p).map_or(0.0, |b| b.topo.min(60.0));
                q.mostrar_na_rolagem(chave, c.y + topo - t - 4.0, c.a + t + 8.0 + if v.lista.resumo().0 > 1 { SOBRA } else { 0.0 });
            }
            v.mostrar = false;
        }
        let y = q.rolar(chave, area, total);
        v.y = y;
        let origem = (area.x, area.y - y + topo);

        let mut toques = vec![];
        let fundo = q.tocar(id("fundo"), area, Papel::Area, "");
        self.limite = Some(area);
        let pasta = self.a().local.pasta().map(|p| Lugar::Pasta(p.into())).filter(|_| !buscando);
        let solta_aqui = self.alvo_de_soltar(q, area, pasta);
        self.visiveis.clear();
        self.rets.clear();
        self.a_vista.clear();
        if v.lista.vazia() {
            self.vazia(q, area, &v);
        } else {
            // Um pouco de folga para o contorno de quem está na beirada.
            let folga = if linhas { 0.0 } else { 5.0 };
            q.recortar(ret(area.x - 8.0, area.y - folga, area.l + 8.0, area.a + folga));
            // Ao entrar em uma pasta, o conteúdo sobe e aparece. Rolar ou atualizar não repete isso.
            let t = self.am();
            if t.nasceu < 0.0 {
                t.nasceu = q.agora;
            }
            let idade = if q.t.ap.movimento { (q.agora - t.nasceu) as f32 } else { 9.0 };
            let entrando = idade < 0.75;
            if entrando {
                q.d.camada(area, 0.0, suave(idade / 0.18));
                q.animar();
            }
            let base = self.base();
            let lixo = forma == Forma::Lixeira;
            let mut c = Cena { forma, medidas, base, colunas: cols, buscando, lixo, v: &v, toques: &mut toques };
            let mut k = 0;
            for (g, faixa) in v.arranjo.visiveis(y - topo, y - topo + area.a) {
                let b = &v.arranjo.blocos[g];
                if b.topo > 0.0 && b.y + b.topo > y - topo {
                    self.titulo_grupo(q, &mut c, g, ret(origem.0, origem.1 + b.y, largura, b.topo));
                }
                for pos in faixa {
                    let Some(i) = v.lista.em(pos) else { continue };
                    let mut r = v.arranjo.ret(pos).mover(origem.0, origem.1);
                    if entrando {
                        let atraso = (k as f32 * 0.028).min(0.32);
                        r.y += 14.0 * (1.0 - suave((idade - atraso) / 0.38));
                    }
                    k += 1;
                    let zona = self.id_item(i.id);
                    self.visiveis.push((zona, i.id));
                    self.rets.push((i.id, r));
                    self.a_vista.push(pos);
                    self.celula(q, &mut c, pos, i, r, v.lista.grupos[g].celula);
                }
            }
            if entrando {
                q.d.fim_camada();
            }
            if let Some(l) = &self.laco {
                if let Some(p) = q.rato() {
                    let f = entre((l.de.0 + origem.0, l.de.1 + origem.1), p);
                    q.d.caixa(f, q.t.raio(4.0), q.t.destaque.alfa(0.16));
                    q.d.contorno(f, q.t.raio(4.0), q.t.destaque, 1.5);
                }
            }
            q.soltar();
        }
        self.limite = None;
        if solta_aqui && !self.rets.iter().any(|r| q.rato().is_some_and(|p| r.1.contem(p))) {
            q.d.contorno(area.recuar_xy(-2.0, 0.0), q.t.raio(10.0), q.t.destaque, 2.0);
        }
        self.borda_que_rola(q, chave, area, y, total);
        *self.am().vm() = v;
        q.barra_rolagem(chave, area);
        self.no_fundo(q, &fundo, origem);
        for t in toques {
            self.resolver_toque(q, t, origem);
        }
        self.cercar(q, origem);
        // Rolou para longe: é como sair do campo.
        if self.renomeando.as_ref().is_some_and(|r| r.focou && !self.visiveis.iter().any(|v| v.1 == r.quem.id)) {
            self.largar_nome();
        }
        if fundo.direito {
            self.largar_nome();
            self.am().vm().lista.nenhum();
            self.abrir_menu(Qual::Fundo, q.rato().unwrap_or_default());
        }
        if let Some(t) = self.mudar_tamanho.take() {
            self.mudar_jeito(|j| j.tam = t);
        }
    }

    /// Ordem, grupos e posições, refeitos só quando algo mudou.
    fn preparar(&mut self, q: &mut Quadro, largura: f32, m: Medidas) {
        let (ocultos, relogio) = (self.gosto.ocultos, self.relogio);
        let a = self.am();
        let (o, desc) = a.ordem();
        let modo = Modo { forma: a.forma(), ordem: o, desc, agrupar: a.jeito.agrupar, ocultos, misto: a.misto(), filtro: a.filtro().to_string() };
        let buscando = a.buscando();
        let v = a.vm();
        if v.escolher.as_ref().is_some_and(|e| v.tocada > e.desde) {
            v.escolher = None;
        }
        if let Some(t) = v.refazer_em {
            if q.agora >= t {
                v.refazer_em = None;
                v.sujo = true;
            } else {
                q.acordar_em(t - q.agora);
            }
        }
        // Resultados de busca chegam aos poucos: reordenar cem mil a cada lote travaria.
        let (mut mudou, mut surgiu) = (false, None);
        if v.sujo {
            v.lista.arrumar(&Modo { ocultos: ocultos || buscando, ..modo.clone() }, &relogio);
            v.sujo = false;
            v.arrumacoes += 1;
            mudou = true;
            if let Some(mut e) = v.escolher.take() {
                if let Some(pos) = v.lista.escolher_nomes(&mut e.nomes, e.achou) {
                    v.mostrar |= e.mostrar && !e.achou;
                    e.achou = true;
                    surgiu = e.criando.take().map(|c| (pos, c));
                }
                // Os que faltam podem vir no próximo aviso do disco.
                v.escolher = Some(e).filter(|e| !e.achou || !e.nomes.is_empty());
            }
        }
        if mudou || v.largura != largura || v.medida != m.tam {
            v.largura = largura;
            v.medida = m.tam;
            let l = &v.lista;
            v.arranjo = Arranjo::novo(&l.grupos, largura, &m, |p| aspecto(l.em(p)));
        }
        if let Some((pos, c)) = surgiu {
            self.renomear_em(pos);
            if let Some(r) = self.renomeando.as_mut().filter(|_| !c.letras.is_empty()) {
                r.campo.inserir(&c.letras, true);
            }
            if c.pronto {
                self.confirmar_nome();
            }
        }
    }
    /// O campo do nome só existe enquanto o item dele estiver à vista.
    fn cuidar_do_nome(&mut self) {
        let Some(r) = &self.renomeando else { return };
        let (v, id) = (self.a().v(), r.quem.id);
        if v.carga != r.quem.carga || v.lista.pos(id).is_some() {
            return;
        }
        if v.lista.itens.iter().any(|i| i.id == id) {
            return self.largar_nome();
        }
        self.renomeando = None;
        self.avisar(t!("The file no longer exists"));
    }
    /// Arrastar perto da beirada rola a lista.
    fn borda_que_rola(&mut self, q: &mut Quadro, chave: Id, area: Ret, y: f32, total: f32) {
        let fora = mesa(&self.mesa).fora.as_ref().map(|f| f.em);
        let p = if self.laco.is_some() || self.arrastando.is_some() { q.rato() } else { fora };
        let Some((x, py)) = p.filter(|p| p.0 > area.x - 40.0 && p.0 < area.direita() + 40.0) else { return };
        let _ = x;
        let perto = 28.0;
        let v = if py < area.y + perto { (py - area.y - perto).max(-90.0) } else { (py - area.base() + perto).clamp(0.0, 90.0) };
        let max = (total - area.a).max(0.0);
        if v != 0.0 && (v < 0.0 && y > 0.0 || v > 0.0 && y < max) {
            q.por_rolagem(chave, (y + v * 12.0 * q.dt()).clamp(0.0, max));
            q.animar();
        }
    }
    /// O botão desceu onde não há item: tira a seleção, e arrastar dali faz um laço.
    fn no_fundo(&mut self, q: &mut Quadro, s: &Resposta, origem: (f32, f32)) {
        if s.apertou {
            let m = q.mods();
            self.apertou_em = q.rato().map_or((0.0, 0.0), |p| (p.0 - origem.0, p.1 - origem.1));
            self.gesto.no_fundo(self.soma(m));
            if !m.ctrl && !m.shift {
                self.am().vm().lista.nenhum();
            }
        } else if s.arrasta.is_some() {
            let f = self.gesto.andou(None, true);
            self.obedecer(q, f);
        }
    }
    /// Quem já está escolhido, se o gesto soma à seleção.
    fn soma(&self, m: Mods) -> Vec<u32> {
        let itens = if m.ctrl || m.shift { &self.a().v().lista.itens[..] } else { &[] };
        itens.iter().filter(|i| i.sel).map(|i| i.id).collect()
    }
    /// Com o laço aberto, a seleção é o que ele cerca e mais o que já havia.
    fn cercar(&mut self, q: &Quadro, origem: (f32, f32)) {
        let (Some(l), Some(p)) = (self.laco.take(), q.rato()) else { return };
        let v = self.am().vm();
        v.lista.marcar(&v.arranjo.dentro(entre(l.de, (p.0 - origem.0, p.1 - origem.1))), &l.antes);
        self.laco = Some(l);
    }
    /// Faz o que o gesto pediu. O item pode já não estar na lista.
    pub fn obedecer(&mut self, q: &mut Quadro, f: Faz) {
        let v = self.a().v();
        let pos = |x: Quem| if x.carga == v.carga { v.lista.pos(x.id) } else { None };
        match f {
            Faz::Nada => {}
            Faz::Clicar { quem, ctrl, shift } => {
                if let Some(p) = pos(quem) {
                    self.am().vm().lista.clicar(p, ctrl, shift);
                }
            }
            Faz::Abrir(quem) => {
                if let Some(p) = pos(quem) {
                    self.am().vm().lista.so(p);
                    self.fazer(q, Acao::Abrir);
                }
            }
            Faz::Levar(_) => {
                let itens = self.excluiveis();
                let caminhos = itens.iter().map(|i| i.caminho.clone()).collect();
                self.arrastando = Some(Arrastando { itens, caminhos });
            }
            Faz::Cercar(antes) => {
                self.laco = Some(Laco { de: self.apertou_em, antes });
                q.animar();
            }
            Faz::Voltar(antes) => self.am().vm().lista.marcar(&[], &antes),
            Faz::Largar => {
                if let Some(p) = q.rato() {
                    self.soltou(p, q.mods());
                }
            }
        }
    }
    /// Esc, o outro botão ou o mouse que saiu da janela: o gesto é cancelado, e nada vale até o botão subir.
    pub fn desistir(&mut self, q: &mut Quadro) {
        self.arrastando = None;
        self.laco = None;
        let f = self.gesto.desistir();
        self.obedecer(q, f);
    }
    fn resolver_toque(&mut self, q: &mut Quadro, t: Toque, origem: (f32, f32)) {
        let inicio = self.a().local == Local::Inicio && !self.a().buscando();
        let quem = |v: &Vista, pos| v.lista.em(pos).map(|i| Quem { carga: v.carga, id: i.id });
        match t {
            Toque::Aperta { pos, vazio, duplo } => {
                let (m, v) = (q.mods(), self.a().v());
                let (Some(quem), l) = (quem(v, pos), &v.lista) else { return };
                let um_clique = l.grupo_de(pos).is_some_and(|g| l.grupos[g].celula == Celula::Fixada);
                let a = Aperto { quem, ja: l.em(pos).is_some_and(|i| i.sel), vazio, um_clique, ctrl: m.ctrl, shift: m.shift };
                self.apertou_em = q.rato().map_or((0.0, 0.0), |p| (p.0 - origem.0, p.1 - origem.1));
                self.foco_item = self.id_item(quem.id);
                let f = self.gesto.no_item(a, duplo, self.soma(m));
                self.obedecer(q, f);
            }
            Toque::Solta(pos) => self.soltou_em = quem(self.a().v(), pos),
            Toque::Direito(pos) => {
                self.largar_nome();
                let l = &mut self.am().vm().lista;
                if !l.em(pos).is_some_and(|i| i.sel) {
                    l.so(pos);
                }
                self.abrir_menu(Qual::Itens, q.rato().unwrap_or_default());
            }
            Toque::Meio(pos) => {
                if let Some(i) = self.a().v().lista.em(pos).filter(|i| i.pasta) {
                    let l = self.local_de(&self.alvo(i));
                    self.nova_aba(l, false);
                }
            }
            Toque::Arrasta(pos) => {
                let v = self.a().v();
                let Some(i) = v.lista.em(pos) else { return };
                // Levar "Documentos" ou um disco embora por engano seria um desastre.
                let fixo = matches!(i.tipo, Tipo::Disco | Tipo::Computador | Tipo::Aparelho) || (inicio && i.pasta) || self.renomeando.is_some();
                let f = self.gesto.andou(quem(v, pos), !fixo);
                self.obedecer(q, f);
            }
            Toque::Grupo(g) => {
                let l = &mut self.am().vm().lista;
                if let Some((a, n)) = l.grupos.get(g).map(|g| (g.ini, g.n)) {
                    l.marcar(&(a..a + n).collect::<Vec<_>>(), &[]);
                }
            }
            Toque::Tocar(p) => {
                self.sorteio = false;
                if self.som.qual.as_ref() == Some(&p) {
                    self.tocar_ou_pausar();
                } else {
                    self.tocar(p);
                }
            }
            Toque::TocarGrupo(g, sorteio) => {
                let (l, base) = (&self.a().v().lista, self.base());
                let v: Vec<PathBuf> = l.grupos.get(g).map_or(vec![], |g| (g.ini..g.ini + g.n).filter_map(|p| l.em(p)).map(|i| i.onde(&base)).collect());
                self.sorteio = sorteio;
                let n = if sorteio { agora() as usize / 1000 % v.len().max(1) } else { 0 };
                if self.som.tocando && !sorteio && v.iter().any(|p| Some(p) == self.som.qual.as_ref()) {
                    self.tocar_ou_pausar();
                } else if let Some(p) = v.get(n) {
                    self.tocar(p.clone());
                }
            }
            Toque::Faz(a) => self.fazer(q, a),
            Toque::NomePronto => {
                if self.confirmar_nome() {
                    self.am().vm().mostrar = true;
                    self.focar_conteudo(q);
                }
            }
            Toque::NomeLargado => self.largar_nome(),
        }
    }

    // Títulos --------------------------------------------------------------------------------------------------------
    fn cabeca(&mut self, q: &mut Quadro, r: Ret, cols: &[Coluna], ordem: Ordem, desc: bool) {
        let nome_l = cols.first().map_or(r.l - 24.0, |c| c.x - 24.0);
        let nome = Coluna { qual: Ordem::Nome, nome: t!("Name"), x: 12.0, l: nome_l, n: 9 };
        let mut acao = None;
        for c in std::iter::once(&nome).chain(cols) {
            let direita = c.qual == Ordem::Tamanho;
            let e = if c.qual == ordem { E13.meio() } else { E13 };
            let lt = q.d.largura(c.nome, &e) + if c.qual == ordem { 18.0 } else { 0.0 };
            let l = lt.min(c.l);
            let x = r.x + if direita { c.x + c.l - l } else { c.x };
            let b = ret(x - 6.0, r.y + 4.0, l + 12.0, r.a - 8.0);
            let s = q.tocar(id(("coluna", c.nome)), b, Papel::Botao, &tf!("Sort by {}"; c.nome));
            let g = q.liga(id(("coluna g", c.nome)), s.sobre, FIRME);
            q.d.caixa(b, q.t.raio(6.0), q.t.sobre.alfa(q.t.sobre.a * g));
            let cor = if c.qual == ordem { q.t.texto } else { q.t.fraco.misturar(q.t.texto, g) };
            q.d.texto(ret(x, r.y, l, r.a), c.nome, &e, cor);
            if c.qual == ordem {
                // A seta aponta para onde os valores crescem, e gira ao inverter.
                let giro = q.liga(id("seta da ordem"), desc, FIRME);
                let i = ret(x + l - 13.0, r.y, 12.0, r.a);
                q.d.transformar(i.meio(), 1.0, giro * 0.5, (0.0, 0.0));
                q.d.icone(ic::SUBIR, i, 11.0, q.t.destaque);
                q.d.fim_transformar();
            }
            q.marca_foco(&s, q.t.raio(6.0));
            if s.clicou {
                acao = Some(if c.qual == ordem { Acao::Sentido(!desc) } else { Acao::Ordenar(c.qual) });
            }
            if s.direito {
                self.abrir_menu(Qual::Ordenar, q.rato().unwrap_or_default());
            }
        }
        for c in cols {
            let b = ret(r.x + c.x - 10.0, r.y, 8.0, r.a);
            let s = q.tocar(id(("largura", c.nome)), b, Papel::Area, t!("Change the width"));
            let g = q.liga(id(("largura g", c.nome)), s.sobre || s.segura, FIRME);
            q.d.ret(ret(b.x + 3.0, r.y + 9.0, 1.0, r.a - 18.0), q.t.divisa);
            q.d.ret(ret(b.x + 2.5, r.y + 7.0, 2.0, r.a - 14.0), q.t.destaque.alfa(g));
            if s.sobre || s.segura {
                q.cursor(Cursor::Lados);
            }
            if s.duplo {
                self.mudar_gosto(|g| g.colunas[c.n] = LARGURAS[c.n]);
            } else if s.apertou {
                self.coluna = Some((c.n, c.l));
            }
            if let (Some((dx, _)), Some((n, de))) = (s.arrasta, self.coluna) {
                if n == c.n {
                    let nova = (de - dx).clamp(56.0, largura_maxima(nome_l, c.l));
                    if s.soltou {
                        self.gosto.colunas[n] = de;
                        self.mudar_gosto(|g| g.colunas[n] = nova.round());
                    } else {
                        self.gosto.colunas[n] = nova;
                    }
                }
            }
        }
        if let Some(a) = acao {
            self.fazer(q, a);
        }
    }
    fn faixa_da_lixeira(&mut self, q: &mut Quadro, r: Ret) {
        let l = &self.a().vista.lista;
        let (n, t) = (l.itens.len() as u64, l.itens.iter().map(|i| i.tam).sum::<u64>());
        let alguns = l.itens.iter().any(|i| i.sel);
        let mut d = ret(r.x + 12.0, r.y + 4.0, r.l - 12.0, 36.0);
        let b = d.dir(104.0);
        if q.botao(id("esvaziar"), b, t!("Empty|verb"), Botao::Comum) {
            self.fazer(q, Acao::Esvaziar);
        }
        d.dir(8.0);
        if alguns {
            let b = d.dir(104.0);
            if q.botao(id("restaurar"), b, t!("Restore"), Botao::Principal) {
                self.fazer(q, Acao::Restaurar);
            }
            d.dir(8.0);
        }
        q.d.texto(d, &format!("{}, {}", itens(n), tamanho(t)), &E14, q.t.fraco);
    }
    fn titulo_grupo(&mut self, q: &mut Quadro, c: &mut Cena, g: usize, r: Ret) {
        let grupo = &c.v.lista.grupos[g];
        if grupo.topo == Topo::Album {
            return self.topo_album(q, c, g, r);
        }
        let (e, cor, x) = match (grupo.topo, grupo.celula) {
            (Topo::Pequeno, _) => (E13.forte(), q.t.destaque, 12.0),
            (Topo::Medio, _) => (Estilo::novo(15.0).forte(), q.t.texto, 8.0),
            _ => (Estilo::novo(20.0).forte(), q.t.texto, 8.0),
        };
        let l = q.d.largura(&grupo.titulo, &e).ceil() + 1.0;
        let linha = ret(r.x + x, r.base() - 34.0, l.min(r.l - x), if grupo.topo == Topo::Pequeno { 32.0 } else { 26.0 });
        let s = q.tocar(id(("grupo", g)), linha, Papel::Area, &grupo.titulo);
        q.d.texto(linha, &grupo.titulo, &e, cor);
        if !grupo.nota.is_empty() {
            q.d.texto(ret(linha.direita() + 10.0, linha.y + 2.0, r.direita() - linha.direita() - 10.0, linha.a), &grupo.nota, &E14, q.t.fraco);
        }
        if s.clicou && c.forma != Forma::Inicio {
            c.toques.push(Toque::Grupo(g));
        }
    }

    // Estados --------------------------------------------------------------------------------------------------------
    fn vazia(&mut self, q: &mut Quadro, r: Ret, v: &Vista) {
        self.relogio_da_espera(q, r, v);
        let local = self.a().local.clone();
        let (figura, titulo, texto, botao): (Figura, String, String, Option<(&str, Acao)>) = match &v.estado {
            Estado::Carregando => return,
            Estado::Falhou(f) => {
                let pasta = local.pasta().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                match f {
                    Falha::NaoExiste => (Figura::Some, t!("This folder doesn't exist").into(), pasta, Some((t!("Go to your folder"), Acao::Ir(casa())))),
                    Falha::SemPermissao => (
                        Figura::Tranca,
                        t!("You don't have permission to see this folder").into(),
                        t!("Windows Explorer can ask for administrator access.").into(),
                        Some((t!("Open in Explorer"), Acao::NoExplorer)),
                    ),
                    Falha::Desligado => {
                        let t = if local.pasta().is_some_and(|p| p.to_string_lossy().starts_with(r"\\")) {
                            t!("The network computer didn't respond")
                        } else {
                            t!("This disk isn't connected")
                        };
                        (Figura::Fora, t.into(), pasta, Some((t!("Try again"), Acao::Atualizar)))
                    }
                    Falha::Outra(t) => (Figura::Some, t!("Couldn't open it").into(), t.clone(), Some((t!("Try again"), Acao::Atualizar))),
                }
            }
            Estado::Pronta if self.a().buscando() => {
                let t = self.a().busca.as_ref().map(|b| b.campo.texto().trim().to_string()).unwrap_or_default();
                let texto = if self.a().busca.as_ref().is_some_and(|b| !b.filtros.nenhum()) {
                    t!("Try removing a filter.")
                } else {
                    t!("Check the spelling or search from a folder above.")
                };
                (Figura::Lupa, if t.is_empty() { t!("Nothing found").into() } else { tf!("Nothing found for “{t}”", t) }, texto.into(), None)
            }
            Estado::Pronta if !self.a().filtro().is_empty() => (Figura::Lupa, tf!("Nothing found for “{t}”", t = self.a().filtro()), String::new(), None),
            Estado::Pronta if v.lista.escondidos > 0 => {
                let n = v.lista.escondidos;
                let t = if n == 1 { t!("There's 1 hidden file here.").into() } else { tf!("There are {} hidden files here."; milhar(n as u64)) };
                (Figura::Pasta, t!("Nothing in sight").into(), t, Some((t!("Show hidden files"), Acao::Ocultos)))
            }
            Estado::Pronta => match &local {
                Local::Lixeira => (Figura::Lixo, t!("The Recycle Bin is empty").into(), String::new(), None),
                Local::Rede => (Figura::Rede, t!("No computers in sight").into(), t!("Type the address in the path, like \\\\name\\folder.").into(), None),
                Local::Inicio => return,
                Local::Pasta(_) => (
                    Figura::Pasta,
                    t!("This folder is empty").into(),
                    t!("Drag files here, paste or create a folder.").into(),
                    Some((t!("New folder"), Acao::NovaPasta)),
                ),
                _ => (Figura::Pasta, t!("Nothing here").into(), String::new(), None),
            },
        };
        let s = q.mola_de(id(("vazia", v.carga, &titulo)), 0.0, 1.0, SALTO);
        let l = (r.l - 48.0).min(420.0);
        let (et, ex) = (Estilo::novo(18.0).forte().centro().linhas(), E14.centro().linhas());
        let (at, ax) = (q.d.altura(&titulo, &et, l), if texto.is_empty() { 0.0 } else { q.d.altura(&texto, &ex, l).min(80.0) });
        let total = 96.0 + 18.0 + at + 6.0 + ax + if botao.is_some() { 18.0 + 38.0 } else { 0.0 };
        let mut d = ret(r.meio().0 - l / 2.0, r.y + ((r.a - total) / 2.0 - 24.0).max(8.0), l, total);
        let f = d.topo(96.0).centro(96.0, 96.0);
        q.d.transformar(f.meio(), 0.7 + 0.3 * s, 0.0, (0.0, 0.0));
        figura.desenhar(q, f);
        q.d.fim_transformar();
        d.topo(18.0);
        let t = d.topo(at);
        q.d.texto(t, &titulo, &et, q.t.texto);
        d.topo(6.0);
        let t = d.topo(ax);
        q.d.texto(t, &texto, &ex, q.t.fraco);
        if let Some((nome, a)) = botao {
            d.topo(18.0);
            let l = q.d.largura(nome, &E14.forte()) + 40.0;
            let b = d.topo(38.0).centro(l, 38.0);
            if q.botao(id("estado"), b, nome, Botao::Principal) {
                self.depois_de_desenhar = Some(a);
            }
        }
    }
    /// Pasta rápida não pisca uma roda de espera: ela só aparece depois de um instante.
    fn relogio_da_espera(&mut self, q: &mut Quadro, r: Ret, v: &Vista) {
        let chave = id(("desde", v.carga));
        if v.estado != Estado::Carregando {
            return;
        }
        let e = q.entrada(chave, 0.25);
        if e > 0.01 {
            let m = ret(r.meio().0 - 100.0, r.y + r.a * 0.4 - 30.0, 200.0, 40.0);
            espera(q, m, 34.0, q.t.destaque.alfa(e.min(1.0)));
            let t = match &self.a().local {
                Local::Rede => t!("Searching the network"),
                l if l.pasta().is_some_and(|p| p.to_string_lossy().starts_with(r"\\")) => t!("Waiting for the network"),
                _ if self.a().buscando() => t!("Searching"),
                _ => t!("Opening"),
            };
            q.d.texto(ret(m.x, m.base() + 8.0, m.l, 24.0), t, &E14.centro(), q.t.fraco.alfa(q.t.fraco.a * e.min(1.0)));
        }
    }
}
pub const LARGURAS: [f32; 4] = [140.0, 190.0, 76.0, 130.0];

/// Desenhos dos estados: formas simples e coloridas, como o resto.
enum Figura {
    Pasta,
    Some,
    Tranca,
    Fora,
    Lupa,
    Lixo,
    Rede,
}
impl Figura {
    fn desenhar(&self, q: &Quadro, r: Ret) {
        let d = q.d;
        let p = |x: f32, y: f32, l: f32, a: f32| ret(r.x + x, r.y + y, l, a);
        let escura = Cor::hex(0x3a3a46);
        let pasta = |c: Cor, t: Cor| {
            d.forma("M4 10a6 6 0 0 1 6-6h16l7 8h29a6 6 0 0 1 6 6v28a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z", (72.0, 56.0), p(4.0, 12.0, 88.0, 68.4), c);
            d.forma("M4 22h64v24a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z", (72.0, 56.0), p(4.0, 12.0, 88.0, 68.4), t);
        };
        match self {
            Figura::Pasta => pasta(Cor::hex(0x55555f), escura),
            Figura::Some => {
                pasta(Cor::hex(0x55555f), escura);
                d.circulo((r.x + 74.0, r.y + 70.0), 20.0, CORAL);
                d.icone_em(ic::FECHAR, p(62.0, 58.0, 24.0, 24.0), 20.0, TINTA, 3.0, 1.0);
            }
            Figura::Tranca => {
                pasta(AMARELO, Cor::hex(0xe0b400));
                d.circulo((r.x + 74.0, r.y + 70.0), 20.0, CORAL);
                d.icone_em(ic::CADEADO, p(62.0, 57.0, 24.0, 24.0), 20.0, TINTA, 2.6, 1.0);
            }
            Figura::Fora => {
                d.caixa(p(10.0, 28.0, 76.0, 44.0), 10.0, Cor::hex(0x55555f));
                d.caixa(p(10.0, 50.0, 76.0, 22.0), 8.0, escura);
                d.circulo((r.x + 72.0, r.y + 61.0), 4.0, CORAL);
                d.linha((r.x + 18.0, r.y + 84.0), (r.x + 78.0, r.y + 16.0), CORAL, 6.0);
            }
            Figura::Lupa => {
                d.circulo((r.x + 42.0, r.y + 42.0), 32.0, AZUL);
                d.circulo((r.x + 42.0, r.y + 42.0), 20.0, escura);
                d.linha((r.x + 67.0, r.y + 67.0), (r.x + 86.0, r.y + 86.0), AMARELO, 12.0);
            }
            Figura::Lixo => {
                d.caixa(p(22.0, 30.0, 52.0, 58.0), 8.0, Cor::hex(0x55555f));
                d.caixa(p(14.0, 20.0, 68.0, 10.0), 5.0, VERDE);
                d.caixa(p(36.0, 10.0, 24.0, 12.0), 5.0, VERDE);
                for x in [36.0, 46.5, 57.0] {
                    d.caixa(p(x, 42.0, 4.0, 34.0), 2.0, escura);
                }
            }
            Figura::Rede => {
                d.linha((r.x + 48.0, r.y + 36.0), (r.x + 22.0, r.y + 74.0), Cor::hex(0x55555f), 6.0);
                d.linha((r.x + 48.0, r.y + 36.0), (r.x + 74.0, r.y + 74.0), Cor::hex(0x55555f), 6.0);
                d.caixa(p(30.0, 12.0, 36.0, 30.0), 8.0, AZUL);
                d.caixa(p(6.0, 60.0, 32.0, 26.0), 7.0, VERDE);
                d.caixa(p(58.0, 60.0, 32.0, 26.0), 7.0, AMARELO);
            }
        }
    }
}
pub fn suave(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
fn entre(a: (f32, f32), b: (f32, f32)) -> Ret {
    ret(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}
/// Largura dividida pela altura. Sem saber ainda, a foto entra como 3:2 e se ajeita depois.
fn aspecto(i: Option<&Item>) -> f32 {
    i.and_then(|i| i.ex().dim).filter(|d| d.0 > 0 && d.1 > 0).map_or(1.5, |(l, a)| (l as f32 / a as f32).clamp(0.45, 3.2))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn colunas_cabem() {
        for l in [120.0, 300.0, 420.0, 600.0, 830.0, 2000.0] {
            for f in [Forma::Detalhes, Forma::Datas, Forma::Lixeira] {
                let c = colunas(f, false, l, &LARGURAS);
                if let Some(u) = c.last() {
                    assert!((u.x + u.l - (l - 12.0)).abs() < 0.5, "{l} {f:?}");
                    assert!(c[0].x >= 200.0);
                }
                assert!(c.windows(2).all(|w| (w[0].x + w[0].l + 12.0 - w[1].x).abs() < 0.1));
            }
        }
        // Alargada o quanto se deixa, nenhuma coluna sai, nem a janela com fração.
        for l in [420.0, 431.3, 600.0, 830.7, 2000.0] {
            for n in 0..4 {
                let mut g = LARGURAS;
                let antes = colunas(Forma::Detalhes, false, l, &g);
                let Some(c) = antes.iter().find(|c| c.n == n) else { continue };
                g[n] = largura_maxima(antes[0].x - 24.0, c.l).round();
                assert!(g[n] + 1.0 >= c.l && colunas(Forma::Detalhes, false, l, &g).len() == antes.len(), "{l} {n}");
            }
        }
        assert_eq!(colunas(Forma::Detalhes, false, 500.0, &LARGURAS).len(), 2);
        assert_eq!(colunas(Forma::Detalhes, false, 330.0, &LARGURAS).len(), 1);
        assert_eq!(colunas(Forma::Detalhes, false, 150.0, &LARGURAS).len(), 0);
    }
}
