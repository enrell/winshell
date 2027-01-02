//! A lista de lugares à esquerda. Vira só ícones quando a janela é estreita.
use super::{acoes::*, app::*, arraste::*, barra::icone_do_local, enderecos::*, menus::*, pecas::*};
use winshell::ui::*;

pub const LARGURA: f32 = 188.0;
pub const ESTREITA: f32 = 52.0;
const VAO: f32 = 14.0;

struct Linha {
    chave: Id,
    nome: String,
    ico: &'static str,
    cor: Cor,
    local: Local,
    disco: Option<Disco>,
    fixada: Option<usize>,
    solta: Option<Lugar>,
    grupo: u8,
}

impl Arquivos {
    pub fn lateral_tem_foco(&self, f: Id) -> bool {
        f != 0 && self.nav.contains(&f)
    }
    /// Zona que aceita arquivos. Devolve se há algo pairando que ela aceitaria.
    pub fn alvo_de_soltar(&mut self, q: &Quadro, r: Ret, lugar: Option<Lugar>) -> bool {
        let Some(lugar) = lugar else { return false };
        let r = match self.limite {
            Some(l) => r.cruza(&l).unwrap_or_default(),
            None => r,
        };
        if r.vazio() {
            return false;
        }
        let mut m = mesa(&self.mesa);
        let em = match (&self.arrastando, &m.fora) {
            (Some(_), _) => q.rato(),
            (None, Some(f)) => Some(f.em),
            _ => None,
        };
        let sobre = em.is_some_and(|p| r.contem(p))
            && match (&self.arrastando, &lugar) {
                (_, Lugar::Aba(_)) => false,
                (Some(a), Lugar::Fixar(_)) => a.itens.iter().any(|i| i.pasta),
                (Some(a), l) => efeito(&a.caminhos, l, q.mods()) != Efeito::Nada,
                (None, l) => m.fora.as_ref().is_some_and(|f| efeito(&f.itens, l, q.mods()) != Efeito::Nada),
            };
        m.zonas.push(Zona { ret: r, lugar });
        sobre
    }
    fn arrastando_pastas(&self) -> bool {
        self.arrastando.as_ref().is_some_and(|a| a.itens.iter().any(|i| i.pasta))
    }
    /// Nome e lugar de cada linha.
    #[cfg(test)]
    pub fn linhas_da_lateral(&self) -> Vec<(String, Local)> {
        self.linhas().into_iter().map(|l| (l.nome, l.local)).collect()
    }
    fn linhas(&self) -> Vec<Linha> {
        let mut v = vec![];
        let mut por = |nome: String, local: Local, grupo: u8, disco: Option<Disco>, fixada: Option<usize>| {
            let (ico, cor) = match &disco {
                Some(d) => (d.icone(), AMARELO),
                None => icone_do_local(&local),
            };
            let solta = match &local {
                Local::Pasta(p) => Some(Lugar::Pasta(p.clone())),
                Local::Lixeira => Some(Lugar::Lixeira),
                _ => None,
            };
            v.push(Linha { chave: id(("lateral", local.endereco(), fixada.is_some())), nome, ico, cor, local, disco, fixada, solta, grupo });
        };
        por(casa().nome(), casa(), 0, None, None);
        for c in conhecidas() {
            por(c.nome.into(), Local::Pasta(c.caminho.clone()), 1, None, None);
        }
        for (i, f) in self.fixadas.iter().enumerate() {
            let l = Local::Pasta(f.clone());
            por(l.nome(), l, 2, None, Some(i));
        }
        por(t!("This PC").into(), Local::Computador, 3, None, None);
        for d in &self.discos {
            por(d.titulo(), Local::Pasta(d.raiz.clone().into()), 3, Some(d.clone()), None);
        }
        por(t!("Network").into(), Local::Rede, 3, None, None);
        por(t!("Recycle Bin").into(), Local::Lixeira, 3, None, None);
        v
    }
    pub fn lateral(&mut self, q: &mut Quadro, r: Ret) {
        let estreita = r.l < 100.0;
        let linhas = self.linhas();
        let aceita = self.arrastando_pastas();
        let atual = self.lugar_marcado(&linhas);
        let alt = |l: &Linha| if l.disco.as_ref().is_some_and(|d| d.total > 0) && !estreita { 42.0 } else { 34.0 };
        // Sem fixadas, um lugar para fixar surge enquanto você arrasta uma pasta.
        let convite = aceita && self.fixadas.is_empty();
        let mut total = 16.0;
        let mut grupo = 0;
        for l in &linhas {
            if l.grupo != grupo {
                total += VAO;
                if grupo == 1 && convite {
                    total += 34.0 + VAO;
                }
                grupo = l.grupo;
            }
            total += alt(l) + 1.0;
        }
        // As setas andam por aqui quando o foco está na lateral.
        if let Some(i) = self.nav.iter().position(|n| q.tem_foco(*n)) {
            if q.tecla(Tecla::BAIXO, Mods::NADA) {
                q.focar(self.nav[(i + 1) % self.nav.len()]);
            } else if q.tecla(Tecla::CIMA, Mods::NADA) {
                q.focar(self.nav[(i + self.nav.len() - 1) % self.nav.len()]);
            }
        }
        let chave = id("lateral");
        let rola = q.rolar(chave, r, total);
        q.recortar(r);
        self.limite = Some(r);
        let mut y = r.y + 4.0 - rola;
        let mut grupo = 0;
        let mut acao = None;
        let mut mover: Option<(usize, usize)> = None;
        self.nav.clear();
        let inteira = ret(r.x + 8.0, 0.0, r.l - 16.0, 0.0);
        for l in &linhas {
            if l.grupo != grupo {
                if grupo == 1 && convite {
                    let b = ret(inteira.x, y + VAO, inteira.l, 34.0);
                    let sobre = self.alvo_de_soltar(q, b, Some(Lugar::Fixar(0)));
                    q.d.contorno(b, q.t.raio(8.0), if sobre { q.t.destaque } else { q.t.borda }, if sobre { 2.0 } else { 1.0 });
                    q.d.icone(ic::FIXAR, ret(b.x + 10.0, b.y, 18.0, b.a), 16.0, q.t.destaque);
                    if !estreita {
                        q.d.texto(ret(b.x + 39.0, b.y, b.l - 44.0, b.a), t!("Pin here"), &E14, q.t.fraco);
                    }
                    y += VAO + 34.0;
                }
                y += VAO;
                grupo = l.grupo;
            }
            let a = alt(l);
            let mut b = ret(inteira.x, y, inteira.l, a);
            y += a + 1.0;
            let s = q.tocar(l.chave, b, Papel::Item, &l.nome);
            self.nav.push(l.chave);
            // Reordenar: a linha segue o mouse e as outras abrem espaço.
            let mut arrastada = false;
            if let Some(i) = l.fixada {
                if let (Some((_, dy)), None) = (s.arrasta, &self.arrastando) {
                    let para = (i as f32 + (dy / 35.0).round()).clamp(0.0, self.fixadas.len() as f32 - 1.0) as usize;
                    self.movendo = Some((i, para));
                    b.y += dy;
                    arrastada = true;
                    if s.soltou {
                        mover = Some((i, para));
                        self.movendo = None;
                    }
                }
                if !arrastada {
                    let d = match self.movendo {
                        Some((de, para)) if i > de && i <= para => -35.0,
                        Some((de, para)) if i < de && i >= para => 35.0,
                        _ => 0.0,
                    };
                    b.y += q.mola(id((l.chave, "abre")), d, FIRME);
                }
            }
            if b.base() < r.y || b.y > r.base() {
                continue;
            }
            let escolhida = atual == Some(l.chave);
            q.estado(l.chave, winshell::ui::Estado::Escolhido(escolhida));
            let mut solta = false;
            if let Some(i) = l.fixada.filter(|_| aceita) {
                // A beirada entre duas fixadas também recebe: ali a pasta entra na lista.
                solta = self.alvo_de_soltar(q, b, l.solta.clone());
                let n = self.fixadas.len();
                for (k, yy) in [(i, b.y - 5.0), (i + 1, b.base() - 5.0)] {
                    if k <= i || k == n {
                        let f = ret(b.x, yy, b.l, 10.0);
                        if self.alvo_de_soltar(q, f, Some(Lugar::Fixar(k))) {
                            solta = false;
                            q.d.caixa(ret(b.x + 4.0, yy + 3.5, b.l - 8.0, 3.0), 1.5, q.t.destaque);
                        }
                    }
                }
            } else if l.fixada.is_none() || !arrastada {
                solta = self.alvo_de_soltar(q, b, l.solta.clone());
            }
            let raio = q.t.raio(8.0);
            let (g, at) = (q.liga(id((l.chave, "g")), s.sobre && !arrastada, FIRME), q.liga(id((l.chave, "a")), escolhida || arrastada, FIRME));
            q.d.caixa(b, raio, q.t.sobre.alfa(q.t.sobre.a * g));
            q.d.caixa(b, raio, q.t.ativo.alfa(q.t.ativo.a * at));
            if solta {
                q.d.caixa(b, raio, q.t.destaque);
            }
            let tinta = if solta { q.t.no_destaque } else { q.t.texto };
            let e = q.mola(
                id((l.chave, "e")),
                if s.segura {
                    0.86
                } else if s.sobre || solta {
                    1.14
                } else {
                    1.0
                },
                SALTO,
            );
            let mut m = b.recuar_xy(if estreita { (b.l - 18.0) / 2.0 } else { 10.0 }, 0.0);
            let i = m.esq(18.0);
            q.d.icone(l.ico, i, 18.0 * e, if solta { q.t.no_destaque } else { l.cor });
            q.marca_foco(&Resposta { ret: b.recuar(3.0), ..s }, raio - 2.0);
            let solto = l.disco.as_ref().is_some_and(|d| d.solto);
            if !estreita {
                m.esq(11.0);
                if solto {
                    let j = m.dir(24.0).mover(4.0, 0.0).centro(28.0, 28.0);
                    let d = l.disco.as_ref().map(|d| d.raiz.clone()).unwrap_or_default();
                    if q.botao_icone(id((l.chave, "ejetar")), j, EJETAR, t!("Eject"), false).clicou {
                        acao = Some(Acao::Ejetar(d));
                    }
                }
                let estilo = if escolhida { E14.forte() } else { E14 };
                match l.disco.as_ref().filter(|d| d.total > 0) {
                    Some(d) => {
                        q.d.texto(ret(m.x, b.y + 5.0, m.l, 20.0), &l.nome, &estilo, tinta);
                        let t = ret(m.x, b.base() - 13.0, m.l, 4.0);
                        let cheio = 1.0 - d.livre as f32 / d.total as f32;
                        q.d.caixa(t, 2.0, if solta { q.t.no_destaque.alfa(0.25) } else { Cor::hex(0x3a3a46) });
                        let l = q.mola_de(id((l.chave, "uso")), 0.0, t.l * cheio.clamp(0.0, 1.0), LENTA).max(4.0);
                        q.d.caixa(
                            ret(t.x, t.y, l, t.a),
                            2.0,
                            if solta {
                                q.t.no_destaque
                            } else if d.cheio() > 0.9 {
                                CORAL
                            } else {
                                q.t.destaque
                            },
                        );
                    }
                    None => q.d.texto(m, &l.nome, &estilo, tinta),
                }
            }
            let dica = match (&l.disco, &l.local) {
                (Some(d), _) if d.total > 0 => tf!("{}: {} free of {}"; l.nome, super::itens::tamanho(d.livre), super::itens::tamanho(d.total)),
                (_, Local::Pasta(p)) => p.to_string_lossy().into_owned(),
                _ if estreita => l.nome.clone(),
                _ => String::new(),
            };
            if !dica.is_empty() {
                q.dica(&s, &dica);
            }
            if s.clicou && s.arrasta.is_none() {
                acao = Some(Acao::Ir(l.local.clone()));
            } else if s.do_meio {
                self.nova_aba(l.local.clone(), false);
            } else if s.direito {
                self.abrir_menu(Qual::Lugar(l.local.clone()), q.rato().unwrap_or_default());
            }
        }
        self.limite = None;
        q.soltar();
        q.barra_rolagem(chave, r);
        if let Some((de, para)) = mover.filter(|m| m.0 != m.1) {
            self.por_na_ordem(&self.fixadas[de].clone(), para + (para > de) as usize);
        }
        if let Some(a) = acao {
            self.fazer(q, a);
        }
    }
    /// O lugar da lista que contém onde você está; o mais específico ganha.
    fn lugar_marcado(&self, linhas: &[Linha]) -> Option<Id> {
        let a = &self.a().local;
        let Local::Pasta(p) = a else { return linhas.iter().find(|l| l.local == *a).map(|l| l.chave) };
        linhas.iter().filter(|l| l.local.pasta().is_some_and(|x| dentro(x, p))).max_by_key(|l| l.local.endereco().len()).map(|l| l.chave)
    }
}
#[cfg(test)]
mod testes {
    use crate::lista::Forma;
    #[test]
    fn formas_de_visao_tem_nome() {
        for f in
            [Forma::Inicio, Forma::Detalhes, Forma::Datas, Forma::Fotos, Forma::Album, Forma::Videos, Forma::Discos, Forma::Grade, Forma::Rede, Forma::Lixeira]
        {
            assert!(!crate::barra::nome_da_forma(f).0.is_empty());
        }
    }
}
