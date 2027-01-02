# winshell

**Um shell colorido para o Windows 11, feito em Rust.** Barra, lançador, três jeitos de arrumar as janelas, 16 temas, explorador de arquivos, ajustes, histórico de cópias, gerenciador de tarefas e mais, todos com a mesma cara.

*[Read in English](README.md)*

![A barra e o lançador](docs/images/launcher.png)

- **Cores chapadas, alto contraste e movimento.** Formas vetoriais e molas. O vidro é opcional.
- **As janelas do seu jeito.** Roláveis como no niri, lado a lado como no Hyprland, com Dock e barra de menus como no macOS, ou soltas como no Windows. Troque quando quiser, sem fechar nada.
- **As cores do seu papel de parede,** ou 16 temas. Catppuccin, Tokyo Night, Gruvbox, Nord, Dracula, Rosé Pine e outros. Um clique muda todos os programas de uma vez.
- **Leve.** Código nativo, uma dependência (a biblioteca [`windows`](https://crates.io/crates/windows), da própria Microsoft) e nada de navegador embutido. Parada, a barra usa 0% do processador.
- **Privado.** Sem telemetria, sem conta. Pergunta ao GitHub uma vez por dia se há versão nova, e só instala se você aceitar. Dá para desligar.
- **Reversível.** O Windows continua por baixo. Ao desinstalar, cada configuração mudada volta ao que era.
- **No seu idioma.** Segue o Windows. Hoje, português do Brasil e inglês; [outro idioma é um arquivo de texto](docs/translating.md).

## Instalar

1. Baixe `winshell-setup-x.y.z.exe` em [Releases](https://github.com/enrell/winshell/releases/latest).
2. Abra, escolha do que o winshell deve cuidar e clique em **Instalar**.

Precisa do Windows 11 de 64 bits. O instalador ainda não tem assinatura digital, então o SmartScreen pode dizer que *o Windows protegeu o computador*: escolha **Mais informações**, **Executar assim mesmo**. Cada versão vem com um arquivo SHA-256 e é compilada em público pelo GitHub Actions.

Para mudar as escolhas ou remover: Configurações do Windows, **Aplicativos**, **Aplicativos instalados**, **winshell**. As opções de linha de comando e a lista completa do que muda estão em [docs/install.md](docs/install.md) (em inglês).

## Primeiros passos

| Teclas | O que fazem |
|---|---|
| `Win` | Lançador: aplicativos, janelas, ajustes e contas, com o que você mais usa primeiro |
| `Win` `E` | Arquivos |
| `Win` `I` | Ajustes |
| `Win` `V` | O que você copiou |
| `Print Screen`, ou `Win` `Shift` `S` | Capturar um pedaço da tela; com `Win` `Print Screen`, tudo |
| `Win` `Shift` `R` | Gravar a tela; de novo para parar |
| `Win` `A` / `Win` `N` | Painel rápido / avisos |
| `Win` `Tab` | Ver todas as janelas de uma vez |
| `Win` `W` | Fecha a janela em uso |
| `Win` `O` | Soltar as janelas, ou voltar |

Todas mudam em Ajustes, **Atalhos**.

## Jeitos de usar as janelas

Escolha em Ajustes, **Janelas**, ou com o botão direito na barra. A troca é na hora, e o modo solto devolve cada janela ao lugar em que estava.

![Os quatro jeitos](docs/images/layouts.png)

- **Roláveis** (o padrão). As janelas ficam em colunas, numa faixa que rola para os lados, como no [niri](https://github.com/YaLTeR/niri). Abrir uma nunca encolhe as outras.
- **Lado a lado.** A tela inteira é dividida entre as janelas abertas, como no [Hyprland](https://hypr.land). A nova fica com metade do espaço da que está em uso. Arraste uma sobre a outra para trocar as duas de lugar, ou puxe uma borda para mudar o tamanho.
- **macOS.** Janelas soltas, barra de menus em cima e um Dock que amplia, marca o que está aberto e tem a Lixeira. `Win` `Tab` espalha todas as janelas pela tela.
- **Soltas.** Uma por cima da outra, onde você deixar.

Nas roláveis e lado a lado, a janela em uso é a que está embaixo do mouse; dá para desligar. O encaixe do Windows fica desligado enquanto o winshell roda. No jeito macOS e nas soltas, o winshell tem o dele: `Win` e setas, `Win` `Alt` e setas para as metades, ou arrastar a janela até a borda.

Em todos os jeitos, segure `Win` e arraste com o botão esquerdo para mover a janela por qualquer ponto dela.

![Quatro janelas lado a lado](docs/images/tiling.png)

![Jeito macOS com todas as janelas à vista](docs/images/macos.png)

Atalhos das roláveis e das lado a lado:

| Teclas | O que fazem |
|---|---|
| `Win` setas | Andar entre janelas; para cima e para baixo, também entre áreas |
| `Win` `Shift` setas, `Win` `Alt` setas | Levar a janela |
| `Win` `Ctrl` setas | Mudar o tamanho, até o mínimo que o programa aceita |
| `Win` `Ctrl` `R` | Passar pelas larguras prontas |
| `Win` `Page Up` / `Page Down`, ou `1` a `9` | Ir a outra área; com `Shift`, leva a janela |
| `Win` `F` | Ocupar a tela |
| `Win` `C` | Roláveis: pôr no meio. Lado a lado: igualar a divisão |
| `Win` `J` | Roláveis: empilhar na coluna da esquerda, ou sair. Lado a lado: virar a divisão |
| `Win` `S` | Soltar uma janela, ou prender |

## Temas

winshell, Catppuccin Mocha e Macchiato, Tokyo Night, Gruvbox, Nord, Dracula, Rosé Pine, Everforest, Kanagawa, Synthwave '84, One Dark, Ayu Dark, Solarized Dark, Monokai e Matte Black. Em Ajustes, **Aparência**.

![Tokyo Night, Gruvbox, Nord e Dracula](docs/images/themes.png)

## Velocidade

No PC de quem o fez, em relação à 0.1.0. A [tabela completa e como rodar as medidas](docs/benchmarks/README.md) (em inglês).

| | 0.1.0 | 0.2.0 |
|---|---:|---:|
| Arquivos: buscar em 60 mil arquivos de 2 mil pastas | 275,7 ms | 81,7 ms |
| Arquivos: ler uma pasta com 20 mil arquivos | 21,3 ms | 11,5 ms |
| Arquivos: filtrar 20 mil itens ao digitar | 4,7 ms | 895 µs |
| Cópias: abrir um histórico de 5 mil | 16,9 ms | 5,2 ms |
| Ajustes: buscar | 2,0 ms | 512 µs |
| Abrir o Arquivos | 99,7 ms | 74,3 ms |
| Abrir o Ajustes | 82,9 ms | 65,7 ms |
| Abrir o Tarefas | 73,3 ms | 57,6 ms |
| Abrir o Imagens | 73,5 ms | 60,4 ms |

## O que vem junto

- **Barra:** você escolhe os módulos, o lado, a ordem e a altura. [Plugins](docs/plugins.md) são um `.ini` e um comando que escreve uma linha; o JSON da Waybar funciona.
- **Arquivos:** escolhe a visão pelo que há na pasta. Tamanho das pastas, abas, busca, desfazer, `.zip` e Lixeira.
- **Ajustes:** aparência, barra, janelas, som, tela, rede, inicialização, sistema, aplicativos padrão, atalhos e digitar falando.
- **Tarefas:** processador, memória, vídeo, disco, rede e temperaturas, com quem abriu o quê.
- **Cópias:** texto, links, cores e imagens, cifrados no disco. Você decide quais programas podem ler o que copia. [Como funciona e os limites](docs/clipboard.md).
- **Digitar falando:** segure `Ctrl` `Espaço`, fale e solte: o texto entra onde está o cursor, em qualquer programa e sem internet. Ou toque no `Alt` direito para começar e de novo para acabar, sem segurar nada. Segue o idioma do seu Windows e distingue sozinho o seu do inglês. Com o vídeo integrado da Intel, o processador fica quase livre. Vem desligado. [Como funciona, números e limites](docs/voice.md).
- **Player:** vídeos e músicas, com legendas, faixas de áudio, velocidade, fila feita da pasta e a cena de cada momento na linha do tempo. Continua de onde você parou.
- **Captura de tela:** a tela congela, você escolhe um pedaço, uma janela ou tudo, e recorta, desenha, escreve, numera ou esconde. Já sai copiada.
- **Gravação de tela:** escolha **Vídeo** no alto, ou aperte `Win` `Shift` `R`, com o som do PC e o microfone se quiser. O vídeo fica em **Vídeos\Screen Recordings** e já sai copiado, pronto para colar no WhatsApp ou no Telegram, no formato que o Instagram e o X aceitam.
- **Imagens, Notas e Inicialização:** ver e editar fotos, escrever texto e saber tudo que inicia com o PC.

![Arquivos](docs/images/files.png)

## Bom saber

- É uma das primeiras versões. Roda todo dia no PC de quem o fez, com um monitor. Só o monitor principal ganha a barra, o Dock e as janelas arrumadas. Nos outros, as janelas ficam soltas: arraste uma para lá, ou vá levando-a para o lado com Win + Shift + seta.
- O jeito macOS não leva os menus dos outros programas para a barra de cima, não muda os botões deles e não agrupa janelas como o Stage Manager.
- O Explorer continua rodando, escondido, cuidando da área de trabalho e das notificações. Se o winshell cair, a barra do Windows volta sozinha.
- O player usa os decodificadores que o Windows tem. Formato que o Windows não conhece não toca, e legendas em figura (Blu-ray, DVD) não aparecem.
- A gravação pega um monitor de cada vez. Nas edições N do Windows, falta instalar o Media Feature Pack da Microsoft. Se a privacidade não deixar os programas tirarem, e no Windows Server, o Windows desenha uma moldura amarela em volta do monitor gravado; ela não sai no vídeo.
- O winshell nunca roda como administrador. Dois ajudantes pequenos rodam, só quando preciso: um move janelas de administrador e o outro lê temperaturas.
- A temperatura do processador precisa de um Intel e do driver [PawnIO](https://pawnio.eu), instalado à parte, ou do MSI Afterburner aberto.

## Licença

[MIT](LICENSE). `IntelMSR.bin` é um módulo do PawnIO, de namazso, sem mudanças, sob a LGPL 2.1 ou mais nova: [fonte e licença](recursos/pawnio/README.md).
