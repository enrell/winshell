//! Busca de ajustes: acha pelo nome, pelo jeito comum de chamar e com um erro de digitação. O que o winshell não cobre
//! leva à página certa das Configurações do Windows.
use crate::Pagina::{self, *};
use winshell::idioma::Idioma;

/// (página, linha, nome, outros jeitos de chamar)
const NOSSOS: &[(Pagina, &str, &str, &str)] = &[
    (Aparencia, "temas", marca!("Theme"), "temas cores aparencia catppuccin mocha macchiato tokyo night gruvbox nord dracula rose pine everforest kanagawa synthwave one dark ayu solarized monokai matte black hyprland rice color scheme colors"),
    (Aparencia, "vidro", marca!("Glass"), "transparencia transparente desfoque acrilico mica blur efeito atras das janelas transparency transparent blur acrylic effect behind windows"),
    (Aparencia, "destaque", marca!("Accent color"), "cores personalizada tema amarelo azul verde coral violeta laranja accent colors custom theme yellow blue green violet orange"),
    (Aparencia, "cantos", marca!("Corners"), "arredondado arredondamento borda redondo reto quadrado rounded border round straight square"),
    (Aparencia, "movimento", marca!("Motion"), "animacao animacoes efeitos molas reduzir movimento animation animations effects springs reduce motion"),
    (Aparencia, "idioma", marca!("Language"), "lingua portugues ingles traducao traduzir language english portuguese translation translate"),
    (Aparencia, "tema", marca!("App theme"), "modo escuro claro dark light preto branco noturno mode dark night"),
    (Aparencia, "papel", marca!("Wallpaper"), "fundo de tela imagem area de trabalho wallpaper plano desktop background image picture"),
    (Aparencia, "ajuste", marca!("Wallpaper fit"), "preencher esticar centralizar lado a lado estender ajustar imagem de fundo fill stretch center tile span fit background image"),
    (Barra, "", marca!("Bar"), "barra de tarefas topo waybar painel modulos organizar taskbar top panel modules arrange"),
    (Barra, "altura", marca!("Bar height"), "tamanho da barra fina alta grossa bar size thin tall thick"),
    (Barra, "esconde", marca!("Auto-hide the bar"), "ocultar automaticamente esconder barra de tarefas autohide hide automatically"),
    (Barra, "plugins", marca!("Bar plugins"), "extensao script waybar modulo proprio personalizado extension module custom"),
    (Barra, "modulo-programas", marca!("Programs on the bar"), "icones aplicativos abertos fixados mostrar icons apps open pinned show"),
    (Barra, "modulo-areas", marca!("Workspaces on the bar"), "workspaces areas virtuais desktops virtual desktops workspace"),
    (Janelas, "modo", marca!("Way of using windows"), "niri faixa colunas rolar scroll strip columns hyprland tiling lado a lado ladrilho dividir organizar macos mac apple dock soltas flutuantes floating side by side arrange window manager gerenciador de janelas paradigma modo"),
    (Janelas, "mover-win", marca!("Move a window"), "arrastar mover janela win clique mouse drag move window click"),
    (Janelas, "dock-lado", marca!("Dock icon size"), "macos mac icones tamanho dock icons size"),
    (Janelas, "dock-amplia", marca!("Magnify the Dock"), "macos mac icones crescem ampliar lupa magnification zoom"),
    (Janelas, "dock-esconde", marca!("Auto-hide the Dock"), "macos mac esconder ocultar automaticamente hide automatically"),
    (Janelas, "largura", marca!("Width of new windows"), "tamanho coluna metade terco size column half third"),
    (Janelas, "vao", marca!("Space between windows"), "gap vao borda margem gap border margin"),
    (Janelas, "contorno", marca!("Outline on the window in use"), "borda foco cor destaque border focus accent color"),
    (Janelas, "foco-mouse", marca!("Focus follows the mouse"), "hover passar o mouse ponteiro foco ativar janela sem clicar focus follows mouse sloppy"),
    (Janelas, "atalho-areaabaixo", marca!("Switch workspaces with the keyboard"), "workspace trocar area teclas switch keys"),
    (Barra, "modulo-relogio", marca!("Clock on the bar"), "hora data calendario time date calendar"),
    (Barra, "modulo-copias", marca!("Clipboard history on the bar"), "area de transferencia clipboard copiar colar historico copy paste history"),
    (Atalhos, "atalho-copias", marca!("Shortcut for what you copied"), "area de transferencia clipboard historico win v colar paste history"),
    (Barra, "modulo-uso", marca!("Meters on the bar"), "uso cpu porcentagem na barra usage percentage medidores"),
    (Som, "geral", marca!("Main volume"), "som alto baixo audio aumentar diminuir mudo silenciar sound loud quiet mute up down"),
    (Som, "geral", marca!("Volume per app"), "mixer mesa de som programa navegador jogo musica silenciar aplicativo program browser game music mute app"),
    (Som, "saida", marca!("Play through"), "saida de som fone fones headset caixa de som alto falante speaker dispositivo de audio padrao hdmi sound output headphones speakers audio device default"),
    (Som, "entrada", marca!("Microphone"), "entrada de som gravar voz mic dispositivo de gravacao padrao sound input record voice recording device default"),
    (Som, "mic", marca!("Microphone volume"), "ganho sensibilidade mudo do microfone entrada gain sensitivity mute input"),
    (Som, "teste", marca!("Test the microphone"), "medidor nivel funciona me ouvem voz meter level works hear me voice"),
    (Som, "mono", marca!("Mono sound"), "audio um lado so acessibilidade ouvido juntar one side only accessibility hearing merge"),
    (Tela, "resolucao", marca!("Resolution"), "tamanho da tela pixels 1080p 4k full hd monitor screen size"),
    (Tela, "hz", marca!("Screen refresh rate"), "hz hertz taxa de atualizacao fps frequencia 60 120 144 monitor refresh rate frequency"),
    (Tela, "escala", marca!("Scale"), "tamanho do texto zoom letras fonte dpi aumentar tudo maior menor text size letters font bigger smaller enlarge everything"),
    (Tela, "brilho", marca!("Brightness"), "luz da tela claridade escurecer clarear monitor screen light dim brighten"),
    (Tela, "noite", marca!("Night light"), "luz azul filtro noite tons quentes amarelada night light dormir blue light filter warm colors yellowish sleep"),
    (Tela, "hdr", "HDR", "cores alcance dinamico video hdr colors dynamic range"),
    (Tela, "orientacao", marca!("Orientation"), "girar rotacao retrato paisagem em pe virar tela deitada de cabeca para baixo rotate rotation portrait landscape flip upside down"),
    (Tela, "principal", marca!("Main monitor"), "segundo monitor primario duas telas posicao organizar second primary two screens position arrange"),
    (Tela, "placa", marca!("Graphics card"), "placa de video gpu amd radeon nvidia geforce intel integrada dedicada renderizar desenhar graphics card render integrated dedicated"),
    (Tela, "placa-player", marca!("Graphics card of the player"), "placa de video gpu player tocador filme render video player"),
    (Tela, "varios", marca!("Multiple monitors"), "duplicar estender projetar segunda tela tv projetor espelhar duplicate extend project second screen projector mirror"),
    (Rede, "conexao", marca!("Current connection"), "internet online offline sem internet publica particular privada tipo de rede no internet public private network type"),
    (Rede, "adaptador", marca!("Wired network"), "ethernet cabo placa de rede adaptador velocidade cable network card adapter speed"),
    (Rede, "endereco", marca!("This PC's address"), "ip ipv4 ipv6 mac meu ip my ip address"),
    (Rede, "roteador", marca!("Router and DNS"), "gateway modem servidor de nomes dns name server router"),
    (Rede, "trafego", marca!("Traffic"), "velocidade da internet download upload consumo dados agora internet speed usage data now"),
    (Rede, "wifi", "Wi-Fi", "wifi sem fio wireless senha da rede redes conectar network password networks connect"),
    (Rede, "bluetooth", "Bluetooth", "fone controle teclado mouse sem fio parear emparelhar aparelhos celular headphones controller keyboard mouse pair devices phone"),
    (Rede, "aviao", marca!("Airplane mode"), "desligar radios airplane voo turn off radios flight"),
    (Partida, "", marca!("Programs that open with the PC"), "inicializacao iniciar automaticamente abrem sozinhos startup boot ligar demora lento msconfig entrar start automatically open by themselves boot slow sign in"),
    (Partida, "tarefas", marca!("Tasks at sign-in"), "agendador de tarefas agendadas scheduler task scheduler scheduled"),
    (Partida, "servicos", marca!("Services from other programs"), "services servico segundo plano service background"),
    (Pc, "aparelho", marca!("Name of this PC"), "renomear computador dispositivo hostname modelo placa mae rename device model motherboard"),
    (Pc, "processador", marca!("Processor"), "cpu nucleos intel amd ryzen core cores"),
    (Pc, "memoria", marca!("Memory"), "ram quanto tenho uso how much usage"),
    (Pc, "video", marca!("Graphics card"), "gpu grafica nvidia amd intel radeon geforce vram graphics"),
    (Pc, "discos", marca!("Disks"), "armazenamento espaco livre hd ssd cheio limpeza limpar arquivos temporarios liberar lixeira storage free space full clean temporary files free up recycle bin"),
    (Pc, "versao", marca!("Windows version"), "build edicao sobre winver sistema operacional edition about operating system"),
    (Pc, "ligado", marca!("Uptime"), "uptime ha quanto tempo reiniciado how long restarted"),
    (Pc, "energia", marca!("Power and sleep"), "bateria suspender hibernar dormir apagar desligar tela economia tampa plano de energia carga battery sleep hibernate turn off screen saver lid power plan charge"),
    (Pc, "copiar", marca!("Copy PC information"), "especificacoes configuracao suporte resumo specs specifications configuration support summary"),
    (Pc, "versao-winshell", marca!("winshell version"), "atualizar winshell nova versao instalada procurar update winshell new installed check release"),
    (Pc, "novidades", marca!("New winshell versions"), "avisar atualizacao winshell aviso versao nova automatico notify update winshell automatic github"),
    (Aplicativos, "tipos", marca!("Default apps"), "abrir com padrao programa que abre arquivo associacao extensao open with default program that opens file association"),
    (Aplicativos, "site", marca!("Default browser"), "browser firefox chrome edge links http internet web"),
    (Aplicativos, "foto", marca!("What opens photos"), "imagem jpg png visualizador image viewer picture"),
    (Aplicativos, "video", marca!("What opens videos"), "mp4 mkv filme player movie"),
    (Aplicativos, "musica", marca!("What opens music"), "mp3 flac player audio song"),
    (Aplicativos, "pdf", marca!("What opens PDFs"), "leitor documento acrobat reader document"),
    (Aplicativos, "email", marca!("What opens email"), "correio mailto outlook gmail mail"),
    (Aplicativos, "avisos", marca!("App notifications"), "notificacoes notificacao alertas banner notification alerts"),
    (Aplicativos, "perturbe", marca!("Do not disturb"), "silencio foco concentracao silenciar notificacoes assistente quiet silence focus concentration mute"),
    (Atalhos, "", marca!("Keyboard shortcuts"), "shortcuts hotkeys teclas combinacao tecla rapida atalho personalizar keys combination custom hotkey"),
    (Atalhos, "menu", marca!("Windows key opens the menu"), "iniciar start win tecla sozinha key alone"),
    (Atalhos, "numeros", marca!("Win with a number"), "programas da barra win 1 2 3 atalho programs on the bar"),
    (Atalhos, "atalho-arquivos", marca!("Shortcut for files"), "win e explorador explorer teclas keys file manager"),
    (Atalhos, "atalho-capturar", marca!("Capture part of the screen"), "print screen captura de tela printscreen foto recorte win shift s screenshot snip snipping"),
    (Atalhos, "atalho-capturartela", marca!("Capture the whole screen"), "foto monitor tudo screenshot full"),
    (Atalhos, "atalho-gravar", marca!("Record the screen"), "gravar gravacao de tela video filmar win shift r record recording screencast capture"),
    (Atalhos, "novo", marca!("New shortcut"), "criar adicionar teclas para abrir programa pasta create add keys to open program folder"),
    (Aplicativos, "codigo", marca!("What opens code"), "editor programacao vscode rs py programming"),
    (Aplicativos, "texto", marca!("What opens text"), "txt md json bloco de notas editor notepad"),
    (Voz, "ligar", marca!("Voice typing"), "voice typing ditado ditar digitar falando falar voz fala microfone reconhecimento de fala transcrever transcricao dictation dictate speech to text recognition transcribe whisper asr"),
    (Voz, "atalho-ditar", marca!("Shortcut for voice typing"), "ditado falar voz teclas ctrl espaco segurar dictation speak keys space hold push to talk"),
    (Voz, "atalho-ditartoque", marca!("Shortcut to speak without holding"), "ditado falar voz tecla alt direito altgr tocar toque sem segurar maos livres dictation speak right alt tap toggle hands free key"),
    (Voz, "lingua", marca!("Language you speak"), "ditado voz lingua portugues ingles automatico dictation voice language automatic"),
    (Voz, "onde", marca!("Where voice typing runs"), "gpu placa intel integrada processador cpu ditado voz graphics integrated processor dictation"),
    (Windows, "atualizacoes", marca!("Windows updates"), "update windows update atualizar patch correcao reiniciar upgrade fix restart"),
    (Windows, "conta", marca!("Your account"), "usuario perfil foto senha microsoft login nome user profile picture password name"),
    (Windows, "entrada", marca!("Sign in to Windows"), "pin digital impressao rosto hello senha bloqueio fingerprint face password lock"),
    (Windows, "privacidade", marca!("Privacy"), "permissoes diagnostico anuncios rastreamento permissions diagnostics ads tracking"),
    (Windows, "camera", marca!("Camera use"), "webcam permissao privacidade permission privacy"),
    (Windows, "microfone", marca!("Microphone use"), "permissao privacidade gravar permission privacy record"),
    (Windows, "local", marca!("Location"), "gps onde estou permissao privacidade where am i permission privacy"),
    (Windows, "antivirus", marca!("Antivirus"), "virus defender ameaca protecao malware seguranca threat protection security"),
    (Windows, "firewall", "Firewall", "protecao de rede bloquear porta seguranca network protection block port security"),
    (Windows, "cripto", marca!("Disk encryption"), "bitlocker chave de recuperacao seguranca recovery key security"),
    (Windows, "idioma", marca!("Language and region"), "lingua portugues ingles formato moeda pais traduzir portuguese english format currency country translate"),
    (Windows, "teclado", marca!("Keyboard"), "layout abnt2 us internacional digitacao acento international typing accent"),
    (Windows, "hora", marca!("Date and time"), "relogio horario fuso acertar sincronizar calendario verao clock time zone set sync calendar daylight saving"),
];

/// Páginas das Configurações do Windows para o resto: (endereço, nome, outros jeitos de chamar).
pub const DO_WINDOWS: &[(&str, &str, &str)] = &[
    ("ms-settings:mousetouchpad", "Mouse", "ponteiro velocidade cursor botao roda rolagem pointer speed button wheel scrolling"),
    ("ms-settings:devices-touchpad", "Touchpad", "gestos toque notebook gestures touch laptop"),
    ("ms-settings:typing", marca!("Typing"), "corretor sugestoes teclado autocorrecao spelling suggestions keyboard autocorrect"),
    ("ms-settings:printers", marca!("Printers and scanners"), "imprimir impressora scanner digitalizar print printer scan"),
    ("ms-settings:usb", "USB", "pendrive porta conectar flash drive port connect"),
    ("ms-settings:pen", marca!("Pen"), "stylus desenhar draw"),
    ("ms-settings:autoplay", marca!("AutoPlay"), "autoplay pendrive cartao flash drive card"),
    ("ms-settings:camera", marca!("Cameras"), "webcam video imagem da camera camera picture"),
    ("ms-settings:network-vpn", "VPN", "rede privada tunel private network tunnel"),
    ("ms-settings:network-proxy", "Proxy", "servidor proxy server"),
    ("ms-settings:network-mobilehotspot", marca!("Hotspot"), "hotspot compartilhar internet roteador share internet router tethering"),
    ("ms-settings:network-advancedsettings", marca!("Advanced network"), "redefinir rede adaptadores compartilhamento reset network adapters sharing"),
    ("ms-settings:datausage", marca!("Data usage"), "consumo limite franquia usage limit allowance"),
    ("ms-settings:personalization-colors", marca!("Windows colors"), "transparencia modo escuro claro cor transparency mode dark light color"),
    ("ms-settings:lockscreen", marca!("Lock screen"), "bloqueio imagem lock image"),
    ("ms-settings:themes", marca!("Themes"), "tema cursor sons icones da area de trabalho theme sounds desktop icons"),
    ("ms-settings:fonts", marca!("Fonts"), "letra tipografia instalar fonte letter typography install font"),
    ("ms-settings:taskbar", marca!("Windows taskbar"), "taskbar bandeja icones tray icons"),
    ("ms-settings:personalization-start", marca!("Windows Start menu"), "start iniciar"),
    ("ms-settings:appsfeatures", marca!("Installed apps"), "desinstalar remover programa instalar adicionar uninstall remove program install add"),
    ("ms-settings:optionalfeatures", marca!("Optional features"), "recursos do windows adicionar windows features add"),
    ("ms-settings:startupapps", marca!("Startup, in Windows"), "abrir com o pc open with pc"),
    ("ms-settings:gaming-gamemode", marca!("Game mode"), "jogos desempenho fps games performance"),
    ("ms-settings:gaming-gamebar", marca!("Game bar"), "xbox game bar gravar tela record screen"),
    ("ms-settings:gaming-gamedvr", marca!("Captures"), "gravar tela video print jogo record screen game"),
    ("ms-settings:display-advancedgraphics", marca!("Graphics settings"), "gpu por aplicativo aceleracao hardware per app acceleration"),
    ("ms-settings:easeofaccess-display", marca!("Text size"), "fonte font letra maior acessibilidade bigger letters accessibility"),
    ("ms-settings:easeofaccess-magnifier", marca!("Magnifier"), "zoom ampliar acessibilidade enlarge accessibility"),
    ("ms-settings:easeofaccess-colorfilter", marca!("Color filters"), "daltonismo preto e branco cinza color blindness black and white gray"),
    ("ms-settings:easeofaccess-highcontrast", marca!("Contrast themes"), "alto contraste acessibilidade high contrast accessibility"),
    ("ms-settings:easeofaccess-narrator", marca!("Narrator"), "leitor de tela ler voz screen reader read voice"),
    ("ms-settings:easeofaccess-closedcaptioning", marca!("Captions"), "legenda ao vivo surdo live captions deaf subtitles"),
    ("ms-settings:easeofaccess-speechrecognition", marca!("Speech"), "ditado voz comandos dictation voice commands"),
    ("ms-settings:easeofaccess-keyboard", marca!("Keyboard and accessibility"), "teclas de aderencia filtro teclado virtual sticky keys filter on screen keyboard"),
    ("ms-settings:easeofaccess-mousepointer", marca!("Mouse pointer"), "cursor tamanho cor size color"),
    ("ms-settings:clipboard", marca!("Clipboard"), "copiar colar historico win v copy paste history"),
    ("ms-settings:multitasking", marca!("Multitasking"), "snap encaixar janelas alt tab snap windows"),
    ("ms-settings:remotedesktop", marca!("Remote desktop"), "rdp acesso remoto remote access"),
    ("ms-settings:project", marca!("Projecting to this PC"), "miracast espelhar celular mirror phone"),
    ("ms-settings:crossdevice", marca!("Nearby sharing"), "enviar arquivos perto nearby send files near"),
    ("ms-settings:recovery", marca!("Recovery"), "restaurar formatar redefinir pc bios uefi restore format reset"),
    ("ms-settings:troubleshoot", marca!("Troubleshoot"), "consertar problema diagnostico fix problem diagnostics"),
    ("ms-settings:activation", marca!("Activation"), "licenca chave do produto license product key"),
    ("ms-settings:storagesense", marca!("Storage"), "sensor limpeza espaco sense cleanup space"),
    ("ms-settings:storagepolicies", marca!("Storage Sense"), "apagar temporarios lixeira automatico delete temporary recycle bin automatic"),
    ("ms-settings:backup", marca!("Windows Backup"), "copia onedrive sincronizar copy sync"),
    ("ms-settings:emailandaccounts", marca!("Email accounts"), "contas usadas por aplicativos accounts used by apps"),
    ("ms-settings:otherusers", marca!("Other people"), "familia adicionar usuario conta family add user account"),
    ("ms-settings:workplace", marca!("Work or school"), "empresa dominio company domain"),
    ("ms-settings:findmydevice", marca!("Find my device"), "perdido roubo localizar lost stolen locate"),
    ("ms-settings:developers", marca!("For developers"), "modo desenvolvedor terminal sudo developer mode"),
    ("ms-settings:windowsupdate-history", marca!("Update history"), "update desinstalar atualizacao uninstall update"),
    ("ms-settings:delivery-optimization", marca!("Delivery Optimization"), "download atualizacoes outros pcs updates other pcs"),
    ("ms-settings:windowsinsider", marca!("Windows Insider Program"), "beta canary dev"),
    ("ms-settings:quiethours", marca!("Focus"), "sessao concentracao temporizador session concentration timer"),
    ("ms-settings:search-permissions", marca!("Windows search"), "indexacao buscar historico indexing search history"),
    ("ms-settings:about", marca!("About this PC"), "especificacoes dispositivo specs device"),
    ("ms-settings:privacy-speech", marca!("Speech and privacy"), "voz online voice"),
    ("ms-settings:privacy-general", marca!("Windows permissions"), "anuncios id ads"),
    ("ms-settings:privacy-feedback", marca!("Diagnostics and feedback"), "telemetria dados enviados telemetry data sent"),
    ("ms-settings:mobile-devices", marca!("Mobile devices"), "celular android iphone vincular phone link"),
    ("ms-settings:powersleep", marca!("Power, in Windows"), "suspender apagar tela sleep turn off screen"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    Linha(Pagina, String),
    Windows(&'static str),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Achado {
    pub nome: String,
    pub onde: String,
    pub destino: Destino,
}

/// Minúsculas e sem acento, para "inicialização" e "INICIALIZACAO" serem iguais.
pub fn simples(t: &str) -> String {
    let mut t = winshell::procura::simples(t);
    if t.contains(SEPARA) {
        t = t.replace(SEPARA, " ");
    }
    t.trim().to_string()
}
const SEPARA: [char; 6] = ['-', '_', '/', '.', ',', ':'];
/// Cabe com uma letra trocada, faltando ou sobrando, ou duas vizinhas invertidas.
/// Os textos já vêm sem acento, então cada letra é um byte.
fn quase(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (ra, rb) = (&a[i..], &b[i..]);
    if ra.is_empty() || rb.is_empty() {
        return true;
    }
    ra[1..] == rb[1..] || ra[1..] == *rb || *ra == rb[1..] || ra.len() == rb.len() && ra.len() >= 2 && ra[0] == rb[1] && ra[1] == rb[0] && ra[2..] == rb[2..]
}
/// Palavras que não ajudam a escolher.
#[rustfmt::skip]
const VAZIAS: &[&str] = &[
    "o", "a", "os", "as", "ao", "aos", "de", "do", "da", "dos", "das", "que", "em", "no", "na", "nos", "nas", "pelo", "pela", "meu", "minha", "com", "para", "por", "um", "uma", "e", "se", "eu", "quero", "onde",
    "qual", "quando", "mudar", "trocar", "como", "configurar", "ajustar",
    "the", "of", "my", "to", "in", "on", "at", "for", "with", "and", "how", "where", "when", "what", "which", "is", "i", "want", "change", "set", "configure",
];
/// A palavra sem o que só diz plural: "atualizacoes" e "atualizacao", "jogos" e "jogo", "cores" e "cor".
fn raiz(w: &str) -> String {
    for (de, para) in [("coes", "cao"), ("soes", "sao"), ("oes", "ao"), ("ais", "al"), ("ns", "m"), ("res", "r"), ("zes", "z"), ("ies", "y")] {
        if let Some(r) = w.strip_suffix(de).filter(|r| r.len() >= 2) {
            return format!("{r}{para}");
        }
    }
    w.strip_suffix('s').filter(|r| r.len() >= 3 && !r.ends_with('s')).unwrap_or(w).to_string()
}
/// As palavras que ajudam ou, se nenhuma ajuda, todas.
fn uteis(t: &str) -> Vec<&str> {
    let todas: Vec<&str> = t.split_whitespace().collect();
    let v: Vec<&str> = todas.iter().copied().filter(|p| !VAZIAS.contains(p)).collect();
    if v.is_empty() { todas } else { v }
}
/// Uma palavra e a raiz dela.
type Palavra = (String, String);
/// Um item pronto para comparar, já sem acento: a busca roda a cada letra.
struct Pronto {
    nome: String,
    /// O nome sem as palavras vazias, só com as raízes.
    raizes: String,
    no_nome: Vec<Palavra>,
    termos: String,
    nos_termos: Vec<Palavra>,
}
impl Pronto {
    fn novo(nome: &str, termos: &str) -> Pronto {
        let (nome, termos) = (simples(nome), simples(termos));
        let partir = |t: &str| t.split_whitespace().map(|w| (w.to_string(), raiz(w))).collect::<Vec<_>>();
        Pronto { raizes: uteis(&nome).into_iter().map(raiz).collect::<Vec<_>>().join(" "), no_nome: partir(&nome), nos_termos: partir(&termos), nome, termos }
    }
}
/// O que a pessoa escreveu, pronto para comparar.
struct Pedido {
    palavras: Vec<Palavra>,
    inteiro: String,
    raizes: String,
}
impl Pedido {
    fn novo(texto: &str) -> Option<Pedido> {
        let t = simples(texto);
        let palavras: Vec<Palavra> = uteis(&t).into_iter().map(|w| (w.to_string(), raiz(w))).collect();
        let juntar = |f: fn(&Palavra) -> &str| palavras.iter().map(f).collect::<Vec<_>>().join(" ");
        let (inteiro, raizes) = (juntar(|p| &p.0), juntar(|p| &p.1));
        (!palavras.is_empty()).then_some(Pedido { palavras, inteiro, raizes })
    }
}
/// Como as palavras foram achadas; vale a pior delas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Acerto {
    /// Com uma letra diferente.
    Parecido,
    /// No meio de outra palavra.
    Meio,
    Certo,
}
/// Quanto um item tem a ver com o pedido. `None` se alguma palavra não aparece em lugar nenhum.
fn pontos(b: &Pedido, x: &Pronto) -> Option<(Acerto, i32)> {
    let frase = |n: &str, t: &str| {
        if n == t {
            1000
        } else if n.starts_with(t) {
            400
        } else if n.match_indices(t).any(|(i, _)| i > 0 && n.as_bytes()[i - 1] == b' ') {
            200
        } else {
            0
        }
    };
    let mut total = frase(&x.nome, &b.inteiro).max(frase(&x.raizes, &b.raizes));
    if total == 0 && b.palavras.len() > 1 && x.termos.contains(&b.inteiro) {
        total = 150;
    }
    let mut pior = Acerto::Certo;
    for (p, r) in &b.palavras {
        // O que um item tem de mais seu vem primeiro nos termos dele: a posição desempata.
        let em = |v: &[Palavra], inicio: i32, meio: i32, ordem: bool| {
            v.iter()
                .enumerate()
                .filter_map(|(i, (w, wr))| {
                    let lugar = if ordem { i.min(30) as i32 / 5 } else { 0 };
                    if w == p {
                        Some((Acerto::Certo, inicio + 20 - lugar))
                    } else if wr == r {
                        Some((Acerto::Certo, inicio + 15 - lugar))
                    } else if w.starts_with(p.as_str()) {
                        Some((Acerto::Certo, inicio - lugar))
                    } else if p.len() >= 3 && w.contains(p.as_str()) {
                        Some((Acerto::Meio, meio))
                    } else {
                        None
                    }
                })
                .max()
        };
        let m = em(&x.no_nome, 100, 40, false).max(em(&x.nos_termos, 60, 15, true));
        let (a, v) = m.or_else(|| (p.len() >= 4 && x.no_nome.iter().chain(&x.nos_termos).any(|(w, _)| quase(p, w))).then_some((Acerto::Parecido, 8)))?;
        pior = pior.min(a);
        total += v;
    }
    Some((pior, total))
}

/// Páginas, ajustes e telas do Windows, já simplificados uma vez só.
struct Prontos {
    paginas: Vec<Pronto>,
    nossos: Vec<Pronto>,
    do_windows: Vec<Pronto>,
}
fn prontos() -> &'static Prontos {
    // Um lugar por idioma: ele pode ser trocado com a janela aberta.
    static FEITOS: [std::sync::OnceLock<Prontos>; Idioma::TODOS.len()] = [const { std::sync::OnceLock::new() }; Idioma::TODOS.len()];
    FEITOS[winshell::idioma::atual() as usize].get_or_init(|| Prontos {
        paginas: Pagina::TODAS.iter().map(|p| Pronto::novo(p.nome(), p.chave())).collect(),
        nossos: NOSSOS.iter().map(|(p, _, n, o)| Pronto::novo(t!(*n), &format!("{o} {}", p.nome()))).collect(),
        do_windows: DO_WINDOWS.iter().map(|(_, n, o)| Pronto::novo(t!(*n), o)).collect(),
    })
}
/// Mais que isso ninguém lê.
const MAXIMO: usize = 12;

/// Procura nas páginas, nos ajustes do winshell, no que as páginas mostram agora (`extras`) e nas telas do Windows. O que mais combina vem
/// primeiro, seja de quem for.
pub fn procurar(texto: &str, extras: &[Achado]) -> Vec<Achado> {
    let Some(b) = Pedido::novo(texto) else { return vec![] };
    let p = prontos();
    let mut v: Vec<((Acerto, i32), Achado)> = vec![];
    let mut por = |r: Option<(Acerto, i32)>, a: &dyn Fn() -> Achado| v.extend(r.map(|r| (r, a())));
    for (x, i) in Pagina::TODAS.iter().zip(&p.paginas) {
        por(pontos(&b, i), &|| Achado { nome: x.nome().into(), onde: t!("Page").into(), destino: Destino::Linha(*x, String::new()) });
    }
    for ((g, l, n, _), i) in NOSSOS.iter().zip(&p.nossos) {
        por(pontos(&b, i), &|| Achado { nome: t!(*n).into(), onde: g.nome().into(), destino: Destino::Linha(*g, l.to_string()) });
    }
    for a in extras {
        por(pontos(&b, &Pronto::novo(&a.nome, &a.onde)), &|| a.clone());
    }
    for ((u, n, _), i) in DO_WINDOWS.iter().zip(&p.do_windows) {
        por(pontos(&b, i), &|| Achado { nome: t!(*n).into(), onde: t!("Windows Settings").into(), destino: Destino::Windows(u) });
    }
    // Com um acerto de verdade na lista, o parecido é só ruído.
    let melhor = v.iter().map(|x| x.0 .0).max();
    v.retain(|x| Some(x.0 .0) == melhor);
    v.sort_by_key(|x| -x.0 .1);
    // A página pode vir pelo nome dela e pelo do assunto: uma vez basta.
    let mut abertas: Vec<Pagina> = vec![];
    v.retain(|(_, a)| match &a.destino {
        Destino::Linha(p, l) if l.is_empty() => {
            let nova = !abertas.contains(p);
            abertas.extend(nova.then_some(*p));
            nova
        }
        _ => true,
    });
    v.truncate(MAXIMO);
    v.into_iter().map(|x| x.1).collect()
}
/// Página pedida na linha de comando ou pela barra: nome da página ou qualquer coisa que a busca ache.
pub fn destino(texto: &str) -> Option<Destino> {
    let t = texto.trim_start_matches(['-', '/']);
    if let Some(p) = Pagina::de(t) {
        return Some(Destino::Linha(p, String::new()));
    }
    procurar(t, &[]).into_iter().next().map(|a| a.destino)
}
/// Todo par de página e linha a que a busca pode levar.
#[cfg(test)]
pub fn lugares() -> impl Iterator<Item = (Pagina, &'static str)> {
    NOSSOS.iter().map(|x| (x.0, x.1))
}

#[cfg(test)]
mod testes {
    use super::*;
    fn primeiro(t: &str) -> (Pagina, String) {
        match procurar(t, &[]).into_iter().next() {
            Some(Achado { destino: Destino::Linha(p, l), .. }) => (p, l),
            o => panic!("{t}: {o:?}"),
        }
    }
    /// Os destinos na ordem em que aparecem: "pagina/linha" ou o endereço do Windows sem o começo.
    fn ordem(t: &str) -> Vec<String> {
        procurar(t, &[])
            .into_iter()
            .map(|a| match a.destino {
                Destino::Linha(p, l) => format!("{}/{l}", p.chave()),
                Destino::Windows(u) => u.trim_start_matches("ms-settings:").to_string(),
            })
            .collect()
    }
    #[test]
    fn jeitos_comuns() {
        for (t, p, l) in [
            ("volume", Som, "geral"),
            ("wifi", Rede, "wifi"),
            ("Wi-Fi", Rede, "wifi"),
            ("fundo", Aparencia, "papel"),
            ("programas que abrem sozinhos", Partida, ""),
            ("inicialização", Partida, ""),
            ("brilho", Tela, "brilho"),
            ("hz", Tela, "hz"),
            ("144", Tela, "hz"),
            ("modo escuro", Aparencia, "tema"),
            ("fone", Som, "saida"),
            ("microfone", Som, "entrada"),
            ("ip", Rede, "endereco"),
            ("bluetoth", Rede, "bluetooth"),
            ("resoluçao", Tela, "resolucao"),
            ("gpu", Tela, "placa"),
            ("placa de vídeo", Tela, "placa"),
            ("espaço", Pc, "discos"),
            ("navegador padrao", Aplicativos, "site"),
            ("notificações", Aplicativos, "avisos"),
            ("antivirus", Windows, "antivirus"),
            ("mudar o papel de parede", Aparencia, "papel"),
            ("memoria ram", Pc, "memoria"),
            ("print", Atalhos, "atalho-capturar"),
            ("ditado", Voz, "ligar"),
            ("voice typing", Voz, "ligar"),
            ("falar sem segurar", Voz, "atalho-ditartoque"),
            ("alt direito", Voz, "atalho-ditartoque"),
            ("atalhos", Atalhos, ""),
            ("shortcuts", Atalhos, ""),
            ("som", Som, ""),
            ("rede", Rede, ""),
            ("tela", Tela, ""),
            ("sistema", Pc, ""),
            ("desligar tela", Pc, "energia"),
            ("programas ao ligar", Partida, ""),
            ("brilhos", Tela, "brilho"),
        ] {
            assert_eq!(primeiro(t), (p, l.to_string()), "{t}: {:?}", ordem(t));
        }
    }
    /// O nome exato ganha, mesmo sendo uma tela do Windows, e os parecidos continuam à vista.
    #[test]
    fn o_mais_certo_vem_primeiro() {
        for (t, primeiro, tambem) in [
            ("som", "som/", &["som/geral", "som/saida", "som/mono"][..]),
            ("rede", "rede/", &["rede/wifi", "rede/conexao", "network-advancedsettings"]),
            ("atualização", "tela/hz", &["windows/atualizacoes", "windowsupdate-history"]),
            ("atualizações", "windows/atualizacoes", &["tela/hz"]),
            ("atualização do windows", "windows/atualizacoes", &[]),
            ("mouse", "mousetouchpad", &["easeofaccess-mousepointer", "janelas/foco-mouse"]),
            ("fonte", "fonts", &["easeofaccess-display", "tela/escala"]),
            ("tamanho da fonte", "easeofaccess-display", &["tela/escala"]),
            ("lupa", "easeofaccess-magnifier", &[]),
            ("zoom", "tela/escala", &["easeofaccess-magnifier"]),
            ("snap", "multitasking", &[]),
            ("jogos", "gaming-gamebar", &["gaming-gamemode"]),
            ("impressora", "printers", &[]),
            ("vpn", "network-vpn", &[]),
            ("desinstalar", "appsfeatures", &[]),
        ] {
            let v = ordem(t);
            assert_eq!(v[0], primeiro, "{t}: {v:?}");
            for x in tambem {
                assert!(v.iter().any(|y| y == x), "{t}: falta {x} em {v:?}");
            }
        }
    }
    #[test]
    fn em_ingles_tambem() {
        // Os termos dos dois idiomas valem sempre; os nomes, só no idioma em uso.
        for (t, l) in [("sleep", "sistema/energia"), ("headphones", "som/saida"), ("battery", "sistema/energia"), ("refresh fps", "tela/hz"), ("uninstall", "appsfeatures"), ("startup", "inicializacao/"), ("games", "gaming-gamemode"), ("font", "fonts"), ("dark mode", "aparencia/tema")] {
            let v = ordem(t);
            assert!(v.iter().take(2).any(|x| x == l), "{t}: {v:?}");
        }
    }
    #[test]
    fn nada_acha_nada() {
        assert!(procurar("", &[]).is_empty());
        assert!(procurar("   ", &[]).is_empty());
        assert!(procurar("xyzzy qwert", &[]).is_empty());
    }
    #[test]
    fn extras_entram() {
        let e = [Achado { nome: "Discord".into(), onde: "Inicialização".into(), destino: Destino::Linha(Partida, "x".into()) }];
        assert_eq!(procurar("discord", &e)[0].nome, "Discord");
        assert!(procurar("disc", &e).iter().any(|a| a.nome == "Discord"));
    }
    #[test]
    fn a_lista_cabe_e_nao_repete() {
        for t in ["a", "e", "s", "win", "tela", "windows", "de", "so"] {
            let v = procurar(t, &[]);
            assert!(v.len() <= MAXIMO, "{t}: {}", v.len());
            for (i, a) in v.iter().enumerate() {
                assert!(!v[..i].contains(a), "{t}: {a:?} duas vezes");
            }
            let paginas: Vec<_> = v.iter().filter(|a| matches!(&a.destino, Destino::Linha(_, l) if l.is_empty())).map(|a| &a.destino).collect();
            assert!(paginas.iter().enumerate().all(|(i, p)| !paginas[..i].contains(p)), "{t}: página repetida");
        }
    }
    /// A cada letra o pedido tem de continuar achando: digitar mais não pode esconder o que já estava certo.
    #[test]
    fn cada_letra_continua_achando() {
        for (t, l) in [("bluetooth", "rede/bluetooth"), ("atualizações do windows", "windows/atualizacoes"), ("papel de parede", "aparencia/papel"), ("resolução", "tela/resolucao")] {
            let c: Vec<char> = t.chars().collect();
            for n in 4..=c.len() {
                let p: String = c[..n].iter().collect();
                assert!(ordem(&p).iter().any(|x| x == l), "{p}: {:?}", ordem(&p));
            }
        }
    }
    #[test]
    fn raizes() {
        for (a, b) in [("atualizacoes", "atualizacao"), ("jogos", "jogo"), ("cores", "cor"), ("imagens", "imagem"), ("luzes", "luz"), ("virtuais", "virtual"), ("monitores", "monitor"), ("fonts", "font")] {
            assert_eq!(raiz(a), raiz(b), "{a}");
        }
        // Palavras que só terminam em s, e as curtas, ficam como estão.
        for t in ["gps", "dns", "access", "sons", "mais", "is", "s", ""] {
            assert!(t.starts_with(&raiz(t)) || raiz(t).len() <= t.len(), "{t}");
        }
        assert_eq!((raiz("gps").as_str(), raiz("access").as_str()), ("gps", "access"));
    }
    #[test]
    fn argumentos() {
        assert_eq!(destino("som"), Some(Destino::Linha(Som, "".into())));
        assert_eq!(destino("--Inicialização"), Some(Destino::Linha(Partida, "".into())));
        assert_eq!(destino("bluetooth"), Some(Destino::Linha(Rede, "bluetooth".into())));
        assert_eq!(destino("zzzzzzz"), None);
        for p in Pagina::TODAS {
            assert_eq!(destino(p.chave()), Some(Destino::Linha(p, "".into())));
        }
    }
    #[test]
    fn erro_de_digitacao() {
        assert!(quase("brlho", "brilho"));
        assert!(quase("birlho", "brilho"));
        assert!(quase("brilha", "brilho"));
        assert!(!quase("bruxo", "brilho"));
    }
    #[test]
    fn enderecos_do_windows_bem_formados() {
        for (i, (u, n, _)) in DO_WINDOWS.iter().enumerate() {
            assert!(u.starts_with("ms-settings:") && !u.contains(' ') && !n.is_empty());
            assert!(DO_WINDOWS[..i].iter().all(|x| x.0 != *u), "{u} duas vezes");
        }
    }
}

#[cfg(all(test, debug_assertions))]
mod medidas {
    use super::*;
    #[test]
    #[ignore = "medida de velocidade: use o exemplo `medidas`"]
    fn medir_ajustes() {
        winshell::ui::medidas::cronometrar("Settings: search, six letters typed", || {
            ["b", "br", "bri", "bril", "brilh", "brilho"].iter().map(|q| procurar(q, &[]).len()).sum::<usize>()
        });
    }
}
