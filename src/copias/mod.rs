//! O histórico do que você copia. Fica cifrado no disco, só neste PC, e um porteiro decide que programas podem ler a área de
//! transferência. Quem usa é o `winshell-copias`; aqui não há tela. O formato dos arquivos é o mesmo do guarda-clip: o histórico dele abre aqui.
pub mod cofre;
pub mod cripto;
pub mod item;
pub mod permissoes;
pub mod porteiro;
pub mod recado;
pub mod registro;
mod regras;

/// Onde o histórico mora: o do guarda-clip, se você já tinha um.
pub fn pasta() -> std::path::PathBuf {
    let eu = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let antigo = eu.join(".guarda-clip");
    if antigo.is_dir() {
        antigo
    } else {
        eu.join(r".winshell\copias")
    }
}
