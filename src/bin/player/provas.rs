//! O player inteiro na memória, com um tocador de mentira no lugar do Windows: nada toca, nada aparece e nada sai da pasta do teste.
use crate::{
    controle::Tecla,
    motor::{self, Aviso, Corrente, Faixa, Motivo, Parte, Tocador},
    prefs::Prefs,
    tela::{Chega, Estado, Player},
};
use std::{
    cell::{RefCell, RefMut},
    collections::VecDeque,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::Sender,
    },
    time::{Duration, Instant},
};
use windows::core::Result;
use winshell::ui::{roteiro::Palco, App, Cursor, Imagem, Opcoes, Punho};

/// Uma pasta só deste teste, apagada no fim.
pub struct Pasta(pub PathBuf);
impl Pasta {
    pub fn nova(arquivos: &[&str]) -> Pasta {
        static VEZ: AtomicU32 = AtomicU32::new(0);
        let p = Pasta(std::env::temp_dir().join(format!("winshell-player-{}-{}", std::process::id(), VEZ.fetch_add(1, Ordering::Relaxed))));
        std::fs::create_dir_all(&p.0).unwrap();
        for a in arquivos {
            p.por(a, "nada que toque");
        }
        p
    }
    pub fn por(&self, nome: &str, texto: &str) {
        let c = self.0.join(nome);
        std::fs::create_dir_all(c.parent().unwrap()).unwrap();
        std::fs::write(c, texto).unwrap();
    }
}
impl Drop for Pasta {
    fn drop(&mut self) {
        // Outra linha ainda pode estar lendo um dos arquivos.
        for _ in 0..100 {
            if std::fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// O que o teste decide e vê do tocador.
pub struct Dados {
    /// O que ele avisa ao abrir cada arquivo.
    pub ao_abrir: Vec<Aviso>,
    pub avisos: VecDeque<Aviso>,
    pub dura: Option<f64>,
    pub pos: f64,
    pub toca: bool,
    pub video: bool,
    /// O arquivo deixa pular.
    pub pula: bool,
    pub faixas: Vec<Faixa>,
    /// As faixas que o Windows não sabe tocar.
    pub mudas: Vec<u32>,
    pub abertos: Vec<PathBuf>,
    pub criados: u32,
    pub volume: (f32, bool),
}
struct Falso(Rc<RefCell<Dados>>);
impl Tocador for Falso {
    fn por(&mut self, _: Corrente, c: &Path) -> Result<()> {
        let mut d = self.0.borrow_mut();
        d.abertos.push(c.into());
        (d.pos, d.toca) = (0.0, false);
        d.avisos = d.ao_abrir.clone().into();
        Ok(())
    }
    fn aviso(&mut self) -> Option<Aviso> {
        self.0.borrow_mut().avisos.pop_front()
    }
    fn tocar(&self, sim: bool) {
        self.0.borrow_mut().toca = sim;
    }
    fn tocando(&self) -> bool {
        self.0.borrow().toca
    }
    fn tem_video(&self) -> bool {
        self.0.borrow().video
    }
    fn duracao(&self) -> Option<f64> {
        self.0.borrow().dura
    }
    fn posicao(&self) -> f64 {
        self.0.borrow().pos
    }
    fn pula(&self) -> bool {
        self.0.borrow().pula
    }
    fn ir(&mut self, t: f64, _: bool) -> bool {
        let mut d = self.0.borrow_mut();
        if d.pula {
            d.pos = t;
            d.avisos.push_back(Aviso::Chegou);
        }
        d.pula
    }
    fn volume(&self, v: f32, mudo: bool) {
        self.0.borrow_mut().volume = (v, mudo);
    }
    fn velocidade(&self, _: f64) {}
    fn passo(&self, _: bool) {
        self.0.borrow_mut().toca = false;
    }
    fn medida(&self) -> Option<(f32, f32)> {
        None
    }
    fn faixas(&self) -> Vec<Faixa> {
        self.0.borrow().faixas.clone()
    }
    fn escolher(&self, faixa: u32) {
        let mut d = self.0.borrow_mut();
        for f in &mut d.faixas {
            f.ligada = f.indice == faixa;
        }
        if d.mudas.contains(&faixa) {
            d.avisos.push_back(Aviso::SemParte(Parte::Som));
        }
    }
    fn atualizar(&mut self) -> bool {
        false
    }
    fn imagem(&self) -> Option<&Imagem> {
        None
    }
}

/// Com as preferências de fábrica: outro teste pode ter gravado as dele.
fn player(pedidos: Vec<PathBuf>, d: Rc<RefCell<Dados>>) -> Player {
    let mut app = Player::novo(pedidos, motor::iniciar(), false);
    app.prefs = Prefs::de(None);
    app.faz_motor = Box::new(move |_| {
        d.borrow_mut().criados += 1;
        Ok(Box::new(Falso(d.clone())))
    });
    app
}

/// O player aberto sobre uma pasta de teste. O palco é o último a sair.
pub struct Prova {
    pub app: Player,
    dados: Rc<RefCell<Dados>>,
    /// As teclas de música, que chegam pelo Windows.
    teclas: Sender<Tecla>,
    pub p: Palco,
    pub pasta: Pasta,
}
impl Prova {
    pub fn nova(arquivos: &[&str]) -> Prova {
        let p = Palco::novo(Opcoes { l: 1120.0, a: 690.0, ..Default::default() });
        let dados = Rc::new(RefCell::new(Dados {
            ao_abrir: vec![Aviso::Pronto],
            avisos: VecDeque::new(),
            dura: Some(7200.0),
            pos: 0.0,
            toca: false,
            video: true,
            pula: true,
            faixas: vec![],
            mudas: vec![],
            abertos: vec![],
            criados: 0,
            volume: (0.0, true),
        }));
        let app = player(vec![], dados.clone());
        let teclas = app.manda_teclas.clone().unwrap();
        let mut eu = Prova { app, dados, teclas, p, pasta: Pasta::nova(arquivos) };
        eu.p.da_pessoa = arquivos.iter().map(|a| crate::fila::nome(Path::new(a))).collect();
        eu
    }
    pub fn d(&self) -> RefMut<'_, Dados> {
        self.dados.borrow_mut()
    }
    pub fn mandar(&mut self, roteiro: &str) {
        self.p.mandar(&mut self.app, roteiro);
        let d = self.p.defeitos();
        assert!(d.is_empty(), "{roteiro}: {d:#?}");
    }
    /// Deixa as outras linhas trabalharem até isto valer.
    #[track_caller]
    pub fn ate(&mut self, o_que: &str, vale: impl Fn(&Prova) -> bool) {
        let fim = Instant::now() + Duration::from_secs(30);
        while !vale(self) {
            assert!(Instant::now() < fim, "esperei demais por: {o_que}\nna tela: {:?}", self.p.textos());
            self.p.mandar(&mut self.app, "espera 5");
        }
    }
    pub fn caminho(&self, nome: &str) -> PathBuf {
        self.pasta.0.join(nome)
    }
    /// Como o Explorador entrega.
    pub fn pedir(&mut self, nomes: &[&str]) {
        let _ = self.app.tx.send(Chega::Pedidos(nomes.iter().map(|n| self.caminho(n)).collect()));
    }
    /// Abre e espera tocar.
    #[track_caller]
    pub fn abrir(&mut self, nome: &str) {
        let (c, n) = (self.caminho(nome), self.d().abertos.len());
        self.pedir(&[nome]);
        self.ate(nome, |p| p.d().abertos.len() > n && p.app.fila.qual() == Some(&c) && p.app.estado == Estado::Pronto);
        self.mandar("assenta");
    }
    /// O programa que começa com estes na linha de comando.
    pub fn comecar_com(&mut self, nomes: &[&str]) {
        self.app = player(nomes.iter().map(|n| self.caminho(n)).collect(), self.dados.clone());
    }
    /// Como outro player manda o que recebeu, pela mensagem de verdade entre as janelas.
    pub fn entregar(&mut self, nomes: &[&str]) {
        let t = nomes.iter().map(|n| self.caminho(n).to_string_lossy().into_owned()).collect::<Vec<_>>().join("|");
        let d = crate::janela::testes::nossa(&t);
        assert_eq!(self.app.mensagem(Punho { h: Default::default() }, 0x004A, 0, &d as *const _ as isize), Some(1));
    }
    pub fn teclar(&mut self, teclas: &[Tecla]) {
        for t in teclas {
            let _ = self.teclas.send(*t);
        }
        self.mandar("passa 50");
    }
    pub fn nomes_da_fila(&self) -> Vec<String> {
        self.app.fila.itens.iter().map(|p| crate::fila::nome(p)).collect()
    }
    pub fn avisar(&mut self, a: &[Aviso]) {
        self.d().avisos.extend(a);
        self.mandar("passa 20");
    }
    pub fn escrito(&self, t: &str) -> bool {
        self.p.textos().contains(&t)
    }
    pub fn recado(&self) -> Option<&str> {
        self.app.recado.as_ref().map(|r| r.0.as_str())
    }
}
fn faixa(indice: u32, lingua: &str) -> Faixa {
    Faixa { indice, lingua: lingua.into(), nome: String::new(), ligada: indice == 1 }
}

#[test]
fn filme_com_som_que_o_windows_nao_toca() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    (p.d().ao_abrir, p.d().faixas, p.d().mudas) = (vec![Aviso::SemParte(Parte::Som), Aviso::Pronto], vec![faixa(1, "eng")], vec![1]);
    p.abrir("Filme.mkv");
    assert!(p.app.tocando() && p.escrito(t!("Windows can't play the sound of this video")), "{:?}", p.p.textos());
}
/// Filmes costumam trazer, além do som em DTS, outro que o Windows toca.
#[test]
fn com_outra_faixa_o_som_toca() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    (p.d().ao_abrir, p.d().mudas) = (vec![Aviso::SemParte(Parte::Som), Aviso::Pronto], vec![1, 2, 4]);
    p.d().faixas = vec![faixa(1, "eng"), faixa(2, "eng"), faixa(3, "por"), faixa(4, "spa")];
    p.abrir("Filme.mkv");
    let ligada = |p: &Prova| p.d().faixas.iter().find(|f| f.ligada).map(|f| f.indice);
    assert_eq!((ligada(&p), p.recado()), (Some(3), Some(t!("Windows can't play this sound track, so another one is playing"))));
    // Escolher no menu uma que não toca volta para a que toca.
    p.app.recado = None;
    p.mandar("direito 500 300; assenta; clique_em Áudio; assenta; clique_em Espanhol; passa 100");
    assert_eq!((ligada(&p), p.recado()), (Some(3), Some(t!("Windows can't play this sound track, so another one is playing"))));
}
#[test]
fn placa_de_video_nova_continua_de_onde_estava() {
    let mut p = Prova::nova(&["Ep 1.mkv", "Ep 2.mkv", "Ep 2.srt"]);
    p.pasta.por("Ep 2.srt", "00:01 --> 00:02\nolá\n");
    p.abrir("Ep 2.mkv");
    p.ate("a fila e a legenda", |p| p.app.fila.itens.len() == 2 && p.app.legendas.len() == 1);
    p.d().pos = 3600.0;
    p.mandar("tecla espaco; tecla h; passa 9000");
    let (fila, atraso) = (p.app.fila.clone(), p.app.atraso);
    for vez in 2..4 {
        p.app.dispositivo_novo();
        p.ate("abrir de novo", |p| p.d().criados == vez && p.app.estado == Estado::Pronto);
        p.mandar("passa 100");
        assert_eq!((p.app.posicao(), p.app.tocando(), p.app.fila.clone()), (3600.0, false, fila.clone()));
        assert_eq!((p.app.legenda, p.app.legendas.len(), p.app.atraso, p.recado()), (Some(0), 1, atraso, None));
        assert_eq!(p.app.lembra.onde(&p.caminho("Ep 2.mkv")), Some((3600.0, 7200.0)));
    }
    // Tocando, continua tocando.
    p.mandar("tecla espaco");
    p.app.dispositivo_novo();
    p.ate("abrir de novo", |p| p.d().criados == 4 && p.app.estado == Estado::Pronto);
    assert!(p.app.tocando() && p.app.posicao() == 3600.0);
}
/// A mesma notícia pode chegar pelo tocador, antes de a janela saber.
#[test]
fn tocador_que_perde_a_placa_abre_de_novo_uma_vez() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    p.abrir("Filme.mkv");
    p.d().pos = 1000.0;
    p.avisar(&[Aviso::Falhou(Motivo::Placa), Aviso::Falhou(Motivo::Placa)]);
    p.ate("abrir de novo", |p| p.d().criados == 2 && p.app.estado == Estado::Pronto);
    assert!(p.app.tocando() && p.app.posicao() == 1000.0);
    // Falhando outra vez em seguida, para e diz: abrir sem parar só travaria o PC.
    p.avisar(&[Aviso::Falhou(Motivo::Placa)]);
    assert_eq!((p.app.estado, p.d().criados), (Estado::Falhou(Motivo::Placa), 2));
    // A janela percebeu a troca: agora vai.
    p.app.dispositivo_novo();
    p.ate("abrir de novo", |p| p.d().criados == 3 && p.app.estado == Estado::Pronto);
    assert_eq!(p.app.posicao(), 1000.0);
}
#[test]
fn placa_nova_com_o_video_no_fim_ou_ainda_abrindo() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    p.abrir("Filme.mkv");
    p.d().pos = 7200.0;
    p.avisar(&[Aviso::Acabou]);
    p.app.dispositivo_novo();
    p.mandar("espera 60; assenta");
    assert!(p.app.estado == Estado::Acabou && p.app.video() && p.d().criados == 1);
    p.mandar(&format!("clique_em {}", t!("Play again")));
    p.ate("tocar do começo", |p| p.d().criados == 2 && p.app.tocando());
    assert_eq!(p.app.posicao(), 0.0);
    // Abrindo: o arquivo já estava com o tocador que morreu.
    p.d().ao_abrir = vec![];
    p.pedir(&["Filme.mkv"]);
    p.ate("chegar ao tocador", |p| p.d().abertos.len() == 3);
    p.app.dispositivo_novo();
    p.d().ao_abrir = vec![Aviso::Pronto];
    p.ate("abrir de novo", |p| p.d().criados == 3 && p.app.tocando());
}
#[test]
fn pen_drive_tirado_guarda_o_lugar_e_diz_o_motivo() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    p.abrir("Filme.mkv");
    p.d().pos = 3600.0;
    // O Windows repete o mesmo erro duas vezes.
    p.avisar(&[Aviso::Falhou(Motivo::Leitura), Aviso::Falhou(Motivo::Leitura)]);
    let c = p.caminho("Filme.mkv");
    assert_eq!((p.app.estado, p.app.lembra.onde(&c)), (Estado::Falhou(Motivo::Leitura), Some((3600.0, 7200.0))));
    p.mandar(&format!("assenta; clique_em {}", t!("Try again")));
    p.ate("voltar a tocar", |p| p.app.estado == Estado::Pronto);
    assert!(p.app.tocando() && p.app.posicao() == 3600.0);
}
#[test]
fn arquivo_que_sumiu_e_tocador_que_nao_abre() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    p.pedir(&["Não há.mkv"]);
    p.ate("falhar", |p| p.app.estado == Estado::Falhou(Motivo::Leitura));
    p.app.faz_motor = Box::new(|_| Err(windows::Win32::Foundation::E_FAIL.into()));
    p.app.motor = None;
    p.pedir(&["Filme.mkv"]);
    p.ate("falhar", |p| p.app.estado == Estado::Falhou(Motivo::Tocador));
    p.mandar("assenta");
}
/// O Windows avisa a imagem que recusa, menos em um .mkv: ali quem sabe que ela existe é o nosso leitor.
#[test]
fn so_o_som_tem_explicacao() {
    let sem_imagem = Some(t!("Windows can't show this kind of video, so only the sound is playing"));
    let mut p = Prova::nova(&["Podcast.mp4", "Filme.mov", "Filme.mkv", "Podcast.webm"]);
    std::fs::write(p.caminho("Filme.mkv"), crate::mkv::testes::so_com(1)).unwrap();
    std::fs::write(p.caminho("Podcast.webm"), crate::mkv::testes::so_com(2)).unwrap();
    p.d().video = false;
    // Um .mp4 só com som não tem imagem nenhuma para mostrar.
    for nome in ["Podcast.mp4", "Podcast.webm"] {
        p.abrir(nome);
        p.mandar("espera 100; passa 100");
        assert!(p.recado().is_none() && !p.app.video(), "{nome}: {:?}", p.recado());
    }
    p.d().ao_abrir = vec![Aviso::SemParte(Parte::Imagem), Aviso::Pronto];
    p.abrir("Filme.mov");
    assert_eq!(p.recado(), sem_imagem);
    p.d().ao_abrir = vec![Aviso::Pronto];
    p.abrir("Filme.mkv");
    p.ate("ler o .mkv", |p| p.recado() == sem_imagem);
}
/// O Windows abre um programa por arquivo escolhido: o primeiro vira a janela e os outros mandam os seus, em qualquer ordem.
#[test]
fn varios_arquivos_escolhidos_entram_todos() {
    for (linha_de_comando, outros, abertos) in [("Ep 1.mkv", ["Ep 10.mkv", "Ep 2.mkv"], vec!["Ep 1.mkv"]), ("Ep 2.mkv", ["Ep 10.mkv", "Ep 1.mkv"], vec!["Ep 2.mkv", "Ep 1.mkv"])] {
        let mut p = Prova::nova(&["Ep 1.mkv", "Ep 2.mkv", "Ep 10.mkv", "Ep 3.mkv"]);
        p.comecar_com(&[linha_de_comando]);
        p.ate("o primeiro", |p| p.d().abertos.len() == 1);
        for o in outros {
            p.entregar(&[o]);
            p.mandar("espera 30");
        }
        p.ate("a fila certa", |p| p.nomes_da_fila() == ["Ep 1", "Ep 2", "Ep 10"]);
        // Nem a fila dos vizinhos da pasta, que chega depois, entra no lugar dela.
        p.mandar("espera 150");
        assert_eq!((p.nomes_da_fila(), p.app.fila.atual), (vec!["Ep 1".into(), "Ep 2".into(), "Ep 10".into()], 0));
        // O que já era o primeiro não recomeça.
        assert_eq!(p.d().abertos, abertos.iter().map(|n| p.caminho(n)).collect::<Vec<_>>());
    }
}
/// A mensagem dos outros pode chegar antes do primeiro quadro.
#[test]
fn arquivo_entregue_cedo_nao_se_perde() {
    let mut p = Prova::nova(&["Ep 1.mkv", "Ep 2.mkv"]);
    p.comecar_com(&["Ep 1.mkv"]);
    p.entregar(&["Ep 2.mkv"]);
    p.ate("tocar", |p| p.app.tocando());
    assert_eq!((p.nomes_da_fila(), p.d().abertos.clone()), (vec!["Ep 1".into(), "Ep 2".into()], vec![p.caminho("Ep 1.mkv")]));
}
#[test]
fn video_e_legenda_soltos_juntos() {
    let mut p = Prova::nova(&["Filme.mkv", "Outro.mkv"]);
    p.pasta.por("legenda baixada.srt", "00:01 --> 00:02\nolá\n");
    p.app.prefs.legendas = false;
    p.pedir(&["legenda baixada.srt", "Filme.mkv"]);
    p.ate("o filme e a legenda", |p| p.app.tocando() && p.app.legenda.is_some());
    p.mandar("espera 100");
    assert_eq!((p.app.legenda, p.app.legendas.len(), p.app.legendas[0].falas[0].texto.as_str()), (Some(0), 1, "olá"));
    assert!(p.nomes_da_fila() == ["Filme", "Outro"] && p.app.estado == Estado::Pronto);
    // Outra legenda sobre o vídeo aberto entra nele; a mesma de novo não aparece duas vezes.
    p.pasta.por("outra.vtt", "WEBVTT\n\n00:01.000 --> 00:02.000\noi\n");
    p.pedir(&["outra.vtt", "legenda baixada.srt"]);
    p.ate("as duas", |p| p.app.legendas.len() == 2);
    p.mandar("espera 100");
    assert!(p.app.legendas.len() == 2 && p.app.tocando() && p.d().abertos.len() == 1);
}
/// A língua da pessoa, onde quer que ela esteja: uma legenda em outra língua ao lado do vídeo não esconde a de dentro dele.
#[test]
fn a_legenda_na_lingua_da_pessoa() {
    let mut p = Prova::nova(&["Filme.mkv", "Outro.mkv"]);
    let dentro = crate::mkv::testes::com_legendas(&[("en", true, false, "hi"), ("pt-BR", false, true, "PADARIA"), ("pt-BR", false, false, "oi")]);
    std::fs::write(p.caminho("Filme.mkv"), &dentro).unwrap();
    std::fs::write(p.caminho("Outro.mkv"), &dentro).unwrap();
    p.pasta.por("Filme.en.srt", "00:01 --> 00:03\nhello\n");
    p.pasta.por("Outro.srt", "00:01 --> 00:03\nbaixada\n");
    for (video, na_tela) in [("Filme.mkv", "oi"), ("Outro.mkv", "baixada")] {
        p.abrir(video);
        p.d().pos = 2.0;
        p.ate("as de fora e as de dentro", |p| p.app.legendas.len() == 4 && p.app.legendas.iter().all(|l| !l.falas.is_empty()));
        p.mandar("passa 100");
        assert_eq!(p.app.dizendo(), na_tela, "{video}");
    }
    // Depois que a pessoa escolhe, as que chegam não mudam mais nada.
    p.mandar("tecla c; passa 100");
    let escolhida = p.app.legenda;
    let _ = p.app.tx.send(Chega::Soltas(2, vec![("pt-BR".into(), vec![])]));
    p.ate("mais uma", |p| p.app.legendas.len() == 5);
    assert_eq!(p.app.legenda, escolhida);
}
#[test]
fn pastas_abrem_e_o_que_nao_toca_fica_de_fora() {
    let mut p = Prova::nova(&["Disco 2/1 b.mp3", "Disco 1/2 b.mp3", "Disco 1/1 a.mp3", "Disco 1/capa.jpg", "Vazia/leia.txt", "Solta.mp3"]);
    p.pedir(&["Disco 1", "Disco 2", "Solta.mp3"]);
    p.ate("tocar", |p| p.app.tocando());
    assert_eq!(p.nomes_da_fila(), ["1 a", "2 b", "1 b", "Solta"]);
    // Sem nada para tocar, o que já tocava continua.
    for nada in [vec!["Vazia"], vec!["Vazia", "Disco 1/capa.srt"]] {
        p.app.recado = None;
        p.pedir(&nada);
        p.ate("avisar", |p| p.recado() == Some(t!("Nothing to play in there")));
        assert!(p.app.tocando() && p.nomes_da_fila().len() == 4 && p.d().abertos.len() == 1, "{nada:?}");
    }
    // Com a tela inicial, volta para ela.
    p.app.parar();
    p.pasta.por("só.srt", "00:01 --> 00:02\nolá\n");
    for nada in [vec!["Vazia"], vec!["só.srt"], vec!["Vazia", "não há.mp3"]] {
        p.app.recado = None;
        p.pedir(&nada);
        p.ate("avisar", |p| p.recado() == Some(t!("Nothing to play in there")));
        assert!(p.app.estado == Estado::Vazio && p.d().abertos.len() == 1, "{nada:?}");
    }
}
/// Gravações interrompidas não dizem quanto duram, e o tocador não sabe pular nelas.
#[test]
fn video_sem_duracao_nao_congela() {
    let mut p = Prova::nova(&["Gravação.webm"]);
    (p.d().dura, p.d().pula) = (None, false);
    p.abrir("Gravação.webm");
    p.d().pos = 65.0;
    for t in ["dir", "esq", "ctrl+dir", "l", "5", "0"] {
        p.app.eco = None;
        p.mandar(&format!("tecla {t}"));
        assert_eq!((p.app.posicao(), p.app.eco.as_ref().map(|e| e.texto.as_str())), (65.0, Some(t!("Can't skip in this file"))), "{t}");
    }
    p.mandar("rato 500 300; rato 520 320; passa 400");
    assert!(p.escrito("1:05") && !p.escrito("0:00") && !p.p.tem(t!("Position|in the video")) && !p.p.tem(t!("Forward 10 seconds")), "{:?}", p.p.textos());
    // Do começo, só abrindo de novo.
    p.mandar("tecla inicio");
    p.ate("abrir de novo", |p| p.d().abertos.len() == 2 && p.app.tocando());
    assert_eq!(p.app.posicao(), 0.0);
}

/// O ponteiro é sempre o mesmo que a pessoa vê: se ele anda, por mais devagar que seja, aparece.
#[test]
fn mexer_devagar_traz_o_ponteiro_e_os_controles() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    p.abrir("Filme.mkv");
    let controles = |p: &Prova| p.p.tem(t!("Full screen"));
    p.mandar("rato 500 200; rato 520 200; passa 300");
    assert!(controles(&p) && p.p.cursor() != Cursor::Nenhum);
    p.mandar("passa 5000");
    assert!(!controles(&p) && p.p.cursor() == Cursor::Nenhum);
    // O tremor de um mouse parado na mesa não conta.
    for i in 0..120 {
        p.mandar(&format!("rato {} 200", 520 + i % 3 - 1));
        assert!(p.p.cursor() == Cursor::Nenhum, "{i}");
    }
    // Um ponto por quadro: em um segundo o ponteiro atravessa um botão inteiro.
    for i in 0..20 {
        p.mandar(&format!("rato {} 200", 520 + i));
    }
    p.mandar("passa 200");
    assert!(controles(&p) && p.p.cursor() != Cursor::Nenhum);
}
#[test]
fn controles_ficam_enquanto_ha_motivo() {
    let mut p = Prova::nova(&["Filme.mkv", "Outro.mkv"]);
    p.abrir("Filme.mkv");
    let controles = |p: &Prova| p.p.tem(t!("Full screen"));
    // Em pausa, sobre eles, com um menu, com a fila ou andando pelo teclado, não somem.
    for (entra, sai) in [
        ("tecla espaco", "tecla espaco"),
        ("rato 560 300; rato 560 640", "rato 560 300"),
        ("direito 560 300", "tecla esc"),
        ("tecla q", "tecla q"),
        ("tecla tab; passa 300; tecla tab", "clique 560 300; clique 560 300"),
    ] {
        p.mandar(entra);
        p.mandar("passa 6000");
        assert!(controles(&p), "{entra}");
        p.mandar(sai);
        p.mandar("passa 6000");
        assert!(!controles(&p), "{sai}");
    }
}
/// Segurar a barra no fim fazia a música acabar, a seguinte abrir já no fim, e assim até a última.
#[test]
fn segurar_a_barra_no_fim_nao_pula_musicas() {
    use crate::controle::Tecla::Proximo;
    let mut p = Prova::nova(&["1.mp3", "2.mp3", "3.mp3"]);
    (p.d().video, p.d().dura) = (false, Some(200.0));
    p.abrir("1.mp3");
    p.ate("a fila", |p| p.app.fila.itens.len() == 3);
    let b = p.p.peca(t!("Position|in the video")).unwrap().0;
    let (x, y) = (b.direita() - 1.0, b.meio().1);
    p.mandar(&format!("aperta {} {y}; rato {x} {y}", b.x + 20.0));
    for i in 0..4 {
        p.avisar(&[Aviso::Acabou]);
        p.mandar(&format!("rato {} {y}; espera 60", x - i as f32));
    }
    assert_eq!((p.d().abertos.len(), p.app.fila.atual), (1, 0));
    // Solta no meio: continua dali.
    let meio = b.meio().0;
    p.d().toca = false;
    p.mandar(&format!("solta {meio} {y}"));
    assert!((p.app.posicao() - 100.0).abs() < 2.0 && p.app.tocando(), "{}", p.app.posicao());
    // Acabando com o botão solto, passa uma só; e a seguinte não vai junto com um botão que já estava apertado.
    p.avisar(&[Aviso::Acabou]);
    p.ate("a segunda", |p| p.app.fila.atual == 1 && p.app.tocando());
    p.mandar(&format!("aperta {meio} {y}"));
    p.teclar(&[Proximo]);
    p.ate("a terceira", |p| p.app.fila.atual == 2 && p.app.tocando());
    p.mandar(&format!("rato {x} {y}; espera 60; rato {} {y}", x - 5.0));
    assert_eq!(p.d().pos, 0.0);
    p.mandar(&format!("solta {x} {y}; aperta {meio} {y}; solta {meio} {y}"));
    assert!((p.d().pos - 100.0).abs() < 2.0);
}
#[test]
fn arquivo_trocado_com_o_mesmo_nome_comeca_do_comeco() {
    let mut p = Prova::nova(&["video.mp4"]);
    let c = p.caminho("video.mp4");
    for (dura, volta) in [(Some(3600.0), 1800.0), (Some(3601.5), 1800.0), (Some(1700.0), 0.0), (Some(3650.0), 0.0), (None, 0.0)] {
        p.app.lembra.anotar(&c, 1800.0, 3600.0);
        p.app.recado = None;
        p.d().dura = dura;
        p.abrir("video.mp4");
        assert_eq!((p.app.posicao(), p.recado().is_some()), (volta, volta > 0.0), "{dura:?}");
        p.app.motor = None;
    }
}
/// Uma queda de luz não avisa: o lugar já tem de estar guardado.
#[test]
fn o_lugar_e_guardado_de_tempos_em_tempos() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    let c = p.caminho("Filme.mkv");
    p.abrir("Filme.mkv");
    p.d().pos = 3600.0;
    p.mandar("passa 10000");
    assert_eq!(p.app.lembra.onde(&c), None);
    p.mandar("passa 11000");
    assert_eq!(p.app.lembra.onde(&c), Some((3600.0, 7200.0)));
    // Em pausa não há nada novo: o lugar já ficou guardado ao pausar.
    p.d().pos = 4000.0;
    p.mandar("tecla espaco");
    assert_eq!(p.app.lembra.onde(&c), Some((4000.0, 7200.0)));
}
/// O fim do programa: pelo X, ou pelo Windows ao desligar, que passa pelo mesmo lugar.
#[test]
fn fechar_guarda_o_lugar_e_solta_o_tocador() {
    let mut p = Prova::nova(&["Filme.mkv"]);
    let c = p.caminho("Filme.mkv");
    p.abrir("Filme.mkv");
    p.d().pos = 1234.0;
    assert!(p.app.fechar(Punho { h: Default::default() }) && p.app.motor.is_none());
    // Ao desligar a janela ainda vive um instante: um quadro a mais, ou fechar outra vez, não estraga o que foi guardado.
    p.mandar("passa 50");
    p.app.fechar(Punho { h: Default::default() });
    assert_eq!(p.app.lembra.onde(&c), Some((1234.0, 7200.0)));
}
/// Na tela inicial: quanto falta, quanto dura, ou nada quando não se sabe.
#[test]
fn cartoes_do_que_ja_tocou() {
    use crate::lembranca::Item;
    let mut p = Prova::nova(&[]);
    let item = |n: &str, pos, dura| Item { caminho: p.caminho(n), pos, dura };
    p.app.recentes = Some(vec![item("Meio.mkv", 600.0, 3600.0), item("Inteiro.mp3", 0.0, 200.0), item("Gravação.webm", 0.0, 0.0)]);
    p.mandar("assenta");
    assert!(p.escrito(&tf!("{tempo} left", tempo = "50:00")) && p.escrito("3:20"), "{:?}", p.p.textos());
    assert!(p.p.tem("Gravação") && !p.escrito("0:00"), "{:?}", p.p.textos());
}
#[test]
fn no_fim_segue_o_que_a_pessoa_pediu() {
    use crate::prefs::Repetir::*;
    // Vídeo, repetir, seguir sozinho, de qual; e para qual vai. `None`: para na tela do fim.
    for (video, repetir, seguir, de, vai) in [
        (true, Nao, false, 0, None),
        (true, Nao, true, 0, Some(1)),
        (true, Nao, true, 1, None),
        (true, Tudo, false, 0, Some(1)),
        (true, Tudo, false, 1, Some(0)),
        (true, Um, true, 0, Some(0)),
        (false, Nao, false, 0, Some(1)),
        (false, Nao, false, 1, None),
        (false, Tudo, false, 1, Some(0)),
        (false, Um, false, 1, Some(1)),
    ] {
        let caso = (video, repetir, seguir, de);
        let nomes = if video { ["1.mkv", "2.mkv"] } else { ["1.mp3", "2.mp3"] };
        let mut p = Prova::nova(&nomes);
        p.d().video = video;
        (p.app.prefs.repetir, p.app.prefs.seguir) = (repetir, seguir);
        p.abrir(nomes[de]);
        p.ate("a fila", |p| p.app.fila.itens.len() == 2);
        (p.d().pos, p.d().toca) = (7200.0, false);
        p.avisar(&[Aviso::Acabou]);
        match vai {
            Some(i) => {
                p.ate("seguir", |p| p.app.tocando());
                assert_eq!((p.app.fila.atual, p.app.posicao()), (i, 0.0), "{caso:?}");
            }
            None => {
                p.mandar("espera 60");
                assert_eq!((p.app.estado, p.app.fila.atual, p.app.lembra.onde(&p.caminho(nomes[de]))), (Estado::Acabou, de, None), "{caso:?}");
            }
        }
    }
}
/// O botão diz a verdade: com "repetir tudo", depois do último vem o primeiro.
#[test]
fn proximo_e_anterior() {
    use crate::prefs::Repetir;
    let mut p = Prova::nova(&["1.mkv", "2.mkv"]);
    p.abrir("2.mkv");
    p.ate("a fila", |p| p.app.fila.itens.len() == 2);
    p.mandar("rato 500 300; rato 520 300; passa 300");
    assert!(!p.p.tem(t!("Next")) && p.p.tem(t!("Previous")));
    p.mandar("tecla n");
    assert_eq!(p.app.eco.as_ref().map(|e| e.texto.as_str()), Some(t!("This is the last one")));
    p.app.prefs.repetir = Repetir::Tudo;
    p.mandar(&format!("rato 540 300; passa 300; clique_em {}", t!("Next")));
    p.ate("o primeiro", |p| p.app.fila.atual == 0 && p.app.tocando());
    // No meio, "anterior" volta ao começo; nos primeiros segundos, vai para o de antes.
    p.mandar("tecla n");
    p.ate("o segundo", |p| p.app.fila.atual == 1 && p.app.tocando());
    p.d().pos = 4.5;
    p.mandar("tecla p; espera 60");
    assert_eq!((p.app.fila.atual, p.app.posicao()), (1, 0.0));
    p.d().pos = 3.5;
    p.mandar("tecla p");
    p.ate("o primeiro", |p| p.app.fila.atual == 0 && p.app.tocando());
}
#[test]
fn teclas_de_midia_enquanto_abre() {
    use crate::controle::Tecla::*;
    for (teclas, toca) in [(vec![Tocar], true), (vec![Pausar], false), (vec![Tocar, Tocar], true), (vec![Pausar, Tocar], true), (vec![], true)] {
        let mut p = Prova::nova(&["Filme.mkv"]);
        p.d().ao_abrir = vec![];
        p.pedir(&["Filme.mkv"]);
        p.ate("chegar ao tocador", |p| p.d().abertos.len() == 1);
        p.teclar(&teclas);
        p.avisar(&[Aviso::Pronto]);
        assert!(p.app.estado == Estado::Pronto && p.app.tocando() == toca, "{teclas:?}");
    }
}

#[test]
fn tela_inicial() {
    use crate::lembranca::Item;
    let mut p = Prova::nova(&["Filme.mkv"]);
    p.app.recentes = Some(vec![]);
    p.mandar("assenta");
    assert!(p.escrito(t!("What are we playing?")) && !p.p.tem(t!("Full screen")));
    p.mandar(&format!("clique_em {}; clique_em {}; tecla ctrl+o; tecla ctrl+shift+o", t!("Open"), t!("Open folder")));
    assert_eq!(p.p.pedidos.iter().filter(|n| **n == "escolher").count(), 4);
    // As teclas de tocar não têm o que fazer aqui.
    p.mandar("tecla espaco; tecla n; tecla q; tecla m; tecla 5; assenta");
    assert!(p.app.estado == Estado::Vazio && !p.app.ver_fila && !p.app.prefs.mudo);
    let c = p.caminho("Filme.mkv");
    p.app.recentes = Some(vec![Item { caminho: c.clone(), pos: 600.0, dura: 3600.0 }]);
    for t in ["460 340", "700 460", "1120 690"] {
        p.mandar(&format!("tamanho {t}; assenta"));
        assert!(p.escrito(t!("Last played")) && p.p.cortados().is_empty(), "{t}: {:?}", p.p.cortados());
    }
    p.mandar("clique_em Filme");
    p.ate("tocar o do cartão", |p| p.app.tocando() && p.d().abertos == [c.clone()]);
    // Limpar a lista vale na hora.
    let mut p = Prova::nova(&["Filme.mkv"]);
    p.app.lembra.anotar(&p.caminho("Filme.mkv"), 600.0, 3600.0);
    p.app.recentes = Some(p.app.lembra.0.clone());
    p.mandar(&format!("assenta; clique_em {}; assenta", t!("Clear this list")));
    assert!(p.app.lembra.0.is_empty() && p.escrito(t!("What are we playing?")));
}
#[test]
fn cada_erro_diz_o_que_fazer() {
    for (m, titulo, botao) in [
        (Motivo::Formato, t!("Windows can't play this file"), Some(t!("Open with another app"))),
        (Motivo::Leitura, t!("Couldn't read this file"), Some(t!("Try again"))),
        (Motivo::Tocador, t!("Windows couldn't start playing"), Some(t!("Try again"))),
        (Motivo::SemMidia, t!("This Windows came without media support"), None),
    ] {
        let mut p = Prova::nova(&["1.mkv", "2.mkv"]);
        p.abrir("1.mkv");
        p.ate("a fila", |p| p.app.fila.itens.len() == 2);
        p.avisar(&[Aviso::Falhou(m)]);
        p.mandar("assenta");
        assert!(p.escrito(titulo) && p.p.tem(t!("Play next")), "{m:?}: {:?}", p.p.textos());
        for b in [t!("Open with another app"), t!("Try again")] {
            assert_eq!(p.p.tem(b), botao == Some(b), "{m:?}: {b}");
        }
        if let Some(b) = botao {
            let antes = p.d().abertos.len();
            p.mandar(&format!("clique_em {b}"));
            if m == Motivo::Formato {
                assert!(p.p.pedidos.contains(&"abrir com"));
            } else {
                p.ate("abrir de novo", |p| p.d().abertos.len() == antes + 1 && p.app.tocando());
                p.avisar(&[Aviso::Falhou(m)]);
                p.mandar("assenta");
            }
        }
        p.mandar(&format!("clique_em {}", t!("Play next")));
        p.ate("o próximo", |p| p.app.fila.atual == 1 && p.app.tocando());
        // No último não há próximo a oferecer.
        p.avisar(&[Aviso::Falhou(m)]);
        p.mandar("assenta");
        assert!(p.escrito(titulo) && !p.p.tem(t!("Play next")), "{m:?}");
    }
}
#[test]
fn a_fila_inteira() {
    let nomes: Vec<String> = (1..=60).map(|i| format!("Faixa {i:02}.mp3")).collect();
    let nomes: Vec<&str> = nomes.iter().map(|n| n.as_str()).collect();
    let mut p = Prova::nova(&nomes);
    p.d().video = false;
    p.abrir("Faixa 40.mp3");
    p.ate("a fila", |p| p.app.fila.itens.len() == 60);
    p.mandar("tecla q; assenta");
    // Abre já no que está tocando, no meio da lista.
    assert!(p.p.tem("Faixa 40") && !p.p.tem("Faixa 01"), "{:?}", p.p.nomes());
    p.mandar("clique_em Faixa 40; assenta");
    assert!(!p.app.tocando() && p.app.fila.atual == 39);
    p.mandar("clique_em Faixa 38");
    p.ate("a escolhida", |p| p.app.fila.atual == 37 && p.app.tocando());
    // Misturar só mexe no que falta.
    let antes = p.nomes_da_fila();
    p.mandar(&format!("clique_em {}; assenta", t!("Shuffle what's left")));
    let mut depois = p.nomes_da_fila();
    assert!(antes[..38] == depois[..38] && antes != depois);
    depois.sort();
    assert_eq!(antes, depois);
    for n in [t!("Repeat: off"), t!("Repeat: everything"), t!("Repeat: this one")] {
        p.mandar(&format!("clique_em {n}; assenta"));
    }
    assert!(p.p.tem(t!("Repeat: off")));
    // Perto do fim, a lista acompanha.
    p.mandar("roda 1000 400 -100; assenta");
    assert!(!p.p.tem("Faixa 38"));
    p.mandar("tecla esc; assenta");
    assert!(!p.app.ver_fila && !p.p.tem(t!("Shuffle what's left")));
}
#[test]
fn legendas_pelo_menu_e_pelo_teclado() {
    let mut p = Prova::nova(&["Filme.mp4"]);
    p.pasta.por("Filme.pt-BR.srt", "00:10 --> 00:20\nbom dia\n");
    p.pasta.por("Filme.en.srt", "00:10 --> 00:20\ngood morning\n");
    p.abrir("Filme.mp4");
    p.ate("as legendas", |p| p.app.legendas.len() == 2);
    p.d().pos = 15.0;
    p.mandar("passa 50");
    assert_eq!(p.app.dizendo(), "bom dia");
    let menu = format!("direito 500 300; assenta; clique_em {}; assenta", t!("Subtitles"));
    p.mandar(&format!("{menu}; clique_em {}; assenta", t!("Off")));
    assert!(p.app.dizendo().is_empty() && !p.app.prefs.legendas);
    // Sem nenhuma na tela, não há tamanho nem tempo a acertar.
    p.mandar(&menu);
    assert!(!p.p.tem(t!("Text size")) && p.p.tem(t!("Open subtitles…")));
    p.mandar("tecla esc; tecla esc; assenta; tecla s; passa 50");
    let primeira = p.app.dizendo();
    p.mandar("tecla s; passa 50");
    assert!(!primeira.is_empty() && !p.app.dizendo().is_empty() && p.app.dizendo() != primeira);
    p.mandar(&format!("{menu}; clique_em {}; assenta; clique_em {}; assenta", t!("Text size"), t!("Large")));
    assert_eq!(p.app.prefs.tamanho, 2);
    // Adiantar e atrasar andam um décimo, e a legenda vai junto.
    p.d().pos = 9.95;
    p.mandar("passa 50");
    assert_eq!(p.app.dizendo(), "");
    p.mandar("tecla g; passa 50");
    assert!((p.app.atraso + 0.1).abs() < 1e-9 && !p.app.dizendo().is_empty());
    p.mandar("tecla h; tecla h; passa 50");
    assert!((p.app.atraso - 0.1).abs() < 1e-9 && p.app.dizendo().is_empty());
}
/// A legenda sobe para os controles passarem, e desce quando eles saem.
#[test]
fn os_controles_nao_cobrem_a_legenda() {
    let mut p = Prova::nova(&["Filme.mp4"]);
    p.pasta.por("Filme.srt", "00:10 --> 99:00\nOLÁ OLÁ OLÁ\n");
    p.abrir("Filme.mp4");
    p.ate("a legenda", |p| p.app.legendas.len() == 1);
    p.d().pos = 15.0;
    // De que altura a que altura há letra branca, na faixa do meio, acima de onde ficam os controles ou no lugar deles.
    let brancos = |p: &mut Prova, de: u32, ate: u32| {
        let x = p.p.pixels(&mut p.app).unwrap();
        (de..ate).flat_map(|y| (430..690).map(move |c| (c, y))).filter(|(c, y)| x.dados[((y * x.l + c) * 4) as usize..][..3].iter().all(|v| *v > 240)).count()
    };
    let alto = 690 - crate::controles::ALTO as u32;
    p.mandar("rato 500 200; rato 520 200; passa 600");
    assert!(p.p.tem(t!("Full screen")) && brancos(&mut p, alto - 130, alto) > 200);
    p.mandar("passa 6000");
    assert!(!p.p.tem(t!("Full screen")) && brancos(&mut p, alto, 690) > 200 && brancos(&mut p, alto - 130, alto) == 0);
}
/// Gestos ao acaso, com o tocador de mentira avisando de tudo no meio. Nada sai da pasta do teste: escolher arquivos, mostrar na pasta
/// e abrir com outro programa só ficam pedidos, e a lista do que já tocou não é gravada em disco.
fn macaco(sementes: std::ops::Range<u32>, arquivos: &[&str], video: bool) {
    for s in sementes {
        let mut p = Prova::nova(arquivos);
        (p.d().video, p.d().faixas, p.d().mudas) = (video, vec![faixa(1, "eng"), faixa(2, "por")], vec![2]);
        p.pasta.por("1.pt-BR.srt", "00:01 --> 99:00\nolá\n");
        p.p.da_pessoa.push("olá".into());
        p.abrir(arquivos[0]);
        p.ate("a fila", |p| p.app.fila.itens.len() == arquivos.len());
        for (i, a) in [None, Some(Aviso::Acabou), Some(Aviso::SemParte(Parte::Som)), Some(Aviso::Falhou(Motivo::Formato)), Some(Aviso::Falhou(Motivo::Leitura)), None].into_iter().enumerate() {
            p.d().pos = 1000.0 * i as f64;
            p.avisar(a.as_slice());
            if i == 5 {
                p.app.dispositivo_novo();
            }
            // Fechar o arquivo levaria à tela inicial, que pede miniaturas ao Windows.
            p.p.macaco_em(&mut p.app, s * 10 + i as u32, 40, |n| n != t!("Close this file"));
            p.mandar("espera 20");
        }
    }
}
#[test]
fn macaco_nos_videos() {
    macaco(0..3, &["1.mkv", "2.mkv", "3.mkv"], true);
}
#[test]
fn macaco_nas_musicas() {
    macaco(3..6, &["1.mp3", "2.mp3", "3.mp3", "4.mp3"], false);
}
#[test]
fn macaco_na_tela_inicial() {
    use crate::lembranca::Item;
    for s in 0..2 {
        let mut p = Prova::nova(&["1.mkv", "2.mkv", "3.mp3"]);
        p.app.recentes = Some(["1.mkv", "2.mkv", "3.mp3"].map(|n| Item { caminho: p.caminho(n), pos: 600.0, dura: 3600.0 }).into());
        p.p.macaco_em(&mut p.app, 70 + s, 60, |n| n != t!("Close this file"));
    }
}
/// Da menor janela à maior, com a fila aberta e fechada: nenhum botão fica sobre outro nem atrás dos controles, e só os nomes dos arquivos são cortados.
#[test]
fn em_janela_pequena_tudo_continua_ao_alcance() {
    let mensagem = [t!("Open with another app"), t!("Try again"), t!("Play next"), t!("Play again")];
    let mut ruins = vec![];
    for m in [None, Some(Estado::Acabou), Some(Estado::Falhou(Motivo::Formato)), Some(Estado::Falhou(Motivo::Leitura)), Some(Estado::Falhou(Motivo::Placa)), Some(Estado::Falhou(Motivo::SemMidia))] {
        for (video, nomes) in [(true, ["Um filme de nome comprido.mkv", "Outro filme de nome comprido.mkv"]), (false, ["Uma música de nome comprido.mp3", "Outra música de nome comprido.mp3"])] {
            let mut p = Prova::nova(&nomes);
            p.d().video = video;
            p.abrir(nomes[1]);
            p.ate("a fila", |p| p.app.fila.itens.len() == 2);
            p.app.fila.atual = 0;
            p.app.fila.itens.reverse();
            p.app.estado = m.unwrap_or(Estado::Pronto);
            for fila in [false, true] {
                p.app.ver_fila = fila;
                for (l, a) in [(460.0, 340.0), (560.0, 380.0), (640.0, 400.0), (700.0, 460.0), (800.0, 500.0), (1120.0, 690.0)] {
                    let caso = format!("{m:?}, vídeo {video}, fila {fila}, {l} por {a}");
                    p.mandar(&format!("tamanho {l} {a}; rato 20 200; rato 40 200; passa 500"));
                    let nossos: Vec<&str> = p.p.cortados().into_iter().filter(|t| !p.p.da_pessoa.iter().any(|d| d == t)).collect();
                    if !nossos.is_empty() {
                        ruins.push(format!("{caso}: cortados {nossos:?}"));
                    }
                    // O começo do painel da fila, e o alto dos controles.
                    let (borda, controles) = (if fila { l - (l * 0.45_f32).min(340.0) } else { l }, a - crate::controles::ALTO);
                    let botoes: Vec<(&str, winshell::ui::Ret)> = p.p.nomes().into_iter().filter_map(|n| Some((n, p.p.peca(n)?.0))).filter(|(n, r)| *n != t!("Video") && r.x < borda && r.y > 60.0).collect();
                    assert!(botoes.iter().any(|b| b.0 == t!("Queue")) && botoes.iter().any(|b| b.0 == t!("Full screen")), "{caso}: {botoes:?}");
                    for (i, (n, r)) in botoes.iter().enumerate() {
                        if r.x < 0.0 || r.direita() > borda + 0.5 || r.base() > a {
                            ruins.push(format!("{caso}: {n} sai da janela: {r:?}"));
                        }
                        if mensagem.contains(n) && r.y < controles && r.base() > controles {
                            ruins.push(format!("{caso}: {n} atrás dos controles: {r:?}"));
                        }
                        for (n2, r2) in &botoes[i + 1..] {
                            if n != n2 && r.cruza(r2).is_some_and(|c| c.l >= 1.0 && c.a >= 1.0) {
                                ruins.push(format!("{caso}: {n} {r:?} sobre {n2} {r2:?}"));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(ruins.is_empty(), "{} defeitos: {ruins:#?}", ruins.len());
}

/// O tocador de verdade, em silêncio e sem janela, com os arquivos de uma pasta: conta o que aconteceu com cada um.
/// `AMOSTRAS=C:/filmes cargo test --bin winshell-player com_o_tocador_do_windows -- --ignored --nocapture`
#[test]
#[ignore = "usa o tocador do Windows; rode à mão"]
fn com_o_tocador_do_windows() {
    let mut p = Prova::nova(&[]);
    p.app = Player::novo(vec![], motor::iniciar(), true);
    for c in std::env::var("AMOSTRAS").unwrap_or_default().split(';').flat_map(std::fs::read_dir).flatten().flatten().map(|e| e.path()).filter(|c| crate::fila::tipo(c).is_some()) {
        let _ = p.app.tx.send(Chega::Pedidos(vec![c.clone()]));
        p.ate("abrir", |p| p.app.fila.qual() == Some(&c) && p.app.estado != Estado::Abrindo);
        p.mandar("espera 700");
        // Só ele: uma música que acaba passa para a seguinte.
        p.app.fila = crate::fila::Fila { itens: vec![c.clone()], atual: 0 };
        let antes = p.app.posicao();
        p.mandar("tecla dir; espera 600");
        let quadro = p.app.motor.as_ref().is_some_and(|m| m.imagem().is_some());
        println!(
            "{:<14} {:?}, vídeo {}, com quadro {quadro}, dura {:?}, {antes:.2} → {:.2}, {:?}",
            c.file_name().unwrap_or_default().to_string_lossy(),
            p.app.estado,
            p.app.video(),
            p.app.duracao(),
            p.app.posicao(),
            p.recado().or(p.app.eco.as_ref().map(|e| e.texto.as_str()))
        );
    }
}
