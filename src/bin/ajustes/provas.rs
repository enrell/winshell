//! A janela inteira na memória, com um PC de mentira: o que se vê e o que acontece a cada clique. Nada daqui chega ao Windows.
use crate::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use winshell::{rolagem::Modo as Jeito, ui::roteiro::Palco};

/// Os Ajustes abertos em um caso do `exemplo`. O palco vem por último porque a placa de vídeo sai depois do programa.
struct Janela {
    a: Ajustes,
    p: Palco,
}
impl Janela {
    fn nova(caso: &'static str, l: f32, al: f32) -> Janela {
        escrita::so_leitura();
        exemplo::no_caso(caso);
        let p = Palco::novo(Opcoes { l, a: al, ..Default::default() });
        let mut j = Janela { a: Ajustes::novo(Modo::Exemplo, None), p };
        // Na lista de idiomas, cada um aparece escrito nele mesmo.
        j.p.da_pessoa = vec!["English".into()];
        j.mandar("assenta");
        j
    }
    fn em(caso: &'static str, pagina: Pagina) -> Janela {
        let mut j = Janela::nova(caso, 1152.0, 752.0);
        j.a.ir(pagina, "");
        j.mandar("assenta");
        j
    }
    #[track_caller]
    fn mandar(&mut self, r: &str) {
        self.p.mandar(&mut self.a, r);
    }
    /// Uma mensagem do Windows, como se a janela existisse.
    fn mensagem(&mut self, m: u32, w: usize) {
        self.a.mensagem(Punho { h: Default::default() }, m, w, 0);
    }
    fn hz(&self) -> u32 {
        self.a.d.telas.as_ref().unwrap()[0].atual.hz
    }
    fn recado(&self) -> &str {
        self.a.recado.as_ref().map_or("", |r| &r.texto)
    }
}
const CASOS: [&str; 6] = ["comum", "vazio", "nomes", "erro", "monitores", "lendo"];

#[test]
fn toda_pagina_abre_em_todo_caso() {
    std::thread::scope(|s| {
        for caso in CASOS {
            s.spawn(move || {
                let mut defeitos = std::collections::BTreeSet::new();
                for (l, a) in [(1152.0, 752.0), (720.0, 560.0)] {
                    let mut j = Janela::nova(caso, l, a);
                    // Na janela pequena, sem movimento: cada página já nasce no lugar.
                    j.p.ap.movimento = l > 1000.0;
                    for p in Pagina::TODAS {
                        j.a.ir(p, "");
                        for passo in ["assenta", "tecla pgdn; assenta", "tecla fim; assenta", "tecla inicio; assenta"] {
                            j.mandar(passo);
                            defeitos.extend(j.p.defeitos().into_iter().map(|d| format!("{p:?}: {d}")));
                            assert!(j.p.nomes().len() > 12, "{caso}, {p:?}: quase nada à vista: {:?}", j.p.nomes());
                        }
                    }
                }
                assert!(defeitos.is_empty(), "{caso}: {defeitos:#?}");
            });
        }
    });
}
/// Com um PC comum, nada do que o programa escreve sai cortado com reticências, nem na menor janela.
#[test]
fn nenhum_texto_sai_cortado() {
    let cortes: Vec<String> = std::thread::scope(|s| {
        let v: Vec<_> = [(1152.0, 752.0), (720.0, 560.0)]
            .into_iter()
            .flat_map(|t| Pagina::TODAS.map(|p| (t, p)))
            .map(|((l, a), p)| {
                s.spawn(move || {
                    let mut j = Janela::nova("comum", l, a);
                    j.p.ap.movimento = false;
                    j.a.ir(p, "");
                    j.mandar("assenta");
                    let mut v = std::collections::BTreeSet::new();
                    let mut antes = vec![];
                    // Uma tela por vez, até o fim da página.
                    for _ in 0..40 {
                        v.extend(j.p.cortados().into_iter().map(|t| format!("{l}, {p:?}: {t}")));
                        let agora: Vec<String> = j.p.textos().into_iter().map(String::from).collect();
                        if agora == antes {
                            break;
                        }
                        antes = agora;
                        j.mandar("tecla pgdn; assenta");
                    }
                    v
                })
            })
            .collect();
        v.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert!(cortes.is_empty(), "{cortes:#?}");
}
#[test]
fn o_macaco_nao_derruba_nenhuma_pagina() {
    std::thread::scope(|s| {
        for (i, caso) in CASOS.into_iter().enumerate() {
            s.spawn(move || {
                let mut j = Janela::nova(caso, 1152.0, 752.0);
                for p in Pagina::TODAS {
                    j.a.ir(p, "");
                    j.p.macaco(&mut j.a, i as u32 * 100 + p as u32, 30);
                }
            });
        }
    });
}
#[test]
fn as_setas_chegam_a_ultima_pagina() {
    let mut j = Janela::nova("comum", 1152.0, 752.0);
    for p in &Pagina::TODAS[1..] {
        j.mandar("tecla baixo; assenta");
        assert_eq!(j.a.pagina, *p);
    }
    j.mandar("tecla baixo; assenta");
    assert_eq!(j.a.pagina, Pagina::Windows, "depois da última não há para onde ir");
    for _ in &Pagina::TODAS[1..] {
        j.mandar("tecla cima; assenta");
    }
    assert_eq!(j.a.pagina, Pagina::Aparencia);
}

// Tela -------------------------------------------------------------------------------------------------------------------
/// As teclas do notebook mudam o brilho por fora: voltar à página, à janela ou apertar F5 tem de mostrar o de agora.
#[test]
fn o_brilho_e_relido() {
    let velho = brilho::Brilho::Valor(13);
    for volta in ["outra página", "outra janela", "f5", "tecla do monitor"] {
        let mut j = Janela::em("monitores", Pagina::Tela);
        assert_eq!(j.a.d.brilhos["1"], brilho::Brilho::Valor(80));
        j.a.d.brilhos.insert("1".into(), velho);
        match volta {
            "outra página" => {
                j.a.ir(Pagina::Som, "");
                j.mandar("assenta");
                j.a.ir(Pagina::Tela, "");
            }
            "outra janela" => {
                j.mensagem(WM_ACTIVATE, 0);
                j.mandar("assenta");
                j.mensagem(WM_ACTIVATE, 1);
            }
            "f5" => j.mandar("tecla f5"),
            _ => {
                // Sem nada que peça uma leitura, fica como está: cada conversa pelo cabo custa.
                j.mandar("assenta");
                assert_eq!(j.a.d.brilhos["1"], velho);
                continue;
            }
        }
        j.mandar("assenta");
        assert_eq!(j.a.d.brilhos["1"], brilho::Brilho::Valor(80), "{volta}");
    }
}
#[test]
fn brilho_recusado_volta_ao_de_verdade() {
    let mut j = Janela::em("erro", Pagina::Tela);
    j.a.pedir(Acao::Brilho("1".into(), 20));
    j.mandar("assenta");
    assert_eq!(j.a.d.brilhos["1"], brilho::Brilho::Valor(80));
    assert!(!j.recado().is_empty());
}
#[test]
fn leitura_que_chega_no_arraste_nao_mexe_na_faixa() {
    let mut j = Janela::em("comum", Pagina::Tela);
    j.a.pedir(Acao::Brilho("1".into(), 20));
    j.mandar("assenta");
    let canal = j.a.motor.as_ref().unwrap().canal.clone();
    canal.mandar(Novidade::Brilhos(vec![("1".into(), brilho::Brilho::Valor(55))], false));
    j.mandar("assenta");
    assert_eq!(j.a.d.brilhos["1"], brilho::Brilho::Valor(20), "a leitura é de antes do toque");
    // Solta a faixa: pergunta de novo, e aí vale a resposta (o PC de mentira diz sempre 80).
    j.mandar("passa 1500; assenta");
    assert_eq!(j.a.d.brilhos["1"], brilho::Brilho::Valor(80));
}
#[test]
fn a_pergunta_da_imagem_obedece() {
    for (gesto, hz) in [("tecla enter", 144), ("tecla esc", 144), ("repete enter; clique_em Ficou bom; repete enter; tecla esc", 144), ("tecla tab; tecla enter", 60), ("clique_em Manter", 60), ("clique_em Voltar", 144)] {
        let mut j = Janela::em("comum", Pagina::Tela);
        assert_eq!(j.hz(), 144);
        j.a.pedir(Acao::Tela(monitor::Pedido::Modo("1".into(), monitor::Modo { l: 2560, a: 1440, hz: 60 })));
        j.mandar("assenta");
        assert!(j.a.d.confirmar.is_some() && j.a.tela.experiencia);
        j.mandar(&gesto.replace("clique_em Ficou bom; ", ""));
        j.mandar("assenta");
        assert_eq!((j.hz(), j.a.d.confirmar.is_some(), j.a.tela.experiencia), (hz, false, false), "{gesto}");
    }
}
#[test]
fn escolher_o_que_ja_esta_marcado_nao_pergunta() {
    let mut j = Janela::em("comum", Pagina::Tela);
    for p in [monitor::Pedido::Modo("1".into(), monitor::Modo { l: 2560, a: 1440, hz: 144 }), monitor::Pedido::Girar("1".into(), 0)] {
        j.a.pedir(Acao::Tela(p));
        j.mandar("assenta");
        assert!(j.a.d.confirmar.is_none() && !j.a.tela.experiencia);
    }
}
/// O monitor apagou no meio da troca e a pessoa fechou a janela antes de a pergunta aparecer: a imagem tem de voltar.
#[test]
fn fechar_no_meio_da_troca_desfaz() {
    let mut j = Janela::em("comum", Pagina::Tela);
    let modo = Acao::Tela(monitor::Pedido::Modo("1".into(), monitor::Modo { l: 2560, a: 1440, hz: 60 }));
    j.a.adiantar(&modo, 0.0);
    j.a.motor.as_mut().unwrap().pedir(&modo);
    assert!(j.a.d.confirmar.is_none(), "a pergunta ainda não chegou à janela");
    assert!(j.a.fechar(Punho { h: Default::default() }));
    j.mandar("assenta");
    assert_eq!(j.hz(), 144);
}

// Sistema ----------------------------------------------------------------------------------------------------------------
#[test]
fn parar_a_medicao_do_disco() {
    let mut j = Janela::em("comum", Pagina::Pc);
    let meio = || ocupacao::Estado { letra: "C:".into(), lendo: true, partes: vec![ocupacao::Parte { nome: "Windows".into(), caminho: r"C:\Windows".into(), bytes: 1 << 30 }], fechadas: 0 };
    j.a.d.uso = Some(meio());
    j.a.ir(Pagina::Pc, "discos");
    j.mandar("assenta; clique_em Parar; assenta");
    assert!(j.a.d.uso.is_none(), "parou");
    // A linha que somava ainda manda uma última notícia, que não pode reabrir a conta.
    j.a.motor.as_ref().unwrap().canal.clone().mandar(Novidade::Uso(meio()));
    j.mandar("assenta");
    assert!(j.a.d.uso.is_none(), "continua parado");
    // Medir de novo funciona.
    j.mandar("clique_em O que ocupa; assenta");
    assert!(j.a.d.uso.as_ref().is_some_and(|u| !u.lendo && u.partes.len() == 5));
}

// Busca e navegação ------------------------------------------------------------------------------------------------------
/// A busca promete uma linha: em qualquer PC e jeito de janelas, ela leva a uma linha que existe, ou à que explica por que não.
#[test]
fn a_busca_sempre_chega_a_uma_linha() {
    std::thread::scope(|s| {
        for caso in CASOS.into_iter().filter(|c| *c != "lendo") {
            s.spawn(move || {
                let mut j = Janela::nova(caso, 1152.0, 752.0);
                j.p.ap.movimento = false;
                let mut faltam = vec![];
                for jeito in Jeito::TODOS {
                    j.a.rolagem.cfg.modo = jeito;
                    for (p, linha) in busca::lugares() {
                        // Só estas páginas mudam com o jeito das janelas. Sem nenhum monitor, a página Tela só diz isso.
                        if jeito != Jeito::TODOS[0] && !matches!(p, Pagina::Janelas | Pagina::Atalhos | Pagina::Barra) || caso == "vazio" && p == Pagina::Tela {
                            continue;
                        }
                        j.a.ir(p, linha);
                        j.mandar("passa 50");
                        assert_eq!(j.a.pagina, p);
                        if j.a.memorias[&p].ir.is_some() {
                            faltam.push(format!("{jeito:?}: {p:?}/{linha}"));
                        }
                    }
                }
                assert!(faltam.is_empty(), "{caso}, linhas que não existem: {faltam:#?}");
            });
        }
    });
}
/// Quando a linha pedida não existe, a pessoa fica sabendo por quê.
#[test]
fn a_linha_que_falta_se_explica() {
    let mut j = Janela::em("comum", Pagina::Som);
    for (jeito, linha, diz) in [
        (Jeito::Soltas, "largura", t!("Only the styles that place the windows for you have this. Choose one of them here first.")),
        (Jeito::Lado, "largura", t!("Only the scrolling style has a width to choose: this one splits the whole screen.")),
        (Jeito::Rolar, "dock-amplia", t!("The Dock is part of the macOS style. Choose that style here first.")),
        (Jeito::Rolar, "largura", ""),
        (Jeito::Mac, "dock-amplia", ""),
    ] {
        j.a.rolagem.cfg.modo = jeito;
        j.a.recado = None;
        j.a.ir(Pagina::Janelas, linha);
        j.mandar("passa 100");
        assert_eq!(j.recado(), diz, "{jeito:?}, {linha}");
    }
}
/// Duas linhas com a mesma chave dividiriam o foco, o destaque e o destino da busca.
#[test]
fn cada_linha_tem_a_sua_chave() {
    std::thread::scope(|s| {
        for caso in CASOS {
            s.spawn(move || {
                let mut j = Janela::nova(caso, 1152.0, 752.0);
                for jeito in Jeito::TODOS {
                    j.a.rolagem.cfg.modo = jeito;
                    for p in Pagina::TODAS {
                        j.a.ir(p, "");
                        j.mandar("passa 50");
                        let mut v: Vec<Id> = j.a.memorias[&p].linhas.iter().map(|l| l.id).collect();
                        assert!(!v.is_empty() || caso == "lendo" || caso == "vazio" && p == Pagina::Tela, "{caso}, {p:?} vazia");
                        let n = v.len();
                        v.sort_unstable();
                        v.dedup();
                        assert_eq!(v.len(), n, "{caso}, {jeito:?}, {p:?}: chave repetida");
                    }
                }
            });
        }
    });
}
/// Ctrl e um número abrem as nove primeiras páginas. Depois do 9 os códigos são de outras teclas: Ctrl + `:` não pode abrir nada.
#[test]
fn control_e_um_numero() {
    let mut j = Janela::em("comum", Pagina::Windows);
    for (i, p) in Pagina::TODAS.into_iter().enumerate().take(9) {
        j.mandar(&format!("tecla ctrl+{}; assenta", i + 1));
        assert_eq!(j.a.pagina, p);
    }
    let antes = j.a.pagina;
    for t in ":<=>?@".chars() {
        j.mandar(&format!("tecla ctrl+{t}; assenta"));
        assert_eq!(j.a.pagina, antes, "{t}");
    }
}
/// Na menor janela a lista de páginas não cabe inteira: ela rola com a roda e acompanha o teclado.
#[test]
fn a_lista_de_paginas_rola_na_janela_pequena() {
    let mut j = Janela::nova("comum", 720.0, 420.0);
    j.p.ap.movimento = false;
    for p in Pagina::TODAS {
        j.a.ir(p, "");
        j.mandar("assenta");
        let (r, _) = j.p.peca(p.nome()).unwrap_or_else(|| panic!("{p:?} fora da vista"));
        assert!(r.y >= -0.5 && r.base() <= 420.5 && r.a >= 24.0, "{p:?}: {r:?}");
    }
    assert!(j.p.peca(Pagina::TODAS[0].nome()).is_none_or(|(r, _)| r.base() < 1.0), "a primeira saiu por cima");
    let (r, _) = j.p.peca(Pagina::Windows.nome()).unwrap();
    j.mandar(&format!("roda {} {} 30; assenta; clique_em {}; assenta", r.meio().0, r.meio().1, Pagina::Aparencia.nome()));
    assert_eq!(j.a.pagina, Pagina::Aparencia);
}

/// Na menor janela, os doze tipos de arquivo aparecem com o nome inteiro; rolando, saem as filas que não cabem, sem espremer as outras.
#[test]
fn os_tipos_de_arquivo_cabem_na_janela_pequena() {
    let fichas = |j: &Janela| -> Vec<Ret> {
        let tipos = j.a.d.padroes.as_ref().unwrap();
        tipos.iter().filter_map(|t| j.p.peca(&format!("{}: ", t.nome)).map(|z| z.0)).filter(|r| r.y < 232.0).collect()
    };
    let mut j = Janela::nova("comum", 720.0, 560.0);
    j.a.ir(Pagina::Aplicativos, "");
    j.mandar("assenta");
    let v = fichas(&j);
    assert!(v.len() == 11 && v.iter().all(|r| r.l > 130.0 && r.a >= 30.0 && r.direita() <= 720.0 && r.base() <= 232.0), "{v:?}");
    assert!(v.iter().enumerate().all(|(i, a)| v[..i].iter().all(|b| a.cruza(b).is_none())), "uma por cima da outra: {v:?}");
    j.mandar("roda 400 400 -0.6; assenta");
    let v = fichas(&j);
    assert!(!v.is_empty() && v.len() < 11 && v.iter().all(|r| r.a >= 30.0), "{v:?}");
}

// Aparência, barra, atalhos e voz ------------------------------------------------------------------------------------------
/// O botão do mouse parado no meio da faixa fazia o canto ir e voltar, gravando a cada quadro.
#[test]
fn segurar_os_cantos_parados_nao_treme() {
    let mut j = Janela::em("comum", Pagina::Aparencia);
    j.a.ir(Pagina::Aparencia, "cantos");
    j.mandar("assenta");
    let (r, _) = j.p.peca(t!("Corners")).expect("a faixa dos cantos");
    for parte in [0.31, 0.5104, 0.487, 0.97] {
        let (x, y) = (r.x + r.l * parte, r.meio().1);
        j.mandar(&format!("aperta {x} {y}"));
        let mut v = vec![];
        for _ in 0..8 {
            j.mandar("passa 16");
            v.push(j.a.ap.cantos);
        }
        j.mandar(&format!("solta {x} {y}"));
        assert!(v.windows(2).all(|p| p[0] == p[1]), "{parte}: {v:?}");
        assert!((v[0] - 24.0 * parte).abs() < 1.6, "{parte}: {v:?}");
    }
    // Em uma janela alta, em que a página não rola, a roda é da faixa: um pixel por clique, nos dois sentidos.
    let mut j = Janela::nova("comum", 1152.0, 2600.0);
    j.a.ir(Pagina::Aparencia, "cantos");
    j.mandar("assenta");
    let (r, _) = j.p.peca(t!("Corners")).expect("a faixa dos cantos");
    j.a.ap.cantos = 12.0;
    for (giro, quer) in [(1.0, 13.0), (1.0, 14.0), (-1.0, 13.0), (-1.0, 12.0), (-1.0, 11.0)] {
        j.mandar(&format!("roda {} {} {giro}", r.meio().0, r.meio().1));
        assert_eq!(j.a.ap.cantos, quer, "roda {giro}");
    }
}
/// A mudança aparece na hora e não volta atrás enquanto a gravação não chega à janela; a que vem de fora vale quando chega.
#[test]
fn a_aparencia_nova_nao_pisca() {
    let mut j = Janela::em("comum", Pagina::Aparencia);
    let (vidro, cantos) = (j.a.ap.vidro, j.a.ap.cantos);
    j.a.mudar(|a| a.vidro = !vidro);
    for _ in 0..4 {
        j.mandar("passa 16");
        assert_eq!(j.a.ap.vidro, !vidro);
    }
    // Duas mudanças antes de a primeira voltar: a segunda não pode levar a primeira embora.
    j.a.mudar(|a| a.cantos = cantos + 3.0);
    j.mandar("passa 50");
    assert_eq!((j.a.ap.vidro, j.a.ap.cantos), (!vidro, cantos + 3.0));
    // Outro programa mudou: a dele vale.
    j.p.ap.cantos = 1.0;
    j.mandar("passa 50");
    assert_eq!((j.a.ap.vidro, j.a.ap.cantos), (vidro, 1.0));
}
/// No estilo macOS a barra de fábrica é outra: voltar a ela não pode montar a do estilo padrão.
#[test]
fn a_barra_volta_a_do_proprio_estilo() {
    for jeito in Jeito::TODOS {
        let original = winshell::barra::Barra::original(jeito == Jeito::Mac);
        let mut j = Janela::nova("comum", 1152.0, 752.0);
        j.a.rolagem.cfg.modo = jeito;
        j.a.barra.cfg = original.clone();
        j.a.ir(Pagina::Barra, "padrao");
        j.mandar("passa 300");
        assert!(!j.p.tem(t!("Restore")), "{jeito:?}: já é a original");
        j.a.barra.cfg.andar("estado", -1);
        let mudada = j.a.barra.cfg.clone();
        assert!(mudada != original);
        j.mandar(&format!("assenta; tecla fim; assenta; clique_em {}; assenta", t!("Restore")));
        assert!(j.a.barra.cfg == original, "{jeito:?}");
        // E desfazer devolve a da pessoa.
        j.mandar(&format!("clique_em {}; assenta", t!("Undo")));
        assert!(j.a.barra.cfg == mudada, "{jeito:?}");
    }
}
/// "Desfazer" volta a montagem inteira: depois de outra mudança ele levaria as duas, então some.
#[test]
fn desfazer_nao_leva_a_mudanca_seguinte() {
    let mut j = Janela::em("comum", Pagina::Barra);
    j.a.pedir(Acao::Barra(barra_tela::Pedido::Por("relogio".into(), None)));
    j.mandar("passa 50");
    assert!(j.a.recado.as_ref().is_some_and(|r| r.desfazer.is_some()) && !j.a.barra.cfg.tem("relogio"));
    j.a.pedir(Acao::Barra(barra_tela::Pedido::Andar("plugin:clima".into(), -1)));
    j.mandar("passa 50");
    assert!(j.a.recado.is_none(), "{}", j.recado());
}
/// A configuração muda por baixo de um menu aberto: o que se escolhe nele muda só aquilo.
#[test]
fn o_menu_da_voz_muda_uma_coisa_so() {
    use winshell::voz::Onde;
    let mut j = Janela::em("comum", Pagina::Voz);
    let pacote = j.a.voz.cfg.pacote().0.nome.to_string();
    j.a.voz.cfg.espera = 30;
    for m in [voz_tela::Muda::Lingua(Some("pt".into())), voz_tela::Muda::Onde(Onde::Processador), voz_tela::Muda::Microfone(Some("x".into())), voz_tela::Muda::Ligado(false)] {
        j.a.pedir(Acao::Voz(voz_tela::Pedido::Mudar(m)));
    }
    j.mandar("assenta");
    let c = &j.a.voz.cfg;
    assert_eq!((c.espera, c.lingua.as_deref(), c.onde, c.microfone.as_deref(), c.ligado), (30, Some("pt"), Onde::Processador, Some("x"), false));
    // Escolher o grupo que já está em uso não baixa nada.
    j.a.pedir(Acao::Voz(voz_tela::Pedido::Baixar(Some(pacote))));
    j.mandar("assenta");
    assert!(j.a.voz.baixando.is_none());
}
/// Trocar de línguas com a voz desligada não a liga; o primeiro download, sim.
#[test]
fn baixar_linguas_respeita_o_desligado() {
    for (ligado, pronto, fica) in [(false, true, false), (true, true, true), (false, false, true)] {
        let mut j = Janela::em("comum", Pagina::Voz);
        j.a.voz.de_teste(ligado, pronto);
        j.a.motor.as_ref().unwrap().canal.clone().mandar(Novidade::Voz(voz_tela::Passo::Fim(Some("en".into()), Ok(()))));
        j.mandar("assenta");
        assert_eq!(j.a.voz.cfg.ligado, fica, "ligado {ligado}, pronto {pronto}");
        assert!(!j.recado().is_empty());
    }
}
#[test]
fn remover_o_modelo_de_voz() {
    let mut j = Janela::em("comum", Pagina::Voz);
    j.a.ir(Pagina::Voz, "apagar");
    j.mandar(&format!("assenta; clique_em {}; assenta", t!("Remove")));
    assert!(!j.a.voz.cfg.ligado && !j.p.tem(t!("Remove")));
    assert_eq!(j.recado(), t!("The voice model was removed"));
    // Sem conseguir, a página diz por quê e continua inteira.
    j.a.motor.as_ref().unwrap().canal.clone().mandar(Novidade::Voz(voz_tela::Passo::Apagou(Err("em uso".into()))));
    j.mandar("assenta");
    assert!(j.recado().contains("em uso"));
}
/// Fotografa a janela para olhar. `FOTOS`: "caso pagina largura altura arquivo.png", separados por `;`.
#[test]
#[ignore = "só para olhar"]
fn fotos() {
    for f in std::env::var("FOTOS").unwrap_or_default().split(';').filter(|f| !f.trim().is_empty()) {
        let v: Vec<&str> = f.split_whitespace().collect();
        let [caso, pagina, l, a, arquivo] = v[..] else { panic!("{f}") };
        let caso = CASOS.into_iter().find(|c| *c == caso).unwrap();
        let mut j = Janela::nova(caso, l.parse().unwrap(), a.parse().unwrap());
        j.a.ir(Pagina::de(pagina).unwrap(), "");
        j.mandar(&format!("assenta; foto {arquivo}"));
    }
}
