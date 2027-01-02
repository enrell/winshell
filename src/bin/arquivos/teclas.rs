//! Atalhos do teclado, os mesmos do Windows sempre que existe um.
use super::{acoes::*, app::*, arranjo::*, enderecos::*, lista::*};
use winshell::ui::{id, Evento, Mods, Quadro, Tecla};

const ALT: Mods = Mods::ALT;
const CTRL: Mods = Mods::CTRL;
const SHIFT: Mods = Mods::SHIFT;
const CTRL_SHIFT: Mods = Mods::CTRL_SHIFT;
const NADA: Mods = Mods::NADA;
/// Depois disto, digitar começa uma procura nova.
const PAUSA: f64 = 1.0;

impl Arquivos {
    /// A pessoa tocou em algo: o que o programa ia escolher sozinho deixa de valer, porque a próxima tecla é para o que ela está vendo.
    pub fn tocou(&mut self, q: &mut Quadro) {
        let conta = match q.evento() {
            // Shift, Ctrl e Alt sozinhos não fazem nada.
            Some(Evento::Tecla { tecla, .. }) => !(16..=18).contains(&tecla.0),
            Some(Evento::Aperta { .. } | Evento::Letra(_) | Evento::Roda(_) | Evento::RodaLado(_)) => true,
            _ => false,
        };
        if conta && !self.adiantar_nome(q) {
            let n = self.numero();
            self.am().vm().tocada = n;
        }
    }
    /// O que está sendo criado e ainda não apareceu.
    fn criando(&mut self) -> Option<&mut Criando> {
        self.am().vista.escolher.as_mut()?.criando.as_mut()
    }
    /// Quem pede uma pasta nova já sai digitando o nome: guarda até o campo abrir. Na lista, as letras escolheriam outro arquivo, e Enter o
    /// abriria.
    fn adiantar_nome(&mut self, q: &mut Quadro) -> bool {
        let m = q.mods();
        if q.em_modal() || m.ctrl || m.alt {
            return false;
        }
        let Some(c) = self.criando() else { return false };
        match q.evento() {
            Some(Evento::Letra(l)) => c.letras.push(l),
            Some(Evento::Tecla { tecla: Tecla::ENTER, .. }) => c.pronto = true,
            Some(Evento::Tecla { tecla: Tecla::APAGA, .. }) => _ = c.letras.pop(),
            // Sem isto o espaço apertaria o botão que está com o teclado.
            Some(Evento::Tecla { tecla: Tecla::ESPACO, .. }) => c.letras.push(' '),
            // As outras seguem o caminho delas: sem isso a letra não viria.
            Some(Evento::Tecla { tecla, .. }) => return tecla != Tecla::ESC,
            _ => return false,
        }
        q.consumir();
        true
    }
    pub fn teclas(&mut self, q: &mut Quadro) {
        match q.evento() {
            Some(Evento::Aperta { botao: 3, .. }) if !q.em_modal() => {
                q.consumir();
                self.voltar();
            }
            Some(Evento::Aperta { botao: 4, .. }) if !q.em_modal() => {
                q.consumir();
                self.avancar();
            }
            _ => {}
        }
        if self.rapida || q.em_modal() {
            return;
        }
        if self.gesto.no_meio() && q.tecla(Tecla::ESC, q.mods()) {
            return self.desistir(q);
        }
        if self.renomeando.is_some() && self.teclas_do_nome(q) {
            return;
        }
        self.acertar_foco(q);
        self.gerais(q);
        // Com algo no ar ou um nome para escrever a lista não ouve: Delete agora valeria para um arquivo.
        if !q.digitando() && !self.gesto.levando() && !self.gesto.cercando() && self.renomeando.is_none() && self.criando().is_none() {
            self.do_conteudo(q);
        }
    }
    /// Até o campo ter o teclado, o que se digita já é do nome. Esc sempre o fecha.
    fn teclas_do_nome(&mut self, q: &mut Quadro) -> bool {
        if q.tecla(Tecla::ESC, NADA) {
            self.renomeando = None;
            self.focar_conteudo(q);
            return true;
        }
        let Some(r) = self.renomeando.as_mut().filter(|r| !r.focou) else { return false };
        if let Some(c) = q.letra() {
            r.campo.inserir(&c.to_string(), true);
        } else if q.tecla(Tecla::ESPACO, NADA) {
            r.campo.inserir(" ", true);
        } else if q.tecla(Tecla::ENTER, NADA) {
            self.confirmar_nome();
        }
        false
    }
    /// O Tab trata a lista inteira como uma parada só, em vez de passar por cada arquivo.
    fn acertar_foco(&mut self, q: &mut Quadro) {
        let f = q.foco();
        let mouse = matches!(q.evento(), Some(Evento::Aperta { .. } | Evento::Solta { .. }));
        if f == 0 || f == self.foco_item || mouse || !self.visiveis.iter().any(|v| v.0 == f) {
            return;
        }
        let vinha_da_lista = self.visiveis.iter().any(|v| v.0 == self.foco_item) && self.foco_item != 0;
        if vinha_da_lista {
            self.foco_item = 0;
            q.focar(if q.mods().shift { id("ver") } else { id("fim da lista") });
        } else {
            let i = self.a().v().lista.cursor.unwrap_or(self.visiveis[0].1);
            self.foco_item = self.id_item(i);
            q.focar(self.foco_item);
        }
    }
    fn gerais(&mut self, q: &mut Quadro) {
        let l = Tecla::de;
        let escrevendo = q.digitando();
        if q.tecla(l('T'), CTRL) {
            self.nova_aba(casa(), true);
        } else if q.tecla(l('T'), CTRL_SHIFT) {
            self.fazer(q, Acao::ReabrirAba);
        } else if q.tecla(l('W'), CTRL) || q.tecla(Tecla::f(4), CTRL) {
            let i = self.aba;
            self.fazer(q, Acao::FecharAba(i));
        } else if q.tecla(Tecla::TAB, CTRL) || q.tecla(Tecla::PGDN, CTRL) {
            self.trocar_aba((self.aba + 1) % self.abas.len());
        } else if q.tecla(Tecla::TAB, CTRL_SHIFT) || q.tecla(Tecla::PGUP, CTRL) {
            self.trocar_aba((self.aba + self.abas.len() - 1) % self.abas.len());
        } else if q.tecla(l('N'), CTRL) {
            let l = self.a().local.clone();
            self.abrir_janela(&l);
        } else if q.tecla(l('N'), CTRL_SHIFT) {
            self.fazer(q, Acao::NovaPasta);
        } else if q.tecla(l('L'), CTRL) || q.tecla(l('D'), ALT) || q.tecla(Tecla::f(4), NADA) {
            self.abrir_endereco();
        } else if q.tecla(l('F'), CTRL) || q.tecla(l('E'), CTRL) || q.tecla(Tecla::f(3), NADA) {
            self.abrir_busca();
        } else if q.tecla(Tecla::f(5), NADA) || q.tecla(l('R'), CTRL) {
            self.atualizar();
        } else if q.tecla(Tecla::f(11), NADA) {
            q.depois("tela cheia", |p| p.tela_cheia(!p.em_tela_cheia()));
        } else if q.tecla(Tecla::ESQ, ALT) {
            self.voltar();
        } else if q.tecla(Tecla::DIR, ALT) {
            self.avancar();
        } else if q.tecla(Tecla::CIMA, ALT) {
            self.subir();
        } else if q.tecla(Tecla::INICIO, ALT) {
            self.ir(casa());
        } else if q.tecla(l('P'), ALT) {
            self.fazer(q, Acao::Painel);
        } else if q.tecla(l('H'), CTRL) {
            self.fazer(q, Acao::Ocultos);
        } else if q.tecla(l('H'), CTRL_SHIFT) {
            self.fazer(q, Acao::Extensoes);
        } else if q.tecla(l('1'), CTRL) {
            self.fazer(q, Acao::Ver(Visao::Automatica));
        } else if q.tecla(l('2'), CTRL) {
            self.fazer(q, Acao::Ver(Visao::Lista));
        } else if q.tecla(l('3'), CTRL) {
            self.fazer(q, Acao::Ver(Visao::Grade));
        } else if q.tecla(Tecla::MAIS, CTRL) || q.tecla(Tecla(107), CTRL) {
            self.mudar_jeito(|j| j.tam = (j.tam + 10.0).min(100.0));
        } else if q.tecla(Tecla::MENOS, CTRL) || q.tecla(Tecla(109), CTRL) {
            self.mudar_jeito(|j| j.tam = (j.tam - 10.0).max(0.0));
        } else if q.tecla(l('0'), CTRL) {
            self.mudar_jeito(|j| j.tam = Jeito::default().tam);
        } else if !escrevendo && q.tecla(l('Z'), CTRL) {
            self.desfazer();
        }
    }
    fn do_conteudo(&mut self, q: &mut Quadro) {
        let l = Tecla::de;
        let f = q.foco();
        // Com o foco em um botão, Enter e Espaço são dele.
        let aqui = f == 0 || f == self.foco_item || self.visiveis.iter().any(|v| v.0 == f);
        let lateral = self.lateral_tem_foco(f);
        for (t, m, a) in [
            (l('A'), CTRL, Acao::Tudo),
            (l('C'), CTRL, Acao::Copiar),
            (l('X'), CTRL, Acao::Recortar),
            (l('V'), CTRL, Acao::Colar),
            (l('C'), CTRL_SHIFT, Acao::CopiarCaminho),
            (Tecla::INSERT, CTRL, Acao::Copiar),
            (Tecla::INSERT, SHIFT, Acao::Colar),
            (Tecla::DELETE, NADA, Acao::Excluir),
            (Tecla::DELETE, SHIFT, Acao::ExcluirDeVez),
            (Tecla::f(2), NADA, Acao::Renomear),
            (Tecla::ENTER, ALT, Acao::Propriedades),
        ] {
            if q.tecla(t, m) {
                return self.fazer(q, a);
            }
        }
        if aqui {
            for (m, a) in [(NADA, Acao::Abrir), (CTRL, Acao::EmAba), (SHIFT, Acao::EmJanela)] {
                if q.tecla(Tecla::ENTER, m) {
                    return self.fazer(q, a);
                }
            }
            if q.tecla(Tecla::ESPACO, CTRL) {
                let l = &mut self.am().vm().lista;
                if let Some(p) = l.pos_cursor() {
                    l.clicar(p, true, false);
                }
                return;
            }
            // No meio de uma procura, o espaço faz parte do nome.
            let procurando = !self.achar.0.is_empty() && q.agora - self.achar.1 < PAUSA;
            if !procurando && q.tecla(Tecla::ESPACO, NADA) {
                return self.fazer(q, Acao::Rapida);
            }
        }
        if q.tecla(Tecla::MENU, NADA) || q.tecla(Tecla::f(10), SHIFT) {
            return self.menu_pelo_teclado(q);
        }
        if q.tecla(Tecla::APAGA, NADA) {
            return self.voltar();
        }
        if q.tecla(Tecla::ESC, NADA) {
            if self.a().busca.is_some() {
                return self.fechar_busca();
            }
            if q.punho.em_tela_cheia() {
                q.depois("tela cheia", |p| p.tela_cheia(false));
                return;
            }
            return self.am().vm().lista.nenhum();
        }
        if !lateral {
            self.andar(q);
        }
        if let Some(c) = q.letra() {
            self.digitar(q, c);
        }
    }
    fn andar(&mut self, q: &mut Quadro) {
        let m = q.mods();
        if m.alt {
            return;
        }
        let (altura, antes) = (self.altura_miolo, self.a().v().lista.cursor);
        let v = self.am().vm();
        let n = v.lista.len();
        if n == 0 {
            return;
        }
        let (atual, lugar) = (v.lista.pos_cursor(), v.lista.lugar().unwrap_or(0));
        let mut alvo = None;
        for (t, r) in [(Tecla::ESQ, Rumo::Esquerda), (Tecla::DIR, Rumo::Direita), (Tecla::CIMA, Rumo::Cima), (Tecla::BAIXO, Rumo::Baixo)] {
            if q.tecla(t, m) {
                // Sem nada marcado, a primeira seta só mostra onde você está: no começo, ou onde ficava o que saiu.
                alvo = Some(atual.map_or(lugar, |p| v.arranjo.vizinho(p, r).unwrap_or(p)));
            }
        }
        if q.tecla(Tecla::INICIO, m) {
            alvo = Some(0);
        } else if q.tecla(Tecla::FIM, m) {
            alvo = Some(n - 1);
        } else if !m.ctrl && q.tecla(Tecla::PGDN, m) {
            alvo = Some(v.arranjo.pagina(lugar, altura, true));
        } else if !m.ctrl && q.tecla(Tecla::PGUP, m) {
            alvo = Some(v.arranjo.pagina(lugar, altura, false));
        }
        let Some(p) = alvo else { return };
        v.lista.andar(p, m.ctrl, m.shift);
        v.mostrar = true;
        let agora = v.lista.cursor;
        if agora != antes {
            self.focar_cursor(q);
        }
    }
    /// O foco do teclado acompanha o item atual: leitores de tela dizem o nome dele.
    pub fn focar_cursor(&mut self, q: &mut Quadro) {
        if let Some(c) = self.a().v().lista.cursor {
            self.foco_item = self.id_item(c);
            q.focar(self.foco_item);
        }
    }
    fn digitar(&mut self, q: &mut Quadro, c: char) {
        if q.agora - self.achar.1 > PAUSA {
            self.achar.0.clear();
        }
        self.achar.0.push(c);
        self.achar.1 = q.agora;
        let (t, e) = (self.achar.0.clone(), self.gosto.extensoes);
        let v = self.am().vm();
        if let Some(p) = v.lista.achar(&t, e) {
            v.lista.so(p);
            v.mostrar = true;
            self.focar_cursor(q);
        }
    }
}
