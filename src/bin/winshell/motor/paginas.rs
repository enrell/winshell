//! Páginas de ajustes que a busca encontra: as do winshell e as do Windows (`ms-settings:`, endereços documentados).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pagina {
    pub nome: &'static str,
    /// Outras palavras que levam a ela.
    pub termos: &'static str,
    pub alvo: &'static str,
    /// É do winshell-ajustes: `alvo` é o argumento dele.
    pub nossa: bool,
}

macro_rules! paginas { ($($nossa:literal marca!($nome:literal) $termos:literal $alvo:literal;)*) => { pub const TODAS: &[Pagina] = &[$(Pagina { nome: $nome, termos: $termos, alvo: $alvo, nossa: $nossa }),*]; } }
paginas! {
    true marca!("Appearance") "configuracoes ajustes winshell tema vidro cor destaque cantos movimento settings theme glass color accent corners motion" "aparencia";
    true marca!("Bar") "topo barra de tarefas modulos plugins altura esconder areas de trabalho top taskbar modules height hide workspaces" "barra";
    true marca!("Sound") "volume audio caixa fone microfone saida speaker headphones microphone output" "som";
    true marca!("Display") "monitor escala brilho resolucao hertz screen scale brightness resolution" "tela";
    true marca!("Network") "internet cabo wifi endereco ip dns cable address" "rede";
    true marca!("Startup") "programas que iniciam com o windows boot programs that start with windows" "inicializacao";
    true marca!("System") "computador processador memoria disco pecas configuracoes computer processor memory disk parts settings" "sistema";
    true marca!("Programs that open files") "aplicativos padrao extensao default apps extension" "aplicativos";
    true marca!("Windows") "atualizacoes conta privacidade seguranca idioma hora configuracoes updates account privacy security language time settings" "windows";
    false marca!("Wallpaper") "fundo de tela imagem area de trabalho background image desktop" "ms-settings:personalization-background";
    false marca!("Windows colors") "tema escuro claro modo theme dark light mode" "ms-settings:colors";
    false marca!("Themes") "personalizar aparencia personalize appearance" "ms-settings:themes";
    false marca!("Lock screen") "senha entrada password sign in" "ms-settings:lockscreen";
    false marca!("Fonts") "letras tipografia typography" "ms-settings:fonts";
    false marca!("Monitors and resolution") "tela escala video screen scale" "ms-settings:display";
    false marca!("Night light") "tons quentes azul warm colors blue" "ms-settings:nightlight";
    false marca!("Graphics card") "graficos gpu hdr desempenho performance" "ms-settings:display-advancedgraphics";
    false marca!("Volume per app") "misturador mixer som sound" "ms-settings:apps-volume";
    false marca!("Sound devices") "audio saida entrada fone caixa output input headphones speaker" "ms-settings:sound";
    false marca!("Notifications|windows") "avisos silencio nao perturbe alerts silence do not disturb" "ms-settings:notifications";
    false marca!("Focus") "concentracao silencio assistente concentration quiet assist" "ms-settings:quiethours";
    false marca!("Power and sleep") "bateria dormir hibernar plano battery hibernate plan" "ms-settings:powersleep";
    false marca!("Battery saver") "energia carga power charge" "ms-settings:batterysaver";
    false marca!("Storage") "disco espaco limpar disk space clean" "ms-settings:storagesense";
    false marca!("Multitasking") "janelas encaixar alt tab areas de trabalho windows snap desktops" "ms-settings:multitasking";
    false marca!("Clipboard") "copiar colar historico copy paste history" "ms-settings:clipboard";
    false marca!("Remote desktop") "rdp acesso remoto access" "ms-settings:remotedesktop";
    false marca!("About this computer") "sistema versao windows processador memoria nome system version processor memory name" "ms-settings:about";
    false marca!("Bluetooth and devices") "parear fone controle pair headphones controller" "ms-settings:bluetooth";
    false marca!("Printers and scanners") "imprimir digitalizar print scan" "ms-settings:printers";
    false marca!("Mouse") "ponteiro velocidade roda botao pointer speed wheel button" "ms-settings:mousetouchpad";
    false marca!("Touchpad") "gestos toque gestures touch" "ms-settings:devices-touchpad";
    false marca!("Pen") "tinta escrever ink write" "ms-settings:pen";
    false marca!("AutoPlay") "pendrive cartao usb flash drive card" "ms-settings:autoplay";
    false marca!("Wi-Fi") "rede sem fio internet senha wireless network password" "ms-settings:network-wifi";
    false marca!("Wired network") "ethernet cabo ip dns cable" "ms-settings:network-ethernet";
    false marca!("VPN") "rede privada private network" "ms-settings:network-vpn";
    false marca!("Airplane mode") "rede desligar radio network turn off" "ms-settings:network-airplanemode";
    false marca!("Share internet") "hotspot roteador router tethering" "ms-settings:network-mobilehotspot";
    false marca!("Proxy") "rede servidor network server" "ms-settings:network-proxy";
    false marca!("Data usage") "consumo internet" "ms-settings:datausage";
    false marca!("Installed apps") "desinstalar remover programas uninstall remove programs" "ms-settings:appsfeatures";
    false marca!("Default apps") "navegador abrir com extensao browser open with extension" "ms-settings:defaultapps";
    false marca!("Startup programs") "iniciar com o windows start with" "ms-settings:startupapps";
    false marca!("Optional features") "adicionar componentes add components" "ms-settings:optionalfeatures";
    false marca!("Your account") "usuario perfil foto microsoft user profile picture" "ms-settings:yourinfo";
    false marca!("Sign-in options") "senha pin digital rosto hello password fingerprint face" "ms-settings:signinoptions";
    false marca!("Other users") "familia contas adicionar family accounts add" "ms-settings:otherusers";
    false marca!("Email accounts") "e-mail calendario calendar" "ms-settings:emailandaccounts";
    false marca!("Date and time") "relogio fuso horario clock time zone" "ms-settings:dateandtime";
    false marca!("Language and region") "lingua teclado traducao portugues keyboard translation english" "ms-settings:regionlanguage";
    false marca!("Typing") "teclado corretor sugestoes keyboard autocorrect suggestions" "ms-settings:typing";
    false marca!("Game mode") "games desempenho performance" "ms-settings:gaming-gamemode";
    false marca!("Game bar") "xbox gravar tela captura record screen capture" "ms-settings:gaming-gamebar";
    false marca!("Text size") "acessibilidade letra maior accessibility bigger font" "ms-settings:easeofaccess-display";
    false marca!("Contrast") "acessibilidade alto contraste accessibility high contrast" "ms-settings:easeofaccess-highcontrast";
    false marca!("Narrator") "acessibilidade leitor de tela voz accessibility screen reader voice" "ms-settings:easeofaccess-narrator";
    false marca!("Magnifier") "acessibilidade ampliar zoom accessibility enlarge" "ms-settings:easeofaccess-magnifier";
    false marca!("Captions") "acessibilidade ouvir accessibility hearing subtitles" "ms-settings:easeofaccess-closedcaptioning";
    false marca!("On-screen keyboard") "acessibilidade teclas de aderencia accessibility sticky keys" "ms-settings:easeofaccess-keyboard";
    false marca!("Camera permissions") "privacidade webcam privacy" "ms-settings:privacy-webcam";
    false marca!("Microphone permissions") "privacidade audio privacy" "ms-settings:privacy-microphone";
    false marca!("Location permissions") "privacidade gps privacy" "ms-settings:privacy-location";
    false marca!("Privacy") "seguranca dados diagnostico security data diagnostics" "ms-settings:privacy";
    false marca!("Windows Security") "defender antivirus virus firewall" "ms-settings:windowsdefender";
    false marca!("Windows Update") "atualizar atualizacao update" "ms-settings:windowsupdate";
    false marca!("Recovery") "restaurar formatar redefinir restore format reset" "ms-settings:recovery";
    false marca!("Activation") "licenca chave produto license key product" "ms-settings:activation";
    false marca!("Developers") "modo de desenvolvedor terminal developer mode" "ms-settings:developers";
}

/// Quanto a página combina com a busca, já sem acento. Palavra do nome vale mais que termo.
pub fn pontos(p: &Pagina, q: &str) -> u32 {
    let nome = t!(p.nome);
    let n = super::apps::pontos(nome, q);
    if n > 0 {
        return n;
    }
    if q.chars().count() < 3 {
        return 0;
    }
    if q.split_whitespace().all(|t| p.termos.split(' ').any(|x| x.starts_with(t)) || super::apps::simples(nome).contains(t)) {
        30
    } else {
        0
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn b(q: &str) -> Vec<&'static str> {
        let mut v: Vec<_> = TODAS.iter().map(|p| (pontos(p, q), t!(p.nome))).filter(|p| p.0 > 0).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|p| p.1).collect()
    }
    #[test]
    fn acha_pelo_nome_e_pelos_termos() {
        assert_eq!(b("luz")[0], "Luz noturna");
        assert_eq!(b("aparencia")[0], "Aparência");
        assert!(b("fone").contains(&"Som"));
        assert!(b("desinstalar").contains(&"Aplicativos instalados"));
        assert!(b("fundo de tela").contains(&"Papel de parede"));
        assert!(b("zzz").is_empty());
    }
    #[test]
    fn sem_repetir() {
        let mut v: Vec<_> = TODAS.iter().map(|p| p.alvo).collect();
        let n = v.len();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), n);
        assert!(TODAS.iter().all(|p| p.nossa || p.alvo.starts_with("ms-settings:")));
        assert!(TODAS.iter().all(|p| p.termos == super::super::apps::simples(p.termos)));
    }
}
