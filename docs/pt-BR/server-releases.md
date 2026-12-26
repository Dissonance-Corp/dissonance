# Versões do servidor

[English](../server-releases.md) · **Português (Brasil)**

O que cada versão do servidor (o backend e o app web) muda para quem roda
uma instância, e o que essa pessoa precisa fazer. O `./dissonance update`
mostra as seções entre a versão que uma instância roda e a nova
([setup-wizard.md](setup-wizard.md)).

**Fazendo uma versão** (mantenedores): junte vários PRs mesclados, como no
app nativo. Um PR com o título `chore: server version X.Y.Z` sobe a
`version` no `backend/mix.exs` e acrescenta uma seção `## X.Y.Z` no topo da
lista abaixo, aqui e na página em inglês. Depois do merge, crie a tag
`server-vX.Y.Z` na `main`. A versão que uma instância informa
(`/api/health`) é a do `mix.exs`, e o `update` a confere com a tag.

Cada seção diz primeiro o que quem opera precisa fazer (ou "Nada a fazer"),
depois o que mudou.

## 0.9.0

Nada a fazer. Atualize logo: a versão corrige problemas de segurança
conhecidos nas bibliotecas do servidor. O banco recebe uma mudança pequena ao
subir (o update roda as migrações sozinho). Duas coisas para saber:

- **Cópia dos envios para o S3:** ela nunca funcionou, e agora funciona. Se o
  seu `.env` tem `S3_ACCESS_KEY` e `S3_SECRET_KEY`, os envios novos passam a
  ir para o seu bucket. Os de antes não são enviados.
- **Planos pagos (`BILLING`):** o plano grátis agora aceita 10 membros, e não
  20. Um servidor grátis que tem mais fica com todos, mas não aceita ninguém
  novo. Se você definiu um número seu, ele fica.

O que mudou:

- Dez bibliotecas do servidor com vulnerabilidades conhecidas foram
  atualizadas. As mais sérias deixavam qualquer pessoa esgotar a memória do
  servidor sem entrar na conta.
- O servidor inicia em processadores Intel mais novos, onde podia parar com
  `Failed to set alternate signal stack`.
- O link de convite volta a perguntar antes de entrar para quem já está na
  conta: ele ficava parado em "Carregando…". Quem está fora da conta segue
  para o convite depois de entrar, e convidar um amigo envia o link a ele.
- Um convite de uso único deixa entrar exatamente uma pessoa, mesmo quando
  várias o abrem no mesmo instante.
- Configuração nova, desligada por padrão: com `SERVER_INVITE_SIGNUP=on`, o
  link de convite de um servidor de chat também deixa quem não tem conta criar
  uma. Leia [security.md](security.md) antes de ligar.
- O tema Warcraft se chama Fortaleza, e as imagens do World of Warcraft e as
  árvores de talentos saíram. A aba de talentos lista os talentos de cada
  personagem.
- A página inicial tem os downloads do app para macOS, assim que uma versão
  para ele for publicada.

## 0.8.0

Nada a fazer.

O que mudou:

- Barra de servidores: mensagens diretas, caixa de entrada, agenda e os
  outros atalhos ficam num só botão (⋯) no topo da barra, com a soma dos
  avisos.
- Uma imagem com spoiler que foi aberta tem um botão no canto para
  esconder de novo.
- Uma mensagem que falhou ao enviar pode ser apagada, pela lixeira ao lado
  do aviso ou com "Excluir mensagem".
- O envio aceita arquivos compactados .rar, .7z e .gz, e o .zip com o tipo
  que alguns computadores com Windows informam
  (`application/x-zip-compressed`), que antes era recusado.
- No app de celular, Amigos e os pedidos de amizade abrem a lista de amigos,
  onde dá para aceitar o pedido.
- O app web traz a própria fonte (Inter), então fica igual onde a Inter não
  está instalada.
- O nome no destaque de uma menção fica no meio.
- A janela de Novidades diz onde abri-la de novo (o menu do perfil).

## 0.7.0

Nada a fazer. O banco ganha uma coluna nova ao subir (o update roda as
migrações sozinho). O servidor passa a consultar `https://wowforeverstatus.com`
(no máximo uma vez por minuto, guardado no Redis) enquanto alguém tiver o
status do WoW Forever ligado; se o servidor não alcança a internet, o status
só aparece como desconhecido.

O que mudou:

- Status do WoW Forever: uma opção em Configurações > Jogos mostra na barra de
  servidores se os servidores do WoW Forever estão online, com cada reino.
  Quando eles voltam depois de cair, o app toca um som, abre um popup e manda
  uma notificação do sistema se a janela estiver em segundo plano.

## 0.6.0

Nada a fazer. O banco ganha uma tabela nova ao subir (o update roda as
migrações sozinho). Duas coisas a saber:

- **Pedido de amizade não aceita mais e-mail**: só nome de usuário, ID de
  usuário ou endereço federado. Avise quem adicionava amigos pelo e-mail.
- **Originais públicos dos anexos.** Com `SIGNED_ATTACHMENTS=true`, a cópia
  pública do anexo de uma mensagem nova é apagada assim que a mensagem é
  salva. Mensagens antigas mantêm a delas até a limpeza apagar: ponha
  `UPLOAD_SWEEP=delete` no `.env` para isso (com `report`, o padrão, nada é
  apagado).

O que mudou:

- Segurança, depois de uma segunda revisão das correções da 0.5.0
  ([security.md](security.md) tem os detalhes): um pedido de amizade não diz
  mais se um e-mail tem conta aqui; o endereço de um anexo privado não leva
  mais ao original sem assinatura; quem perde "Conectar" numa troca de papéis
  sai da chamada em que está, com o espectador do Cast; o limite de membros de
  um servidor pago nunca fica abaixo do plano gratuito, pague o que pagarem os
  apoiadores; com a federação, uma instância que viu a declaração de quem
  adicionou alguém a um grupo não consegue mais usá-la para pôr a pessoa de
  volta depois que ela saiu, nem o próprio hub do grupo com uma antiga; um link
  de convite de outra instância pergunta antes de entrar.

## 0.5.0

Nada a fazer. O banco ganha algumas tabelas e colunas novas ao subir (o update
roda as migrações sozinho). Duas coisas a saber:

- **Papéis da equipe agora pedem dois fatores.** Staff e admin só vão para uma
  conta que já tem os dois fatores ligados (o painel avisa). Os poderes dos
  papéis já dependiam disso; contas que receberam um papel antes continuam com
  ele, sem poder, até ligarem os dois fatores.
- **Com a federação ligada**, atualize também as instâncias com que você
  conversa: acrescentar alguém de uma terceira instância a um grupo agora pede
  uma declaração assinada pela instância de quem acrescenta, e uma instância
  antiga não manda.

O que mudou:

- No app web: notificações por servidor; as últimas pessoas que te mandaram
  DM embaixo dos servidores na barra; a câmera aparece na lista do canal de
  voz; o jogo no perfil com o ícone dele (contas novas mostram o jogo por
  padrão, as que existem ficam com a escolha delas); marcar imagens como
  spoiler e ajustar a foto de perfil antes de enviar; zoom na imagem aberta,
  aviso de imagem que não carregou, e Enter voltando para a caixa de mensagem;
  avisos redesenhados; "Novidades" uma vez depois de uma atualização; uma
  página de apresentação na raiz do domínio.
- Um servidor em que você entrou num aparelho aparece na hora nos outros, e um
  membro novo na hora na lista de membros.
- Uma aba "Ataques" no painel de administração, com bloqueio de endereço.
- Links de convite mostram o servidor e perguntam antes de entrar. Imagens com
  link nas mensagens carregam por este servidor, então os sites delas não
  ficam sabendo quem lê (GIPHY e KLIPY continuam diretos).
- Segurança, depois de uma revisão do código todo ([security.md](security.md)
  tem os detalhes): um clipe vencido não apaga mais um arquivo que outra coisa
  usa; anexos privados não abrem por uma grafia diferente do endereço; quem
  saiu de um servidor deixa de receber as mensagens de tópico dele; um aparelho
  confiável deixa de ser quando o acesso dele acaba; a moderação de voz
  pergunta ao LiveKit onde as pessoas estão, e o espectador do Cast só fica ao
  lado da pessoa dele; notificações push param quando a sessão que as
  registrou acaba; as vagas precisam cobrir os membros, e só o dono torna um
  servidor pago; um hub da federação não consegue acrescentar alguém em nome de
  uma pessoa de outra instância, nem trazer alguém de uma instância bloqueada,
  e listas de aparelhos são conferidas com a chave lembrada para a instância
  delas; enquetes pedem "enviar mensagens" (e a amizade numa DM), um castigo
  também impede editar e mexer em tópicos; ícones de jogo, o admin oculto e
  abrir DM por e-mail não vazam mais nada; um convidado não abre o socket dos
  membros; uma conta Google não consegue ser a primeira no cadastro aberto;
  fotos não guardam mais o lugar; o ícone de um servidor tem de ser um arquivo
  enviado aqui; sons do soundboard só tocam de quem pode falar.
- `./dissonance`: as respostas das conferências de fora não são mais
  confiadas (uma resposta hostil podia chegar ao `.env` e a um comando rodado
  como root no `restore`), e o `restore` não põe mais a frase dos backups numa
  linha de comando.

## 0.4.0

Nada a fazer. O banco ganha quatro tabelas novas e algumas colunas ao subir (o
update roda as migrações sozinho). A cobrança pela hospedagem vem desligada
(`BILLING=off`): nenhum servidor é limitado e nada muda nos aplicativos até
você ligar.

- Planos de hospedagem ([hosting-plans.md](hosting-plans.md)): uma instância
  agora pode cobrar pela hospedagem de servidores. Ligada, os servidores que já
  existem ficam sem limites para sempre, e os novos começam num plano gratuito:
  20 membros, 3 canais de texto e 3 de voz, as 10.000 mensagens mais novas
  mostradas, 10 emojis, figurinhas e sons da soundboard, 20 buscas de GIF por
  pessoa por dia, a capa padrão, sem clipes, e 3 servidores gratuitos por dono.
- Os membros compram vagas para tirar esses limites, uma por membro, por mês ou
  por ano, pela AbacatePay (cartão, em reais). O dono pode pagar, e qualquer
  membro também (um "apoiador", marcado na lista de membros). Um servidor novo
  pode passar os 3 primeiros dias como pago, sem nada ser pedido.
- Ninguém é removido e nada é apagado por falta de pagamento. Cancelar
  interrompe a renovação e mantém as vagas até o fim do período pago; um
  servidor que fica sem vagas volta ao plano gratuito, onde o que passa dos
  limites só não pode crescer.
- Uma página Plano nas configurações do servidor, na web e no aplicativo de
  desktop (a partir da native-v0.17.0): o plano, o uso contra cada limite, as
  vagas, quem paga por elas, e a compra e o cancelamento. Quando um limite
  recusa algo, o aplicativo diz qual.
- Avisos na caixa de entrada e por e-mail: um pagamento que falhou, um teste
  que acaba amanhã, um servidor que voltou ao plano gratuito, as vagas de um
  apoiador que acabaram, e um dono anterior que continua pagando.
- Para cobrar na sua instância, leia antes o guia de quem opera
  ([deployment.md](deployment.md), seção 6). `BILLING=test` ensaia com a chave
  de teste do provedor e pagamentos que não são de verdade, `BILLING_TERMS_URL`
  é onde você publica os seus termos, e o log do backend diz ao subir o que
  está errado na configuração. As variáveis novas estão no `.env.example`.
- Segurança: o caminho de um anexo privado só entra numa mensagem nova se quem
  envia já consegue ler o arquivo. Quem viu um link uma vez (um membro removido
  depois) conseguia continuar gerando links válidos, anexando o caminho numa
  mensagem própria. E só um participante sai de uma chamada entre amigos, e com
  isso a encerra.

## 0.3.0

Nada a fazer. O banco ganha uma tabela nova ao subir (o update roda a migração
sozinho).

- Caixa de entrada: uma tecla nova na barra de servidores, entre as mensagens
  diretas e a agenda, abre a lista do que aconteceu enquanto a pessoa olhava
  outra coisa: menções (pelo nome, mesmo em canal silenciado; @everyone/@here só
  onde a mensagem avisaria), respostas, lembretes que venceram, avisos da agenda
  (evento adicionado, convite, resposta, cancelamento, "amanhã", "começa logo"),
  pedidos de amizade, amizades aceitas e cutucadas. A tecla mostra quantos não
  foram lidos. "Tudo" ou só menções; "marcar tudo como lido"; um clique leva à
  mensagem, ao evento ou aos pedidos e marca como lido.
- Fica no servidor, então todos os aparelhos e o app de desktop (a partir do
  native-v0.16.0) mostram a mesma lista, inclusive o que chegou com o app
  fechado (`/api/inbox`). Ler um canal marca as menções dele como lidas; uma
  mensagem apagada sai de todas as caixas.
- Itens com mais de 90 dias, e além dos 300 mais novos de cada pessoa, são
  apagados a cada hora.

## 0.2.0

Nada a fazer. O banco ganha duas tabelas novas ao subir (o update roda a
migração sozinho).

- Sons do app: 150 sons novos em cinco pacotes (Dissonance, Ocean, Material,
  Mínimo, Clássico), e uma aba Sons nas configurações onde cada pessoa escolhe
  o pacote e, para cada momento, o som, o volume e se toca, ou um som seu (MP3,
  OGG ou WAV, até 5 segundos e 1 MB, 32 por pessoa). Essas escolhas ficam na
  conta, então seguem a pessoa em todos os aparelhos e no app de desktop
  (`/api/me/sounds`; os envios estão em security.md).
- Sons novos: menção, resposta, mensagem direta, mensagem enviada, amigo que
  fica online, conexão da chamada perdida e de volta, movido para outra sala e
  fim de chamada. O aviso de mensagem de canal agora diz se ela menciona a
  pessoa ou responde a ela.
- As configurações de som guardadas em cada navegador até agora vão para a
  conta na primeira visita.
- As abas das configurações estão numa nova ordem (a conta, o painel de admin,
  depois aparência, voz, sons, atividade, idioma, bloqueados e sessões).
- O soundboard de um servidor guarda até 100 sons (eram 48).
- No Android, a câmera em pé aparece em pé e sem recorte.

## 0.1.1

Nada a fazer.

- Em máquinas arm64 (um Raspberry Pi 4/5), o Redis sobe: antes ele saía ao
  subir por causa da conferência de um bug de kernel arm64 que só atinge
  gravações em disco em segundo plano, que este Redis nunca faz.
- O `./dissonance restore` compila a imagem do backup do zero, e tenta de
  novo, quando o Docker não consegue iniciá-la (o armazenamento de imagens
  dele pode perder uma camada em cache); e então diz que foi o Docker, não
  onde os backups estão nem a frase.
- O teste inteiro do assistente de instalação passa em arm64 (sob emulação):
  veja o setup-wizard.md, seções 7 e 8.

## 0.1.0

Nada a fazer.

A primeira versão que o `./dissonance setup` instala e de onde o
`./dissonance update` parte: tudo o que foi mesclado até o assistente de
instalação,
com os backups de toda noite (setup-wizard.md, seção 8).
