//! A lista de itens de um lugar: ordem, grupos e seleção. Só lógica, sem tela e sem disco.
use super::{enderecos::igualado, itens::*};
pub use winshell::procura::{comeca, contem, simples};
use std::{
    cell::Cell,
    cmp::Ordering,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Como o lugar aparece. O automático escolhe uma destas pelo conteúdo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Forma {
    Inicio,
    Detalhes,
    Datas,
    Fotos,
    Album,
    Videos,
    Discos,
    Grade,
    Rede,
    Lixeira,
}
/// O que você escolheu no menu de visão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Visao {
    #[default]
    Automatica,
    Lista,
    Grade,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ordem {
    #[default]
    Nome,
    Data,
    Tamanho,
    Tipo,
    /// Site de onde veio, pasta original ou pasta do resultado.
    Origem,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agrupar {
    Nada,
    Data,
    Tipo,
    Tamanho,
}
/// O desenho de cada item de um grupo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Celula {
    Linha,
    Grade,
    Foto,
    Faixa,
    Video,
    Cartao,
    Fixada,
    Disco,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topo {
    Nada,
    /// Pequeno e na cor de destaque, dentro da lista.
    Pequeno,
    Medio,
    Grande,
    /// Capa, nome do álbum e botões de tocar.
    Album,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Grupo {
    pub titulo: String,
    pub nota: String,
    pub ini: usize,
    pub n: usize,
    pub celula: Celula,
    pub topo: Topo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Modo {
    pub forma: Forma,
    pub ordem: Ordem,
    pub desc: bool,
    /// `None`: o que a forma pede.
    pub agrupar: Option<Agrupar>,
    pub ocultos: bool,
    /// Imagens em grade no meio de uma lista.
    pub misto: bool,
    /// Já sem acentos e em minúsculas.
    pub filtro: String,
}

#[derive(Default)]
pub struct Lista {
    pub itens: Vec<Item>,
    /// Posições em `itens`, na ordem em que aparecem.
    pub ordem: Vec<u32>,
    pub grupos: Vec<Grupo>,
    pub cursor: Option<u32>,
    ancora: Option<u32>,
    /// Quem herdou o lugar do cursor quando o item dele saiu: a próxima seta parte daqui.
    vaga: Option<u32>,
    proximo: u32,
    /// Quantos ficaram de fora por estarem ocultos.
    pub escondidos: usize,
    /// Contas da seleção e do conteúdo, refeitas só depois de uma mudança: a tela pergunta várias vezes por quadro.
    conta: Cell<Option<Conta>>,
    /// Onde o cursor estava da última vez: quase sempre continua lá.
    palpite: Cell<usize>,
    /// Nomes que já saíram da tela e ainda estão no disco, e se o disco já disse que sumiram.
    no_disco: HashMap<String, bool>,
    /// Chegou algo que só dá para entender quando eles assentarem.
    reler: bool,
    /// Enquanto a pasta é lida: os nomes de que o disco já avisou. O aviso é mais novo que a leitura, e vale sobre ela.
    avisados: Option<HashSet<String>>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Conta {
    pub escolhidos: usize,
    pub bytes: u64,
    /// Pastas escolhidas cujo tamanho ainda não se sabe.
    pub sem_medida: usize,
    pub pastas_escolhidas: usize,
    primeiro: Option<usize>,
    pub pastas: usize,
    pub bytes_todos: u64,
}

/// Minúsculas e sem acentos: "Ação" vira "acao", para achar sem precisar digitar igual.
/// Os dezesseis primeiros bytes da chave, na mesma ordem dela.
fn comeco(c: &[u8]) -> u128 {
    let mut b = [0u8; 16];
    let n = c.len().min(16);
    b[..n].copy_from_slice(&c[..n]);
    u128::from_be_bytes(b)
}
/// A data que conta para "quando chegou aqui".
fn chegou(i: &Item) -> i64 {
    i.modif.max(i.criado)
}
/// Quando a foto foi tirada; sem essa informação, a data mais antiga do arquivo.
fn tirada(i: &Item) -> i64 {
    let e = i.ex();
    if e.quando > 0 {
        e.quando
    } else if i.criado > 0 {
        i.modif.min(i.criado)
    } else {
        i.modif
    }
}

impl Lista {
    pub fn len(&self) -> usize {
        self.ordem.len()
    }
    pub fn vazia(&self) -> bool {
        self.ordem.is_empty()
    }
    pub fn em(&self, pos: usize) -> Option<&Item> {
        self.itens.get(*self.ordem.get(pos)? as usize)
    }
    pub fn pos(&self, id: u32) -> Option<usize> {
        if self.em(self.palpite.get()).is_some_and(|i| i.id == id) {
            return Some(self.palpite.get());
        }
        let p = self.ordem.iter().position(|i| self.itens[*i as usize].id == id)?;
        self.palpite.set(p);
        Some(p)
    }
    pub fn pos_cursor(&self) -> Option<usize> {
        self.cursor.and_then(|c| self.pos(c))
    }
    /// De onde as setas partem: o cursor ou, se o item dele saiu, quem ficou no lugar.
    pub fn lugar(&self) -> Option<usize> {
        self.pos_cursor().or_else(|| self.vaga.and_then(|v| self.pos(v)))
    }
    pub fn grupo_de(&self, pos: usize) -> Option<usize> {
        self.grupos.iter().position(|g| pos >= g.ini && pos < g.ini + g.n)
    }

    // Conteúdo -------------------------------------------------------------------------------------------------------
    /// Começa uma leitura da pasta. O fim dela é `trocar` ou `acabou_de_ler`.
    pub fn vai_ler(&mut self) {
        self.avisados = Some(HashSet::new());
    }
    pub fn acabou_de_ler(&mut self) {
        self.avisados = None;
    }
    pub fn receber(&mut self, lote: Vec<Item>) {
        self.conta.set(None);
        self.itens.reserve(lote.len());
        for mut i in lote {
            if self.avisados.as_ref().is_some_and(|a| a.contains(&i.nome)) {
                continue;
            }
            self.proximo += 1;
            i.id = self.proximo;
            self.itens.push(i);
        }
    }
    /// Troca tudo, mantendo a seleção e o que já se sabia de quem continua aqui.
    pub fn trocar(&mut self, novos: Vec<Item>) {
        if !self.no_disco.is_empty() {
            self.reler = true;
            return;
        }
        self.conta.set(None);
        let ordem = self.ids();
        let avisados = self.avisados.take().unwrap_or_default();
        let velhos = std::mem::take(&mut self.itens);
        let mapa: HashMap<(&str, Option<&str>), &Item> = velhos.iter().map(|i| ((i.nome.as_str(), i.caminho.as_deref()), i)).collect();
        let mut v = Vec::with_capacity(novos.len());
        for mut n in novos.into_iter().filter(|n| !avisados.contains(&n.nome)) {
            let velho = mapa.get(&(n.nome.as_str(), n.caminho.as_deref())).copied();
            match velho {
                Some(a) => herdar(&mut n, a),
                None => {
                    self.proximo += 1;
                    n.id = self.proximo;
                }
            }
            v.push(n);
        }
        drop(mapa);
        v.extend(velhos.into_iter().filter(|i| avisados.contains(&i.nome)));
        self.itens = v;
        self.reapontar(&ordem);
    }
    fn ids(&self) -> Vec<u32> {
        self.ordem.iter().map(|i| self.itens[*i as usize].id).collect()
    }
    /// A ordem guarda posições em `itens`: quando eles saem do lugar ela é refeita na mesma hora, porque teclas e
    /// menus consultam a lista antes de ela ser arrumada de novo.
    fn reapontar(&mut self, ids: &[u32]) {
        let onde: HashMap<u32, u32> = self.itens.iter().enumerate().map(|(p, i)| (i.id, p as u32)).collect();
        self.ordem = ids.iter().filter_map(|i| onde.get(i).copied()).collect();
        self.passar_o_lugar(ids);
    }
    /// O cursor não fica em quem saiu. O lugar passa ao vizinho: o seguinte na ordem de antes ou, no fim dela, o anterior.
    fn passar_o_lugar(&mut self, antes: &[u32]) {
        let Some(c) = self.cursor.or(self.vaga).filter(|c| self.pos(*c).is_none()) else { return };
        let tem: HashSet<u32> = self.ids().into_iter().collect();
        self.cursor = None;
        self.vaga = antes.iter().position(|i| *i == c).and_then(|p| {
            let (acima, abaixo) = antes.split_at(p);
            abaixo.iter().chain(acima.iter().rev()).copied().find(|i| tem.contains(i))
        });
    }
    /// Aplica avisos de mudança: `None` é "sumiu". Devolve se algo mudou.
    pub fn mudar(&mut self, mut mudancas: Vec<(String, Option<Item>)>) -> bool {
        // Do nome velho de quem está mudando a lista já não fala: o arquivo apareceria duas vezes, com os dois nomes.
        mudancas.retain(|(nome, novo)| match (self.no_disco.get_mut(nome), novo) {
            (Some(sumiu), None) => {
                *sumiu = true;
                false
            }
            (Some(_), Some(i)) if i.nome == *nome => {
                self.reler = true;
                false
            }
            _ => true,
        });
        if let Some(a) = &mut self.avisados {
            a.extend(mudancas.iter().flat_map(|(n, i)| [n.clone(), i.as_ref().map_or_else(|| n.clone(), |i| i.nome.clone())]));
        }
        // Uma passada só acha todos os citados, pelo nome do aviso e pelo nome que o arquivo tem agora.
        let citados: HashSet<&str> = mudancas.iter().flat_map(|(n, i)| [n.as_str(), i.as_ref().map_or(n, |i| &i.nome)]).collect();
        let mut onde: HashMap<String, usize> =
            self.itens.iter().enumerate().filter(|(_, x)| citados.contains(x.nome.as_str())).map(|(k, x)| (x.nome.clone(), k)).collect();
        let mut fora = HashSet::new();
        let mut mudou = false;
        for (nome, novo) in mudancas {
            let Some(mut n) = novo else {
                fora.extend(onde.get(&nome));
                continue;
            };
            let atual = onde.get(&n.nome).copied();
            // Só as maiúsculas mudaram: o nome velho ainda acha o arquivo. É o mesmo item, e o que já tinha o nome novo é repetido.
            let velho = if nome == n.nome { None } else { onde.remove(&nome) };
            if velho.is_some() {
                fora.extend(atual);
            }
            let Some(k) = velho.or(atual) else {
                self.proximo += 1;
                n.id = self.proximo;
                onde.insert(n.nome.clone(), self.itens.len());
                self.itens.push(n);
                mudou = true;
                continue;
            };
            fora.remove(&k);
            onde.insert(n.nome.clone(), k);
            let x = &self.itens[k];
            if n.tam != x.tam || n.modif != x.modif || n.atrib != x.atrib || n.nome != x.nome {
                herdar(&mut n, x);
                self.itens[k] = n;
                mudou = true;
            }
        }
        self.conta.set(None);
        mudou |= !fora.is_empty();
        self.tirar_posicoes(&fora);
        mudou
    }
    fn tirar_posicoes(&mut self, fora: &HashSet<usize>) {
        if fora.is_empty() {
            return;
        }
        self.conta.set(None);
        let ordem = self.ids();
        let mut i = 0;
        self.itens.retain(|_| {
            i += 1;
            !fora.contains(&(i - 1))
        });
        self.reapontar(&ordem);
    }
    /// Um tamanho de pasta chegou. Devolve se é de alguém daqui.
    pub fn por_tamanho(&mut self, serve: impl Fn(&Item) -> bool, o: super::tamanhos::Ocupa) -> bool {
        let Some(i) = self.itens.iter_mut().find(|i| i.pasta && serve(i)) else { return false };
        i.extra.get_or_insert_default().ocupa = Some(o);
        self.conta.set(None);
        true
    }
    pub fn limpar(&mut self) {
        *self = Lista { proximo: self.proximo, ..Default::default() };
    }

    /// Refaz a ordem e os grupos. Chame depois de mudar os itens ou o modo.
    pub fn arrumar(&mut self, m: &Modo, r: &Relogio) {
        self.conta.set(None);
        let itens = &self.itens;
        let mut v: Vec<u32> = Vec::with_capacity(itens.len());
        self.escondidos = 0;
        for (i, x) in itens.iter().enumerate() {
            if !m.ocultos && x.oculto() && !matches!(m.forma, Forma::Discos | Forma::Lixeira | Forma::Inicio) {
                self.escondidos += 1;
                continue;
            }
            if !m.filtro.is_empty() && !contem(&x.nome, &m.filtro) {
                continue;
            }
            v.push(i as u32);
        }
        let nome = |a: &Item, b: &Item| a.chave.cmp(&b.chave).then_with(|| a.nome.cmp(&b.nome));
        let vira = |o: Ordering| if m.desc { o.reverse() } else { o };
        let data = |i: &Item| match m.forma {
            Forma::Datas => chegou(i),
            Forma::Fotos => tirada(i),
            Forma::Lixeira => i.ex().quando,
            _ => i.modif,
        };
        let comum = |a: &Item, b: &Item| match m.ordem {
            Ordem::Nome => vira(nome(a, b)),
            Ordem::Data => vira(data(a).cmp(&data(b))).then_with(|| nome(a, b)),
            Ordem::Tamanho => vira(peso(a).cmp(&peso(b))).then_with(|| nome(a, b)),
            Ordem::Tipo => vira(a.tipo.cmp(&b.tipo)).then_with(|| nome(a, b)),
            Ordem::Origem => vira(origem(a).cmp(&origem(b))).then_with(|| nome(a, b)),
        };
        let it = |i: &u32| &itens[*i as usize];
        let mut misto = false;
        let em_grade = |i: &Item| i.tipo == Tipo::Imagem && !i.pasta && !i.baixando();
        // Cada item ganha a chave do seu grupo; dentro do grupo vale a ordem escolhida.
        let (dentro, topo, celula): (Box<dyn Fn(&Item) -> (u32, String)>, Topo, Celula) = match (m.forma, m.agrupar) {
            (Forma::Inicio, _) => {
                (Box::new(|i| if i.pasta { (1, t!("Pinned").into()) } else { (0, t!("Pick up where you left off").into()) }), Topo::Medio, Celula::Cartao)
            }
            (Forma::Discos, _) => (Box::new(|i| if i.tipo == Tipo::Disco { (0, String::new()) } else { (1, t!("Devices").into()) }), Topo::Medio, Celula::Disco),
            (Forma::Fotos, None | Some(Agrupar::Data)) => (
                Box::new(|i| {
                    if i.pasta {
                        (0, String::new())
                    } else if i.tipo != Tipo::Imagem && i.tipo != Tipo::Video {
                        (u32::MAX, t!("Other files").into())
                    } else {
                        let d = local(tirada(i));
                        (200_000 - (d.ano as u32 * 12 + d.mes as u32), mes_por_extenso(d.ano, d.mes))
                    }
                }),
                Topo::Grande,
                Celula::Foto,
            ),
            (Forma::Fotos, _) => (
                Box::new(|i| {
                    if i.pasta {
                        (0, String::new())
                    } else if i.tipo != Tipo::Imagem && i.tipo != Tipo::Video {
                        (2, t!("Other files").into())
                    } else {
                        (1, String::new())
                    }
                }),
                Topo::Grande,
                Celula::Foto,
            ),
            (Forma::Videos, _) => (
                Box::new(|i| {
                    if i.pasta {
                        (0, String::new())
                    } else if i.tipo != Tipo::Video {
                        (2, t!("Other files").into())
                    } else {
                        (1, String::new())
                    }
                }),
                Topo::Grande,
                Celula::Video,
            ),
            (Forma::Album, _) => (
                Box::new(|i| {
                    if i.pasta {
                        (0, String::new())
                    } else if i.tipo != Tipo::Musica {
                        (2, t!("Other files").into())
                    } else {
                        (1, i.ex().album.clone())
                    }
                }),
                Topo::Album,
                Celula::Faixa,
            ),
            (f, a) => {
                misto = m.misto && itens.iter().any(em_grade);
                let cel = if f == Forma::Grade || f == Forma::Rede { Celula::Grade } else { Celula::Linha };
                let r = *r;
                let quando = move |i: &Item| match f {
                    Forma::Lixeira => i.ex().quando,
                    Forma::Datas => chegou(i),
                    _ => i.modif,
                };
                match a.unwrap_or(if f == Forma::Datas { Agrupar::Data } else { Agrupar::Nada }) {
                    Agrupar::Nada => (Box::new(|_| (0, String::new())), Topo::Nada, cel),
                    Agrupar::Data => (Box::new(move |i| r.grupo(quando(i))), Topo::Pequeno, cel),
                    Agrupar::Tipo => (Box::new(|i| (i.tipo as u32, plural(i.tipo).into())), Topo::Pequeno, cel),
                    Agrupar::Tamanho => (Box::new(|i| if i.pasta { (0, t!("Folders").into()) } else { faixa_de_tamanho(i.tam) }), Topo::Pequeno, cel),
                }
            }
        };
        // As imagens de cada grupo formam uma grade logo depois das linhas dele.
        let dentro = move |i: &Item| {
            let (k, t) = dentro(i);
            match misto {
                false => (k, t),
                true if t.is_empty() && em_grade(i) => (k.saturating_mul(2) + 1, t!("Images").into()),
                true => (k.saturating_mul(2).saturating_add(em_grade(i) as u32), t),
            }
        };
        // Só pela data: o número do grupo sai sem escrever o nome dele.
        let simples = (!misto && topo == Topo::Pequeno && m.agrupar.unwrap_or(Agrupar::Data) == Agrupar::Data).then_some(data);
        let topo = if misto && topo == Topo::Nada { Topo::Medio } else { topo };
        let por_data = m.agrupar == Some(Agrupar::Data) || (m.agrupar.is_none() && m.forma == Forma::Datas);
        let album = m.forma == Forma::Album;
        let inicio = m.forma == Forma::Inicio;
        // Pastas primeiro, menos quando o assunto é a data: ali a mais nova vem antes, seja o que for.
        let pastas = !por_data && !inicio;
        // O que decide a ordem vai junto com o número: quase toda comparação se resolve sem ir buscar o item na memória.
        let ordenar = |v: Vec<u32>| -> Vec<u32> {
            let decide = |i: &Item| match m.ordem {
                Ordem::Nome => comeco(&i.chave),
                Ordem::Data => (data(i) as u64 ^ 1 << 63) as u128,
                Ordem::Tipo => i.tipo as u128,
                Ordem::Tamanho | Ordem::Origem => 0,
            };
            let mut k: Vec<(bool, u128, u32)> = v.iter().map(|i| (pastas && !it(i).pasta, decide(it(i)), *i)).collect();
            k.sort_unstable_by(|a, b| {
                a.0.cmp(&b.0).then_with(|| vira(a.1.cmp(&b.1))).then_with(|| comum(&itens[a.2 as usize], &itens[b.2 as usize])).then_with(|| a.2.cmp(&b.2))
            });
            k.into_iter().map(|k| k.2).collect()
        };
        // O grupo de cada item, quando ele é só um número.
        let mut k: Vec<u32> = vec![];
        // Fixadas, recentes e discos já chegam na ordem certa.
        if inicio || m.forma == Forma::Discos {
            v.sort_by_key(|i| dentro(it(i)).0);
        } else if topo == Topo::Nada {
            v = ordenar(v);
        } else if album {
            v.sort_unstable_by(|a, b| if m.ordem == Ordem::Nome && !m.desc { it(a).ex().faixa.cmp(&it(b).ex().faixa).then_with(|| nome(it(a), it(b))) } else { comum(it(a), it(b)) });
            // Quem não tem álbum fica depois dos álbuns.
            v.sort_by_cached_key(|i| {
                let g = dentro(it(i));
                (g.0, g.1.is_empty(), chave_natural(&g.1))
            });
        } else {
            k = match simples {
                Some(quando) => {
                    let mut meses = Meses::default();
                    itens.iter().map(|i| r.chave(quando(i), &mut meses)).collect()
                }
                None => itens.iter().map(|i| dentro(i).0).collect(),
            };
            // Da data mais antiga para a mais nova, as datas dos grupos também viram. Só elas: nas fotos, as pastas continuam antes
            // dos meses e os outros arquivos depois; e a grade de imagens de um dia continua depois das linhas dele.
            let fotos = m.forma == Forma::Fotos;
            let contra = m.ordem == Ordem::Data && !m.desc && (por_data || fotos && m.agrupar.is_none());
            let grupo = |i: &u32| {
                let k = k[*i as usize];
                let (data, grade) = if misto { (k / 2, k % 2) } else { (k, 0) };
                (fotos && data > 0, fotos && data == u32::MAX, if contra { u32::MAX - data } else { data }, grade)
            };
            // Um monte por grupo, cada um na sua ordem.
            v.sort_by_key(grupo);
            v = v.chunk_by(|a, b| k[*a as usize] == k[*b as usize]).flat_map(|x| ordenar(x.to_vec())).collect();
        }
        // Os itens já estão juntos por grupo: basta ver onde a chave muda.
        let mut g: Vec<Grupo> = vec![];
        let mut atual: Option<(u32, String)> = None;
        // Escrever o nome do mês de cada um dos milhares de itens custava mais do que ordenar.
        let mesmo = |a: u32, b: u32| k.get(a as usize).is_some_and(|x| k.get(b as usize) == Some(x));
        if topo == Topo::Nada {
            if !v.is_empty() {
                g.push(Grupo { titulo: String::new(), nota: String::new(), ini: 0, n: v.len(), celula, topo });
            }
        } else {
            for (p, i) in v.iter().enumerate() {
                let x = it(i);
                if p > 0 && mesmo(v[p - 1], *i) {
                    if let Some(u) = g.last_mut() {
                        u.n += 1;
                    }
                    continue;
                }
                let c = dentro(x);
                // O mesmo álbum pode vir escrito com maiúsculas diferentes em cada faixa.
                if atual.as_ref().is_some_and(|a| *a == c || album && a.0 == c.0 && chave_natural(&a.1) == chave_natural(&c.1)) {
                    if let Some(u) = g.last_mut() {
                        u.n += 1;
                    }
                    continue;
                }
                let cel = match m.forma {
                    Forma::Inicio if x.pasta => Celula::Fixada,
                    Forma::Discos if x.tipo != Tipo::Disco => Celula::Grade,
                    _ if misto && em_grade(x) => Celula::Foto,
                    Forma::Fotos | Forma::Videos | Forma::Album if x.pasta => Celula::Linha,
                    Forma::Fotos | Forma::Videos | Forma::Album if c.1 == t!("Other files") => Celula::Linha,
                    _ => celula,
                };
                let t = if cel == Celula::Faixa {
                    Topo::Album
                } else if c.1.is_empty() {
                    Topo::Nada
                } else if topo == Topo::Album || c.1 == t!("Other files") {
                    Topo::Medio
                } else {
                    topo
                };
                g.push(Grupo { titulo: c.1.clone(), nota: String::new(), ini: p, n: 1, celula: cel, topo: t });
                atual = Some(c);
            }
        }
        if misto {
            // A mesma data não se repete em cima da grade.
            for k in (1..g.len()).rev() {
                if g[k].titulo == g[k - 1].titulo {
                    (g[k].titulo, g[k].topo) = (String::new(), Topo::Nada);
                }
            }
        }
        for x in &mut g {
            x.nota = match x.celula {
                Celula::Foto if misto => {
                    if x.titulo == t!("Images") { milhar(x.n as u64) } else { String::new() }
                }
                Celula::Foto => {
                    if x.n == 1 {
                        t!("1 photo").into()
                    } else {
                        tf!("{} photos"; milhar(x.n as u64))
                    }
                }
                _ => String::new(),
            };
        }
        let saiu = self.cursor.or(self.vaga).is_some_and(|c| !v.iter().any(|i| it(i).id == c));
        let antes = if saiu { self.ids() } else { vec![] };
        self.ordem = v;
        self.grupos = g;
        if saiu {
            self.passar_o_lugar(&antes);
        }
        // O que saiu da vista não pode continuar escolhido: uma ação pegaria um item que você não vê.
        if self.ordem.len() < self.itens.len() {
            let mut ve = vec![false; self.itens.len()];
            for i in &self.ordem {
                ve[*i as usize] = true;
            }
            for (i, x) in self.itens.iter_mut().enumerate() {
                x.sel &= ve[i];
            }
        }
    }

    // Seleção --------------------------------------------------------------------------------------------------------
    pub fn escolhidos(&self) -> Vec<usize> {
        (0..self.ordem.len()).filter(|p| self.itens[self.ordem[*p] as usize].sel).collect()
    }
    /// Quantos e o tamanho total dos arquivos.
    pub fn resumo(&self) -> (usize, u64) {
        let c = self.conta();
        (c.escolhidos, c.bytes)
    }
    /// O item que a prévia mostra: o do cursor, se estiver escolhido, ou o único escolhido.
    pub fn atual(&self) -> Option<usize> {
        if let Some(p) = self.pos_cursor() {
            if self.em(p).is_some_and(|i| i.sel) {
                return Some(p);
            }
        }
        self.conta().primeiro
    }
    pub fn conta(&self) -> Conta {
        if let Some(c) = self.conta.get() {
            return c;
        }
        let mut c = Conta::default();
        for (p, i) in self.ordem.iter().map(|i| &self.itens[*i as usize]).enumerate() {
            c.pastas += i.pasta as usize;
            c.bytes_todos += i.tam;
            if i.sel {
                c.escolhidos += 1;
                let o = i.ex().ocupa.filter(|o| o.certo && !o.negado);
                c.bytes += if i.pasta { o.map_or(0, |o| o.bytes) } else { i.tam };
                c.sem_medida += (i.pasta && o.is_none()) as usize;
                c.pastas_escolhidas += i.pasta as usize;
                c.primeiro.get_or_insert(p);
            }
        }
        self.conta.set(Some(c));
        c
    }
    pub fn nenhum(&mut self) {
        self.conta.set(None);
        for i in &mut self.itens {
            i.sel = false;
        }
    }
    pub fn todos(&mut self) {
        self.conta.set(None);
        for i in &self.ordem {
            self.itens[*i as usize].sel = true;
        }
        if self.cursor.is_none() {
            self.cursor = self.em(0).map(|i| i.id);
        }
    }
    fn id_em(&self, pos: usize) -> Option<u32> {
        self.em(pos).map(|i| i.id)
    }
    fn por(&mut self, pos: usize, sim: bool) {
        self.conta.set(None);
        if let Some(i) = self.ordem.get(pos) {
            self.itens[*i as usize].sel = sim;
        }
    }
    pub fn so(&mut self, pos: usize) {
        self.nenhum();
        self.por(pos, true);
        self.cursor = self.id_em(pos);
        self.ancora = self.cursor;
    }
    fn faixa(&mut self, ate: usize, soma: bool) {
        // Sem a âncora na lista, a faixa nasce do cursor ou daqui mesmo.
        let de = self.ancora.and_then(|a| self.pos(a)).or_else(|| self.pos_cursor()).unwrap_or(ate);
        self.ancora = self.id_em(de);
        if !soma {
            self.nenhum();
        }
        for p in de.min(ate)..=de.max(ate) {
            self.por(p, true);
        }
        self.cursor = self.id_em(ate);
    }
    /// Clique com Ctrl e Shift, como no Explorer.
    pub fn clicar(&mut self, pos: usize, ctrl: bool, shift: bool) {
        if shift {
            self.faixa(pos, ctrl);
        } else if ctrl {
            let s = self.em(pos).is_some_and(|i| i.sel);
            self.por(pos, !s);
            self.cursor = self.id_em(pos);
            self.ancora = self.cursor;
        } else {
            self.so(pos);
        }
    }
    /// Seta, Home, End: com Shift estende; com Ctrl anda sem escolher.
    pub fn andar(&mut self, pos: usize, ctrl: bool, shift: bool) {
        if pos >= self.len() {
            return;
        }
        if shift {
            self.faixa(pos, ctrl);
        } else if ctrl {
            self.cursor = self.id_em(pos);
        } else {
            self.so(pos);
        }
    }
    /// Escolhe estas posições; com `soma`, junto das que já estavam em `antes`.
    pub fn marcar(&mut self, posicoes: &[usize], antes: &[u32]) {
        self.conta.set(None);
        let antes: HashSet<u32> = antes.iter().copied().collect();
        for i in &mut self.itens {
            i.sel = antes.contains(&i.id);
        }
        for p in posicoes {
            self.por(*p, true);
        }
        if let Some(p) = posicoes.last() {
            self.cursor = self.id_em(*p);
            self.ancora = posicoes.first().and_then(|p| self.id_em(*p));
        }
    }
    /// Escolhe quem tem um destes nomes, a pedido do programa e não da pessoa, e tira de `nomes` quem já apareceu. Com `soma`, junto
    /// dos que já estavam escolhidos. Devolve a primeira posição.
    pub fn escolher_nomes(&mut self, nomes: &mut Vec<String>, soma: bool) -> Option<usize> {
        let mut quer: HashMap<String, bool> = nomes.iter().map(|n| (n.to_lowercase(), false)).collect();
        let mut v = vec![];
        for p in 0..self.len() {
            let Some(achou) = self.em(p).and_then(|i| quer.get_mut(&i.nome.to_lowercase())) else { continue };
            *achou = true;
            v.push(p);
        }
        let um = v.first().copied()?;
        nomes.retain(|n| !quer[&n.to_lowercase()]);
        if !soma {
            self.itens.iter_mut().for_each(|i| i.sel = false);
        }
        for p in v {
            self.por(p, true);
        }
        if !soma || self.cursor.is_none() {
            self.cursor = self.id_em(um);
            self.ancora = self.cursor;
        }
        Some(um)
    }
    /// Os nomes novos valem já, nos próprios itens: continuam escolhidos, com os mesmos números. O endereço ainda é o de antes, porque o
    /// disco só muda daqui a pouco: quem abre, mede ou desenha o arquivo continua achando. Quem encerra é `assentar`.
    pub fn renomear(&mut self, pasta: &Path, novos: &HashMap<&Path, &str>) -> Vec<Renomeado> {
        let mut v = vec![];
        for x in &mut self.itens {
            let onde = x.onde(pasta);
            let Some(novo) = novos.get(&*onde) else { continue };
            let n = Item { caminho: Some(onde.to_string_lossy().into()), ..com_nome(x, novo) };
            let velho = std::mem::replace(x, n);
            if velho.caminho.is_none() {
                self.no_disco.insert(velho.nome.clone(), false);
            }
            v.push(Renomeado { id: velho.id, nome: velho.nome, caminho: velho.caminho });
        }
        v
    }
    /// O Windows terminou: quem tem o endereço (`igualado`) em `feitos` passa para o endereço novo, e quem foi recusado volta ao que era. Devolve se é
    /// preciso ler a pasta de novo.
    pub fn assentar(&mut self, pasta: &Path, v: Vec<Renomeado>, feitos: &HashSet<String>) -> bool {
        let sumiram: HashSet<String> = v.iter().filter_map(|r| self.no_disco.remove_entry(&r.nome)).filter(|e| e.1).map(|e| e.0).collect();
        let mut v: HashMap<u32, Renomeado> = v.into_iter().map(|r| (r.id, r)).collect();
        for x in &mut self.itens {
            let Some(r) = v.remove(&x.id) else { continue };
            let novo = r.caminho.as_ref().map_or_else(|| pasta.join(&x.nome), |c| Path::new(&**c).with_file_name(&x.nome));
            if feitos.contains(&igualado(&novo)) {
                x.caminho = r.caminho.map(|_| novo.to_string_lossy().into());
            } else {
                self.reler |= sumiram.contains(&r.nome);
                *x = Item { caminho: r.caminho, ..com_nome(x, &r.nome) };
            }
        }
        std::mem::take(&mut self.reler)
    }
    /// Em uma lista com endereços inteiros: de onde saiu e para onde foi, ou `None` se não está mais. O que havia dentro de uma pasta vai junto.
    /// Devolve se algo mudou.
    pub fn seguir<'a>(&mut self, foram: impl Iterator<Item = (&'a Path, Option<&'a Path>)>) -> bool {
        let foram: HashMap<String, Option<&Path>> = foram.map(|(d, p)| (igualado(d), p)).collect();
        if foram.is_empty() {
            return false;
        }
        let (mut fora, mut mudou) = (HashSet::new(), false);
        for (k, x) in self.itens.iter_mut().enumerate() {
            let Some(c) = x.caminho.as_deref().map(PathBuf::from) else { continue };
            let Some((d, para)) = c.ancestors().find_map(|a| foram.get(&igualado(a)).map(|p| (a, *p))) else { continue };
            let Some(para) = para else {
                fora.insert(k);
                continue;
            };
            let novo = if d == c { para.to_path_buf() } else { para.join(c.strip_prefix(d).unwrap_or(d)) };
            if let Some(n) = novo.file_name().map(|n| n.to_string_lossy()).filter(|n| *n != x.nome) {
                *x = com_nome(x, &n);
            }
            if let (Some(e), Some(p)) = (&mut x.extra, novo.parent()) {
                e.de = p.to_string_lossy().into_owned();
            }
            x.caminho = Some(novo.to_string_lossy().into());
            mudou = true;
        }
        mudou |= !fora.is_empty();
        self.tirar_posicoes(&fora);
        mudou
    }
    /// Digitar para achar: o próximo nome que começa assim, a partir do cursor. Uma letra repetida passa para o seguinte.
    pub fn achar(&self, t: &str, extensoes: bool) -> Option<usize> {
        let n = self.len();
        if n == 0 || t.is_empty() {
            return None;
        }
        let s = simples(t);
        let igual = {
            let mut c = s.chars();
            let p = c.next();
            s.chars().count() > 1 && c.all(|x| Some(x) == p)
        };
        let (busca, pula) = if igual { (s.chars().take(1).collect::<String>(), 1) } else { (s.clone(), (s.chars().count() == 1) as usize) };
        let de = self.pos_cursor().map_or(0, |p| p + pula);
        (0..n).map(|k| (de + k) % n).find(|p| self.em(*p).is_some_and(|i| comeca(i.visivel(extensoes), &busca)))
    }
}
/// Um item com o nome novo na tela e ainda com o velho no disco: o que ele era.
pub struct Renomeado {
    pub id: u32,
    nome: String,
    caminho: Option<Box<str>>,
}
/// O mesmo item com outro nome: o tipo e a ordem saem dele.
fn com_nome(a: &Item, nome: &str) -> Item {
    let mut n = Item::novo(nome.into(), a.pasta, a.tam, a.modif, a.criado, a.atrib);
    herdar(&mut n, a);
    n.pidl = a.pidl.clone();
    n.ponte = a.ponte;
    if let Some(e) = n.extra.as_mut().filter(|_| n.tipo != a.tipo) {
        e.lido = false;
    }
    n
}
fn herdar(n: &mut Item, a: &Item) {
    n.id = a.id;
    n.sel = a.sel;
    let igual = n.tam == a.tam && n.modif == a.modif;
    if n.extra.is_none() && (igual || n.pasta || !a.ex().origem.is_empty()) {
        // O que já se sabia fica na tela até a leitura nova chegar.
        n.extra = a.extra.clone();
        if let Some(e) = n.extra.as_mut().filter(|_| !igual) {
            e.lido = false;
        }
    }
}
fn peso(i: &Item) -> u64 {
    if i.pasta {
        i.ex().ocupa.map_or(0, |o| o.bytes)
    } else {
        i.tam
    }
}
fn origem(i: &Item) -> String {
    let e = i.ex();
    simples(if e.de.is_empty() { &e.origem } else { &e.de })
}
fn plural(t: Tipo) -> &'static str {
    match t {
        Tipo::Pasta => t!("Folders"),
        Tipo::Documento => t!("Documents"),
        Tipo::Pdf => "PDF",
        Tipo::Planilha => t!("Spreadsheets"),
        Tipo::Apresentacao => t!("Presentations"),
        Tipo::Codigo => t!("Code"),
        Tipo::Imagem => t!("Images"),
        Tipo::Musica => t!("Music"),
        Tipo::Video => t!("Videos"),
        Tipo::Compactado => t!("Archives"),
        Tipo::ImagemDisco => t!("Disk images"),
        Tipo::App => t!("Apps"),
        Tipo::Fonte => t!("Fonts"),
        Tipo::Sistema => t!("System files"),
        Tipo::Disco => t!("Disks"),
        Tipo::Computador => t!("Computers"),
        Tipo::Aparelho => t!("Devices"),
        Tipo::Outro => t!("Others"),
    }
}
fn faixa_de_tamanho(t: u64) -> (u32, String) {
    let (k, n) = match t {
        0 => (6, t!("Empty|files")),
        1..=0xF_FFFF => (5, t!("Up to 1 MB")),
        0x10_0000..=0x63F_FFFF => (4, t!("1 to 100 MB")),
        0x640_0000..=0x3FFF_FFFF => (3, t!("100 MB to 1 GB")),
        _ => (2, t!("Over 1 GB")),
    };
    (k, n.into())
}

/// Escolhe a forma pelo que há na pasta. `conhecida` é o nome da pasta do Windows, se for uma delas.
pub fn forma_do_conteudo(itens: &[Item], conhecida: Option<&str>) -> Forma {
    if conhecida == Some("Downloads") {
        return Forma::Datas;
    }
    let (mut arq, mut img, mut mus, mut vid) = (0usize, 0usize, 0usize, 0usize);
    for i in itens.iter().filter(|i| !i.pasta && !i.oculto()) {
        arq += 1;
        match i.tipo {
            Tipo::Imagem => img += 1,
            Tipo::Musica => mus += 1,
            Tipo::Video => vid += 1,
            _ => {}
        }
    }
    match conhecida {
        Some("Pictures") if img + vid > 0 => return Forma::Fotos,
        Some("Music") if mus > 0 => return Forma::Album,
        Some("Videos") if vid > 0 => return Forma::Videos,
        Some("Pictures" | "Music" | "Videos") if arq == 0 && !itens.is_empty() => return Forma::Detalhes,
        _ => {}
    }
    let maioria = |n: usize, min: usize| n >= min && n * 10 >= arq * 7;
    if maioria(vid, 2) {
        return Forma::Videos;
    }
    if maioria(mus, 2) {
        return Forma::Album;
    }
    if maioria(img, 3) || (img > 1 && maioria(img + vid, 3)) {
        return Forma::Fotos;
    }
    Forma::Detalhes
}

#[cfg(test)]
pub mod testes {
    use super::*;
    fn i(n: &str, tam: u64, modif: i64) -> Item {
        Item::novo(n.trim_end_matches('/').into(), n.ends_with('/'), tam, modif, 0, 0)
    }
    fn modo(f: Forma) -> Modo {
        Modo { forma: f, ordem: Ordem::Nome, desc: false, agrupar: None, ocultos: false, misto: false, filtro: String::new() }
    }
    fn nomes(l: &Lista) -> Vec<String> {
        (0..l.len()).map(|p| l.em(p).unwrap().nome.clone()).collect()
    }
    fn lista(v: Vec<Item>, m: &Modo) -> Lista {
        let mut l = Lista::default();
        l.receber(v);
        l.arrumar(m, &Relogio::novo());
        l
    }
    #[test]
    fn ordena_com_pastas_primeiro() {
        let mut m = modo(Forma::Detalhes);
        let mut l = lista(vec![i("b10.txt", 5, 1), i("b2.txt", 9, 3), i("zeta/", 0, 2), i("Alfa/", 0, 9)], &m);
        assert_eq!(nomes(&l), ["Alfa", "zeta", "b2.txt", "b10.txt"]);
        m.ordem = Ordem::Tamanho;
        m.desc = true;
        l.arrumar(&m, &Relogio::novo());
        assert_eq!(nomes(&l)[2..], ["b2.txt", "b10.txt"]);
        m.ordem = Ordem::Data;
        l.arrumar(&m, &Relogio::novo());
        assert_eq!(nomes(&l), ["Alfa", "zeta", "b2.txt", "b10.txt"]);
        m.filtro = "b1".into();
        l.arrumar(&m, &Relogio::novo());
        assert_eq!(nomes(&l), ["b10.txt"]);
    }
    #[test]
    fn ocultos_ficam_de_fora_e_perdem_a_selecao() {
        let mut m = modo(Forma::Detalhes);
        m.ocultos = true;
        let mut o = i("x.ini", 1, 1);
        o.atrib = 2;
        let mut l = lista(vec![o, i("a", 1, 1)], &m);
        l.todos();
        assert_eq!(l.resumo().0, 2);
        m.ocultos = false;
        l.arrumar(&m, &Relogio::novo());
        assert_eq!((l.len(), l.escondidos, l.resumo().0), (1, 1, 1));
    }
    #[test]
    fn downloads_por_data() {
        let r = Relogio::novo();
        let m = modo(Forma::Datas);
        let mut m = m;
        m.ordem = Ordem::Data;
        m.desc = true;
        let l = lista(vec![i("velho", 1, r.ontem + 5), i("novo", 1, r.hoje + 10), i("pasta/", 0, r.hoje + 5), i("antigo", 1, r.hoje - 400 * DIA)], &m);
        assert_eq!(nomes(&l), ["novo", "pasta", "velho", "antigo"]);
        let g: Vec<_> = l.grupos.iter().map(|g| (g.titulo.as_str(), g.n)).collect();
        assert_eq!(g[..2], [("Hoje", 2), ("Ontem", 1)]);
        assert_eq!(l.grupos.len(), 3);
        assert_eq!(l.grupo_de(2), Some(1));
    }
    #[test]
    fn fotos_e_albuns() {
        let d = agora();
        let mut m = modo(Forma::Fotos);
        m.ordem = Ordem::Data;
        m.desc = true;
        let l = lista(vec![i("a.jpg", 1, d), i("b.jpg", 1, d - 62 * DIA), i("notas.txt", 1, d), i("sub/", 0, d)], &m);
        assert_eq!(
            l.grupos.iter().map(|g| (g.celula, g.n)).collect::<Vec<_>>(),
            [(Celula::Linha, 1), (Celula::Foto, 1), (Celula::Foto, 1), (Celula::Linha, 1)]
        );
        assert_eq!(l.grupos[1].nota, "1 foto");
        let faixa = |n: &str, a: &str, t: u32| {
            let mut x = i(n, 1, d);
            x.extra = Some(Box::new(Extra { album: a.into(), faixa: t, ..Default::default() }));
            x
        };
        let l = lista(vec![faixa("z.mp3", "Mar", 1), faixa("a.mp3", "Mar", 2), faixa("solta.mp3", "", 0), faixa("q.mp3", "Céu", 1)], &modo(Forma::Album));
        assert_eq!(nomes(&l), ["q.mp3", "z.mp3", "a.mp3", "solta.mp3"]);
        assert_eq!(l.grupos.iter().map(|g| g.titulo.as_str()).collect::<Vec<_>>(), ["Céu", "Mar", ""]);
    }
    #[test]
    fn lista_com_as_imagens_em_grade() {
        let mut m = modo(Forma::Detalhes);
        m.misto = true;
        let g = |l: &Lista| l.grupos.iter().map(|g| (g.titulo.clone(), g.celula, g.n, g.topo)).collect::<Vec<_>>();
        let v = || vec![i("b.png", 1, 1), i("sub/", 0, 1), i("a.rs", 1, 1), i("a.jpg", 1, 1)];
        let l = lista(v(), &m);
        assert_eq!(nomes(&l), ["sub", "a.rs", "a.jpg", "b.png"]);
        assert_eq!(g(&l), [("".into(), Celula::Linha, 2, Topo::Nada), ("Imagens".into(), Celula::Foto, 2, Topo::Medio)]);
        assert_eq!(l.grupos[1].nota, "2");
        // Sem imagem nada muda.
        assert_eq!(lista(vec![i("a", 1, 1)], &m).grupos.len(), 1);
        m.forma = Forma::Datas;
        let r = Relogio::novo();
        let l = lista(vec![i("x.png", 1, r.hoje + 5), i("y.zip", 1, r.hoje + 1), i("z.png", 1, r.ontem + 1)], &m);
        let g = g(&l);
        assert_eq!(g[0], ("Hoje".into(), Celula::Linha, 1, Topo::Pequeno));
        assert_eq!(g[1], (String::new(), Celula::Foto, 1, Topo::Nada));
        assert_eq!(g[2], ("Ontem".into(), Celula::Foto, 1, Topo::Pequeno));
    }
    #[test]
    fn pastas_por_tamanho() {
        let mut m = modo(Forma::Detalhes);
        (m.ordem, m.desc) = (Ordem::Tamanho, true);
        let mut l = lista(vec![i("a/", 0, 1), i("b/", 0, 1), i("c", 9, 1)], &m);
        let o = super::super::tamanhos::Ocupa { bytes: 50, certo: true, negado: false };
        assert!(l.por_tamanho(|i| i.nome == "b", o) && !l.por_tamanho(|i| i.nome == "c", o));
        l.arrumar(&m, &Relogio::novo());
        assert_eq!(nomes(&l), ["b", "a", "c"]);
        l.so(0);
        assert_eq!((l.resumo(), l.conta().sem_medida), ((1, 50), 0));
        l.todos();
        assert_eq!((l.resumo(), l.conta().sem_medida), ((3, 59), 1));
    }
    #[test]
    fn selecao() {
        let m = modo(Forma::Detalhes);
        let mut l = lista((0..10).map(|n| i(&format!("{n}"), 2, 1)).collect(), &m);
        l.clicar(2, false, false);
        l.clicar(5, false, true);
        assert_eq!(l.escolhidos(), [2, 3, 4, 5]);
        assert_eq!(l.resumo(), (4, 8));
        l.clicar(1, false, true);
        assert_eq!(l.escolhidos(), [1, 2]);
        l.clicar(8, true, false);
        assert_eq!(l.escolhidos(), [1, 2, 8]);
        l.clicar(2, true, false);
        assert_eq!(l.escolhidos(), [1, 8]);
        l.andar(9, true, false);
        assert_eq!(l.pos_cursor(), Some(9));
        assert_eq!(l.escolhidos(), [1, 8]);
        l.andar(0, false, false);
        assert_eq!(l.escolhidos(), [0]);
        l.andar(99, false, false);
        assert_eq!(l.pos_cursor(), Some(0));
    }
    /// Entre a mudança e a arrumação a lista continua sendo consultada: nada pode apontar para quem já saiu.
    #[test]
    fn encolher_nao_deixa_posicao_velha() {
        let m = modo(Forma::Detalhes);
        let mut l = lista(vec![i("a", 1, 1), i("b", 2, 1), i("c", 4, 1)], &m);
        l.so(2);
        l.trocar(vec![i("c", 4, 1)]);
        assert_eq!((l.len(), l.pos_cursor(), l.atual(), l.resumo()), (1, Some(0), Some(0), (1, 4)));
        l.trocar(vec![]);
        assert_eq!((l.len(), l.pos_cursor(), l.atual(), l.resumo()), (0, None, None, (0, 0)));
        let mut l = lista(vec![i("a", 1, 1), i("b", 2, 1), i("c", 4, 1)], &m);
        l.so(1);
        assert!(l.mudar(vec![("a".into(), None), ("b".into(), None)]));
        assert_eq!((l.len(), l.cursor, l.atual(), nomes(&l)), (1, None, None, vec!["c".to_string()]));
    }
    #[test]
    fn mudancas_mantem_a_selecao() {
        let m = modo(Forma::Detalhes);
        let r = Relogio::novo();
        let mut l = lista(vec![i("a", 1, 1), i("b", 1, 1), i("c", 1, 1)], &m);
        l.so(1);
        assert!(l.mudar(vec![("a".into(), None), ("d".into(), Some(i("d", 1, 1))), ("b".into(), Some(i("b", 7, 2)))]));
        l.arrumar(&m, &r);
        assert_eq!(nomes(&l), ["b", "c", "d"]);
        assert_eq!(l.escolhidos(), [0]);
        assert_eq!(l.em(0).unwrap().tam, 7);
        assert!(!l.mudar(vec![("x".into(), None)]));
        l.mudar(vec![("b".into(), None)]);
        l.arrumar(&m, &r);
        assert_eq!((l.cursor, l.resumo().0), (None, 0));
        l.so(0);
        l.trocar(vec![i("c", 1, 1), i("0", 1, 1)]);
        l.arrumar(&m, &r);
        assert_eq!(l.escolhidos(), [1]);
        assert!(l.mudar((0..40).map(|n| (format!("n{n}"), Some(i(&format!("n{n}"), 1, 1)))).collect()));
    }
    #[test]
    fn digitar_para_achar() {
        let m = modo(Forma::Detalhes);
        let mut l = lista(["Ação.txt", "acervo", "bola", "aço"].iter().map(|n| i(n, 1, 1)).collect(), &m);
        assert_eq!(nomes(&l), ["Ação.txt", "acervo", "aço", "bola"]);
        l.so(0);
        assert_eq!(l.achar("a", true), Some(1));
        assert_eq!(l.achar("aco", true), Some(2));
        assert_eq!(l.achar("aa", true), Some(1));
        assert_eq!(l.achar("z", true), None);
        l.so(2);
        assert_eq!(l.achar("a", true), Some(0));
    }
    /// Números ao acaso que se repetem com a mesma semente.
    pub struct Acaso(pub u64);
    impl Acaso {
        pub fn de(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n.max(1) as u64) as usize
        }
    }
    /// Trocar só as maiúsculas manda dois avisos, em qualquer ordem: o do nome velho, que ainda acha o arquivo, e o do novo.
    #[test]
    fn so_as_maiusculas_mudam_no_lugar() {
        let m = modo(Forma::Detalhes);
        let aviso = |velho: &str, novo: &str| (velho.to_string(), Some(i(novo, 1, 1)));
        for outros in [0, 40] {
            for vira in [false, true] {
                let mut l = lista(vec![i("a.txt", 1, 1), i("fotos/", 0, 1), i("z", 1, 1)], &m);
                l.so(1);
                let id = l.cursor;
                let mut v = vec![aviso("a.txt", "A.txt"), aviso("A.txt", "A.txt"), aviso("fotos", "Fotos/"), aviso("Fotos", "Fotos/")];
                v.extend((0..outros).map(|k| aviso(&format!("n{k}"), &format!("n{k}"))));
                if vira {
                    v.reverse();
                }
                assert!(l.mudar(v));
                l.arrumar(&m, &Relogio::novo());
                assert_eq!((&nomes(&l)[..2], l.len()), (&["Fotos".to_string(), "A.txt".into()][..], 3 + outros));
                // É o mesmo arquivo: continua escolhido e com o cursor.
                assert_eq!((l.cursor, l.escolhidos()), (id, vec![1]));
            }
        }
        // Os dois avisos em lotes separados.
        for v in [["a", "A"], ["A", "a"]] {
            let mut l = lista(vec![i("a", 1, 1)], &m);
            l.so(0);
            for n in v {
                l.mudar(vec![aviso(n, "A")]);
                l.arrumar(&m, &Relogio::novo());
            }
            assert_eq!((nomes(&l), l.resumo().0), (vec!["A".to_string()], 1), "{v:?}");
        }
    }
    #[test]
    fn sumir_e_voltar_no_mesmo_lote() {
        let m = modo(Forma::Detalhes);
        let mut l = lista(vec![i("a", 1, 1), i("b", 1, 1)], &m);
        l.so(0);
        l.mudar(vec![("a".into(), None), ("a".into(), Some(i("a", 5, 2)))]);
        l.arrumar(&m, &Relogio::novo());
        assert_eq!((nomes(&l), l.resumo()), (vec!["a".to_string(), "b".into()], (1, 5)));
    }
    /// O vigia junta os nomes mexidos e, ao avisar, conta como cada um está no disco. Em qualquer ordem e em lotes de qualquer
    /// tamanho, a lista acaba igual ao disco.
    #[test]
    fn avisos_ao_acaso_levam_ao_que_esta_no_disco() {
        let m = modo(Forma::Detalhes);
        for semente in 1..200 {
            let mut s = Acaso(semente * 7919);
            let nome = |s: &mut Acaso| {
                let n = ["foto", "nota", "ação", "x", "y", "z", "pasta nova", "b1"][s.de(8)];
                [n.to_string(), n.to_uppercase()][s.de(2)].clone()
            };
            let mut disco: Vec<(String, u64)> = vec![];
            let mut l = lista(vec![], &m);
            let mut mexidos: Vec<String> = vec![];
            for passo in 0..60 {
                let (a, b) = (nome(&mut s), nome(&mut s));
                let onde = |d: &[(String, u64)], n: &str| d.iter().position(|x| x.0.to_lowercase() == n.to_lowercase());
                // O aviso traz o nome como está guardado, e não como foi pedido.
                mexidos.push(onde(&disco, &a).map_or(a.clone(), |k| disco[k].0.clone()));
                match (s.de(3), onde(&disco, &a), onde(&disco, &b)) {
                    (0, None, _) => disco.push((a, passo)),
                    (0, Some(k), _) => disco[k].1 = passo,
                    (1, Some(k), _) => drop(disco.remove(k)),
                    // Mudar o nome, às vezes só nas maiúsculas.
                    (2, Some(k), j) if j.is_none_or(|j| j == k) => {
                        disco[k].0 = b.clone();
                        mexidos.push(b);
                    }
                    _ => {}
                }
                while !mexidos.is_empty() && (passo == 59 || s.de(3) == 0) {
                    let mut lote = vec![];
                    for _ in 0..1 + s.de(mexidos.len()) {
                        let n = mexidos.swap_remove(s.de(mexidos.len()));
                        lote.push((n.clone(), onde(&disco, &n).map(|k| i(&disco[k].0, disco[k].1, 1))));
                    }
                    l.mudar(lote);
                    if s.de(2) == 0 {
                        l.arrumar(&m, &Relogio::novo());
                        l.clicar(s.de(l.len().max(1)), s.de(2) == 0, s.de(2) == 0);
                    }
                }
            }
            l.arrumar(&m, &Relogio::novo());
            let mut tem: Vec<(String, u64)> = l.itens.iter().map(|i| (i.nome.clone(), i.tam)).collect();
            tem.sort();
            disco.sort();
            assert_eq!(tem, disco, "semente {semente}");
            let ids: HashSet<u32> = l.itens.iter().map(|i| i.id).collect();
            assert_eq!(ids.len(), l.itens.len(), "semente {semente}");
        }
    }
    #[test]
    fn fotos_da_mais_antiga_para_a_mais_nova() {
        let d = agora();
        let v = || vec![i("hoje 2.jpg", 1, d - DIA / 24), i("hoje 1.jpg", 1, d - DIA / 12), i("meses.jpg", 1, d - 100 * DIA), i("ano.jpg", 1, d - 400 * DIA), i("notas.txt", 1, d), i("sub/", 0, d)];
        for agrupar in [None, Some(Agrupar::Data)] {
            let mut m = modo(Forma::Fotos);
            (m.ordem, m.desc, m.agrupar) = (Ordem::Data, false, agrupar);
            assert_eq!(nomes(&lista(v(), &m)), ["sub", "ano.jpg", "meses.jpg", "hoje 1.jpg", "hoje 2.jpg", "notas.txt"], "{agrupar:?}");
            m.desc = true;
            assert_eq!(nomes(&lista(v(), &m)), ["sub", "hoje 2.jpg", "hoje 1.jpg", "meses.jpg", "ano.jpg", "notas.txt"], "{agrupar:?}");
        }
    }
    /// Da mais antiga para a mais nova os dias viram, mas em cada um a grade de imagens continua depois das linhas.
    #[test]
    fn imagens_depois_das_linhas_nos_dois_sentidos() {
        let r = Relogio::novo();
        let mut m = modo(Forma::Datas);
        (m.ordem, m.misto) = (Ordem::Data, true);
        for desc in [true, false] {
            m.desc = desc;
            let l = lista(vec![i("x.png", 1, r.hoje + 5), i("y.zip", 1, r.hoje + 1), i("w.zip", 1, r.ontem + 2), i("z.png", 1, r.ontem + 1)], &m);
            let g: Vec<_> = l.grupos.iter().map(|g| (g.titulo.as_str(), g.celula)).collect();
            let (a, b) = if desc { ("Hoje", "Ontem") } else { ("Ontem", "Hoje") };
            assert_eq!(g, [(a, Celula::Linha), ("", Celula::Foto), (b, Celula::Linha), ("", Celula::Foto)], "{desc}");
        }
    }
    #[test]
    fn album_escrito_de_dois_jeitos_e_um_so() {
        let faixa = |n: &str, a: &str, t: u32, modif: i64| {
            let mut x = i(n, 1, modif);
            x.extra = Some(Box::new(Extra { album: a.into(), faixa: t, ..Default::default() }));
            x
        };
        let v = || vec![faixa("1.mp3", "Ao Vivo", 1, 9), faixa("2.mp3", "AO VIVO", 2, 8), faixa("3.mp3", "Ao Vivo", 3, 7), faixa("s.mp3", "", 0, 6), faixa("4.mp3", "Zelo", 1, 5)];
        let g = |m: &Modo| lista(v(), m).grupos.iter().map(|g| (g.titulo.to_lowercase(), g.n)).collect::<Vec<_>>();
        let quer = [("ao vivo".to_string(), 3), ("zelo".into(), 1), (String::new(), 1)];
        let mut m = modo(Forma::Album);
        assert_eq!(g(&m), quer);
        // Quem não tem álbum fica no fim em qualquer ordem.
        for (o, d) in [(Ordem::Nome, true), (Ordem::Data, true), (Ordem::Data, false), (Ordem::Tamanho, true)] {
            (m.ordem, m.desc) = (o, d);
            assert_eq!(g(&m), quer, "{o:?} {d}");
        }
    }
    #[test]
    fn faixa_com_a_ancora_sumida() {
        let m = modo(Forma::Detalhes);
        let v = |de: u32| (de..10).map(|n| i(&format!("{n}"), 1, 1)).collect::<Vec<_>>();
        let marcados = |l: &Lista| l.escolhidos().into_iter().map(|p| l.em(p).unwrap().nome.clone()).collect::<Vec<_>>();
        let mut l = lista(v(0), &m);
        l.so(0);
        l.trocar(v(1));
        l.arrumar(&m, &Relogio::novo());
        l.clicar(1, false, true);
        assert_eq!(marcados(&l), ["2"]);
        l.clicar(3, false, true);
        assert_eq!(marcados(&l), ["2", "3", "4"]);
        // A âncora foi escondida.
        let mut com = m.clone();
        com.ocultos = true;
        let mut o = v(0);
        o[3].atrib = 2;
        let mut l = lista(o, &com);
        l.so(3);
        l.arrumar(&m, &Relogio::novo());
        l.clicar(0, false, true);
        l.clicar(2, false, true);
        assert_eq!(marcados(&l), ["0", "1", "2"]);
        // Só a âncora saiu: a faixa passa a nascer do cursor, sem perder o resto.
        let mut l = lista(v(0), &m);
        l.so(3);
        l.clicar(6, false, true);
        l.mudar(vec![("3".into(), None)]);
        l.arrumar(&m, &Relogio::novo());
        l.andar(l.pos_cursor().unwrap() + 1, false, true);
        assert_eq!(marcados(&l), ["6", "7"]);
    }
    #[test]
    fn depois_de_excluir_o_lugar_fica() {
        let m = modo(Forma::Detalhes);
        let nome = |n: usize| format!("foto {n:04}.jpg");
        let fora = |l: &mut Lista, v: &[usize]| {
            l.mudar(v.iter().map(|n| (nome(*n), None)).collect());
            l.arrumar(&m, &Relogio::novo());
        };
        let lugar = |l: &Lista| l.lugar().map(|p| l.em(p).unwrap().nome.clone());
        let mut l = lista((0..30).map(|n| i(&nome(n), 1, 1)).collect(), &m);
        l.so(25);
        fora(&mut l, &[25]);
        assert_eq!((l.cursor, lugar(&l)), (None, Some(nome(26))));
        // Os avisos podem vir em partes, e quem herdou o lugar também sair.
        fora(&mut l, &[26, 27]);
        fora(&mut l, &[24]);
        assert_eq!(lugar(&l), Some(nome(28)));
        // No fim da lista, o lugar é o do último que ficou.
        fora(&mut l, &[28, 29]);
        assert_eq!(lugar(&l), Some(nome(23)));
        l.so(2);
        assert_eq!(lugar(&l), Some(nome(2)));
        // Listar de novo sem ele, ou esconder, também guarda o lugar.
        l.trocar((0..10).filter(|n| *n != 2).map(|n| i(&nome(n), 1, 1)).collect());
        l.arrumar(&m, &Relogio::novo());
        assert_eq!(lugar(&l), Some(nome(3)));
        l.so(0);
        l.itens[0].atrib = 2;
        l.arrumar(&m, &Relogio::novo());
        assert_eq!(lugar(&l), Some(nome(1)));
        fora(&mut l, &(0..10).collect::<Vec<_>>());
        assert_eq!(lugar(&l), None);
    }
    /// Comparar todos com todos levava segundos com esta quantidade.
    #[test]
    fn escolher_muitos_nomes_de_uma_vez() {
        let m = modo(Forma::Detalhes);
        let nome = |k: usize| format!("IMG_2026_{k:06}.jpg");
        let mut l = lista((0..20_000).map(|k| i(&nome(k), 1, 1)).collect(), &m);
        let mut quer: Vec<String> = (0..20_000).rev().filter(|k| k % 2 == 1).map(|k| nome(k).to_uppercase()).collect();
        quer.push("ainda não veio".into());
        let t = std::time::Instant::now();
        assert_eq!(l.escolher_nomes(&mut quer, false), Some(1));
        assert!(t.elapsed().as_secs() < 3, "{:?}", t.elapsed());
        assert_eq!((l.resumo().0, l.pos_cursor(), quer.len()), (10_000, Some(1), 1));
        // Ninguém com esse nome: a seleção fica como estava.
        assert_eq!(l.escolher_nomes(&mut quer, false), None);
        assert_eq!(l.resumo().0, 10_000);
        // Chegou depois: entra junto dos outros, e o cursor não sai do lugar.
        l.mudar(vec![("Ainda Não veio".into(), Some(i("Ainda Não veio", 1, 1)))]);
        l.arrumar(&m, &Relogio::novo());
        let cursor = l.cursor;
        assert_eq!(l.escolher_nomes(&mut quer, true), Some(0));
        assert_eq!((l.resumo().0, l.cursor, quer.len()), (10_001, cursor, 0));
    }
    #[test]
    fn renomear_fica_no_mesmo_item() {
        let m = modo(Forma::Detalhes);
        let r = Relogio::novo();
        let mut l = lista(vec![i("a.txt", 3, 1), i("b.txt", 1, 1), i("c.txt", 1, 1)], &m);
        l.so(0);
        let id = l.cursor.unwrap();
        let pasta = Path::new(r"C:\x");
        let para_z = |l: &mut Lista| l.renomear(pasta, &[(Path::new(r"C:\x\a.txt"), "z.jpg")].into());
        let feitos = |v: &[&str]| v.iter().map(|n| igualado(&pasta.join(n))).collect::<HashSet<_>>();
        let antes = para_z(&mut l);
        l.arrumar(&m, &r);
        assert_eq!((nomes(&l), l.escolhidos(), l.cursor), (vec!["b.txt".to_string(), "c.txt".into(), "z.jpg".into()], vec![2], Some(id)));
        // Quem for abrir o arquivo agora ainda o acha.
        assert_eq!((l.em(2).unwrap().tipo, l.em(2).unwrap().onde(pasta)), (Tipo::Imagem, r"C:\x\a.txt".into()));
        // O Windows recusou: volta ao que era.
        l.assentar(pasta, antes, &feitos(&["outro"]));
        l.arrumar(&m, &r);
        assert_eq!((l.escolhidos(), l.cursor, l.em(0).unwrap().tipo), (vec![0], Some(id), Tipo::Documento));
        assert_eq!(l.em(0).unwrap().onde(pasta), pasta.join("a.txt"));
        // Aceitou, com o aviso do disco antes ou depois da resposta: nada muda nem se repete.
        for antes_da_resposta in [false, true] {
            let mut l = lista(vec![i("a.txt", 3, 1), i("b.txt", 1, 1), i("c.txt", 1, 1)], &m);
            l.so(0);
            let antes = para_z(&mut l);
            let aviso = |l: &mut Lista| l.mudar(vec![("a.txt".into(), None), ("z.jpg".into(), Some(i("z.jpg", 3, 1)))]);
            if antes_da_resposta {
                assert!(!aviso(&mut l));
            }
            l.assentar(pasta, antes, &feitos(&["z.jpg"]));
            assert!(antes_da_resposta || !aviso(&mut l));
            l.arrumar(&m, &r);
            assert_eq!((nomes(&l).len(), l.escolhidos(), l.em(2).unwrap().onde(pasta)), (3, vec![2], pasta.join("z.jpg")));
        }
        // O aviso do arquivo ainda com o nome velho: antes ele aparecia duas vezes, com os dois nomes.
        let antes = para_z(&mut l);
        assert!(!l.mudar(vec![("a.txt".into(), Some(i("a.txt", 9, 9)))]));
        l.trocar(vec![i("a.txt", 9, 9), i("b.txt", 1, 1)]);
        assert_eq!(l.itens.len(), 3);
        // O tamanho novo só entra com uma leitura, que fica para quando os nomes assentarem.
        assert!(l.assentar(pasta, antes, &feitos(&["z.jpg"])));
        l.trocar(vec![i("z.jpg", 9, 9), i("b.txt", 1, 1)]);
        assert_eq!((l.itens.len(), l.itens[0].id, l.itens[0].tam), (2, id, 9));
        // Recusado porque o arquivo sumiu: a lista não pode ficar com ele.
        for some in [true, false] {
            let mut l = lista(vec![i("a.txt", 3, 1)], &m);
            let antes = para_z(&mut l);
            if some {
                l.mudar(vec![("a.txt".into(), None)]);
            }
            assert_eq!(l.assentar(pasta, antes, &feitos(&[])), some);
        }
        // O item saiu da lista enquanto o Windows trabalhava.
        let mut l = lista(vec![i("a.txt", 3, 1), i("b.txt", 1, 1), i("c.txt", 1, 1)], &m);
        let antes = para_z(&mut l);
        l.mudar(vec![("z.jpg".into(), None)]);
        l.assentar(pasta, antes, &feitos(&["z.jpg"]));
        assert_eq!(l.itens.len(), 2);
    }
    #[test]
    fn marcar_junto_dos_que_ja_estavam() {
        let m = modo(Forma::Detalhes);
        let mut l = lista((0..6).map(|n| i(&format!("{n}"), 1, 1)).collect(), &m);
        l.clicar(0, false, false);
        l.clicar(5, true, false);
        let antes: Vec<u32> = l.itens.iter().filter(|i| i.sel).map(|i| i.id).collect();
        l.marcar(&[1, 2], &antes);
        assert_eq!(l.escolhidos(), [0, 1, 2, 5]);
        // O laço encolheu: quem ele largou sai, quem já estava fica.
        l.marcar(&[1], &antes);
        assert_eq!(l.escolhidos(), [0, 1, 5]);
        l.marcar(&[], &antes);
        assert_eq!(l.escolhidos(), [0, 5]);
        l.marcar(&[], &[]);
        assert_eq!(l.resumo().0, 0);
    }
    #[test]
    fn grupos_por_tipo_e_tamanho() {
        let mut m = modo(Forma::Detalhes);
        let v = || vec![i("b.pdf", 2 << 20, 1), i("a.pdf", 10, 1), i("sub/", 0, 1), i("c.txt", 0, 1), i("z.iso", 5 << 30, 1)];
        let g = |m: &Modo| lista(v(), m).grupos.iter().map(|g| (g.titulo.clone(), g.n)).collect::<Vec<_>>();
        m.agrupar = Some(Agrupar::Tipo);
        assert_eq!(g(&m), [("Pastas".to_string(), 1), ("Documentos".into(), 1), ("PDF".into(), 2), ("Imagens de disco".into(), 1)]);
        assert_eq!(nomes(&lista(v(), &m)), ["sub", "c.txt", "a.pdf", "b.pdf", "z.iso"]);
        m.agrupar = Some(Agrupar::Tamanho);
        assert_eq!(nomes(&lista(v(), &m)), ["sub", "z.iso", "b.pdf", "a.pdf", "c.txt"]);
        assert_eq!(g(&m).len(), 5);
    }
    #[test]
    fn escolhe_a_forma() {
        let f = |n: &[&str], c| forma_do_conteudo(&n.iter().map(|n| i(n, 1, 1)).collect::<Vec<_>>(), c);
        assert_eq!(f(&["a.jpg", "b.png", "c.jpg", "x/"], None), Forma::Fotos);
        assert_eq!(f(&["a.jpg", "b.txt", "c.txt"], None), Forma::Detalhes);
        assert_eq!(f(&["1.flac", "2.flac", "capa.jpg"], None), Forma::Detalhes);
        assert_eq!(f(&["1.flac", "2.flac", "3.flac", "capa.jpg"], None), Forma::Album);
        assert_eq!(f(&["a.mp4", "b.mkv"], None), Forma::Videos);
        assert_eq!(f(&[], Some("Downloads")), Forma::Datas);
        assert_eq!(f(&["a.jpg"], Some("Pictures")), Forma::Fotos);
        assert_eq!(f(&["a/", "b/"], Some("Music")), Forma::Detalhes);
        assert_eq!(f(&["a.jpg"], None), Forma::Detalhes);
    }

    /// Em uma busca cada item tem o endereço inteiro, e o que está dentro da pasta vai junto com ela; uma de nome parecido, não.
    #[test]
    fn o_resultado_segue_o_que_mudou_de_lugar() {
        let m = modo(Forma::Detalhes);
        let com = |n: &str, de: &str| {
            let mut x = i(n, 1, 1);
            x.caminho = Some(format!("{de}\\{}", n.trim_end_matches('/')).into());
            x.extra = Some(Box::new(Extra { de: de.into(), ..Default::default() }));
            x
        };
        let mut l = lista(vec![com("foto/", r"C:\x"), com("foto 1.jpg", r"C:\x\foto"), com("foto 2.jpg", r"C:\x\foto nova"), com("foto.txt", r"C:\x")], &m);
        l.so(1);
        assert!(l.seguir([(Path::new(r"c:\X\Foto"), Some(Path::new(r"C:\y\fim")))].into_iter()));
        l.arrumar(&m, &Relogio::novo());
        let onde = |l: &Lista| l.itens.iter().map(|i| (i.nome.clone(), i.caminho.as_deref().unwrap().to_string(), i.ex().de.clone())).collect::<Vec<_>>();
        let quer = [("fim", r"C:\y"), ("foto 1.jpg", r"C:\y\fim"), ("foto 2.jpg", r"C:\x\foto nova"), ("foto.txt", r"C:\x")];
        assert_eq!(onde(&l), quer.map(|(n, de)| (n.to_string(), format!("{de}\\{n}"), de.to_string())));
        assert_eq!(l.escolhidos().len(), 1);
        // Nada a ver com ninguém daqui, e depois a pasta some com o que tem dentro.
        assert!(!l.seguir([(Path::new(r"C:\x\fot"), None)].into_iter()) && !l.seguir(std::iter::empty()));
        assert!(l.seguir([(Path::new(r"C:\y\fim"), None)].into_iter()));
        assert_eq!(onde(&l).into_iter().map(|x| x.0).collect::<Vec<_>>(), ["foto 2.jpg", "foto.txt"]);
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    use winshell::ui::medidas::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_lista() {
        let r = Relogio::novo();
        let mut l = Lista::default();
        l.receber(nomes(20_000).into_iter().enumerate().map(|(i, n)| Item::novo(n, false, i as u64 * 977 % 5_000_000, r.agora - i as i64 * 7 * SEGUNDO, 0, 0)).collect());
        let mut m = Modo { forma: Forma::Detalhes, ordem: Ordem::Nome, desc: false, agrupar: None, ocultos: true, misto: false, filtro: String::new() };
        cronometrar("Files: sort 20,000 items by name", || l.arrumar(&m, &r));
        m.agrupar = Some(Agrupar::Data);
        cronometrar("Files: group 20,000 items by date", || l.arrumar(&m, &r));
        m.agrupar = None;
        m.filtro = "orca".into();
        cronometrar("Files: filter 20,000 items while typing", || l.arrumar(&m, &r));
    }
}
