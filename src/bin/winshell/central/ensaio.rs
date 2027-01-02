//! Prova das janelas de verdade sem mexer no PC: tudo nasce fora da área visível, sem teclado, sem bandeja, sem esconder a barra
//! do Windows e com as ações desligadas. Imprime tempos, memória e uso do processador. Pedido por `--roteiro x --ensaio`.
use super::*;
use crate::estado::Previa;
use std::time::Instant;
use winshell::ui::medidas::*;
use windows::Win32::{
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

fn recorte(p: Punho) -> String {
    let mut r = RECT::default();
    let t = unsafe { GetWindowRgnBox(p.h, &mut r) };
    let j = p.lugar();
    format!(
        "janela {}x{} em ({}, {}), recorte tipo {} [{} {} {} {}], à mostra {}",
        j.right - j.left,
        j.bottom - j.top,
        j.left,
        j.top,
        t.0,
        r.left,
        r.top,
        r.right,
        r.bottom,
        p.visivel()
    )
}

pub fn correr() -> Result<()> {
    let inst = tela::iniciar()?;
    println!("no começo: {} KB", memoria());
    let antes = janelas::da_frente();
    // As classes do programa de verdade também existem aqui: um nome repetido apareceria no ensaio.
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ouvir), hInstance: inst, lpszClassName: CLASSE, ..Default::default() });
    }
    let h = janela_crua(inst, w!("WinshellEnsaio"), Some(ouvir), WS_EX_NOACTIVATE)?;
    let c = Central::novo(h, Modo::Ensaio, ui::argumentos().iter().any(|a| a == "--amostra"));
    CENTRAL.with(|x| *x.borrow_mut() = Some(c.clone()));
    let t = Instant::now();
    nascer(&c)?;
    viver(&c);
    c.vigia.borrow_mut().ligar(h);
    println!("barra pronta em {} ms, {} KB", t.elapsed().as_millis(), memoria());
    passar(2500);
    if let Some(b) = c.barra.get() {
        println!("barra: {}; {} KB", recorte(b), memoria());
    }
    let mesma = |quando: &str| {
        let g = janelas::da_frente();
        println!(
            "   frente {quando}: {}",
            if g == antes {
                "a de antes"
            } else if frente_nossa() {
                "NOSSA"
            } else {
                "outra, de outro programa"
            }
        );
    };
    let parado = |nome: &str| {
        let g = gasto();
        passar(4000);
        println!("{nome}: {:.1} ms de processador em 4 s; {} KB", gasto() - g, memoria());
    };
    mesma("com a barra");
    c.com(|e| e.ap.barra_esconde = false);
    c.trazer_barra();
    passar(500);
    parado("parada, à mostra");
    parado("de novo");
    c.com(|e| e.ap.barra_esconde = true);
    for p in [Painel::Iniciar, Painel::Rapido, Painel::Relogio, Painel::Bandeja, Painel::Barra, Painel::Uso] {
        let t = Instant::now();
        c.com(|e| e.abrir_painel(p.clone()));
        c.cumprir();
        let ms = t.elapsed().as_millis();
        passar(900);
        mesma("com o painel aberto");
        match c.painel.get() {
            Some(j) => println!("{}: aberto em {ms} ms; {}; {} KB", titulo(&p), recorte(j), memoria()),
            None => println!("{}: NÃO ABRIU", titulo(&p)),
        }
        c.com(|e| e.fechar_painel());
        c.redesenhar();
        passar(700);
        println!("   fechado: {}; {} KB", c.painel.get().is_none(), memoria());
        mesma("com o painel fechado");
    }
    // Prévias com as janelas que estiverem abertas: só se confere que o Windows entrega as imagens; nada é fotografado.
    c.trazer_barra();
    c.em(RECOLHER, 9000);
    passar(500);
    let alvo = c
        .com(|e| {
            let v = e.vagas.iter().max_by_key(|v| v.janelas.len())?;
            let x = e.ancoras.get(&v.app.chave)?.meio().0;
            Some((v.app.chave.clone(), x, v.janelas.len()))
        })
        .flatten();
    if let Some((chave, x, n)) = alvo {
        c.com(|e| {
            let desde = e.agora;
            e.previa = Previa { chave, x, aberta: true, desde, ..Default::default() };
        });
        c.cumprir();
        passar(150);
        if let Some(j) = c.previas.get() {
            println!("prévias de {n} janelas: {}; sem imagem: {}", recorte(j), c.com(|e| e.sem_previa.len()).unwrap_or(0));
        }
        passar(1000);
        println!("   escondida: {}", c.previas.get().is_none_or(|p| !p.visivel()));
        passar(4200);
        println!("   solta: {}", c.previas.get().is_none());
    }
    let m = memoria();
    for _ in 0..30 {
        c.com(|e| e.abrir_painel(Painel::Iniciar));
        c.cumprir();
        passar(60);
        c.com(|e| e.fechar_painel());
        c.redesenhar();
        passar(350);
    }
    println!("30 vezes o menu: {m} KB antes, {} KB depois", memoria());
    c.com(|e| e.visivel = false);
    c.redesenhar();
    passar(900);
    println!("recolhida: {}", c.barra.get().is_some_and(|b| !b.visivel()));
    parado("recolhida");
    c.trazer_barra();
    passar(600);
    println!("de volta: {}", c.barra.get().is_some_and(|b| b.visivel()));
    mesma("no fim");
    c.postar(WM_CLOSE, 0, 0);
    let t = Instant::now();
    ui::laco();
    CENTRAL.with(|x| x.borrow_mut().take());
    println!("encerrou em {} ms", t.elapsed().as_millis());
    Ok(())
}
