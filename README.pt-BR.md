# winshell

**Um shell colorido para o Windows 11, feito em Rust.** Barra, lançador, janelas roláveis, explorador de arquivos, ajustes, histórico de cópias, gerenciador de tarefas e mais, todos com a mesma cara.

*[Read in English](README.md)*

![A barra e o lançador](docs/images/launcher.png)

- **Cores chapadas, alto contraste e movimento.** Formas vetoriais e molas. O vidro é opcional.
- **Janelas roláveis.** Elas ficam em colunas, numa faixa que rola para os lados, como no [niri](https://github.com/YaLTeR/niri). Abrir uma nunca encolhe as outras.
- **Leve.** Código nativo, uma dependência (a biblioteca [`windows`](https://crates.io/crates/windows), da própria Microsoft) e nada de navegador embutido. Parada, a barra usa 0% do processador.
- **Privado.** Sem telemetria, sem conta, sem atualização automática.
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
| `Win` | Lançador: aplicativos, janelas, arquivos, ajustes e contas |
| `Win` `E` | Arquivos |
| `Win` `I` | Ajustes |
| `Win` `V` | O que você copiou |
| `Win` `A` / `Win` `N` | Painel rápido / avisos |
| `Win` `W` | Fecha a janela em uso |
| `Win` `O` | Liga e desliga as janelas roláveis |

Com as janelas roláveis:

| Teclas | O que fazem |
|---|---|
| `Win` setas | Andar entre janelas; para cima e para baixo, também entre áreas |
| `Win` `Shift` setas | Levar a janela |
| `Win` `Ctrl` setas | Mudar o tamanho, até o mínimo que o programa aceita |
| `Win` `Ctrl` `R` | Passar pelas larguras prontas |
| `Win` `Page Up` / `Page Down`, ou `1` a `9` | Ir a outra área; com `Shift`, leva a coluna |
| `Win` `F` / `Win` `C` | Ocupar a tela / pôr no meio |
| `Win` `J` | Empilhar na coluna da esquerda, ou sair da pilha |
| `Win` `S` | Soltar da faixa, ou prender |

Todas mudam em Ajustes, **Atalhos**.

## O que vem junto

- **Barra:** você escolhe os módulos, o lado, a ordem e a altura. [Plugins](docs/plugins.md) são um `.ini` e um comando que escreve uma linha; o JSON da Waybar funciona.
- **Arquivos:** escolhe a visão pelo que há na pasta. Tamanho das pastas, abas, busca, desfazer, `.zip` e Lixeira.
- **Ajustes:** aparência, barra, janelas, som, tela, rede, inicialização, sistema, aplicativos padrão e atalhos.
- **Tarefas:** processador, memória, vídeo, disco, rede e temperaturas, com quem abriu o quê.
- **Cópias:** texto, links, cores e imagens, cifrados no disco. Você decide quais programas podem ler o que copia. [Como funciona e os limites](docs/clipboard.md).
- **Imagens, Notas e Inicialização:** ver e editar fotos, escrever texto e saber tudo que inicia com o PC.

![Arquivos](docs/images/files.png)

## Bom saber

- É uma das primeiras versões. Roda todo dia no PC de quem o fez, com um monitor. Só o monitor principal ganha a barra e as janelas roláveis.
- O Explorer continua rodando, escondido, cuidando da área de trabalho e das notificações. Se o winshell cair, a barra do Windows volta sozinha.
- O winshell nunca roda como administrador. Dois ajudantes pequenos rodam, só quando preciso: um move janelas de administrador e o outro lê temperaturas.
- A temperatura do processador precisa de um Intel e do driver [PawnIO](https://pawnio.eu), instalado à parte, ou do MSI Afterburner aberto.

## Licença

[MIT](LICENSE). `IntelMSR.bin` é um módulo do PawnIO, de namazso, sem mudanças, sob a LGPL 2.1 ou mais nova: [fonte e licença](recursos/pawnio/README.md).
