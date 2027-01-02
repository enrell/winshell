//! Página Aplicativos: que programa abre cada tipo de arquivo. Dentro do winshell a troca é aqui; no PC
//! inteiro, só na tela do Windows, que bloqueia o resto de propósito.
use crate::{padroes::Tipo, pecas::*, *};
use winshell::{
    padroes::{self, Escolha},
    ui::*,
};

const TELA: &str = "ms-settings:defaultapps";
fn figura(chave: &str) -> &'static str {
    match chave {
        "site" => ic::REDE,
        "email" => ic::ENVIAR,
        "pacote" => ic::ZIP,
        "foto" => ic::IMAGEM,
        "video" => ic::VIDEO,
        "musica" => ic::MUSICA,
        "codigo" => ic::DOCUMENTO,
        _ => ic::DOCUMENTO,
    }
}

impl Ajustes {
    pub fn resumo_padroes(&self) -> String {
        self.d
            .padroes
            .as_ref()
            .and_then(|v| v.iter().find(|t| t.chave == "site"))
            .filter(|t| !t.app.is_empty())
            .map_or(String::new(), |t| tf!("Websites in {}"; t.app))
    }

    pub fn palco_padroes(&mut self, q: &mut Quadro, r: Ret) {
        let Some(v) = self.d.padroes.clone() else {
            em_espera(q, r, t!("Checking what opens what…"), TINTA);
            return;
        };
        let margem = if r.l < 640.0 { 26.0 } else { 40.0 };
        let dentro = ret(r.x + margem, r.y + 54.0, r.l - 2.0 * margem, r.a - 74.0);
        // Em seis colunas estreitas os nomes viravam "Plan…": em pouco espaço, três colunas de fichas deitadas, cada uma com o nome inteiro.
        let deitada = dentro.l < 612.0;
        let (col, vao) = if deitada { (3, 8.0) } else { (6, 12.0) };
        let lc = (dentro.l - vao * (col - 1) as f32) / col as f32;
        let ac = if deitada { 32.0 } else { (dentro.a - vao) / 2.0 };
        let mut ir = None;
        let outros = Tipo { chave: "tipos", nome: t!("Others"), app: t!("By extension").into(), ..Default::default() };
        for (i, t) in v.iter().take(11).chain([&outros]).enumerate() {
            let c = ret(dentro.x + (i % col) as f32 * (lc + vao), dentro.y + (i / col) as f32 * (ac + vao), lc, ac);
            // Rolando a página, as filas que não cabem saem: as linhas de baixo têm todos.
            if deitada && c.base() > dentro.base() + 1.0 {
                break;
            }
            let (quem, fig) = quem_abre(t);
            let quem = if quem.is_empty() { t!("Nobody yet").into() } else { quem };
            let quem = quem.as_str();
            let s = q.tocar(id(("tipo", t.chave)), c, Papel::Botao, &format!("{}: {quem}", t.nome));
            q.dica(&s, &tf!("{} files open in {quem}", quem; t.nome));
            if s.clicou {
                ir = Some(t.chave);
            }
            let g = q.liga(id((s.id, "g")), s.sobre, SALTO);
            let e = if s.segura { 0.97 } else { 1.0 + 0.03 * g };
            q.d.transformar(c.meio(), e, 0.0, (0.0, 0.0));
            q.d.caixa(c, q.t.raio(if deitada { 9.0 } else { 12.0 }), TINTA);
            if deitada {
                let f = ret(c.x + 10.0, c.meio().1 - 9.0, 18.0, 18.0);
                if !self.figuras.icone(q, &fig, f) {
                    q.d.icone_em(figura(t.chave), f, 17.0, BRANCO, 2.0, 1.0);
                }
                q.d.texto(ret(c.x + 36.0, c.y, c.l - 42.0, c.a), t.nome, &Estilo::novo(14.0).forte(), BRANCO);
                q.d.fim_transformar();
                if s.foco && self.por_teclado {
                    q.d.contorno(c.recuar(-3.0), q.t.raio(11.0), CORAL, 3.0);
                }
                continue;
            }
            let largo = lc > 140.0;
            // Rolando a página o cartão encolhe: primeiro sai o nome do programa, depois o do tipo.
            let (tem_quem, tem_nome) = (ac > 68.0, ac > 46.0);
            let letras = if tem_quem {
                46.0
            } else if tem_nome {
                26.0
            } else {
                0.0
            };
            let borda = ((ac - letras) * 0.2).clamp(3.0, 14.0);
            let lado = (ac - letras - borda - 2.0).clamp(12.0, 40.0);
            let f = if largo { ret(c.x + 14.0, c.y + borda, lado, lado) } else { ret(c.meio().0 - lado / 2.0, c.y + borda, lado, lado) };
            if !self.figuras.icone(q, &fig, f) {
                q.d.icone_em(figura(t.chave), if largo { ret(f.x - 3.0, f.y, lado * 0.8, lado) } else { f }, lado * 0.8, BRANCO, 2.0, 1.0);
            }
            let (a, b) = (Estilo::novo(14.0).forte(), Estilo::novo(13.0));
            let (a, b) = if largo { (a, b) } else { (a.centro(), b.centro()) };
            let x = ret(c.x + 10.0, c.base() - letras, c.l - 20.0, 20.0);
            let x = if largo { ret(c.x + 14.0, x.y, c.l - 24.0, 20.0) } else { x };
            if tem_nome {
                q.d.texto(x, t.nome, &a, BRANCO);
            }
            if tem_quem {
                q.d.texto(ret(x.x, x.base() - 1.0, x.l, 18.0), quem, &b, Cor::hex(0xcdcdd8));
            }
            q.d.fim_transformar();
            if s.foco && self.por_teclado {
                q.d.contorno(c.recuar(-3.0), q.t.raio(14.0), CORAL, 3.0);
            }
        }
        if let Some(k) = ir {
            self.ir(Pagina::Aplicativos, k);
        }
    }

    pub fn linhas_padroes(&mut self, q: &mut Quadro, l: &mut Linhas) {
        let Some(v) = self.d.padroes.clone() else { return };
        l.recado(q, t!("Applies to what you open from the file manager, the bar and the launcher. In other programs Windows decides, and it only accepts the change on its own screen: each type's menu takes you there."));
        for t in &v {
            self.linha_tipo(q, l, t);
        }
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "tipos", t!("Other file types"), t!("By extension, on the Windows screen"), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir(TELA.into()));
        }
        l.grupo(q, t!("Notifications"), "");
        for (k, n, s, u) in [
            ("avisos", t!("App notifications"), t!("Who can notify you, with or without sound"), "ms-settings:notifications"),
            ("perturbe", t!("Do not disturb"), t!("Windows only lets you turn it on from its own screen"), "ms-settings:quiethours"),
        ] {
            let c = q.largura_botao(t!("Open"));
            let li = l.linha(q, k, n, s, c);
            if l.botao(q, &li, t!("Open")) {
                self.pedir(Acao::Abrir(u.into()));
            }
        }
        l.grupo(q, t!("Installed"), "");
        let c = q.largura_botao(t!("Open"));
        let li = l.linha(q, "instalados", t!("Installed apps"), t!("Remove, repair or move to another disk"), c);
        if l.botao(q, &li, t!("Open")) {
            self.pedir(Acao::Abrir("ms-settings:appsfeatures".into()));
        }
    }
    fn linha_tipo(&mut self, q: &mut Quadro, l: &mut Linhas, t: &Tipo) {
        let (quem, fig) = quem_abre(t);
        let fora = !matches!(t.aqui, None | Some(Escolha::Windows));
        let mut sub = t.abre.to_string();
        if fora && !t.app.is_empty() {
            sub += &tf!(". In the rest of Windows, {}"; t.app);
        } else if !fora && !t.outros.is_empty() {
            sub += &format!(". {}", t.outros.iter().map(|(e, a)| tf!("{e} opens in {a}", e, a)).collect::<Vec<_>>().join(", "));
        }
        let quem = if quem.is_empty() { t!("Asks each time").into() } else { quem };
        let c = q.largura_seletor(&quem);
        let li = l.por(q, t.chave, Ficha { titulo: t.nome, sub: &sub, controle: c, recuo: 46.0, ..Default::default() });
        let f = ret(li.figura.x, li.figura.meio().1 - 16.0, 32.0, 32.0);
        if li.na_tela && !self.figuras.icone(q, &fig, f) {
            q.d.icone(figura(t.chave), f, 22.0, q.t.fraco);
        }
        if !l.seletor(q, &li, t.nome, &quem) {
            return;
        }
        // Direto na página do nosso programa: lá cada tipo tem um clique.
        let no_windows = Acao::Abrir(match t.chave {
            "foto" => format!("{TELA}?registeredAppMachine=winshell-imagens"),
            "video" | "musica" => format!("{TELA}?registeredAppMachine=winshell-player"),
            "texto" => format!("{TELA}?registeredAppMachine=winshell"),
            _ => TELA.into(),
        });
        let (Some(aqui), Some(g)) = (&t.aqui, padroes::grupo(t.chave)) else { return self.pedir(no_windows) };
        let mut v = vec![];
        let mut por = |n: String, e: Escolha| v.push(ItemMenu::novo(n, Acao::Padrao(t.chave, e.clone())).marcado(*aqui == e));
        if let Some((_, n)) = g.nosso {
            por(tf!("{n}, from winshell", n = t!(n)), Escolha::Nosso);
        }
        // O escolhido à mão pode não estar entre os que o Windows sugere.
        let mut lista = t.programas.clone();
        if let Escolha::Outro(p) = aqui {
            if !lista.contains(p) {
                lista.insert(0, p.clone());
            }
        }
        for p in lista {
            por(p.nome.clone(), Escolha::Outro(p));
        }
        por(if t.app.is_empty() { t!("Same as Windows").into() } else { tf!("Same as Windows ({})"; t.app) }, Escolha::Windows);
        v.push(ItemMenu::separador());
        v.push(ItemMenu::novo(t!("Choose another program…"), Acao::EscolherPrograma(t.chave)));
        v.push(ItemMenu::novo(t!("Change it for all of Windows…"), no_windows).icone(ic::ABRIR_FORA));
        self.menu = Some(Menu::de_botao(v, li.ctl.centro(li.ctl.l, 40.0)));
    }
    pub fn por_padrao(&mut self, q: &mut Quadro, chave: &'static str, e: Escolha) {
        let Some(g) = padroes::grupo(chave) else { return };
        let Some(t) = self.d.padroes.as_mut().and_then(|v| v.iter_mut().find(|t| t.chave == chave)) else { return };
        let Some(antes) = t.aqui.replace(e.clone()).filter(|a| *a != e) else { return };
        let (quem, nome) = (quem_abre(t).0, t.nome);
        self.dizer(
            q.agora,
            if quem.is_empty() { tf!("{nome}: Windows asks each time", nome) } else { tf!("{nome} now open in {quem}", nome, quem) },
            Some(Acao::Padrao(chave, antes)),
        );
        let canal = self.motor.as_ref().map(|m| m.canal.clone());
        q.depois("gravar programa padrão", move |_| {
            if escrita::permitido().is_ok() && !padroes::escolher(g, &e) {
                if let Some(c) = canal {
                    c.falhou(t!("Couldn't save this choice."));
                }
            }
        });
    }
}
/// O nome e o ícone de quem abre o tipo dentro do winshell.
fn quem_abre(t: &Tipo) -> (String, String) {
    match (&t.aqui, padroes::grupo(t.chave).and_then(|g| g.nosso)) {
        (Some(Escolha::Nosso), Some((_, n))) => (t!(n).into(), t.nosso.clone()),
        (Some(Escolha::Outro(p)), _) => {
            let c = if std::path::Path::new(&p.chave).is_absolute() { p.chave.clone() } else { format!(r"shell:AppsFolder\{}", p.chave) };
            (p.nome.clone(), c)
        }
        _ => (t.app.clone(), t.figura.clone()),
    }
}
