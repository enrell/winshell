//! Junta os programas compilados em um instalador só: `cargo build --release --locked` e depois
//! `cargo run --release --locked --example empacotar`. Sai em `dist/`, com o SHA-256 ao lado.
use std::{fs, path::Path};
use winshell::{
    copias::cripto::sha256,
    pacote::{juntar, separar, Item},
};

const PROGRAMAS: [&str; 14] = ["winshell-captura", "winshell-player", "winshell", "winshell-guarda", "winshell-copias", "winshell-voz", "winshell-arquivos", "winshell-ajustes", "winshell-imagens", "winshell-inicio", "winshell-notas", "winshell-tarefas", "winshell-janelas", "winshell-sensores"];
/// O módulo do driver PawnIO, assinado pelo autor dele. Só entra se for exatamente o arquivo conferido.
const MODULO: &str = "30a5a302283de1e080dfee99e686eca91d7e53e911095cb91a320fb961f1ce12";

fn hexa(d: &[u8]) -> String {
    sha256(d).iter().map(|x| format!("{x:02x}")).collect()
}
fn main() {
    // `examples/` fica ao lado dos programas, qualquer que seja a pasta de compilação.
    let pasta = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    let ler = |p: &Path| fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut itens: Vec<Item> = PROGRAMAS.iter().map(|n| Item { nome: format!("{n}.exe"), dados: ler(&pasta.join(format!("{n}.exe"))) }).collect();
    for (de, para) in [("IntelMSR.bin", "IntelMSR.bin"), ("COPYING", "IntelMSR-license.txt")] {
        itens.push(Item { nome: para.into(), dados: ler(&Path::new("recursos/pawnio").join(de)) });
    }
    assert_eq!(hexa(&itens[PROGRAMAS.len()].dados), MODULO, "IntelMSR.bin não é o arquivo conferido");
    let exe = ler(&pasta.join("winshell-setup.exe"));
    let v = juntar(&exe, &itens).expect("o Windows não comprimiu");
    assert_eq!(separar(&v), Some((&exe[..], itens)), "o pacote não abre de volta");
    fs::create_dir_all("dist").unwrap();
    let nome = format!("winshell-setup-{}.exe", env!("CARGO_PKG_VERSION"));
    fs::write(format!("dist/{nome}"), &v).unwrap();
    fs::write(format!("dist/{nome}.sha256"), format!("{}  {nome}\n", hexa(&v))).unwrap();
    println!("dist/{nome}: {:.1} MB", v.len() as f64 / 1e6);
}
