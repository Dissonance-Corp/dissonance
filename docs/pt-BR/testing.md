# Testando o Dissonance (desktop)

[English](../testing.md) · **Português (Brasil)**

Obrigado por testar! Esta página cobre os dois clientes desktop:

- **Cliente nativo em Rust (`desktop-native/`) — o app desktop que as
  pessoas baixam.** Seções 1 a 4.
- **App Electron (`desktop/`) — o cliente antigo.** Seção 5. O último
  release dele é o `desktop-v0.4.2` (30 de novembro de 2026); o trabalho
  novo no desktop acontece no cliente nativo.

## 1. Instalar (cliente nativo em Rust)

Baixe na página inicial do seu servidor Dissonance (o endereço sem o
`/app`, por exemplo `https://www.dissonance.com.br`): ela oferece o build mais
novo para o seu computador. O servidor também lista todos os arquivos em
`/api/desktop/releases/native`. Depois de instalado, o app se atualiza por
esse servidor.

| Sistema | Arquivo | Passos |
|---|---|---|
| Arch / Manjaro | `…-linux-x86_64.tar.gz` | `tar xf` nele, depois `./install.sh` (por usuário, sem root) — ou use `desktop-native/packaging/arch/PKGBUILD` com `makepkg -si` |
| Debian / Ubuntu / Mint / Pop | `dissonance_…_amd64.deb` | `sudo apt install ./dissonance_*.deb` |
| Outros Linux | `…-linux-x86_64.tar.gz` | `./install.sh` |
| Windows 10/11 | `dissonance-…-windows-x86_64-setup.exe` | rode: ele instala para o seu usuário, sem precisar de administrador. O `…-windows-x86_64.zip` é o build portátil: descompacte e rode `Dissonance.exe`. Se o SmartScreen avisar (um build sem os secrets de assinatura): **Mais informações → Executar assim mesmo** |
| macOS 11+ (Apple Silicon) | `…-macos-aarch64.dmg` | Arraste para Aplicativos e abra. Ele não é notarizado, então o macOS recusa na primeira vez: **Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim**, e abra de novo (até o macOS 14, clique com o botão direito → Abrir também funciona) |
| macOS (Intel) | `…-macos-x86_64.dmg` | igual ao de cima |

O Linux precisa de um servidor de som (PipeWire ou PulseAudio — todo desktop
tem um) e de um keyring (GNOME Keyring / KWallet) para lembrar o seu login.

## 2. Entrar

1. Abra o Dissonance. Na página inicial, adicione o endereço do servidor que
   você recebeu (ex.: `chat.example.com`). O ponto fica verde quando o
   servidor responde.
2. **Criar conta** com o código de convite que você recebeu (ou **Entrar com
   Google**, se o servidor oferecer).
3. Nas próximas vezes, o app entra sozinho.

Quer duas contas no mesmo computador (ex.: para ligar para você mesmo)? Abra
uma segunda cópia com um perfil: `DISSONANCE_PROFILE=second dissonance`
(Linux/macOS) ou `set DISSONANCE_PROFILE=second && Dissonance.exe` (Windows).

## 3. Relatar um problema

Configurações (⚙ embaixo, à esquerda) → Sobre e ajuda → **Relatar um
problema** → descreva o que aconteceu → **Salvar relatório**. Um arquivo de
texto aparece em `Downloads/Dissonance`; envie para quem cuida do servidor.
Ele contém informações do app e do sistema, nomes dos dispositivos,
configurações e logs recentes — nunca senhas ou tokens.

## 4. O que testar

Marque o que você testou; anote qualquer coisa estranha num relatório. O que
está marcado com ★ **ainda não foi testado em hardware real** — é onde você
mais ajuda.

### Início e conta
- [ ] A página inicial mostra o logo, o status do servidor e as opções de login
- [ ] Criar conta com um código de convite; código errado mostra um erro claro
- [ ] Sair da conta → entrar com usuário + senha
- [ ] ★ Entrar com Google (o navegador abre e volta sozinho)
- [ ] Configurações → Aparência: trocar de tema, cor de destaque, tamanho do texto, densidade
- [ ] Admins: Configurações → Convidar amigos → código copiado para a área de transferência
- [ ] Uma conta nova: o tour começa sozinho e passa pelas partes do app; o
      menu do perfil (o seu avatar, embaixo à esquerda) → **Fazer o tour**
      roda de novo
- [ ] Depois de uma atualização: **Novidades** aparece uma vez; o menu do
      perfil abre de novo
- [ ] Configurações → Minha Conta → trocar a foto: **Ajustar foto** deixa
      arrastar e dar zoom; o recorte é o que os outros veem
- [ ] Configurações → Aparência → **Criar tema**: tudo muda ao vivo enquanto
      você edita; salvo, ele também aparece na web (mesma conta). Aba
      **Comunidade**: **Experimentar** um tema, depois ficar com ele ou voltar
- [ ] Configurações → Aparência → **Seu Dissonance num arquivo**:
      **Exportar**, mudar alguma coisa, **Importar**: volta como estava

### Voz ★
- [ ] Entrar num canal de voz, falar, silenciar/ativar o microfone, ensurdecer/desensurdecer
- [ ] ★ Com **caixas de som** (não fones): os outros ouvem um eco de si
      mesmos? Teste Configurações → Voz & Vídeo → Cancelamento de eco ligado
      e desligado
- [ ] Configurações → Voz & Vídeo: escolher outro microfone/alto-falante, mudar o ganho do microfone (o medidor se mexe)
- [ ] Clicar com o botão direito em alguém na chamada → mudar o volume da pessoa
- [ ] Qualidade do microfone Padrão / Alta / Música — as pessoas ouvem diferença?
- [ ] ★ Configurações → Voz & Vídeo → Modo de entrada → **Push-to-talk**:
      escolha uma tecla; numa chamada, os outros só ouvem você enquanto ela
      está pressionada (também com um jogo ou outra janela na frente), e o
      botão do microfone acende enquanto isso
- [ ] Configurações → Voz & Vídeo → Atalhos da chamada: uma tecla para
      silenciar e uma para ensurdecer funcionam em qualquer janela
- [ ] ★ macOS, com outra janela na frente: uma tecla de função ou o Ctrl
      direito funciona como push-to-talk na hora. Uma letra funciona depois de
      Configurações → Voz & Vídeo → Atalhos da chamada → **Abrir os Ajustes do
      Sistema**, permitir o Dissonance em Monitoramento de Entrada e reabrir o
      app. Depois de uma atualização, o macOS pode exigir a permissão de novo
      (desligue e ligue nessa lista)
- [ ] Soundboard → botão direito num som → **Atalho de teclado…**: escolha
      uma tecla; numa chamada naquele servidor ela toca o som para todos de
      qualquer janela (Windows, macOS, Linux no X11). A tecla aparece no som, e
      Configurações → Sobreposição → Atalhos de sons lista todas
- [ ] Linux, numa sessão X11 com um compositor rodando (a maioria dos
      ambientes tem um; com um gerenciador de janelas simples, rode o
      picom): Configurações → Sobreposição → ligue com "Em toda chamada",
      entre numa chamada e ponha outra janela na frente. A chamada aparece
      no canto, transparente em volta dos nomes, e os cliques passam por
      ela. Sem compositor ela aparece sobre preto, e a página avisa. No
      Wayland a página diz que a sobreposição não existe ali
- [ ] ★ macOS, numa chamada com Configurações → Sobreposição ligada: ponha
      um jogo em tela cheia (o botão verde, ou a do próprio jogo). A chamada
      aparece por cima, transparente em volta dos nomes, e os cliques passam
      por ela. **Ctrl+Tab** abre o modo interativo sem sair da tela do jogo:
      clique, escreva no bate-papo, Esc, e as teclas voltam a ser do jogo.
      Experimente a roda de sons com o jogo segurando o ponteiro
- [ ] Configurações → Sobreposição → Nas suas lives (Windows, macOS): compartilhe
      a tela inteira numa chamada com a sobreposição aparecendo. Quem
      assiste não vê a sobreposição; ligue "Mostrar a sobreposição nas
      minhas lives" e passa a ver, sem reiniciar a live. Os avisos só
      chegam à live com "Mostrar também os avisos" ligado também
- [ ] Configurações → Sons: trocar o pacote e ouvi-lo, escolher outro som
      para um evento, adicionar um som seu; a web (mesma conta) acompanha
- [ ] Configurações → Voz & Vídeo → **Avisar quando alguém entrar na
      chamada**: numa chamada, quem entra aparece no canto superior
      esquerdo da tela, por cima de qualquer programa; desligado, não
- [ ] ★ Modo interativo (Windows; macOS; Linux no X11): numa chamada, com um jogo na
      frente, aperte **Ctrl+Tab** (Configurações → Sobreposição → **Tecla da
      sobreposição**): as teclas da chamada, quem está nela, o
      **Bate-papo** e o soundboard aparecem como cartões. Arraste-os, mande
      uma mensagem pelo bate-papo, mude o volume de alguém; Esc devolve o
      jogo
- [ ] Roda de sons: soundboard → clique com o botão direito num som →
      **Fixar na roda**; Configurações → Sobreposição → **Tecla da roda**.
      Numa chamada, segure a tecla, leve o mouse na direção de um som e
      solte: todos ouvem
- [ ] Windows, numa chamada: o botão da barra de tarefas mostra o estado da
      voz (microfone mudo, transmitindo)
- [ ] ★ Chamada entre **dois computadores diferentes** na rede (não a
      mesma máquina)

### Vídeo ★
- [ ] Ligar a câmera; os outros veem você
- [ ] Compartilhar a tela; os outros veem (clique num quadro para ampliar)
- [ ] ★ Linux no Wayland: aparece o diálogo do sistema para escolher o que compartilhar
- [ ] ★ macOS: aparecem os pedidos de permissão de gravação de tela / câmera /
      microfone, e o compartilhamento funciona depois de permitir
- [ ] ★ macOS 14+, numa chamada: compartilhe uma janela que toca som, depois uma
      tela. Os outros ouvem, e nunca ouvem a si mesmos de volta
- [ ] Riscar na live de alguém: os outros veem o traço enquanto você risca
- [ ] Assistindo uma live, **Clipar**: os últimos 30 segundos, com som,
      salvos num arquivo ou enviados a um canal de texto; o clipe toca no
      chat
- [ ] ★ Controle remoto: quem compartilha liga Configurações → Atividade e
      notificações → **Permitir que peçam o controle da minha tela**. Quem
      assiste aperta **Pedir controle** na live; nada acontece até quem
      compartilha permitir; aí o mouse e as teclas de quem assiste
      funcionam no computador compartilhado, e quem compartilha retoma o
      controle quando quiser
- [ ] ★ Controle remoto de um Mac: com a opção ligada, as Configurações pedem
      para permitir o Dissonance em Acessibilidade (**Abrir os Ajustes do
      Sistema**); só então dá para pedir o controle. Clique, clique duplo,
      arraste, role e digite; compartilhe uma janela, mova-a, e os cliques
      continuam caindo nela. O ponteiro de quem assiste aparece no Mac com o
      nome, e Ctrl+Option+Delete retoma o controle
- [ ] ★ **Transmitir para a TV** numa live (um Chromecast na mesma rede)

### Extras da chamada
- [ ] Chat da chamada: as mensagens chegam para todos na chamada
- [ ] 📎 enviar um arquivo na chamada; ele vai para `Downloads/Dissonance`
- [ ] Wi-Fi desligado por ~10 s durante uma chamada → "Reconectando…", depois volta
- [ ] Criptografia: clique com o botão direito num canal de voz → defina uma
      senha; todos usam a mesma → aparece 🔒; quem tem uma senha diferente
      fica marcado com "senha diferente"

### Texto
- [ ] Servidores, canais, DMs, enviar/editar/apagar mensagens, reações,
      anexos, notificações com a janela em segundo plano
- [ ] ★ DM em grupo: "Criar mensagem", marque dois ou mais amigos, crie o
      grupo; todos veem as mensagens; adicione um amigo, renomeie o grupo,
      defina um ícone (a lista de membros, no canto superior direito);
      remova alguém como dono; saia
- [ ] Arrastar uma imagem ou um arquivo da área de trabalho para o chat: a
      miniatura aparece e ele é enviado
- [ ] Antes de enviar uma imagem, **Marcar como spoiler** (o olho): ela
      chega coberta e aparece com um clique
- [ ] Abrir uma imagem: a roda do mouse dá zoom, arrastar move, um clique
      duplo aproxima e volta. Uma imagem que não carrega mostra um cartão
      dizendo isso
- [ ] Clicar em outro lugar da janela e apertar Enter: você volta a digitar
      na caixa de mensagem
- [ ] Wi-Fi desligado, enviar uma mensagem: ela continua no chat, marcada
      como não enviada, depois de trocar de conversa e voltar
- [ ] Clique com o botão direito num servidor → **Config. de notificação**:
      **Silenciar servidor** por um tempo, **Só @menções**, **Silenciar
      @everyone e @here**; o que você silenciou fica quieto
- [ ] As últimas pessoas que mandaram mensagem aparecem embaixo dos seus
      servidores, na barra lateral; um clique abre a conversa
- [ ] DM: **Iniciar chamada de voz** / **Iniciar chamada de vídeo**; o amigo
      recebe um cartão para atender; desligar dos dois lados

### Conversas criptografadas ★
- [ ] Numa DM: **Criptografar esta conversa**. Os dois veem o cadeado;
      mensagens, edições e arquivos chegam; a web, na mesma conta, também
      lê as novas
- [ ] O cadeado no topo da conversa → **Números de segurança**: compare os
      dígitos com o amigo, **Marcar como verificado**
- [ ] Configurações → Sessões → **Backup das mensagens criptografadas** →
      **Ligar**: a chave de recuperação aparece uma vez; anote. Entre em
      outro computador (ou na web), **Restaurar** com a chave: as mensagens
      criptografadas antigas voltam
- [ ] Uma DM em grupo criptografada; adicione alguém depois: a pessoa lê o
      que vem dali em diante
- [ ] Uma chamada numa conversa criptografada: funciona, e também é
      criptografada

### Caixa de entrada, agenda e despertador
- [ ] **Caixa de entrada** (a barra lateral, embaixo do Início): menções,
      respostas, lembretes, pedidos de amizade; um clique leva até lá e
      marca como lido
- [ ] Agenda (a barra lateral): **Novo evento** num dia, convide um amigo;
      ele aceita ou recusa; uma enquete com datas põe o evento dela ali
      quando fecha
- [ ] **Despertador** (a barra lateral): um alarme para daqui a um minuto,
      hoje; ele toca com a janela fechada na bandeja e por cima de um jogo.
      Um **Timer** toca no fim. A barra mostra a hora do próximo

### Integração com o sistema (nativo, Windows)

- [ ] Fechar a janela: ela vai para a bandeja; o menu do ícone da bandeja a
      abre de novo; "Sair do Dissonance" fecha de verdade. Configurações →
      Atividade e notificações → "Fechar para a bandeja" desligado: fechar
      encerra o app.
- [ ] Com o app escondido na bandeja, abra-o de novo pelo menu Iniciar: a
      janela volta (sem segunda cópia).
- [ ] Mensagens não lidas com a janela minimizada, ou só na bandeja: chega
      um toast e o botão da barra de tarefas mostra a contagem; clicar no
      toast traz a janela para a frente e abre aquela conversa.
- [ ] "Iniciar com o sistema" ligado, sair do sistema e entrar de novo: o
      app está rodando.
- [ ] Mover/redimensionar a janela, sair, abrir de novo: mesmo lugar e tamanho.
- [ ] Minimizar, sair com a janela minimizada, abrir de novo: a janela abre
      no tamanho normal, e a lista de canais mantém a largura.
- [ ] ★ Atualizações (Windows), com uma versão antiga instalada e uma nova publicada:
      ao abrir, uma janelinha com o logo instala a nova e ela abre; ou, com
      o app aberto, **Reiniciar para atualizar** pela bandeja; ou só sair:
      instala na saída.
- [ ] ★ Atualizações (macOS), com a versão antiga em Aplicativos: a bandeja
      mostra **Reiniciar para atualizar**, e a versão nova abre; ou saia pela
      bandeja e abra o app de novo: é a versão nova. O macOS pede de novo as
      permissões de microfone, câmera e tela (o app não é notarizado). Aberto
      direto da imagem de disco, o app oferece **Baixar**.

### Donos de servidor e admins
- [ ] Configurações do servidor → **Moderação assistida**: ligue e adicione
      uma palavra proibida; uma mensagem com ela espera na fila de revisão
      (a contagem aparece na aba e no menu do servidor); decida o que fazer.
      Nada acontece sozinho
- [ ] Configurações do servidor → **Plano** (só num servidor que cobra pela
      hospedagem): o plano e quanto ele usa de cada limite; comprar vagas
      leva à página de pagamento (`BILLING=test` num servidor local)
- [ ] Painel de administração → **Ataques**: o que o servidor recusou na
      última hora; bloquear um endereço e desbloquear

## 5. App Electron (cliente antigo)

Os builds vêm de GitHub → Releases, com a tag `desktop-vX.Y.Z` (releases
normais, não pre-releases). Os apps instalados se atualizam pelo servidor do
Dissonance (o workflow envia cada build para lá), não pelo GitHub. Versões até
a 0.2.8 ainda apontam para o GitHub: instale um build mais novo à mão uma vez.

| Sistema | Arquivo | Observações |
|---|---|---|
| Windows 10/11 | `Dissonance-X.Y.Z-win-x64.exe` | SmartScreen: **Mais informações → Executar assim mesmo** enquanto os builds não são assinados |
| macOS | `Dissonance-X.Y.Z-mac-<arch>.dmg` (arraste para Aplicativos) | Sem assinatura: **clique com o botão direito → Abrir → Abrir**. A atualização automática não funciona sem assinatura |
| Linux | `.AppImage` (se atualiza sozinho) ou `.deb` (não) | |

Os nomes dos arquivos seguem `Dissonance-${version}-${os}-${arch}.${ext}`
(`artifactName` em `desktop/package.json`); confira os nomes exatos na página
do release.

Entre com a sua conta na página inicial; "Entrar com Google" abre o seu
navegador normal e volta para o app sozinho.

Para mantenedores: como gerar o build e publicar um release está em
[`desktop/README.md`](../../desktop/README.md). `cd desktop && npm test` roda
os testes automatizados; o checklist abaixo é o que nenhum teste unitário
cobre. Rode-o num build **empacotado** (`npm run dist:win`, instale), porque
bandeja, iniciar com o sistema, links e atualizações não existem no
`npm start`.

### Checklist (Electron)

Marque um item quando ele funcionar; se falhar, escreva ao lado o que
aconteceu. Os itens marcados com ★ nunca foram rodados em hardware real.

**Instalação e início**
- [ ] Instala por usuário, cria atalhos no menu Iniciar e na área de trabalho, abre o app
- [ ] Offline (Wi-Fi desligado, depois abrir): a página offline aparece; **Tentar de novo** funciona quando a rede volta
- [ ] Fechar e reabrir: o tamanho e a posição da janela são lembrados
- [ ] Abrir uma segunda cópia traz a primeira para a frente (sem segunda janela)

**Login**
- [ ] Conta com senha entra; a sessão sobrevive a fechar e reabrir o app
- [ ] ★ **Entrar com Google**: o navegador do sistema abre e volta para o app já conectado
- [ ] Fechar a aba do Google sem entrar: o app não fica num estado quebrado (depois de 5 min, uma mensagem de tempo esgotado)

**Voz, câmera, tela**
- [ ] Entrar num canal de voz, falar, silenciar/ensurdecer; outro computador ouve você
- [ ] Câmera ligada: os outros veem você
- [ ] Compartilhar a tela: o seletor lista telas e janelas com miniaturas; compartilhar a escolhida funciona
- [ ] ★ A própria janela do Dissonance não aparece no seletor
- [ ] ★ As miniaturas não ficam em branco (o Windows pode registrar erros `wgc_capture_session`)
- [ ] Compartilhar uma tela com áudio ligado e com áudio desligado
- [ ] Cancelar o seletor: nada é compartilhado e a chamada continua funcionando
- [ ] ★ Windows, duas pessoas: quem assiste desenha (pincel e laser) no seu compartilhamento; você vê o desenho por cima da sua tela/janela, quem assiste não o vê duas vezes, e **Limpar** o apaga
- [ ] ★ O mesmo com uma janela compartilhada: o desenho acompanha quando você a move ou redimensiona, some quando ela é minimizada e desaparece quando você para de compartilhar

**Barra de título (Windows)**
- [ ] A barra tem a cor do Dissonance, com botões vermelho/amarelo/verde à esquerda; a página começa logo abaixo dela, sem nada escondido atrás
- [ ] O amarelo minimiza, o verde maximiza e depois restaura, o vermelho fecha (ou esconde na bandeja quando essa opção está ligada); duplo clique na barra maximiza
- [ ] Arrastar a barra move a janela; modais e toasts ficam abaixo da barra
- [ ] Tela cheia (vídeo) esconde a barra e a traz de volta ao sair
- [ ] A página offline mostra a mesma barra e os botões dela funcionam
- [ ] macOS/Linux: a barra de título nativa não muda

**Notificações e indicador**
- [ ] Uma mensagem com o app em segundo plano mostra uma notificação do sistema
- [ ] Bandeja → **Silenciar notificações** faz elas pararem
- [ ] O ícone na barra de tarefas mostra o ponto de não lidas; ele some depois da leitura
- [ ] Num canal de voz o ícone da barra de tarefas mostra a chamada no lugar: microfone riscado vermelho (mutado), fone riscado vermelho (áudio desligado), microfone verde enquanto você fala, disco escuro com microfone verde conectado em silêncio, amarelo conectando ou reconectando. Ao sair da chamada volta o ponto de não lidas. Passar o mouse no ícone da bandeja diz o mesmo em palavras

**Bandeja e sistema**
- [ ] ★ O ícone da bandeja fica certo (barra de tarefas clara e escura, escala de 100% e 150%)
- [ ] Fechar a janela esconde na bandeja; bandeja → **Abrir Dissonance** traz de volta; **Sair** fecha de verdade
- [ ] Bandeja → **Fechar para a bandeja** desligado: fechar a janela encerra o app
- [ ] ★ Instalador: a última página tem **Iniciar o Dissonance com o Windows**. Com a opção marcada, saia do Windows e entre de novo: o app abre com a janela na tela, e o item da bandeja **Iniciar com o sistema** está marcado
- [ ] **Iniciar com o sistema** ligado pela bandeja, sair e entrar de novo: a janela abre na tela
- [ ] Desligado de novo: ele não inicia mais com o Windows

**Links**
- [ ] `dissonance://invite/CODE` pelo navegador (ou Win+R) abre o app na página do convite, também com o app fechado
- [ ] ★ Qual página exatamente abre para um convite quando a pessoa já está conectada
- [ ] Um link para outro site clicado dentro do app abre no navegador do sistema, não na janela

**Atualizações** (precisa de duas versões publicadas, ex.: `desktop-v0.2.0` e depois `0.2.1`)
- [ ] ★ Com a 0.2.0 instalada e a 0.2.1 publicada: em ~15 s a bandeja mostra o download e depois **Reiniciar para atualizar (0.2.1)**
- [ ] Reiniciar pela bandeja instala a atualização; a bandeja mostra a versão nova
- [ ] Sair normalmente (sem clicar em reiniciar) também instala
- [ ] ★ Com a 0.2.0 instalada e a 0.2.1 publicada, abra o app: uma janela pequena com o logo mostra "Procurando atualizações…", depois a barra de download e "Instalando a versão 0.2.1…"; a versão nova abre sozinha
- [ ] Sem atualização (ou sem rede): a janela pequena aparece por cerca de um segundo e o app abre

**Outras plataformas** (quando alguém tiver o hardware)
- [ ] ★ macOS: o DMG instala; pedidos de permissão de gravação de tela/câmera/microfone; o seletor funciona
- [ ] ★ Linux: o AppImage roda, a bandeja aparece (ou fechar para a bandeja fica desligado), compartilhamento de tela no Wayland e no X11

## Para mantenedores

- Publicar um release: aumente `version` em `desktop-native/Cargo.toml`, faça
  o merge e então envie uma tag `native-vX.Y.Z` →
  `.github/workflows/desktop-release.yml` gera o build de Linux e Windows
  (instalador + zip; macOS também num repositório público, quando a variável de
  repositório `RELEASE_MACOS` é `true`, ou quando o "Run workflow" pede), publica como
  build *stable* no GitHub e envia todos os arquivos ao servidor
  (`POST /api/desktop/releases`, secrets `DESKTOP_RELEASE_URL` +
  `DESKTOP_RELEASE_TOKEN`; o servidor precisa do mesmo token no ambiente
  dele), que é onde os apps instalados o procuram (verificado ~10 s depois de
  abrir e a cada 6 h; o Windows baixa sozinho e instala em "Reiniciar para
  atualizar", ao sair do app (o `/S /NORUN` do instalador: o app continua
  fechado) ou na próxima abertura).
  Uma tag com sufixo (`native-vX.Y.Z-beta.1`) é um build *testing*: ele só é
  oferecido a builds testing do app. Todo release nativo continua marcado
  como "pre-release" no GitHub, de propósito: o atualizador do app Electron
  segue o "latest" do GitHub (veja o cabeçalho do workflow). "Run workflow"
  gera o build sem publicar (só artifacts).
- Assinatura no Windows: os secrets do Azure Trusted Signing do workflow do
  Electron (docs/desktop-code-signing.md) também assinam o exe e o
  instalador nativos quando definidos; sem eles o SmartScreen avisa na
  primeira execução.
- Pacotes locais: `cd desktop-native && cargo build --release -p dissonance
  && packaging/package.sh linux` (precisa de `cargo install cargo-deb`).
- Servidor para testadores: defina `REGISTRATION=invite` (padrão), crie a
  primeira conta no servidor vazio com o código de instalação do log do
  backend (ela vira admin) e depois gere códigos de convite
  em Admin → Convites (um cadastro cada). `SERVER_NAME` aparece na página inicial.
- Capturas de tela para revisão de UI: `DISSONANCE_SCREENSHOT=out.png dissonance`
  renderiza a página inicial. Com `DISSONANCE_SCREENSHOT_TOKEN=<session token>`
  (e `DISSONANCE_PROFILE=shot`, para a execução ter a própria configuração)
  ele entra na conta, e `DISSONANCE_SCREEN` escolhe a tela: `settings`,
  `settings:appearance|voice|activity|overlay|language|about`, `server:<id>`,
  `server:<id>/<channel id>`, `dm:<conversation id>`,
  `call:<server id>/<voice channel id>`, `friends:online|all|pending|add`,
  `profile:<user id>`, `invite:<server id>`, `switcher`, `new-dm`, `server-dialog`
  `server-settings:<server id>[:profile|channels|members|roles|invites|plan|danger[:<role id>[:display|permissions|members]]]`,
  `whats-new` ("Novidades", nunca marcadas como vistas), `alarms` (o despertador; `alarms:timer`, o lado do timer),
  `tour[:<passo>]` (o tour na tela inicial, nesse passo, a partir de 1; nunca
  fica marcado como visto),
  `poll:<poll id>`, `poll-create:<channel id>`, `share:<server id>/<voice
  channel id>` (entra, compartilha a primeira tela, desenha um traço de
  demonstração), `share-options:<server id>/<voice channel id>` (o mesmo,
  com o menu da transmissão aberto), `live:<server id>/<voice channel id>`
  (entra como `call:`, mas fica no chat: com outra pessoa compartilhando
  naquela sala e a live sendo assistida, a live flutuante aparece; as lives
  só chegam depois de assistidas, então clique antes no "Assistir live"
  dela; rode quem compartilha como um segundo perfil com
  `share:`) ou
  `camera:<server>/<voice channel>` (entra com a câmera padrão ligada),
  `inbox[:mentions]` (a caixa de entrada aberta ao lado da barra, nessa aba),
  `wow-status` (o status do WoW Forever aberto ao lado da barra; a conta precisa estar com ele ligado),
  `wow-back` (o aviso de que os servidores voltaram) ou
  `admin[:servers|users|allowlist|invites|federation|security|logs]`.
  `DISSONANCE_SEARCH=<text>` abre a busca do canal com essa consulta.
  `DISSONANCE_DRAFT=<text>` começa com esse texto na caixa de mensagem.
  `DISSONANCE_ATTACH=<path>|<path>` começa com esses arquivos anexados na
  caixa de mensagem.
  `DISSONANCE_ATTACH_TO=thread` põe esses arquivos na caixa do tópico
  aberto (com `DISSONANCE_OPEN=thread:<id>`).
  `DISSONANCE_SEND=<ms>` envia a caixa de mensagem (texto e arquivos) esse
  tanto de milissegundos depois de abrir, uma vez.
  `DISSONANCE_TOAST=kind:title[:description[>key]]|kind:title` mostra esses
  toasts (tipos: `success`, `info`, `warning`, `error`); `>key` acrescenta um
  botão com esse texto embaixo da descrição.
  `DISSONANCE_OPEN_IMAGE=1` abre o primeiro anexo de imagem desenhado no
  visualizador de imagens.
  `DISSONANCE_CROP=<path>` (com `DISSONANCE_SCREEN=settings`) abre essa
  imagem na janela que ajusta a foto de perfil.
  `DISSONANCE_SKELETON_DEMO=1` mantém toda imagem, GIF, figurinha e card de
  vídeo "ainda chegando": os placeholders pulsantes que eles mostram
  enquanto carregam.
  `DISSONANCE_CONTROL_DEMO=request|notice|setting` mostra o controle
  remoto como no computador que está sendo compartilhado: um pedido para
  responder, o aviso de "alguém está controlando" ou (em qualquer tela) a
  opção nas Configurações, em qualquer sistema.
  `DISSONANCE_CONTROL_DEMO=busy` (numa live sendo assistida) mostra o lado
  de quem assiste enquanto a pessoa que compartilha usa o mouse;
  `DISSONANCE_CONTROL_DEMO=taken` mostra o botão "Pedir controle" de uma
  live assistida como ocupado por outra pessoa.
  `DISSONANCE_CONTROL_DEMO=ghost` (Windows, com `share:`) mostra o ponteiro
  de quem controla, com o nome "Bruno", sobre a tela compartilhada;
  acrescente `DISSONANCE_OVERLAY_CAPTURABLE=1` para vê-lo numa captura da
  área de trabalho.
  `DISSONANCE_CLIP=<file.webm>:<name>` começa com a janela do clipe de uma
  live aberta (Salvar / Enviar em #canal), como depois de "Clipar".
  `DISSONANCE_OPEN=thread:<thread id>` (com `DISSONANCE_SCREEN=server:<id>/<its
  channel>`) abre esse tópico ao lado do canal dele.
  `DISSONANCE_TITLEBAR=custom` desenha a barra de título do Windows em
  qualquer sistema (para revisá-la no Linux/macOS).
  `DISSONANCE_OVERLAY_CAPTURABLE=1` (Windows, com `share:`) deixa capturável
  a camada de desenho sobre a sua tela real, para que uma captura da área de
  trabalho mostre o traço de demonstração; normalmente ela fica fora da
  captura, para a tinta nunca voltar na transmissão.
  `DISSONANCE_OVERLAY_DEMO=1` (Windows, macOS, Linux no X11) mostra a sobreposição em jogos com
  pessoas inventadas, sem chamada e por cima de qualquer janela, inclusive
  a do próprio Dissonance; não precisa de execução de captura nem de
  backend. Palavras depois dele, separadas por vírgulas, mudam a execução:
  um canto (`top_right`, `bottom_left`, `bottom_right`), um tamanho
  (`small`, `large`), `speaking` (só quem fala), `photos` (sem nomes),
  `many` (mais gente do que cabe). `wheel` mostra a roda de sons no lugar:
  aberta no meio da tela com sons inventados, seguindo o mouse, sem tocar
  nada. (A de verdade precisa de uma chamada num servidor com sons e de
  uma tecla em Configurações › Sobreposição;
  `cargo test -p dissonance the_mouse_is_read -- --ignored`, rodado à mão
  numa área de trabalho, confere que o mouse é lido enquanto outro
  programa tem o foco: move o ponteiro três pixels e volta.)
  `panel` começa com o modo interativo aberto (cobre a tela e pega o foco;
  Esc fecha): fora de chamada mostra as peças e os cartões para arrastar
  (o bate-papo é o que está aberto no app), numa chamada também as teclas
  da chamada, as pessoas, o bate-papo do servidor e o soundboard.
  `DISSONANCE_OVERLAY_HERE=1` (execuções de captura) desenha esse modo
  interativo dentro da janela, em vez de sobre a área de trabalho: com `call:`
  para os cartões de uma chamada.
  `toasts` liga os avisos da sobreposição e mantém avisos inventados
  chegando (alguém entrando, uma mensagem, um som tocado). Os de verdade
  precisam dos avisos ligados em Configurações › Sobreposição e, fora de um
  jogo reconhecido, de "Em toda chamada" com uma chamada em andamento: uma
  mensagem que notifica você com a janela do app sem foco, alguém entrando
  ou saindo da sua chamada, um som que outra pessoa toca.
  `arrivals` mantém pessoas inventadas entrando na chamada (a pílula no canto
  superior esquerdo, Configurações › Voz). A de verdade aparece por cima de
  qualquer programa, menos do Dissonance, numa chamada. `card` mostra o cartão
  do despertador (embaixo à esquerda).
  A sobreposição fica fora da captura, como a camada de desenho, a não ser
  que Configurações › Sobreposição › Nas suas lives diga o contrário
  (`in_lives` em `overlay`, e em `overlay.toasts` para os avisos, no
  `config.json` do perfil): acrescente `DISSONANCE_OVERLAY_CAPTURABLE=1`
  para vê-la numa captura da área de trabalho, digam o que disserem as
  configurações. Para ver o que chega a quem assiste, rode quem compartilha
  com `share:` e um segundo perfil com `live:`. Numa execução de captura com
  `call:`, a sobreposição como salva naquele perfil (Configurações ›
  Sobreposição, "Em toda chamada") aparece também por cima da janela do
  próprio Dissonance, onde normalmente ela some. Ali a janela do próprio
  app conta como a de qualquer outro programa, então uma regra de
  Configurações › Sobreposição › Jogos e programas para `dissonance.exe`
  (`overlay_rules` no `config.json` do perfil) pode ser testada sem jogo:
  com "Com um jogo na frente" a chamada só aparece depois que essa regra
  existe, e uma regra com `"show": false` esconde a chamada e impede a roda
  de sons de abrir.
  No Linux dá para testar a sobreposição sem ambiente gráfico nenhum: um
  servidor X em memória (`Xvfb :99 -screen 0 1920x1080x24`), um gerenciador
  de janelas com compositor (`dbus-launch xfwm4 --compositor=on`, ou
  `openbox` e `picom`), uma janela qualquer como "jogo", e o app com
  `DISPLAY=:99` e `LIBGL_ALWAYS_SOFTWARE=1`. `import -window root shot.png`
  (ImageMagick) captura o que o compositor mostra, o `xdotool` segura
  teclas, move o mouse (`mousemove_relative`: a roda lê o movimento bruto) e
  diz qual janela está com o teclado, e `WINIT_X11_SCALE_FACTOR=1.5` testa
  uma tela com escala. Uma chamada precisa de um servidor de som:
  `pulseaudio` com um `module-null-sink` serve. A "janela da frente" ali é a
  que está com o teclado, então alguma janela precisa estar com ele para
  qualquer coisa aparecer. Não existe nada como
  `DISSONANCE_OVERLAY_CAPTURABLE` no Linux: o X não consegue deixar uma
  janela fora da captura.
  `DISSONANCE_POINTER` reproduz entrada de mouse depois que a tela assentou
  e então captura: passos separados por `;`, em pontos da janela (os pixels
  do PNG na escala de 100%): `drag:x1,y1,x2,y2` (ex.: selecionar texto de
  mensagem), `click:x,y`, `rclick:x,y` (menus de contexto), `move:x,y`
  (passar o mouse), `scroll:x,y,dy` (a roda do mouse sobre x,y; um dy
  positivo mostra o que está acima),
  `key:ArrowUp` (também `ArrowDown`, `Escape`, `Enter`: um toque de tecla,
  ex.: seta para cima na caixa de mensagem; `key:Shift+Enter` segura o Shift), `type:text` (digitado no campo que tem
  o foco, ex.: um código; não pode conter `;`), `wait:ms` (entre passos: uma pausa de verdade, ex.: para uma live chegar antes de
  clicar nos botões dela; como último passo: espera esse tempo antes de
  capturar, padrão 500, ex.: para pegar uma janela destacada com uma captura
  da área de trabalho enquanto isso).
  `DISSONANCE_THEME=light` e `DISSONANCE_SCREENSHOT_SETTLE_MS=15000`
  (chamadas precisam de mais tempo) são opcionais.
- Desempenho: `DISSONANCE_PERF=1` registra no log, a cada dois segundos, o
  tempo de CPU da thread de UI por quadro (média e pior), as imagens
  decodificadas e as texturas na GPU. Rode com o modo de captura num canal
  cheio de mensagens (`DISSONANCE_POINTER=scroll:x,y,-3000;wait:800;…` rola
  o canal) para comparar uma mudança com a `main`. Também registra quem pediu
  os quadros (arquivo e linha de cada pedido de redesenho) e quais eventos do
  núcleo acordaram a janela. Para ver quanto uma
  tela fica parada de verdade, acrescente `DISSONANCE_SCREENSHOT_IDLE=1`: o
  modo de captura deixa de desenhar a cada quadro e só acorda duas vezes por
  segundo, então qualquer quadro além desses é do próprio app. As execuções de
  captura guardam a chave do armazenamento de criptografia só na memória,
  durante a execução, sem o cofre de senhas do sistema: no macOS, cada build
  novo pediria o Keychain de novo, numa janela que ninguém responde.
- Vídeo no chat: um build feito a partir do código-fonte não tem o auxiliar
  de vídeo ao lado, então um vídeo abre no player do sistema. Para tocar no
  app (e para rodar os testes que decodificam vídeo), ponha um ao lado do
  binário com `desktop-native/packaging/ffmpeg/fetch.sh` (veja o README de
  lá), ou aponte `DISSONANCE_FFMPEG` para um. No modo de captura,
  `DISSONANCE_POINTER=click:x,y;wait:1500` num card de vídeo captura o
  vídeo tocando (o som sai pelo alto-falante).
- Presença por inatividade: depois de 5 minutos sem entrada (no Windows, em
  qualquer lugar do computador; nos outros sistemas, na janela do app) o app
  avisa o servidor que está inativo, e um status "Disponível" aparece como
  ausente. `DISSONANCE_IDLE_SECS=<n>` encurta a espera (0: inativo na
  primeira checagem, a cada 15 s).
- Duas instâncias na mesma máquina (federação, [federation.md](federation.md)):
  rode dois backends com bancos próprios, `PORT=4000` e `PORT=4001`,
  `FEDERATION=allowlist`, `FEDERATION_DOMAIN=localhost:4000` e
  `localhost:4001`, e `FEDERATION_INSECURE_HTTP=true` (HTTP sem TLS e
  endereços locais entre elas; recusado em produção). As rotas de
  administração pedem um dono com dois fatores ligado. Cada equipe adiciona a
  outra em Admin › Federação (ou `POST /api/admin/federation/peers`), e
  "Testar conexão" manda um pedido assinado. Um convidado:
  `POST /api/federation/identity-token {"audience": "localhost:4001"}` na
  instância de origem, com a sessão da pessoa, e depois
  `POST /api/federation/guest-session {"token"}` na outra; o `token` da
  resposta é uma sessão lá (`Authorization: Bearer`).
  Para o web, dê a cada instância o seu app web: um segundo Vite com
  `VITE_API_URL=http://localhost:4001 npx vite --port 5174 --strictPort`, e
  `FRONTEND_URL=http://localhost:5174` naquele backend (o `web` do cartão
  dela). Aí `http://localhost:5173/app/federation/go?to=localhost:4001`
  abre a outra instância como convidado.

## Quem pode chamar cada rota (backend)

`backend/test/dissonance_web/authorization_matrix_test.exs` chama todas as rotas do
router como alguém que não deveria entrar. Ele espera:

- 401 sem sessão;
- 403 em `/api/admin` para quem não é do time da plataforma;
- 403 ou 404 para um intruso logado usando ids de outra pessoa. Isso inclui o
  servidor do próprio intruso com o canal, o cargo ou o convite de outro servidor na URL.

Uma rota nova faz o teste falhar até ser classificada. Ou ela é checada como as outras
(ensine em `@ids` qual coisa da vítima é o seu `:id`), ou entra em `@public` (sem sessão
de propósito) ou em `@open` (só mexe nos dados de quem chama), com o motivo.

## Testes de ponta a ponta (web, Playwright)

A suíte em `frontend/src/test/e2e` conduz o app web no Chromium contra uma stack
rodando: login, duas pessoas trocando mensagens (canal e DM), uma DM travada depois de
desfazer a amizade, alguém de fora de um servidor tentando lê-lo, um pedido vindo de outro
site (CSRF), entrada por link de convite, mensagens enviadas offline, entrar e sair de
uma chamada, e a criptografia de ponta a ponta entre dois navegadores (o worker e o
armazenamento dela, duas abas da mesma conta, uma recarga).

**Localmente** (a stack de desenvolvimento do `compose.yaml` rodando, web em http://localhost:5173):

```sh
cd frontend
npx playwright install chromium   # uma vez
npm run test:e2e                  # relatório: npx playwright show-report
```

- Os testes usam dez contas fixas (`e2e_ana` … `e2e_intruso`, senha `correct horse
  battery staple`). A primeira execução as cria, então precisa de `REGISTRATION=open` no
  backend; as seguintes reaproveitam as sessões salvas (`frontend/.playwright/auth`, 30 dias).
- Num banco vazio, essa primeira execução também precisa do código de instalação que está no
  log do backend: `E2E_SETUP_CODE=XXXX-XXXX-XXXX npm run test:e2e`. A `e2e_ana` vira a dona
  do servidor.
- O cadastro permite 10 contas novas por IP a cada 10 minutos e o login 20 tentativas por
  minuto: a suíte fica abaixo dos dois. Reiniciar o backend zera os contadores.
- O teste de chamada precisa do serviço `livekit` e dá ao Chromium um microfone falso.
- `PLAYWRIGHT_BASE_URL` aponta a suíte para outro lugar.

**No Actions:** Actions → "E2E" → Run workflow (`.github/workflows/e2e.yml`). Em qual
máquina: [self-hosted-runner.md](self-hosted-runner.md).

- Ele sobe uma stack nova com Docker Compose (cadastro aberto, um segredo novo), Playwright
  na imagem oficial dele, tudo removido no fim. O `compose.e2e.yaml` tira os nomes fixos
  dos containers e mantém o Postgres e o LocalStack fora do host, para não haver conflito
  com outras stacks na máquina. Num runner self-hosted, as portas 4000, 5173 e as do
  LiveKit (7880–7882) ainda precisam estar livres, então pare uma stack local do
  Dissonance antes de rodar.
- Uma execução que falha envia o relatório HTML como artifact (7 dias).
