//! A janela inteira na memória, com o computador inventado de `exemplo`. Nada é encerrado, pausado nem mudado: o motor só anota o que faria.
use crate::{exemplo, motor::Novidade, *};
use winshell::ui::roteiro::Palco;

struct Prova {
    p: Palco,
    t: Tarefas,
    n: u32,
}
impl Prova {
    fn nova() -> Prova {
        let mut p = Palco::novo(opcoes());
        // Os nomes dos programas e dos serviços são os que eles mesmos dão.
        for x in exemplo::amostra(0).processos {
            p.da_pessoa.extend([x.nome, x.descricao, x.caminho]);
        }
        for s in exemplo::servicos() {
            p.da_pessoa.extend([s.nome, s.titulo]);
        }
        let mut x = Prova { p, t: Tarefas::novo(true), n: 48 };
        x.mandar("assenta");
        x
    }
    #[track_caller]
    fn mandar(&mut self, roteiro: &str) {
        self.p.mandar(&mut self.t, roteiro);
    }
    /// Chega uma leitura nova do computador.
    #[track_caller]
    fn ler(&mut self, muda: impl FnOnce(&mut Amostra, &mut Vec<Servico>)) {
        self.n += 1;
        let (mut a, mut s) = (exemplo::amostra(self.n), exemplo::servicos());
        muda(&mut a, &mut s);
        self.t.motor.as_ref().unwrap().entregar(Novidade::Amostra(Box::new(a), Arc::new(s)));
        self.mandar("assenta");
    }
    fn tem(&self, nome: &str) -> bool {
        self.p.tem(nome)
    }
    fn escrito(&self, t: &str) -> bool {
        self.p.textos().contains(&t)
    }
    /// O que o motor faria desde a última pergunta.
    fn feito(&self) -> Vec<String> {
        self.t.motor.as_ref().unwrap().feito.take()
    }
}

#[test]
fn o_painel_se_fecha_quando_o_programa_acaba() {
    for busca in ["", "blend"] {
        let mut p = Prova::nova();
        p.mandar(&format!("texto {busca}; assenta; clique_em Blender; assenta"));
        assert!(p.tem("Encerrar") && p.tem("Fechar detalhes"), "{busca}");
        p.ler(|a, _| a.processos.retain(|x| x.nome != "blender.exe"));
        assert!(!p.tem("Encerrar") && !p.tem("Fechar detalhes"), "{busca}: {:?}", p.p.nomes());
    }
}
/// A busca esconde a linha, mas o painel é dela: os números andam e os botões valem.
#[test]
fn o_painel_continua_valendo_com_a_linha_escondida() {
    let mut p = Prova::nova();
    p.mandar("clique_em Firefox; assenta; texto blender; assenta");
    assert!(!p.tem("Firefox, 14 processos") && p.tem("Encerrar"), "{:?}", p.p.nomes());
    p.ler(|a, _| a.processos.iter_mut().filter(|x| x.nome == "firefox.exe").for_each(|x| x.cpu = if x.id.pid == 3000 { 77.7 } else { 0.0 }));
    assert!(p.escrito("77,7%"), "{:?}", p.p.textos());
    p.mandar("clique_em Encerrar; assenta");
    assert_eq!(p.feito(), ["encerrar [3000, 3001, 3002, 3003, 3004, 3005, 3006, 3007, 3008, 3009, 3010, 3011, 3012, 3013]"]);
}

#[test]
fn cada_tela_mostra_o_seu() {
    let mut p = Prova::nova();
    for (tela, tem) in [("Monitor", "Temperaturas"), ("Programas", "Firefox"), ("Processos", "3011"), ("Quem abriu", "Quem abriu quem"), ("Serviços", "Windows Audio")] {
        p.mandar(&format!("clique_em {tela}; assenta"));
        let t = p.p.textos();
        assert!(t.iter().any(|x| x.contains(tem)), "{tela}: {t:?}");
        assert_eq!(p.p.defeitos(), [""; 0], "{tela}");
    }
}
#[test]
fn a_busca_acha_pelo_nome_e_pelo_numero() {
    let mut p = Prova::nova();
    let linhas = |p: &Prova| p.t.linhas.iter().map(|l| l.arquivo.clone()).collect::<Vec<_>>();
    p.mandar("texto BLEN; assenta");
    assert_eq!(linhas(&p), ["blender.exe"]);
    // Esc limpa; o número acha até o que está dentro de um grupo.
    p.mandar("tecla esc; texto 3005; assenta");
    assert_eq!(linhas(&p), ["firefox.exe"]);
    p.mandar("clique_em Limpar busca; texto zzz; assenta");
    assert!(linhas(&p).is_empty() && p.escrito("Nada com “zzz”"), "{:?}", p.p.textos());
    p.mandar("clique_em Serviços; assenta");
    assert!(p.escrito("Nada com “zzz”"));
    p.mandar("clique_em Limpar busca; texto 1300; assenta");
    assert!(p.tem("Windows Event Log") && p.tem("Base Filtering Engine") && !p.tem("Windows Audio"), "{:?}", p.p.nomes());
}
/// Cada estado oferece só o que o Windows aceita.
#[test]
fn servicos_em_cada_estado() {
    let mut p = Prova::nova();
    p.mandar("clique_em Serviços; assenta");
    assert!(p.escrito("3 rodando, 2 parados"), "{:?}", p.p.textos());
    let botoes = ["Iniciar", "Parar", "Reiniciar", "Continuar"];
    let casos: [(&str, &[&str], &str); 5] = [
        ("Windows Audio", &["Parar", "Reiniciar"], "Reiniciar"),
        ("Print Spooler", &["Iniciar"], "Iniciar"),
        ("Fax", &[], "Desativado: não dá para iniciar"),
        ("Windows Update", &[], "O serviço está mudando…"),
        ("Backup copies", &["Parar", "Continuar"], "Continuar"),
    ];
    for (nome, tem, faz) in casos {
        p.mandar(&format!("clique_em {nome}; assenta"));
        assert_eq!(botoes.iter().copied().filter(|b| p.tem(b)).collect::<Vec<_>>(), tem, "{nome}");
        if tem.is_empty() {
            assert!(p.escrito(faz), "{nome}: {:?}", p.p.textos());
            continue;
        }
        p.mandar(&format!("clique_em {faz}; assenta"));
        let quer = match nome {
            "Windows Audio" => "reiniciar Audiosrv",
            "Print Spooler" => "iniciar Spooler",
            _ => "continuar backupsvc",
        };
        assert_eq!(p.feito(), [quer]);
    }
    // Parar pergunta antes.
    p.mandar("clique_em Windows Audio; assenta; clique_em Parar; assenta; clique_em Cancelar; assenta");
    assert_eq!(p.feito(), [""; 0]);
    p.mandar("clique_em Parar; assenta; clique_em Parar; assenta");
    assert_eq!(p.feito(), ["parar Audiosrv"]);
    // No menu, o mesmo: o que não vale fica apagado.
    let vale = |p: &Prova| p.t.menu.is_some();
    p.mandar("direito_em Fax; assenta");
    assert!(vale(&p) && p.tem("Iniciar") && !p.tem("Continuar"));
    p.mandar("clique_em Iniciar; tecla esc; assenta; direito_em Backup copies; assenta; clique_em Continuar; assenta");
    assert_eq!(p.feito(), ["continuar backupsvc"]);
    // Um que foi removido do Windows leva o painel com ele; uma leitura que falhou, não.
    p.ler(|_, s| s.clear());
    assert!(p.tem("Continuar"));
    p.ler(|_, s| s.retain(|s| s.nome != "backupsvc"));
    assert!(!p.tem("Continuar") && !p.tem("Fechar detalhes"));
}
/// O que derruba mais do que parece pergunta antes, e diz por quê.
#[test]
fn encerrar_pergunta_quando_precisa() {
    let mut p = Prova::nova();
    p.ler(|a, _| {
        let novo = |pid, pai, nome: &str| Processo { id: Id { pid, criacao: i64::MAX / 2 + pid as i64 }, pai, nome: nome.into(), caminho: format!(r"C:\Programs\{nome}"), sessao: 1, cpu: 90.0, ..Default::default() };
        a.processos.extend([novo(7000, 2000, "winshell.exe"), novo(7001, 7000, "winshell-guarda.exe"), novo(7002, 7000, "jogo.exe"), novo(std::process::id(), 7000, "winshell-tarefas.exe")]);
    });
    // Um programa comum acaba na hora.
    p.mandar("clique_em Blender; assenta; clique_em Encerrar; assenta");
    assert_eq!(p.feito(), ["encerrar [4000]"]);
    // A barra, sozinha: pergunta; o resto fica.
    p.mandar("clique_em winshell.exe; tecla delete; assenta");
    assert!(p.escrito("Encerrar winshell.exe?"), "{:?}", p.p.textos());
    p.mandar("clique_em Cancelar; assenta");
    assert_eq!(p.feito(), [""; 0]);
    p.mandar("tecla delete; assenta; clique_em Encerrar; assenta");
    assert_eq!(p.feito(), ["encerrar [7000]"]);
    // Com tudo o que ela abriu: sem o guarda e sem este programa.
    p.mandar("tecla shift+delete; assenta");
    assert!(p.p.textos().iter().any(|t| t.contains("2 processos")), "{:?}", p.p.textos());
    p.mandar("clique_em Encerrar; assenta");
    assert_eq!(p.feito(), ["encerrar [7000, 7002]"]);
    // Este programa, escolhido de propósito.
    p.mandar("clique_em winshell-tarefas.exe; tecla delete; assenta");
    assert_eq!(p.feito(), [format!("encerrar [{}]", std::process::id())]);
}
/// O que já acabou e não saiu, o pausado e o travado oferecem cada um a sua saída.
#[test]
fn estados_que_pedem_atencao() {
    let mut p = Prova::nova();
    p.mandar("texto spreadsheet; assenta; clique_em Old spreadsheet; assenta; clique_em Forçar fechar; assenta");
    assert_eq!(p.feito(), ["forcar [4300]"]);
    p.mandar("clique_em Limpar busca; assenta; clique_em Backup; assenta; clique_em Mais ações; assenta; clique_em Continuar; assenta");
    assert_eq!(p.feito(), ["pausar=0 [4400]"]);
    // Preso no vídeo: sobra reiniciar o vídeo.
    p.mandar("clique_em 3D editor; assenta; clique_em Forçar fechar; assenta; clique_em Reiniciar o vídeo; assenta");
    assert_eq!(p.feito(), ["reiniciar o vídeo"]);
    // O motor conta que outro ficou preso. Com alguém preso no vídeo, o mais provável é ser a mesma causa; sem ninguém, só reiniciando o PC.
    let preso = |p: &Prova| p.t.motor.as_ref().unwrap().entregar(Novidade::Preso(vec![Id { pid: 1, criacao: 1 }], "Jogo".into()));
    preso(&p);
    p.mandar("assenta");
    assert!(p.escrito("Jogo está preso no driver de vídeo"), "{:?}", p.p.textos());
    p.mandar("clique_em Cancelar; assenta");
    p.ler(|a, _| a.processos.retain(|x| !x.preso));
    preso(&p);
    p.mandar("passa 300");
    assert!(!p.tem("Reiniciar o vídeo") && p.p.textos().iter().any(|t| t.starts_with("Jogo foi encerrado, mas está preso")), "{:?}", p.p.textos());
}
/// "Abrir de novo" aparece com o aviso e some com ele.
#[test]
fn o_aviso_deixa_voltar_atras() {
    let mut p = Prova::nova();
    let avisar = |p: &Prova| p.t.motor.as_ref().unwrap().entregar(Novidade::Dizer("Jogo foi encerrado".into(), Some(r"C:\jogo.exe".into())));
    avisar(&p);
    p.mandar("passa 300");
    assert!(p.escrito("Jogo foi encerrado"));
    p.mandar("clique_em Abrir de novo; passa 300");
    assert_eq!(p.feito(), [r"abrir C:\jogo.exe"]);
    avisar(&p);
    p.mandar("passa 9000");
    assert!(!p.tem("Abrir de novo"));
}
/// Ninguém troca de lugar enquanto o mouse anda pela lista; parado, a ordem volta a valer.
#[test]
fn a_lista_nao_muda_sob_o_mouse() {
    let mut p = Prova::nova();
    let primeiro = |p: &Prova| p.t.linhas[0].arquivo.clone();
    assert_eq!(primeiro(&p), "blender.exe");
    p.mandar("rato_em Blender; passa 100");
    let mut a = exemplo::amostra(p.n);
    a.processos.iter_mut().filter(|x| x.nome == "musica.exe").for_each(|x| x.cpu = 99.0);
    p.t.motor.as_ref().unwrap().entregar(Novidade::Amostra(Box::new(a), Arc::new(exemplo::servicos())));
    p.mandar("passa 500");
    assert_eq!(primeiro(&p), "blender.exe");
    p.mandar("passa 3000");
    assert_eq!(primeiro(&p), "musica.exe");
}
/// Os botões que encerram, pausam e param só chegam ao motor, que aqui nada faz; a área de transferência é a do teste.
fn macaco(telas: &[&str]) {
    for (i, tela) in telas.iter().enumerate() {
        let mut p = Prova::nova();
        p.mandar(&format!("clique_em {tela}; assenta"));
        for s in 0..2 {
            p.p.macaco(&mut p.t, i as u32 * 10 + s, 50);
            // No meio da bagunça, um terço dos programas acaba.
            p.ler(|a, _| a.processos.retain(|x| x.id.pid % 3 != s));
        }
    }
}
#[test]
fn macaco_nos_programas() {
    macaco(&["Programas", "Monitor"]);
}
#[test]
fn macaco_nos_processos() {
    macaco(&["Processos", "Quem abriu"]);
}
#[test]
fn macaco_nos_servicos() {
    macaco(&["Serviços"]);
}
