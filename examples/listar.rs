//! Escreve o inventário em texto, para comparar com outra leitura: `cargo run --example listar -- [tudo]`
use winshell::inventario::*;
fn main() {
    let t = std::time::Instant::now(); let inv = ler(&Fontes::deste_pc()); let tudo = std::env::args().any(|a| a == "tudo");
    for i in inv.itens.iter().filter(|i| tudo || !i.comum) {
        println!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", i.origem.rotulo(), i.nome, if i.ativo { "ativo" } else { "desativado" }, if i.privilegiado { "admin" } else { "-" }, i.quando, i.editor(), i.comando, i.atencao.join(" | "), i.local);
    }
    println!("# itens={} lista_curta={} elevado={} ms={}", inv.itens.len(), inv.itens.iter().filter(|i| !i.comum).count(), inv.elevado, t.elapsed().as_millis());
    for l in inv.lacunas { println!("# sem acesso: {l}"); }
}
