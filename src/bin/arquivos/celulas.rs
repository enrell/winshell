//! O desenho de cada item: linha, grade, foto, faixa de música, vídeo, cartão, fixada e disco.
use super::{
    acoes::*,
    app::*,
    arranjo::*,
    arraste::*,
    discos::PARTES,
    enderecos::*,
    gestos::Quem,
    itens::{Tipo, *},
    lista::*,
    miniaturas,
    miolo::*,
    pecas::*,
    transferencia,
};
use std::path::PathBuf;
use winshell::ui::*;

pub struct Cena<'a> {
    pub forma: Forma,
    pub medidas: Medidas,
    pub base: PathBuf,
    pub colunas: Vec<Coluna>,
    pub buscando: bool,
    pub lixo: bool,
    pub v: &'a Vista,
    pub toques: &'a mut Vec<Toque>,
}
const PASTA_ATRAS: &str = "M4 10a6 6 0 0 1 6-6h16l7 8h29a6 6 0 0 1 6 6v28a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z";
const PASTA_FRENTE: &str = "M4 22h64v24a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z";
/// Cinza das trilhas de barras.
pub const TRILHA: Cor = Cor::hex(0x3a3a46);

/// Pasta grande, na cor do lugar. A frente se inclina quando o mouse passa.
pub fn pasta_grande(d: &Desenho, r: Ret, cor: Cor, escura: Cor, abre: f32) {
    d.forma(PASTA_ATRAS, (72.0, 56.0), r, escura);
    if abre > 0.01 {
        let e = r.l / 72.0;
        let (x0, x1, y0, y1) = (r.x + 4.0 * e, r.x + 68.0 * e, r.y + (22.0 + 7.0 * abre) * e, r.y + 52.0 * e);
        let s = 5.0 * abre * e;
        d.poligono(&[(x0 + s, y0), (x1 + s, y0), (x1 - 2.0 * e, y1), (x0 + 2.0 * e, y1)], cor);
    } else {
        d.forma(PASTA_FRENTE, (72.0, 56.0), r, cor);
    }
}
/// Capa para álbuns sem imagem: sempre a mesma arte, em formas chapadas.
pub fn capa(d: &Desenho, r: Ret, raio: f32) {
    d.camada(r, raio, 1.0);
    d.ret(r, CORAL);
    let e = r.l / 120.0;
    let (cx, cy) = (r.x + 60.0 * e, r.y + 56.0 * e);
    d.circulo((cx, cy), 44.0 * e, MARINHO);
    d.circulo((cx, cy), 27.0 * e, AMARELO);
    d.poligono(&[(r.x, r.base()), (cx, r.y + 60.0 * e), (r.direita(), r.base())], VERDE);
    d.circulo((cx, cy), 7.0 * e, TINTA);
    d.fim_camada();
}
pub fn tem_miniatura(i: &Item) -> bool {
    !i.na_nuvem()
        && !i.baixando()
        && !i.pasta
        && (matches!(
            i.tipo,
            Tipo::Imagem | Tipo::Video | Tipo::Pdf | Tipo::Musica | Tipo::Documento | Tipo::Planilha | Tipo::Apresentacao | Tipo::App | Tipo::Fonte
        ) || i.atalho())
}
/// Quanto a pasta ocupa no disco, com reticências enquanto a conta anda.
pub fn peso_da_pasta(i: &Item) -> String {
    match i.ex().ocupa {
        None => String::new(),
        Some(o) if o.negado => t!("No access").into(),
        Some(o) if !o.certo => format!("{}…", tamanho(o.bytes)),
        Some(o) if o.bytes == 0 && i.ex().itens == Some(0) => t!("Empty").into(),
        Some(o) => tamanho(o.bytes),
    }
}
/// Nome em até duas linhas; o que não cabe perde o meio.
fn duas_linhas(d: &Desenho, t: &str, e: &Estilo, l: f32) -> String {
    if d.altura(t, e, l) <= 38.0 {
        return t.into();
    }
    encurtar(d, t, &Estilo { quebra: false, ..*e }, l * 1.75)
}

impl Arquivos {
    pub fn celula(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret, cel: Celula) {
        let cortado = !self.recorte.1.is_empty() && self.recorte.0 == transferencia::numero() && self.recorte.1.contains(&i.onde(&c.base));
        let alfa = if cortado {
            0.45
        } else if i.oculto() && cel != Celula::Disco {
            0.6
        } else {
            1.0
        };
        if alfa < 1.0 {
            q.d.camada(r.recuar(-4.0), 0.0, alfa);
        }
        match cel {
            Celula::Linha => self.linha(q, c, pos, i, r),
            Celula::Grade => self.grade(q, c, pos, i, r),
            Celula::Foto => self.foto(q, c, pos, i, r),
            Celula::Faixa => self.faixa(q, c, pos, i, r),
            Celula::Video => self.video(q, c, pos, i, r),
            Celula::Cartao => self.cartao(q, c, pos, i, r),
            Celula::Fixada => self.fixada(q, c, pos, i, r),
            Celula::Disco => self.disco(q, c, pos, i, r),
        }
        if alfa < 1.0 {
            q.d.fim_camada();
        }
    }
    /// Torna o item tocável e anota o que o mouse fez. `nome_ate`: depois disto, arrastar faz um laço.
    fn toque(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret, nome_ate: f32) -> (Resposta, bool) {
        let chave = self.id_item(i.id);
        let s = q.tocar(chave, r, Papel::Item, i.visivel(self.gosto.extensoes));
        q.estado(chave, winshell::ui::Estado::Escolhido(i.sel));
        if s.apertou {
            c.toques.push(Toque::Aperta { pos, vazio: q.rato().is_some_and(|p| p.0 > nome_ate), duplo: s.duplo });
        } else if s.soltou {
            if s.clicou {
                c.toques.push(Toque::Solta(pos));
            }
        } else if s.arrasta.is_some() {
            c.toques.push(Toque::Arrasta(pos));
        }
        if s.direito {
            c.toques.push(Toque::Direito(pos));
        } else if s.do_meio {
            c.toques.push(Toque::Meio(pos));
        }
        // Não dá para soltar uma pasta nela mesma, nem em algo que está sendo levado.
        let recebe = i.pasta && !c.lixo && i.pidl.is_none() && !(self.arrastando.is_some() && i.sel);
        let solta = recebe && self.alvo_de_soltar(q, r, Some(Lugar::Pasta(i.onde(&c.base))));
        (s, solta)
    }
    /// Miniatura do arquivo em até `px` de lado, quando houver.
    pub fn mini(&mut self, i: &Item, caminho: PathBuf, px: f32) -> Option<Imagem> {
        if !tem_miniatura(i) {
            return None;
        }
        let icone = matches!(i.tipo, Tipo::App | Tipo::Fonte) || i.atalho();
        let lado = miniaturas::degrau(px * self.punho.escala().max(1.0));
        self.minis.pegar(miniaturas::Chave { caminho, modif: i.modif, lado, icone })
    }
    /// Contorno de quem está com o cursor mas não escolhido, ao andar com Ctrl.
    fn marca_cursor(&self, q: &Quadro, c: &Cena, i: &Item, r: Ret, raio: f32) {
        if !i.sel && c.v.lista.cursor == Some(i.id) && q.tem_foco(self.id_item(i.id)) {
            q.d.contorno(r, raio, q.t.texto.alfa(0.55), 1.5);
        }
    }
    fn renomeando_este(&self, i: &Item) -> bool {
        self.renomeando.as_ref().is_some_and(|r| r.quem == Quem { carga: self.a().v().carga, id: i.id })
    }
    /// O nome vira campo no próprio lugar.
    fn campo_nome(&mut self, q: &mut Quadro, c: &mut Cena, r: Ret, centro: bool) {
        let Some(mut n) = self.renomeando.take() else { return };
        let chave = id("renomear");
        if !n.focou {
            q.focar(chave);
        }
        let e = if centro { E13 } else { E14 };
        q.d.caixa(r, q.t.raio(6.0), q.t.solido);
        q.d.contorno(r, q.t.raio(6.0), if n.erro.is_some() { q.t.erro } else { q.t.destaque }, 2.0);
        let s = q.campo(chave, r.recuar_xy(8.0, 0.0), &mut n.campo, &OpcoesCampo { dica: t!("Name"), estilo: e, nu: true, ..Default::default() });
        if s.mudou {
            n.erro = nome_invalido(n.campo.texto().trim()).filter(|_| !n.campo.texto().trim().is_empty());
        }
        if let Some(t) = n.erro {
            let l = q.d.largura(t, &E13.meio()) + 20.0;
            let b = ret(r.x, r.base() + 4.0, l, 28.0).prender(&q.area.recuar(8.0));
            q.d.caixa(b, q.t.raio(6.0), q.t.erro);
            q.d.texto(b, t, &E13.meio().centro(), TINTA);
        }
        if s.enter {
            c.toques.push(Toque::NomePronto);
        } else if n.focou && !s.foco {
            c.toques.push(Toque::NomeLargado);
        }
        n.focou |= s.foco;
        self.renomeando = Some(n);
    }

    // Linha ----------------------------------------------------------------------------------------------------------
    fn linha(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let it = c.medidas.icone_linha();
        let ini = 12.0 + it + 11.0;
        let baixando = i.baixando();
        // Um download abandonado fica na pasta por meses: só se mexe o que mudou há pouco.
        let vivo = baixando && agora() - i.modif < 10 * 60 * SEGUNDO;
        let cols = std::mem::take(&mut c.colunas);
        let nome_l = (cols.first().map_or(r.l - 12.0, |k| k.x - 12.0) - ini).max(20.0);
        let nome = i.visivel(self.gosto.extensoes);
        let tam_nome = q.d.largura(nome, &E14).min(nome_l);
        let (s, solta) = self.toque(q, c, pos, i, r, r.x + ini + tam_nome + 10.0);
        let tinta = q.fundo_linha(&s, i.sel);
        let raio = q.t.raio(8.0);
        if solta {
            q.d.caixa(r, raio, q.t.destaque.alfa(0.18));
            q.d.contorno(r, raio, q.t.destaque, 2.0);
        }
        self.marca_cursor(q, c, i, r, raio);
        let ir = ret(r.x + 12.0, r.y + (r.a - it) / 2.0, it, it);
        let tampa = q.liga(id((s.id, "tampa")), i.pasta && (s.sobre || solta), SALTO);
        let shell = if i.tipo == Tipo::App || i.atalho() { self.mini(i, i.onde(&c.base), it) } else { None };
        match shell {
            Some(m) => {
                q.d.imagem(&m, ir, Ajuste::Caber, 0.0, 1.0);
            }
            None => i.tipo.desenhar(q.d, ir, i.sel.then_some(q.t.destaque), tampa),
        }
        let mut nr = ret(r.x + ini, r.y, nome_l, r.a);
        if baixando {
            nr = ret(nr.x, r.y + 2.0, nr.l, r.a - 13.0);
            q.progresso(ret(nr.x, r.base() - 11.0, nr.l, 5.0), if vivo { -1.0 } else { 0.0 });
        }
        if self.renomeando_este(i) {
            self.campo_nome(q, c, ret(nr.x - 8.0, r.y + 3.0, nome_l + 14.0, r.a - 6.0), false);
        } else {
            if i.na_nuvem() && tam_nome + 26.0 < nome_l {
                q.d.icone(ic::NUVEM, ret(nr.x + tam_nome + 8.0, nr.y, 16.0, nr.a), 14.0, tinta.alfa(0.6));
            } else if i.ex().conteudo && tam_nome + 80.0 < nome_l {
                q.d.texto(ret(nr.x + tam_nome + 10.0, nr.y, 80.0, nr.a), t!("in the text"), &E12, tinta.alfa(0.65));
            }
            q.d.texto(nr, &encurtar(q.d, nome, &E14, nome_l), &E14, tinta);
        }
        let leve = tinta.alfa(0.8);
        for k in &cols {
            let t = match k.qual {
                Ordem::Data if c.lixo => self.relogio.escrever(i.ex().quando),
                Ordem::Data if c.forma == Forma::Datas => self.relogio.escrever(i.criado.max(i.modif)),
                Ordem::Data => self.relogio.escrever(i.modif),
                Ordem::Tamanho if i.pasta => peso_da_pasta(i),
                Ordem::Tamanho => tamanho(i.tam),
                Ordem::Tipo => i.descricao(),
                Ordem::Origem if vivo => t!("Downloading").into(),
                Ordem::Origem if c.buscando || c.lixo => pasta_curta(&i.ex().de),
                Ordem::Origem => i.ex().origem.clone(),
                Ordem::Nome => String::new(),
            };
            let e = if k.qual == Ordem::Tamanho { E13.direita() } else { E13 };
            // Enquanto a conta anda, o número cresce mais apagado.
            let andando = k.qual == Ordem::Tamanho && i.ex().ocupa.is_some_and(|o| !o.certo);
            q.d.texto(ret(r.x + k.x, r.y, k.l, r.a), &t, &e, if andando { tinta.alfa(0.5) } else { leve });
        }
        // Só explica o que ficou cortado.
        if c.buscando || c.lixo {
            q.dica(&s, &i.ex().de);
        } else if tam_nome >= nome_l {
            q.dica(&s, nome);
        }
        c.colunas = cols;
    }

    // Grade ----------------------------------------------------------------------------------------------------------
    fn grade(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let lado = c.medidas.icone_grade();
        let (s, solta) = self.toque(q, c, pos, i, r, f32::MAX);
        let raio = q.t.raio(10.0);
        let g = q.liga(id((s.id, "g")), s.sobre && !i.sel, FIRME);
        q.d.caixa(r, raio, if i.sel { q.t.ativo } else { q.t.sobre.alfa(q.t.sobre.a * g) });
        if solta {
            q.d.contorno(r, raio, q.t.destaque, 2.0);
        }
        q.marca_foco(&s, raio);
        self.marca_cursor(q, c, i, r, raio);
        let ar = ret(r.x + 10.0, r.y + 10.0, r.l - 20.0, lado);
        let e = q.mola(id((s.id, "e")), if s.sobre && !s.segura { 1.05 } else { 1.0 }, SALTO);
        let ar = ar.escalar(e);
        match self.mini(i, i.onde(&c.base), ar.l.max(ar.a)) {
            Some(m) => {
                let dentro = if matches!(i.tipo, Tipo::App | Tipo::Fonte) || i.atalho() { ar.centro(lado.min(ar.l) * 0.86, lado * 0.86) } else { ar };
                q.d.imagem(&m, dentro, Ajuste::Caber, q.t.raio(6.0), 1.0);
                if i.tipo == Tipo::Video {
                    selo_tocar(q, ar.meio(), 13.0);
                }
            }
            None => {
                let l = lado.min(ar.l);
                let tampa = q.liga(id((s.id, "tampa")), i.pasta && (s.sobre || solta), SALTO);
                let conhecida = if i.pasta { conhecida(&i.onde(&c.base)) } else { None };
                match conhecida {
                    Some(k) => pasta_grande(q.d, ar.centro(l, l * 0.78), k.cor, k.escura, tampa),
                    None if i.pasta => pasta_grande(q.d, ar.centro(l, l * 0.78), AMARELO, Cor::hex(0xd6ac00), tampa),
                    None => i.tipo.desenhar(q.d, ar.centro(l * 0.92, l * 0.92), None, 0.0),
                }
            }
        }
        let nr = ret(r.x + 8.0, r.y + 10.0 + lado + 8.0, r.l - 16.0, 40.0);
        if self.renomeando_este(i) {
            return self.campo_nome(q, c, ret(nr.x - 4.0, nr.y - 2.0, nr.l + 8.0, 30.0), true);
        }
        let est = E13.centro().linhas();
        let nome = i.visivel(self.gosto.extensoes);
        let t = duas_linhas(q.d, nome, &est, nr.l - 12.0);
        let a = q.d.altura(&t, &est, nr.l - 12.0).min(40.0);
        if i.sel {
            let l = (q.d.largura(&t, &Estilo { quebra: false, ..est }) + 16.0).min(nr.l);
            q.d.caixa(ret(nr.meio().0 - l / 2.0, nr.y, l, a + 4.0), q.t.raio(6.0), q.t.destaque);
        }
        q.d.texto(ret(nr.x + 6.0, nr.y + 2.0, nr.l - 12.0, a), &t, &est, if i.sel { q.t.no_destaque } else { q.t.texto });
        if t.len() != nome.len() {
            q.dica(&s, nome);
        }
    }

    // Foto -----------------------------------------------------------------------------------------------------------
    fn foto(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let (s, _) = self.toque(q, c, pos, i, r, f32::MAX);
        let raio = q.t.raio(6.0);
        let g = q.liga(id((s.id, "g")), s.sobre, FIRME);
        let v = r.escalar(q.mola(id((s.id, "e")), if s.segura { 0.97 } else { 1.0 }, SALTO));
        match self.mini(i, i.onde(&c.base), r.l.max(r.a)) {
            Some(m) => {
                q.d.camada(v, raio, 1.0);
                q.d.imagem(&m, v.escalar(1.0 + 0.04 * g), Ajuste::Cobrir, 0.0, 1.0);
                q.d.fim_camada();
            }
            None => {
                q.d.caixa(v, raio, q.t.campo);
                // Sem figura para mostrar, o nome fica à vista.
                i.tipo.desenhar(q.d, v.centro(36.0, 36.0).mover(0.0, -10.0), None, 0.0);
                if r.l > 60.0 && g < 0.5 {
                    let nome = encurtar(q.d, i.visivel(self.gosto.extensoes), &E12, r.l - 16.0);
                    q.d.texto(ret(v.x + 8.0, v.base() - 26.0, v.l - 16.0, 18.0), &nome, &E12.centro(), q.t.fraco);
                }
            }
        }
        if i.tipo == Tipo::Video {
            let t = i.ex().dur.map(duracao).unwrap_or_default();
            chip(q, ret(v.x, v.y, v.l, v.a), &t, true);
        }
        if self.renomeando_este(i) {
            return self.campo_nome(q, c, ret(r.x + 4.0, r.base() - 34.0, r.l - 8.0, 30.0), true);
        }
        if g > 0.01 && r.l > 70.0 {
            // O nome só aparece quando você aponta: a foto vem primeiro.
            let nome = encurtar(q.d, i.visivel(self.gosto.extensoes), &E12, r.l - 28.0);
            let l = q.d.largura(&nome, &E12) + 14.0;
            let b = ret(v.x + 6.0, v.base() - 28.0 + 6.0 * (1.0 - g), l, 22.0);
            q.d.caixa(b, 5.0, Cor::hex(0x0c0c0f).alfa(0.86 * g));
            q.d.texto(b, &nome, &E12.centro(), BRANCO.alfa(g));
        }
        if i.sel {
            q.d.contorno(v.recuar(-5.0), raio + 5.0, q.t.destaque, 3.0);
        } else {
            q.marca_foco(&s, raio);
            self.marca_cursor(q, c, i, v.recuar(-3.0), raio + 3.0);
        }
    }

    // Música ---------------------------------------------------------------------------------------------------------
    pub fn topo_album(&mut self, q: &mut Quadro, c: &mut Cena, g: usize, r: Ret) {
        let l = &c.v.lista;
        let gr = &l.grupos[g];
        let todos = || (gr.ini..gr.ini + gr.n).filter_map(|p| l.em(p));
        let Some(um) = l.em(gr.ini) else { return };
        let x = um.ex();
        let mut d = ret(r.x + 8.0, r.y + 2.0, r.l - 8.0, 168.0);
        let lado = if d.l < 460.0 { 120.0 } else { 168.0 };
        let cr = d.esq(lado).centro(lado, lado);
        let com = todos().find(|i| !i.ex().album.is_empty()).unwrap_or(um);
        let img = if gr.titulo.is_empty() { None } else { self.mini(com, com.onde(&c.base), lado) };
        match img {
            Some(m) => {
                q.d.imagem(&m, cr, Ajuste::Cobrir, q.t.raio(10.0), 1.0);
            }
            None => capa(q.d, cr, q.t.raio(10.0)),
        }
        d.esq(22.0);
        let ano = if x.ano > 0 {
            tf!("Album · {}"; x.ano)
        } else if gr.titulo.is_empty() {
            t!("Music").into()
        } else {
            t!("Album").into()
        };
        let mut t = ret(d.x, d.meio().1 - 66.0, d.l, 132.0);
        let a = t.topo(20.0);
        q.d.texto(a, &ano, &E14, q.t.fraco);
        let a = t.topo(42.0);
        q.d.texto(a, if gr.titulo.is_empty() { t!("No album") } else { &gr.titulo }, &Estilo::novo(32.0).negrito(), q.t.texto);
        let (soma, sabe) = todos().fold((0u32, true), |(s, k), i| (s + i.ex().dur.unwrap_or(0), k && i.ex().dur.is_some()));
        let ext: Vec<String> = todos().filter_map(|i| i.nome.rsplit_once('.').map(|e| e.1.to_uppercase())).take(200).collect();
        let mut partes = vec![if gr.n == 1 { t!("1 track").into() } else { tf!("{} tracks"; milhar(gr.n as u64)) }];
        let mut artistas: Vec<&str> = todos().map(|i| i.ex().artista.as_str()).filter(|a| !a.is_empty()).take(200).collect();
        artistas.dedup();
        if artistas.len() == 1 {
            partes.insert(0, artistas[0].into());
        }
        if sabe && soma > 0 {
            partes.push(if soma < 60 {
                format!("{soma} s")
            } else if soma < 3600 {
                format!("{} min", soma / 60)
            } else {
                format!("{} h {:02} min", soma / 3600, soma / 60 % 60)
            });
        }
        if ext.windows(2).all(|w| w[0] == w[1]) {
            partes.extend(ext.first().cloned());
        }
        let a = t.topo(24.0);
        q.d.texto(a, &partes.join(" · "), &E14, q.t.fraco);
        t.topo(10.0);
        let mut b = t.topo(36.0);
        let tocando = self.som.tocando && todos().any(|i| self.som.qual.as_deref().is_some_and(|p| p.ends_with(&i.nome)));
        let nome = if tocando { t!("Pause") } else { t!("Play") };
        let r1 = b.esq(q.d.largura(nome, &E14.forte()) + 36.0);
        let s = q.tocar(id(("tocar album", g)), r1, Papel::Botao, nome);
        let h = q.liga(id((s.id, "g")), s.sobre, FIRME);
        let v = r1.escalar(q.mola(id((s.id, "e")), if s.segura { 0.95 } else { 1.0 }, SALTO));
        q.d.caixa(v, q.t.raio(8.0), q.t.destaque.misturar(BRANCO, 0.18 * h));
        q.d.texto(v, nome, &E14.forte().centro(), q.t.no_destaque);
        q.marca_foco(&s, q.t.raio(8.0));
        if s.clicou {
            c.toques.push(Toque::TocarGrupo(g, false));
        }
        b.esq(8.0);
        if gr.n > 1 && b.l >= 96.0 {
            let r2 = b.esq(96.0);
            if q.botao(id(("aleatorio", g)), r2, t!("Shuffle"), Botao::Comum) {
                c.toques.push(Toque::TocarGrupo(g, true));
            }
        }
    }
    fn faixa(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let caminho = i.onde(&c.base);
        let esta = self.som.qual.as_ref() == Some(&caminho);
        let (s, _) = self.toque(q, c, pos, i, r, f32::MAX);
        let tinta = q.fundo_linha(&s, i.sel);
        self.marca_cursor(q, c, i, r, q.t.raio(8.0));
        let mut d = r.recuar_xy(12.0, 0.0);
        let n = d.esq(26.0);
        // O número vira "tocar" ao apontar, e barras que dançam enquanto toca.
        let b = q.tocar(id((s.id, "tocar")), n.recuar_xy(-6.0, 4.0), Papel::Area, if esta && self.som.tocando { t!("Pause") } else { t!("Play") });
        if b.clicou {
            c.toques.push(Toque::Tocar(caminho));
        }
        let destaque = if i.sel { q.t.no_destaque } else { q.t.destaque };
        if b.sobre || s.sobre || (esta && !self.som.tocando) {
            let g = q.liga(id((b.id, "g")), b.sobre, SALTO);
            q.d.icone(
                if esta && self.som.tocando { ic::PAUSAR } else { ic::TOCAR },
                ret(n.x, n.y, 18.0, n.a),
                14.0 + 4.0 * g,
                if esta { destaque } else { tinta },
            );
        } else if esta {
            for k in 0..4 {
                let f = (q.agora * (5.0 + k as f64 * 1.3) + k as f64 * 1.7).sin().abs() as f32;
                let a = 4.0 + 11.0 * if q.t.ap.movimento { f } else { 0.4 + 0.15 * k as f32 };
                q.d.caixa(ret(n.x + k as f32 * 4.5, n.meio().1 + 7.0 - a, 3.0, a), 1.0, destaque);
            }
            if q.t.ap.movimento {
                q.animar();
            }
        } else {
            let t = if i.ex().faixa > 0 { i.ex().faixa } else { (pos - c.v.lista.grupo_de(pos).map_or(0, |g| c.v.lista.grupos[g].ini) + 1) as u32 };
            q.d.texto(n, &t.to_string(), &E14, tinta.alfa(0.7));
        }
        d.esq(10.0);
        let dur = d.dir(52.0);
        q.d.texto(dur, &i.ex().dur.map(duracao).unwrap_or_default(), &E13.direita(), tinta.alfa(0.8));
        d.dir(10.0);
        if d.l > 360.0 {
            let a = d.dir(150.0);
            q.d.texto(a, &i.ex().artista, &E13, tinta.alfa(0.8));
            d.dir(10.0);
        }
        if self.renomeando_este(i) {
            return self.campo_nome(q, c, ret(d.x - 8.0, r.y + 5.0, d.l, r.a - 10.0), false);
        }
        let nome = if i.ex().titulo.is_empty() { i.visivel(false) } else { &i.ex().titulo };
        q.d.texto(d, nome, &if esta { E14.forte() } else { E14.meio() }, if esta { destaque } else { tinta });
    }

    // Vídeo e cartões ------------------------------------------------------------------------------------------------
    fn video(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let (s, _) = self.toque(q, c, pos, i, r, f32::MAX);
        let v = ret(r.x, r.y, r.l, r.l * 9.0 / 16.0);
        self.quadro_grande(q, c, i, &s, v);
        if i.ex().dur.is_some() {
            chip(q, v, &i.ex().dur.map(duracao).unwrap_or_default(), false);
        }
        let n = ret(r.x + 2.0, v.base() + 8.0, r.l - 4.0, 20.0);
        if self.renomeando_este(i) {
            return self.campo_nome(q, c, ret(r.x, v.base() + 4.0, r.l, 30.0), false);
        }
        q.d.texto(n, &encurtar(q.d, i.visivel(self.gosto.extensoes), &E14.forte(), n.l), &E14.forte(), if i.sel { q.t.destaque } else { q.t.texto });
        q.d.texto(ret(n.x, n.base(), n.l, 18.0), &format!("{} · {}", self.relogio.escrever(i.modif), tamanho(i.tam)), &E13, q.t.fraco);
    }
    /// Imagem de cartão: enche o espaço, com um zoom leve ao apontar e contorno quando escolhida.
    fn quadro_grande(&mut self, q: &mut Quadro, c: &Cena, i: &Item, s: &Resposta, v: Ret) {
        let raio = q.t.raio(10.0);
        let z = q.mola(id((s.id, "z")), if s.sobre { 1.05 } else { 1.0 }, LENTA);
        match self.mini(i, i.onde(&c.base), v.l.max(v.a)) {
            Some(m) if matches!(i.tipo, Tipo::Imagem | Tipo::Video | Tipo::Musica) => {
                q.d.camada(v, raio, 1.0);
                q.d.imagem(&m, v.escalar(z), Ajuste::Cobrir, 0.0, 1.0);
                q.d.fim_camada();
            }
            Some(m) => {
                q.d.camada(v, raio, 1.0);
                q.d.ret(v, q.t.campo);
                let icone = matches!(i.tipo, Tipo::App | Tipo::Fonte) || i.atalho();
                // Documentos mostram o alto da página, que é o que se reconhece.
                let f = if icone { v.centro(64.0, 64.0) } else { ret(v.x + v.l * 0.18, v.y + 14.0, v.l * 0.64, v.l * 0.9) };
                q.d.imagem(&m, f.escalar(z), if icone { Ajuste::Caber } else { Ajuste::Cobrir }, 4.0, 1.0);
                q.d.fim_camada();
            }
            None => {
                q.d.caixa(v, raio, q.t.campo);
                i.tipo.desenhar(q.d, v.centro(56.0 * z, 56.0 * z), None, 0.0);
            }
        }
        if i.tipo == Tipo::Video {
            selo_tocar(q, v.meio(), 18.0 * z);
        }
        if i.sel {
            q.d.contorno(v.recuar(-5.0), raio + 5.0, q.t.destaque, 3.0);
        } else {
            q.marca_foco(&Resposta { ret: v, ..*s }, raio);
            self.marca_cursor(q, c, i, v.recuar(-3.0), raio + 3.0);
        }
    }
    fn cartao(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let (s, _) = self.toque(q, c, pos, i, r, f32::MAX);
        let v = ret(r.x, r.y, r.l, r.a - 32.0);
        self.quadro_grande(q, c, i, &s, v);
        let n = ret(r.x + 2.0, v.base() + 8.0, r.l - 4.0, 20.0);
        if self.renomeando_este(i) {
            return self.campo_nome(q, c, ret(r.x, v.base() + 4.0, r.l, 28.0), false);
        }
        q.d.texto(
            n,
            &encurtar(q.d, i.visivel(self.gosto.extensoes), &E14, n.l),
            &if i.sel { E14.forte() } else { E14 },
            if i.sel { q.t.destaque } else { q.t.texto },
        );
        q.dica(&s, &i.onde(&c.base).to_string_lossy());
    }
    fn fixada(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let (s, solta) = self.toque(q, c, pos, i, r, f32::MAX);
        let raio = q.t.raio(10.0);
        let g = q.liga(id((s.id, "g")), s.sobre || solta, FIRME);
        q.d.caixa(r, raio, if i.sel { q.t.ativo } else { q.t.sobre.alfa(q.t.sobre.a * g) });
        if solta {
            q.d.contorno(r, raio, q.t.destaque, 2.0);
        }
        q.marca_foco(&s, raio);
        self.marca_cursor(q, c, i, r, raio);
        let e = q.mola(
            id((s.id, "e")),
            if s.segura {
                0.92
            } else if s.sobre || solta {
                1.08
            } else {
                1.0
            },
            SALTO,
        );
        let abre = q.liga(id((s.id, "tampa")), s.sobre || solta, SALTO);
        let (cor, escura) = conhecida(&i.onde(&c.base)).map_or((AMARELO, Cor::hex(0xd6ac00)), |k| (k.cor, k.escura));
        pasta_grande(q.d, ret(r.meio().0 - 36.0, r.y + 12.0, 72.0, 56.0).escalar(e), cor, escura, abre);
        q.d.texto(ret(r.x + 6.0, r.base() - 30.0, r.l - 12.0, 22.0), &encurtar(q.d, &i.nome, &E14, r.l - 12.0), &E14.centro(), q.t.texto);
    }

    // Disco ----------------------------------------------------------------------------------------------------------
    fn disco(&mut self, q: &mut Quadro, c: &mut Cena, pos: usize, i: &Item, r: Ret) {
        let raiz = i.caminho.as_deref().unwrap_or_default().to_string();
        let (s, solta) = self.toque(q, c, pos, i, r, f32::MAX);
        let raio = q.t.raio(10.0);
        let g = q.liga(id((s.id, "g")), s.sobre && !i.sel, FIRME);
        q.d.caixa(r, raio, if i.sel { q.t.ativo } else { q.t.sobre.alfa(q.t.sobre.a * g * 0.7) });
        if solta {
            q.d.contorno(r, raio, q.t.destaque, 2.0);
        }
        q.marca_foco(&s, raio);
        self.marca_cursor(q, c, i, r, raio);
        let mut d = r.recuar_xy(12.0, 0.0);
        d.topo(10.0);
        let mut t = d.topo(28.0);
        let info = self.discos.iter().find(|x| x.raiz == raiz).cloned();
        if info.as_ref().is_some_and(|d| d.solto) {
            let b = t.dir(32.0).centro(32.0, 32.0);
            if q.botao_icone(id((s.id, "ejetar")), b, EJETAR, t!("Eject"), false).clicou {
                c.toques.push(Toque::Faz(Acao::Ejetar(raiz.clone())));
            }
        }
        let e20 = Estilo::novo(20.0).forte();
        let ln = q.d.largura(&i.nome, &e20).ceil() + 1.0;
        let n = t.esq(ln.min(t.l));
        q.d.texto(n, &i.nome, &e20, q.t.texto);
        t.esq(12.0);
        let Some((total, livre)) = i.ex().espaco.filter(|e| e.0 > 0) else {
            q.d.texto(t, t!("No disc"), &E14, q.t.fraco);
            return;
        };
        let ocupado = total.saturating_sub(livre);
        q.d.texto(ret(t.x, t.y + 1.0, t.l, t.a), &tf!("{} free of {}"; tamanho(livre), tamanho(total)), &E14, q.t.fraco);
        d.topo(12.0);
        let barra = d.topo(46.0);
        let uso = self.usos.get(&raiz).cloned();
        let medindo = self.medindo(&raiz);
        let mut partes: Vec<(&str, Cor, u64)> = match &uso {
            Some(u) => PARTES.iter().zip(u.ajustado(ocupado)).map(|((n, c), v)| (t!(*n), *c, v)).filter(|p| p.2 > total / 2000).collect(),
            None => vec![],
        };
        partes.sort_by_key(|p| std::cmp::Reverse(p.2));
        let contado: u64 = partes.iter().map(|p| p.2).sum();
        if contado < ocupado && (uso.is_none() || medindo) {
            partes.push((if medindo { t!("Counting") } else { t!("Used") }, Cor::hex(0x77778a), ocupado - contado));
        }
        partes.push((t!("Free"), TRILHA, livre));
        let vao = 3.0;
        let min = 6.0;
        let n = partes.len() as f32;
        let util = barra.l - vao * (n - 1.0) - min * n;
        let nasce = q.mola_de(id((s.id, "nasce")), 0.0, 1.0, LENTA).clamp(0.0, 1.0);
        let mut x = barra.x;
        for (nome, cor, v) in &partes {
            let alvo = min + util * (*v as f32 / total as f32);
            let l = q.mola_de(id((s.id, *nome)), min, alvo, LENTA) * if *nome == t!("Free") { 1.0 } else { nasce };
            let l = l.min(barra.direita() - x).max(0.0);
            q.d.caixa(ret(x, barra.y, l, barra.a), q.t.raio(6.0), *cor);
            x += l + vao;
        }
        d.topo(12.0);
        let mut lx = d.x;
        let mut ly = d.y;
        for (nome, cor, v) in &partes {
            let t = format!("{nome} ");
            let k = tamanho(*v);
            let (l1, l2) = (q.d.largura(&t, &E13.forte()), q.d.largura(&k, &E13));
            let l = 17.0 + l1 + 3.0 + l2;
            if lx + l > d.direita() && lx > d.x {
                lx = d.x;
                ly += 24.0;
                if ly + 18.0 > r.base() {
                    break;
                }
            }
            q.d.caixa(ret(lx, ly + 4.0, 10.0, 10.0), 3.0, *cor);
            q.d.texto(ret(lx + 17.0, ly, l1 + 2.0, 18.0), &t, &E13.forte(), q.t.texto);
            q.d.texto(ret(lx + 20.0 + l1, ly, l2 + 2.0, 18.0), &k, &E13, q.t.fraco);
            lx += l + 20.0;
        }
        if medindo {
            let r = ret(lx, ly, 22.0, 18.0);
            espera(q, r, 15.0, q.t.destaque);
        }
    }
}
/// "Viagem" em vez do endereço inteiro; a dica mostra o resto.
fn pasta_curta(p: &str) -> String {
    if p.is_empty() {
        return String::new();
    }
    Local::Pasta(p.into()).nome()
}
fn selo_tocar(q: &Quadro, (x, y): (f32, f32), raio: f32) {
    q.d.circulo((x, y), raio, Cor::hex(0x0c0c0f).alfa(0.78));
    let t = raio * 0.46;
    q.d.poligono(&[(x - t * 0.7, y - t), (x + t, y), (x - t * 0.7, y + t)], BRANCO);
}
/// Duração no canto de um vídeo.
fn chip(q: &Quadro, v: Ret, t: &str, com_seta: bool) {
    let s = if com_seta { 12.0 } else { 0.0 };
    let l = q.d.largura(t, &E12.meio()) + 14.0 + s;
    if (t.is_empty() && !com_seta) || l > v.l - 12.0 {
        return;
    }
    let b = ret(v.direita() - l - 8.0, v.base() - 30.0, l, 21.0);
    q.d.caixa(b, 5.0, Cor::hex(0x0c0c0f).alfa(0.88));
    if com_seta {
        let (x, y) = (b.x + 7.0, b.meio().1);
        q.d.poligono(&[(x, y - 4.0), (x + 7.0, y), (x, y + 4.0)], BRANCO);
    }
    q.d.texto(ret(b.x + 7.0 + s, b.y, b.l - 14.0 - s + 1.0, b.a), t, &E12.meio(), BRANCO);
}
