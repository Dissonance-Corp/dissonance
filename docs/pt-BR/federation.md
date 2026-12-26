# Federação entre instâncias: desenho

[English](../federation.md) · **Português (Brasil)**

**Situação:** construída, passos 2 a 10 da seção 15, e **experimental**:
desligada por padrão até uma revisão independente. O protocolo como
especificação é o [federation-protocol.md](federation-protocol.md); como
operar, o [deployment.md](deployment.md), seção 5. As decisões da seção 2 foram
tomadas em 17/11/2026, todas como recomendado; a decisão 2 foi pesada de
novo diante de instâncias rodando em casa, e a seção 17 diz por que ela se
mantém. A seção 3 diz como teriam sido as outras opções.

Esta página diz o que a federação vai permitir às pessoas no Dissonance, o
que ela vai e o que não vai proteger, como funciona e em que ordem é
construída. Foi escrita antes do código para que o desenho possa ser
revisado sozinho, como o [e2ee.md](e2ee.md).

Duas palavras aparecem na página inteira. Uma **instância** é uma instalação
do Dissonance (`dissonance.com.br`, a instalação própria de um grupo de
amigos). Um **servidor** é uma comunidade dentro de uma instância, com seus
canais e cargos.

---

## 1. Objetivo

Uma pessoa com conta numa instância pode, sem criar outra conta:

- entrar em servidores que ficam em outras instâncias, por convite;
- ser amiga de pessoas de outras instâncias;
- trocar mensagens diretas e chamadas com elas.

Cada instância continua sendo de quem a opera. Quem a opera decide se ela
federa, e com quem.

O que o projeto promete molda o desenho:

- **Segurança:** poucas peças móveis entre as instâncias, criptografia
  padrão, e nenhuma regra sobre a qual duas instâncias precisem chegar a um
  acordo mesclando os seus históricos.
- **Privacidade:** os dados ficam onde foram criados. Uma instância só fica
  sabendo de uma pessoa o que precisa para atendê-la.
- **Autonomia:** um servidor pertence a uma instância, e as regras, os
  banimentos e as exclusões dele valem de verdade. Uma instância pode sair
  da federação a qualquer momento e continuar funcionando.

**Fora dos objetivos** da primeira versão: falar com outras redes (Matrix,
XMPP, o fediverso), mudar uma conta para outra instância, um diretório
público de instâncias ou servidores, e servidores que sobrevivem ao fim da
sua instância. A seção 16 diz quais deles podem vir depois.

## 2. Decisões

Tomadas em 17/11/2026: todas as recomendações abaixo. A criptografia das
mensagens diretas entre instâncias (4) e servidores primeiro (6) foram
escolhidas com todas as letras; a conexão direta (2), depois da seção 17.

| # | Pergunta | Decidido | A alternativa |
| --- | --- | --- | --- |
| 1 | Protocolo | Próprio, pequeno, feito de peças padrão (pedidos HTTP assinados, tokens assinados, MLS). Não o Matrix | Virar um homeserver Matrix (seção 3) |
| 2 | Servidores em outra instância | O app se conecta **direto** a essa instância, com uma identidade garantida pela instância de origem dele. Nada do servidor é copiado para outro lugar | Tudo passa pela instância de origem, que guarda uma cópia (seção 3) |
| 3 | Amigos e mensagens diretas | De instância para instância. Cada conversa vive numa instância (o **hub** dela), que a ordena; as outras seguem | Um histórico compartilhado que toda instância mescla (Matrix) |
| 4 | Criptografia das mensagens diretas que cruzam instâncias | Sempre com criptografia de ponta a ponta ([e2ee.md](e2ee.md)). Texto aberto nunca sai de uma instância | Permitidas em texto aberto também |
| 5 | Quem federa com quem | `FEDERATION=off` por padrão. Quem opera escolhe `allowlist` (só as instâncias que adicionou) ou `open` (qualquer uma, menos uma lista de bloqueadas) | Aberta por padrão |
| 6 | Ordem | A base, depois entrar em servidores (o maior ganho com menos protocolo), depois amigos, depois mensagens diretas | Amigos e mensagens diretas primeiro |
| 7 | A instância de origem sabe a quais instâncias as pessoas dela se conectam | Aceito na primeira versão (a seção 7 diz por quê) | Tokens que não dizem o nome da instância: mais privacidade, e nenhum jeito de cortar o acesso nem de repassar notificações |
| 8 | Mudar uma conta para outra instância | Depois, sobre a chave da conta que a criptografia já tem | Na primeira versão |
| 9 | Servidores de outra instância no app web (decidido em 2026-11-18) | Abrem no app web daquela instância, como convidado, numa aba própria (seção 7.4) | Uma página na origem chamando todas as instâncias, com todos os servidores numa lista só |
| 10 | Convidados donos de servidor (decidido em 2026-11-18) | Nunca: um servidor pertence a alguém da instância que o hospeda | Permitido |

## 3. As opções consideradas

| Opção | O que é | Por que não (ou por que sim) |
| --- | --- | --- |
| **Matrix, como homeserver** | O backend fala o protocolo entre servidores do Matrix, ou é trocado por um homeserver como o Conduit, e os apps viram clientes Matrix | Veja abaixo. O maior ecossistema, e o pior encaixe |
| **ActivityPub** | O protocolo do fediverso (Mastodon) | Feito para publicações públicas e seguidores. Sem criptografia de ponta a ponta, sem noção de canais, cargos ou chamadas |
| **XMPP** | Chat entre servidores, maduro; uma conversa em grupo vive num servidor | Servidores, cargos, tópicos, emoji, enquetes e chamadas seriam todos extensões nossas, então nenhum outro app XMPP os entenderia. A criptografia dele (OMEMO) não é o MLS que construímos |
| **IETF MIMI** | Um rascunho de padrão para mensagens entre provedores, construído sobre o MLS: cada sala tem um provedor hub que a ordena | O formato certo para mensagens diretas, e o mesmo que o [e2ee.md](e2ee.md) já faz dentro de uma instância. Ainda é um Internet-Draft (`draft-ietf-mimi-protocol-07`, novembro de 2026), e cobre conversas, não servidores. **Usado como modelo da seção 9** |
| **polyproto** | Um protocolo novo para apps parecidos com o Discord: o servidor de origem assina uma identidade para cada sessão, e o app a apresenta a outros servidores | A mesma ideia da seção 7. Em beta inicial, com certificados X.509 de que não precisamos. **Usado como inspiração, não como dependência** |
| **Próprio, com peças padrão** | Esta página | Serve aos recursos que temos, mantém a criptografia que construímos e é pequeno o bastante para revisar |

### Por que não o Matrix

O Matrix é a federação aberta mais completa que existe, e este desenho
aproveita coisas dele (abaixo). Adotá-lo inteiro é outra história.

- **Toda instância de uma sala guarda uma cópia inteira dela.** Uma sala do
  Matrix é um histórico compartilhado que cada servidor participante guarda
  e mescla. Um servidor viveria em toda instância que tem um membro nele,
  para sempre. Apagar vira um pedido que as outras instâncias podem ignorar,
  e banir também. Isso é o contrário de "os dados ficam onde foram criados"
  e de "um servidor pertence à sua instância".
- **Mesclar é a parte difícil.** Servidores que discordam sobre uma sala
  rodam um algoritmo (resolução de estado) para decidir quem é membro e quem
  tem poder. Ele é sutil, precisou de correções de segurança ainda na versão
  12 das salas (2025), e toda implementação de servidor precisa acertá-lo
  exatamente. O Conduit, o exemplo citado no pedido, se descreve como beta,
  e o trabalho nele hoje continua principalmente em forks (Continuwuity,
  Tuwunel). Teríamos de escrever esse algoritmo em Elixir ou trocar o nosso
  backend pelo de outra pessoa.
- **Os nossos recursos não se encaixam.** Cargos com bits de permissão,
  categorias de canais, um servidor como uma unidade com uma lista de
  membros só, emoji personalizados, figurinhas, o soundboard, canais de voz:
  no Matrix isso são coleções soltas de salas, níveis de poder de 0 a 100 e
  propostas que ainda não estão na especificação. A paridade visual dos apps
  com o web seria refeita sobre outro modelo de dados.
- **A criptografia que acabamos de construir iria embora.** O Matrix
  criptografa com Olm e Megolm. MLS no Matrix é experimental. Tudo o que
  está no [e2ee.md](e2ee.md) (uma única crate auditada, a sequência ordenada
  pelo servidor, o backup, a chave da conta, chamadas com chave vinda do
  grupo) seria deixado de lado ou rodaria ao lado de um segundo sistema.
- **Metadados.** Quem está em qual sala, e quando cada pessoa escreve, fica
  visível para todo servidor da sala.

O que o Matrix daria é a rede dele: pessoas em outros servidores Matrix e as
pontes dele. Se isso virasse o objetivo, o caminho honesto é uma **ponte**
(uma instância liga canais escolhidos a salas do Matrix), não uma reescrita;
seção 16.

**Aproveitado do Matrix:** a instância de origem responde pelas suas
pessoas; cada instância tem uma chave de assinatura que as outras buscam e
lembram; os pedidos entre instâncias são assinados, enfileirados e tentados
de novo; um token de identidade permite a uma pessoa provar quem é a um
terceiro; as regras têm versão; quem opera pode bloquear uma instância.

### Por que não "tudo pela instância de origem"

O outro jeito de entrar num servidor de outro lugar: o app fala só com a
instância de origem dele, que repassa para a instância do servidor e guarda
uma cópia para atender as suas pessoas.

- Todo recurso existiria duas vezes: uma na API que os apps usam, outra
  entre instâncias. Canais, cargos, tópicos, enquetes, emoji, figurinhas,
  sons, mensagens fixadas, reações, busca, moderação, tokens de voz e
  uploads, e todo recurso acrescentado dali em diante.
- O conteúdo do servidor ficaria guardado na instância de cada membro, como
  no Matrix, com as mesmas exclusões fracas.
- A voz e os arquivos ainda iriam direto para a outra instância, ou seriam
  repassados a um custo alto.

O que isso daria: uma conexão por app, a outra instância nunca vê o endereço
IP da pessoa, e as notificações num lugar só. A seção 16 deixa uma porta
aberta para o endereço IP (um modo de repasse); a seção 10 cuida das
notificações.

## 4. O modelo: uma autoridade para cada coisa

Nada jamais é mesclado entre instâncias, porque tudo tem exatamente uma
instância que decide.

| Coisa | Quem decide | Quem mais guarda |
| --- | --- | --- |
| Uma conta: nome, senha, sessões, aparelhos, chaves de criptografia | A **instância de origem** dela | Ninguém. As outras instâncias guardam um cartão pequeno: endereço, nome de exibição, foto, chave da conta |
| Um servidor: canais, cargos, membros, mensagens, arquivos, voz | A instância onde ele foi criado | Ninguém |
| Uma amizade | As duas instâncias de origem, cada uma pelo seu lado | — |
| Uma mensagem direta ou conversa em grupo | O **hub** dela: a instância de quem a criou | As instâncias dos outros membros guardam uma cópia da sequência cifrada, para atender as suas próprias pessoas |

- **Endereço.** Uma pessoa é `username@domain`, em que o domínio é o da
  instância de origem dela (`ana@dissonance.com.br`). Dentro da própria
  instância ela continua `ana`. O que a identifica para sempre é a dupla
  (domínio, id da conta): o endereço é como ela é mostrada e encontrada.
- **Domínio.** `FEDERATION_DOMAIN`, por padrão o host de `FRONTEND_URL` sem
  `www.`. Depois que uma instância federa, ele não pode mudar: todo endereço
  e toda chave lembrada apontam para ele.
- **Convidado.** Uma pessoa usando um servidor numa instância que não é a de
  origem dela.
- **Par.** Outra instância com que esta fala.

## 5. Instâncias: identidade e confiança

- **Chave.** Cada instância tem uma chave de assinatura Ed25519, criada na
  primeira vez que a federação é ligada. A parte privada fica no banco,
  cifrada com `DATA_ENCRYPTION_KEY` como os segredos de dois fatores
  ([security.md](security.md)).
- **Cartão.** `GET https://<domain>/api/federation/instance` responde, sem
  login: o domínio, as versões do protocolo, as chaves públicas (cada uma
  com um id e suas datas), o que a instância aceita (convidados, mensagens
  diretas e com qual protocolo de criptografia), o nome e a versão do
  software, e onde está o código-fonte dele. Fica sob `/api` para que todo
  proxy reverso já o encaminhe.
- **Chaves lembradas.** Na primeira vez que uma instância encontra um par,
  ela busca o cartão por HTTPS e lembra a chave. Daí em diante só aceita uma
  chave nova se a antiga a assinou. Uma chave que muda de qualquer outro
  jeito pausa aquele par e avisa a equipe: é uma reinstalação ou um ataque,
  e uma pessoa precisa dizer qual dos dois. No modo `allowlist`, quem opera
  pode colar a impressão digital da chave ao adicionar o par, de modo que
  nem o primeiro contato é aceito na confiança: aí só essa chave, e as
  chaves que ela assinou, são lembradas.
- **Modos** (`FEDERATION`), como o `REGISTRATION`:
  - `off` (padrão): sem cartão, sem pedidos de entrada ou de saída, sem
    convidados.
  - `allowlist`: só as instâncias que a equipe adicionou.
  - `open`: qualquer instância, menos as bloqueadas.
- Uma lista de bloqueadas vale em todos os modos. Bloquear, pausar ou remover
  um par encerra as sessões dos convidados dele, interrompe as entregas nos
  dois sentidos e recusa os pedidos dele. A sessão de um convidado também é
  checada a cada pedido, então nenhuma sobrevive ao bloqueio da instância
  de origem ou à federação ser desligada.
- O bloqueio vale também por uma terceira instância: o hub de um grupo não
  consegue trazer alguém de uma instância bloqueada para um grupo aqui, nem
  as linhas dela (`DirectGroups.resolve/2`). Um grupo que passa a incluí-la
  não é aceito desse hub.
- A equipe gerencia os pares no painel de administração: adicionar,
  bloquear, pausar, ver quando cada um respondeu pela última vez, e quantos
  convidados e conversas ele tem aqui.

## 6. Pedidos entre instâncias

- **Assinados.** Todo pedido leva uma assinatura de mensagem HTTP
  ([RFC 9421](https://www.rfc-editor.org/rfc/rfc9421)) feita com a chave da
  instância que envia sobre o método, o endereço completo, o hash do corpo
  ([RFC 9530](https://www.rfc-editor.org/rfc/rfc9530)), a hora e um número
  aleatório. Quem recebe recusa um pedido com mais de cinco minutos ou cujo
  número já viu (guardado no Redis por esse tempo). O TLS protege o
  transporte; a assinatura diz qual instância está falando. Certificados de
  cliente, que o MIMI usa, não servem para instâncias que ficam atrás de um
  proxy reverso.
- **Enfileirados.** O que precisa chegar (um pedido de amizade, os eventos
  de uma conversa) é gravado numa tabela de caixa de saída na mesma
  transação da mudança, e um worker entrega, em ordem para cada par, com
  esperas crescentes (até uma hora) por até sete dias. Cada item tem um id,
  então uma entrega repetida não muda nada. Depois de sete dias o par é
  marcado como inalcançável e as pessoas afetadas veem isso.
- **Não enfileirados:** digitação e status. São enviados uma vez e
  esquecidos.
- **Limitados.** Por par: pedidos por minuto, tamanho do corpo (os mesmos
  limites da API dos apps), e quanto da fila ele pode ocupar. Um par que
  passa do limite fica mais lento, não ganha mais confiança. O limite de um
  par só é contado depois que a assinatura confere, então ninguém mais pode
  gastá-lo em nome dele. Um pedido cuja chave precisa ser buscada antes (uma
  instância ainda desconhecida, ou uma chave nova) é limitado por endereço,
  e a resposta nunca diz por que a chave não foi obtida.
- **Protegidos.** Uma instância só chama o endereço que o domínio de um par
  dá, passando pelas mesmas checagens que as prévias de links usam contra
  pedidos a redes privadas ([security.md](security.md), seção 4): só
  endereços públicos, o nome resolvido uma vez, redirecionamentos não
  seguidos.
- **Com versão.** As rotas ficam sob `/api/federation/v1/`. O cartão lista
  as versões que uma instância fala; duas instâncias usam a mais alta que
  têm em comum.

## 7. Entrar num servidor de outra instância

O próprio app fala com a outra instância, como faz com a dele. O que a
federação acrescenta é o jeito de ele entrar lá.

### 7.1 Entrar como convidado

1. A pessoa abre um link de convite da instância B, ou adiciona B pelo
   domínio. O app dela lê o cartão de B: B precisa aceitar convidados, e a
   instância de origem dela, A, precisa permitir B.
2. O app pede a A um **token de identidade** para B. A responde com um
   pequeno documento assinado (um JWT assinado com a chave de instância de
   A): quem assina (o domínio de A), quem é a pessoa (id da conta, nome de
   usuário, nome de exibição, foto e o hash dela, chave da conta se tiver),
   para quem é (o domínio de B), um id, e um vencimento dali a dois minutos.
   A só dá um token a uma sessão aberta de uma conta em situação regular, e
   só para um par que ela permite.
3. O app envia o token a B. B confere que A é um par que ela aceita, a
   assinatura de A com a chave que ela lembra, que o token é para B, ainda
   vale e nunca foi usado; depois encontra ou cria a **conta de convidado**
   daquele (domínio, id da conta), atualiza o cartão dela e abre uma sessão.
4. Com essa sessão o app usa a API comum de B, o websocket, os uploads e a
   voz. No servidor, a pessoa é um membro como qualquer outro, mostrada como
   `ana@a.example`.

- Uma sessão de convidado dura **24 horas**. Para renová-la o app repete os
  passos 2 e 3, sem a pessoa perceber. Assim, uma conta que foi suspensa,
  apagada ou saiu de todos os aparelhos na instância de origem perde as
  sessões de convidado em até um dia, mesmo que nenhuma mensagem entre as
  instâncias chegue.
- A também avisa, na hora, as instâncias para as quais deu tokens quando
  encerra as sessões ou a conta de uma pessoa ("encerre as sessões desta
  pessoa"). As 24 horas são a garantia; o aviso é o caminho rápido.
- O token diz o nome de B, dura dois minutos e funciona uma vez. Uma cópia
  dele não serve para nenhuma outra instância, nem para B uma segunda vez.

### 7.2 O que uma conta de convidado é, e o que não é

É uma linha de conta comum com um domínio de origem, então tudo o que um
servidor faz com membros funciona sem mudança: cargos, permissões,
banimentos, castigos, automod, menções, marcas de leitura, denúncias, voz.

Ela **não** tem senha, e-mail, dois fatores nem papel na plataforma. E em B
um convidado não pode:

- criar servidores (quem opera pode permitir);
- ter amigos ou mensagens diretas lá: isso passa pela instância de origem da
  pessoa (seções 8 e 9), e a API de B diz isso;
- registrar um aparelho de criptografia: os aparelhos pertencem à instância
  de origem.

A foto de um convidado é copiada para B quando a sessão é criada (buscada
pelo cliente protegido da seção 6, recodificada como qualquer upload), então
as páginas de B nunca carregam uma foto de outro site. O nome de exibição
acompanha a conta de origem a cada renovação.

O dono de um servidor pode desligar "Pessoas de outras instâncias podem
entrar" no servidor dele. A entrada é por convite, como hoje.

### 7.3 O que cada lado fica sabendo

| Quem | Fica sabendo |
| --- | --- |
| Instância de origem A | Que a pessoa se conecta à instância B, e quando a sessão é renovada. Não em quais servidores ela está lá, nem o que faz |
| Instância B | O que ela fica sabendo dos seus próprios membros dentro dos seus servidores, inclusive o endereço IP da pessoa; da conta em si, só o cartão. Não o e-mail da pessoa, os amigos, as outras instâncias nem os outros servidores |
| Outras instâncias | Nada |

O fato de A conhecer "B" é a decisão 7. Um token que não dissesse para quem
é esconderia isso, mas aí A não poderia nem dizer a B para encerrar uma
sessão nem aceitar o pedido de B para notificar um celular (seção 10), e a
lista das instâncias de uma pessoa precisa ficar guardada em algum lugar de
qualquer jeito, para os outros aparelhos dela.

**O que uma instância de origem pode fazer.** Ela responde pelas suas
pessoas, então também pode se passar por uma delas em outra instância. Isso
vale para toda federação em que um servidor guarda as contas. É a mesma
confiança que a pessoa já deposita na instância que escolheu, e o motivo
para escolher bem, ou para rodar a própria.

### 7.4 Nos apps

- **A origem guarda a lista.** As instâncias a que uma pessoa se conectou, e
  os servidores remotos na lista de servidores dela (ordem e pastas,
  `/api/rail`), ficam guardados na instância de origem, então um segundo
  aparelho mostra a mesma lista de servidores.
- **App nativo.** Ele já guarda uma lista de instâncias e entra em uma por
  vez. Vai manter uma sessão de origem e uma sessão de convidado por
  instância conectada, cada uma com seu cliente de API e seu websocket, e
  mostrar todos os servidores numa lista só. Os tokens de convidado vão para
  o cofre de senhas do sistema, como o de origem.
- **App web** (decidido em 2026-11-18). Um servidor de outra instância abre
  no app web daquela instância, numa aba própria, e não dentro da página da
  origem. Cada app web continua chamando só a própria instância, como
  sempre.
  - **A partir da origem.** A lista de servidores mostra as instâncias que a
    pessoa visita; cada uma, e um link de convite de outra instância colado
    em "entrar num servidor", abre `/app/federation/go?to=<instância>` na
    origem, numa aba nova. Essa página pergunta antes quando a instância
    nunca foi visitada (ela recebe o nome, o nome de usuário e a foto da
    pessoa), depois pega um token de identidade de uso único e manda a aba
    para `<app web dela>/app/guest#token=…`, com o código do convite quando
    houver. O token vai no fragmento, que os navegadores nunca mandam a um
    servidor. A outra instância só entra no servidor na hora quando a pessoa
    pediu aquele convite em "entrar num servidor" na origem (a origem põe
    `asked=1`); um link sozinho abre a página de convite da outra instância,
    que mostra o servidor e pergunta, como `/app/invite/<código>`.
  - **Na outra instância.** `/app/guest` troca o token por uma sessão de
    convidado, apaga-o da barra de endereço e guarda o token da sessão só
    naquela aba (`sessionStorage`). Toda chamada à API daquela instância o
    leva como `Authorization: Bearer`, sem cookies, e o socket é o de
    convidado (`/socket/guest`). A aba mostra de quem é a instância e como
    voltar para a origem; DMs, amigos, o calendário e as configurações da
    conta ficam na origem.
  - **Renovar.** Na última hora da sessão, e depois que ela acaba ou é
    revogada, a aba oferece entrar de novo pela origem: vai para
    `/app/federation/go` lá (autenticada pelo cookie da origem), que a
    manda de volta com um token novo, para a página onde estava.
  - O token da sessão de origem continua sem chegar ao JavaScript. O de uma
    sessão de convidado chega, na aba dela, como os tokens do app nativo
    ficam no app: dura no máximo um dia, e a origem pode encerrá-la a
    qualquer momento.
  - Não escolhido, por ora: uma página na origem chamando todas as
    instâncias a partir do navegador. Ela mostra todos os servidores numa
    lista só, como o app nativo, mas o app web supõe uma instância em cada
    chamada, endereço de imagem e store, então seria reescrever a maior
    parte dele.
- **Do lado da outra instância**, para pedidos vindos de outro site (o que
  aquela página única precisaria; mantido, porque vale também para qualquer
  página de outro site):
  - uma sessão de convidado só é aceita pelo cabeçalho `Authorization`,
    nunca por cookie, então uma página de fora não consegue pegar carona no
    login de alguém;
  - o `OriginCheck` e o `check_origin` do websocket só aceitam uma origem de
    fora junto com um token de convidado, e só a origem que um par conhecido
    declarou no cartão dele;
  - o CORS dessas rotas permite essa origem sem credenciais.
- **Nomes.** Qualquer pessoa de outra instância é mostrada com o endereço
  (`ana@a.example`) onde quer que um nome de usuário apareça, e um servidor
  de outra instância mostra o domínio dele. Os textos vêm do catálogo, como
  sempre.

### 7.5 Voz e arquivos

- **Voz.** B emite o token do LiveKit e diz a qual endereço se conectar (a
  resposta do token já traz `url`). O app se conecta ao LiveKit de B. Nada
  entre instâncias entra nisso.
- **Arquivos.** Enviados a B e servidos por B, com os limites dela e os
  links assinados dela.

## 8. Amigos entre instâncias

Entre as duas instâncias de origem, em nome das suas pessoas.

| Mensagem | O que faz |
| --- | --- |
| Procurar | "Existe um `bruno` aqui?", só pelo nome de usuário exato. A resposta é o cartão (id da conta, nomes, foto, chave da conta) ou "não encontrado". Quem desligou os pedidos de outras instâncias também é "não encontrado" |
| Pedido de amizade | De Ana (com o cartão dela) para Bruno. A instância de Bruno aplica as próprias regras (bloqueios, limites) e mostra como qualquer pedido, com o endereço |
| Aceitar, remover | Cada instância atualiza o seu lado |

- **Recusar e bloquear não dizem nada.** Um bloqueio fica dentro da
  instância de quem bloqueou. Para o outro lado tudo parece um pedido que
  nunca foi respondido, a mesma regra de hoje (não conta que houve
  bloqueio).
- Cada instância guarda um cartão da outra pessoa: o mesmo tipo de linha de
  uma conta de convidado (seção 7.2), sem sessão.
- Uma pessoa pode desligar "Pedidos de amizade de outras instâncias" nas
  configurações. Os pedidos de amizade vindos de outra instância contam num
  limite por pessoa e num por par.
- Duas pessoas que se conheceram num servidor de uma terceira instância
  viram amigas pelas suas duas instâncias de origem. A terceira não
  participa.

## 9. Mensagens diretas entre instâncias

O desenho é o do [e2ee.md](e2ee.md) com o papel do servidor dividido em
dois, no modelo do IETF MIMI.

### 9.1 Sempre criptografadas

Uma conversa com alguém de outra instância tem criptografia de ponta a ponta
desde a primeira mensagem. Não existe período em texto aberto nem opção de
ligar.

- Nenhuma das duas instâncias consegue ler. Cada uma ainda vê o que a seção
  3 do e2ee.md lista: quem, quando, tamanhos.
- O que cruza instâncias são bytes opacos, então a parte do protocolo que
  carrega conteúdo é pequena, e um erro nela vaza texto cifrado.
- Se um membro não tem aparelho que consiga criptografar, o app diz quem é e
  para, como hoje. Um grupo que não é criptografado precisa ligar a
  criptografia antes que alguém de outra instância seja adicionado.

### 9.2 Hub e seguidoras

- O **hub** é a instância da pessoa que criou a conversa. Ele faz o que o
  servidor faz hoje: numera toda mensagem e todo commit numa sequência só,
  aceita um commit por época, guarda a informação do grupo e as mensagens de
  boas-vindas, e registra os fatos que ficam fora do texto cifrado (quem
  enviou, respostas, mensagens fixadas, exclusões).
- Uma **seguidora** é a instância de qualquer outro membro. Os apps das
  pessoas dela falam só com ela, com a API que usam hoje:
  - o que um app envia, a seguidora passa ao hub e devolve a resposta do hub
    (o número que recebeu, ou "época errada");
  - o que o hub aceita, ele entrega a toda seguidora, em ordem (seção 6).
    Uma seguidora só aplica o item *n* depois do *n − 1*, e pede ao hub o
    que estiver faltando;
  - a seguidora guarda uma cópia da sequência cifrada, então as pessoas dela
    leem o histórico, e os aparelhos delas se atualizam, mesmo com o hub
    fora do ar.
- Uma seguidora fala só com o hub. Duas seguidoras nunca precisam ser pares
  uma da outra; o hub precisa ser par da instância de cada membro.
- **O que um hub diz é conferido com a conversa.** As pessoas que um item,
  uma chamada ou uma linha do grupo citam precisam estar naquela conversa;
  um item nunca mexe numa mensagem de outra; uma chamada só toca para os
  membros, dentro de limites. Pessoas só entram como amigas de quem as
  adiciona, e quem confere é a instância delas. Quem as adicionou é a
  palavra do hub só para as pessoas do próprio hub: para alguém de uma
  terceira instância, a origem dessa pessoa assina quem ela adicionou a qual
  grupo, o hub repassa, e a instância de quem foi adicionado confere
  (`Dissonance.Federation.GroupAdds`). Depois que alguém saiu, o que foi
  assinado antes não traz a pessoa de volta, e quando uma cópia é
  descartada nenhuma outra instância consegue hospedar ali um grupo com
  aquele id no lugar do hub, enquanto uma declaração vale. Um cartão só é renomeado
  pela instância da própria pessoa: um hub que cita alguém de uma terceira
  instância pode criar o cartão, nunca mudá-lo.

### 9.3 Aparelhos e chaves

- **As listas de aparelhos e os pacotes de chave** vêm da instância de
  origem de cada pessoa, pelo hub, e só para pessoas que estão na conversa
  ou que estão sendo adicionadas a ela por um amigo. Pegar pacotes de chave
  tem limite por par e por pessoa.
- **Uma lista de aparelhos é assinada pela instância de origem** que a fez.
  A instância de cada pessoa confere essa assinatura antes de dar a lista ao
  app dela, então um hub não consegue inventar um aparelho para alguém de
  outra instância. A lista diz quem é a pessoa, a chave da conta dela, os
  aparelhos e quando foi assinada; um hub a repassa sem mudar nada, e uma
  com mais de um dia é recusada, então um hub não consegue continuar
  repassando uma lista que a origem já trocou
  (`Dissonance.Federation.DeviceLists`). A chave da origem é a lembrada
  para ela, com as mesmas regras dos pedidos dela (seção 5): uma chave que o
  cartão mostra depois só vale se uma lembrada a assinou. Uma instância ainda pode mentir sobre os aparelhos das
  suas próprias pessoas: é para isso que servem a chave da conta e os
  números de segurança (seção 6 do e2ee.md), e eles funcionam sem mudança,
  já que comparam chaves tiradas do grupo, não de um servidor.
- **Identidades no grupo.** Um aparelho diz quem é como `user/device`. Para
  alguém cuja origem não é o hub isso vira `user@domain/device`; a forma
  curta continua querendo dizer "da instância do hub", então as conversas de
  hoje não precisam mudar. Os apps conferem cada membro com a lista de
  aparelhos do domínio certo. Isso é uma mudança na crate compartilhada, com
  casos em `design/e2ee/`.

### 9.4 Arquivos, chamadas e o fim de um hub

- **Arquivos.** Um arquivo cifrado é enviado para a instância de origem de
  quem envia. As outras instâncias o buscam uma vez, pelo registro do hub de
  quais arquivos uma mensagem carrega, e o servem às suas próprias pessoas
  com os seus próprios links assinados, então um app nunca busca numa
  instância que não é a dele e a regra "o endereço de um arquivo precisa ser
  um upload do próprio servidor" continua valendo. Uma cópia é texto
  cifrado, tem tamanho limitado e é descartada quando a mensagem é apagada.
- **Apagar** é decidido pelo hub e repassado. Uma seguidora que ignore isso
  fica com texto cifrado que não consegue ler.
- **As chamadas** usam o LiveKit do hub. Uma seguidora pede ao hub um token
  para a pessoa dela; o app se conecta ao LiveKit do hub, com a chave da
  chamada vinda do grupo, como hoje (seção 16 do e2ee.md). O LiveKit do hub
  vê o endereço IP da pessoa, e nenhum áudio ou vídeo.
- **Um hub que sumiu.** A conversa para de aceitar mensagens. O que cada
  aparelho já tem fica (o armazenamento local, o backup). As pessoas começam
  uma conversa nova, em outro hub. Mudar uma conversa viva para outro hub
  fica para depois.
- **Denúncias.** Como no e2ee.md: o app de quem denuncia envia o texto
  decifrado à equipe da própria instância.

## 10. Status, digitação e notificações

- **O status** só cruza instâncias entre amigos, a regra que o
  `PresenceVisibility` já aplica, e só o status em si (disponível, ausente,
  não perturbe, offline). A atividade de jogo só cruza para quem a mostra.
  Uma pessoa pode desligar "Mostrar meu status a amigos de outras
  instâncias".
- Dentro de um servidor em outra instância, o status funciona como hoje,
  porque o app está conectado lá.
- **A digitação** numa conversa é repassada pelo hub, enviada uma vez.
- **Notificações com o app fechado** (o push do celular). O token de push
  pertence à instância de origem. Para uma menção ou uma chamada num
  servidor de outro lugar, aquela instância pede à instância de origem da
  pessoa que notifique: o nome do servidor e o tipo de evento, nunca o
  texto. Só para quem ligou isso para aquela instância, e com limite por
  par.

## 11. Moderação e abuso

- **A equipe da instância:** os pares (seção 5); os convidados de cada par;
  bloquear um convidado pelo endereço; limites por par; e `FEDERATION=off`,
  que corta tudo de uma vez.
- **Os moderadores de um servidor:** nada de novo para aprender. Expulsão,
  banimento, castigo e automod agem sobre convidados porque convidados são
  contas. Um banimento se mantém: a instância da pessoa banida não tem voz
  nisso nem cópia do servidor.
- **As denúncias** sobre um convidado vão para a equipe da instância onde
  aconteceu, como hoje. Essa equipe pode repassar uma denúncia à instância
  de origem do convidado (passo 9, `Dissonance.Federation.Reports`); o que
  a origem faz com ela é
  decisão dela.
- **Spam.** Os limites por pessoa continuam, e cada par tem limites próprios
  por cima. No modo `open`, um par novo começa com limites mais baixos.
- **Uma instância hostil** pode criar quantas contas quiser. É por isso que
  os convites continuam sendo a entrada de um servidor, que os pedidos de
  amizade de outras instâncias podem ser desligados, e que o `allowlist`
  existe.

## 12. O que é protegido, e o que não é

**Protegido:**

- O conteúdo de um servidor nunca sai da instância dele. Ninguém mais tem
  uma cópia para vazar, guardar depois de uma exclusão ou entregar.
- Uma mensagem direta que cruza instâncias não pode ser lida por nenhuma
  delas.
- Uma instância não consegue falar por uma pessoa de outra instância: não
  tem a chave daquela instância nem um token feito para ela.
- Um pedido entre instâncias não pode ser forjado, alterado nem repetido por
  alguém no meio do caminho.
- Uma instância que nunca liga a federação é exatamente o que é hoje.

**Não protegido:**

- **Uma pessoa, diante da própria instância de origem.** Ela guarda a conta
  e pode agir como a pessoa em qualquer lugar (seção 7.3). As conversas
  criptografadas são a exceção: ela não consegue lê-las, e um aparelho que
  ela invente é pego pela chave da conta.
- **Metadados entre instâncias.** O hub e as seguidoras de uma conversa
  sabem quem fala com quem, quando e quanto. A instância de origem de uma
  pessoa sabe a quais instâncias ela se conecta.
- **O endereço IP** de um convidado, diante da instância em que ele é
  convidado e do LiveKit do hub durante uma chamada.
- **Disponibilidade.** Um servidor fica fora do ar enquanto a instância dele
  estiver; uma conversa para enquanto o hub dela estiver. Nada é replicado
  para sobreviver a isso.
- **O que já foi entregue.** O cartão de uma pessoa em outras instâncias, e
  o texto cifrado nas seguidoras, são apagados a pedido (uma conta apagada
  na origem avisa os pares), mas não dá para obrigar o banco de quem opera
  outra instância.

O [security.md](security.md) ganha uma seção com esta lista quando o
primeiro passo for lançado, e os apps dizem isso com palavras simples no
lugar onde a pessoa se conecta a outra instância.

**A licença.** A federação não muda nada nos termos da AGPL: quem roda uma
instância modificada oferece o código-fonte dela às pessoas que a usam, e os
convidados estão entre elas. O campo de código-fonte do cartão é onde uma
instância diz onde está o código dela.

## 13. Onde entra no código

| Área | Onde | O quê |
| --- | --- | --- |
| Identidade da instância, pares, modos | contexto novo `Dissonance.Federation` (`Keys`, `Peers`, `Card`), rotas e tela de admin | A chave, o cartão, as chaves lembradas, as listas de permitidas e de bloqueadas |
| Pedidos entre instâncias | `Dissonance.Federation.Signature` (um plug e um cliente), `Outbox` (uma tabela e um worker, como o `Reminders.Worker`), o cliente HTTP protegido compartilhado com `Dissonance.LinkPreviews` | Assinar, conferir, enfileirar, limites |
| Convidados | `Dissonance.Accounts` (`User` ganha um domínio de origem e um id da conta de origem; `Session` ganha um tipo), `Dissonance.Federation.Guests`, `OriginCheck`, `UserSocket`, CORS | Tokens de identidade, sessões de convidado, o que um convidado não pode fazer |
| Amigos | `Dissonance.Friendships`, `Dissonance.Blocks` | Pedidos para outra instância e vindos de outra, os cartões |
| Mensagens diretas | `Dissonance.DirectMessaging`, `Dissonance.E2ee.Conversations` (hub e seguidora), `Dissonance.E2ee` (listas de aparelhos e pacotes de chave para outras instâncias) | Seção 9 |
| Crate compartilhada | `desktop-native/crates/dissonance-e2ee` (`identity`), depois o pacote do web | O domínio na identidade de um aparelho |
| App nativo | `dissonance-core` (`config.rs`, `session.rs`, `api.rs`, `rail.rs`), a lista de servidores e as telas de membros | Várias sessões ao mesmo tempo, endereços |
| App web | o cliente de API e os sockets por instância, as stores, a lista de servidores | O mesmo |
| Ambiente de testes | um segundo backend no `compose.e2e.yaml` | Duas instâncias que conversam entre si |

## 14. Regras para a implementação

- **Nenhuma criptografia própria.** Ed25519, HTTP Message Signatures, JWT e
  MLS, de bibliotecas mantidas.
- **Uma autoridade.** Nenhum código jamais mescla as versões que duas
  instâncias têm de alguma coisa. Se um desenho precisa disso, o desenho
  está errado.
- **Os dados de outra instância são entrada.** Tudo o que um par envia é
  conferido como algo que um desconhecido digitou: tamanhos, tipos, nomes
  (`Dissonance.Names`), endereços.
- **O texto aberto de uma mensagem direta nunca cruza.** A rota que aceita
  eventos de outra instância não tem campo para ele.
- **Nada privado nos logs:** nem tokens, nem as entradas das assinaturas,
  nem corpos.
- **Desligado é desligado.** Com `FEDERATION=off` nenhuma rota de federação
  responde e nenhum pedido sai.
- **As falhas aparecem.** Um par que não pode ser alcançado, uma chave que
  mudou, uma mensagem que não pôde ser entregue: a pessoa ou a equipe vê.
- **Tudo tem versão:** as rotas, o cartão, o token.
- **Testes:** dois backends de verdade conversando (entrar como convidado,
  um pedido de amizade, uma conversa com conflito de commit, um par que cai
  e volta, uma chave que mudou); casos compartilhados em
  `design/federation/` (um pedido assinado, um token) contra os quais uma
  segunda implementação pode se conferir.
- O recurso é chamado de **experimental** até alguém independente revisar,
  como a criptografia.

## 15. Ordem do trabalho

Um pull request (ou alguns) por passo: backend primeiro, depois o nativo,
depois o web.

1. Este documento, e as decisões da seção 2.
2. **A base:** a chave e o cartão da instância, os modos, os pares e a tela
   deles no painel de administração, pedidos assinados nos dois sentidos, a
   caixa de saída, os limites, o ambiente de testes com duas instâncias.
   Nada que uma pessoa possa usar ainda.
   **Começado:** o backend (`Dissonance.Federation`). O cartão é
   `GET /api/federation/instance`; as outras instâncias entregam em
   `POST /api/federation/v1/inbox` (assinado); as rotas da equipe ficam em
   `/api/admin/federation` (a chave, os pares, um ping que testa a conexão
   nos dois sentidos, uma chave nova). Testado entre duas instâncias
   locais: uma instância não adicionada é recusada, uma troca de chave
   assinada é seguida na hora, uma sem assinatura pausa o par até a equipe
   dele confiar nela. Próximo: as telas no painel de administração e o
   ambiente de testes.
3. **Convidados, no backend:** tokens de identidade, contas e sessões de
   convidado, o que eles não podem fazer, as regras para pedidos de outra
   origem, encerrar sessões, a opção "pessoas de outras instâncias" do
   servidor.
   **Construído** (`Dissonance.Federation.Guests`), menos as regras para
   pedidos de outra origem, que vêm com o app web (passo 5), o primeiro
   cliente que os faz. Lado da origem: `POST /api/federation/identity-token
   {audience}` (um JWT assinado com a chave da instância, dois minutos, uma
   vez) e `GET /api/federation/connections`. Lado visitado:
   `POST /api/federation/guest-session {token}` responde uma sessão de 24
   horas, só no corpo. O nome de usuário de um convidado é `nome@domínio`; a
   foto dele é copiada quando muda. O `DissonanceWeb.GuestGuard` responde
   `403 guest` para amigos, mensagens diretas, criptografia, dois fatores,
   sessões, criar servidores e editar o perfil (só `status`). O
   `allow_guests` de um servidor (ligado por padrão) impede convidados de
   entrar; os dois apps o mostram no topo dos Convites do servidor para
   quem pode mudar o servidor, enquanto a federação está ligada (`/api/me`
   diz `federation`). Encerrar as sessões de uma pessoa na origem põe `guest.revoke` na
   fila para cada instância a que ela se conectou. Testado entre duas
   instâncias locais: entrar por convite, uma mensagem, um token de voz, e a
   sessão de convidado acabando dois segundos depois de "sair das outras
   sessões" na origem.
4. **Convidados, no app nativo:** várias sessões ao mesmo tempo, entrar por
   um convite de outra instância, endereços nos nomes, a lista de servidores
   guardada pela origem.
   **Construído** (`desktop-native/crates/dissonance/src/federation.rs`): um
   núcleo (store, socket, voz) por instância, e o da instância em que a
   pessoa está é o ativo, o que as telas leem. Uma sessão de convidado não
   roda criptografia, atividade de jogo nem chaveiro. A sessão da origem
   pede cada sessão de convidado; o app a renova uma hora antes de acabar e,
   ao entrar, reabre as instâncias que a origem lembra. A lista de
   servidores mostra a parte da origem e depois os servidores de cada
   instância sob o nome dela; configurações, painel de administração e a
   página inicial são sempre da origem; uma chamada por vez. Um link de
   outra instância em "Entrar num servidor" conecta lá primeiro. Pessoas de
   outra instância mostram `@domínio` sob o nome na lista de membros. Ainda
   não: o endereço no cabeçalho das mensagens (o servidor manda só o nome do
   autor), notificações das instâncias em que a pessoa não está, apertar
   para falar numa chamada de outra instância.
5. **Convidados, no app web:** o mesmo. **Primeiro lançamento:** entrar num
   servidor de outra instância com a conta que você tem.
   **Começado:** a parte do servidor. Cada cartão diz a origem do app web
   dela (`web`); os apps web das instâncias com que esta conversa passam no
   CORS, escrevem só com o cabeçalho `Authorization` e abrem o socket de
   convidado (`/socket/guest`), que aceita o token de um convidado e nunca um
   cookie. Um pedido de outro site nunca é autenticado pelo cookie
   ([security.md](security.md), seção 4). As mensagens trazem `authorHome`,
   a instância de onde vem um autor convidado. Os cartões dos pares são
   lidos de novo a cada hora. **Depois, o app web**, como decidido em
   2026-11-18 (seção 7.4): um servidor de outra instância abre no app web
   daquela instância, como convidado, por `/app/federation/go` na origem e
   `/app/guest` lá. A lista de servidores mostra as instâncias visitadas; um
   convite de outra instância segue o mesmo caminho.
6. **Amigos entre instâncias:** procurar, pedir, aceitar, remover, a opção;
   backend, depois os dois apps.
   **Construído no backend** (`Dissonance.Federation.Friends`, com
   `Dissonance.Federation.Cards`, a linha de conta de uma pessoa de outra
   instância, a mesma dos convidados): o "adicionar amigo" dos apps aceita
   `nome@domínio` de uma instância com que esta conversa (qualquer outro
   endereço é um e-mail, como antes); `GET /api/federation/v1/users/:username`
   (assinado) responde a procura; `friend.request`, `friend.accept` e
   `friend.remove` cruzam pelas caixas de saída; recusar e bloquear não dizem
   nada. `PATCH /api/me {"federatedRequests": false}` desliga os pedidos de
   outras instâncias. Uma mensagem direta com esse amigo responde `422
   remote` até o passo 7. Testado entre duas instâncias locais: pedido,
   aceite, a mensagem direta recusada, a remoção. A opção está na tela dos
   dois apps (configurações da conta, abaixo de "Chamados de atenção"), enquanto a
   federação está ligada.

7. **Mensagens diretas entre instâncias:** a crate compartilhada
   (identidades com domínio), hub e seguidora no backend, arquivos, depois
   os dois apps (que mudam pouco: continuam falando com a origem).
   **Começado:** as identidades da crate. Uma credencial é `user/device` ou
   `user@domain/device` (casos em `design/e2ee/identity.json`), e dentro de
   uma conversa a crate nomeia as pessoas como `Identity::person` faz
   (`user`, ou `user@domain`): os membros que o servidor lista, o remetente
   que ele informa, as chaves de conta, os números de segurança (um caso em
   `design/e2ee/safety.json`), os avisos. Uma conversa dentro de uma
   instância fica exatamente como antes.
   **Depois, o backend** (`Dissonance.Federation.Direct`), para conversas a
   dois com texto e edições:
   - Abrir uma com um amigo de outra instância a cria aqui (o hub) e, no
     mesmo pedido, o espelho dela lá (a seguidora), com o mesmo id; se
     aquela instância não responde, nada é criado. Ela é criptografada desde
     a primeira mensagem: texto puro é recusado, e a conversa diz
     `e2eeRequired`.
   - No hub o amigo é o cartão dele, e os aparelhos dele são linhas
     espelhadas desse cartão, lidas da origem dele
     (`GET /api/federation/v1/e2ee/devices`, no máximo a cada 30 segundos)
     com a chave de conta. Os key packages de um aparelho espelhado são
     pedidos à origem dele (`POST /api/federation/v1/e2ee/key-packages`),
     que os dá do segundo conjunto de key packages que um aparelho publica
     (`"federated": true`, credencial `user@domain/device`) sempre que a
     conversa é hospedada em outra instância.
   - Só as pessoas do hub começam ou reiniciam o grupo (`403 hub_only` na
     seguidora). O que o hub aceita (um item, um estado novo, um welcome
     para um aparelho espelhado) chega à seguidora pela caixa de saída, em
     ordem (`dm.event`, `dm.state`, `dm.welcome`); a seguidora guarda os
     mesmos números e ids de mensagem, e pede ao hub o que falta
     (`GET /api/federation/v1/dm/:id/events`).
   - O que o app de uma seguidora envia vai para o hub
     (`POST /api/federation/v1/dm/:id/events`, como aquela pessoa e
     aparelho), e a resposta do hub, ou `wrong_epoch`, volta ao app.
   - Tudo que um app lê também nomeia as pessoas como a conversa nomeia:
     `person` nos membros e aparelhos, `senderPerson` nos itens, `you` na
     criptografia da conversa.
   - Ainda não: arquivos, apagar e fixar entre instâncias, chamadas, grupos
     com alguém de outra instância (continuam recusados).
   Testado entre duas instâncias locais com bytes de mentira (os servidores
   não leem nenhum): pedido e aceite, abrir, aparelhos, key packages do
   segundo conjunto, ligar a criptografia, o welcome chegando à seguidora,
   uma mensagem em cada sentido, um commit da seguidora, e a época antiga
   recusada dos dois lados. **Depois, a crate**: num grupo, um aparelho é
   quem a própria folha diz (`user@domain/device` numa conversa hospedada
   em outra instância), e antes de entrar, quem o `you` do servidor diz;
   ela mantém o segundo conjunto de key packages abastecido enquanto a
   instância conversa com outras, entra de fora com o nome da instância, e
   lê `person`, `domain`, `senderPerson` e `you` onde o servidor os dá. O
   servidor em memória da crate segue as regras das duas instâncias:
   alguém de outra instância conversa nos dois sentidos, os dois leem o
   mesmo número de segurança, e um aparelho novo dele entra de fora com o
   nome da instância dele. **Depois, o app nativo**: numa conversa entre
   instâncias ele liga a criptografia sozinho quando a pessoa é do hub (e
   uma mensagem espera, com um aviso, até ela estar ligada), e mostra as
   pessoas pela conta daqui enquanto a engine as conhece pelos nomes da
   conversa (linhas de aparelho, números de segurança, verificação).
   Testado em duas instâncias locais com MLS de verdade: a engine do app
   nativo dos dois lados (uma mensagem em cada sentido, o mesmo número de
   segurança, nenhum aviso), depois o app nativo de cada lado como aparelho
   novo entrando de fora e lendo, ao vivo, o que o outro lado escreveu.
   **Depois, o app web**, do mesmo jeito (a engine dele é a da crate, pelo
   WebAssembly): ligada sozinha do lado do hub, nada para apertar do outro,
   uma mensagem espera até ela estar ligada, e as linhas de aparelho e os
   números de segurança mostram as contas deste app. Testado nas duas
   instâncias: o app web da seguidora, como aparelho novo, entra de fora
   com o nome da instância e lê, ao vivo, o que o lado do hub escreveu.
   **Depois apagar e fixar**: o hub decide. O app de uma seguidora pede à
   própria instância como antes; a seguidora pede ao hub
   (`POST /api/federation/v1/dm/:id/messages/:message_id`, como aquela
   pessoa: só o autor apaga uma mensagem) e guarda a mudança quando o hub
   concorda. O hub passa o que fez às outras seguidoras (`dm.message`), e
   todo item que ele entrega diz se a mensagem está apagada ou fixada agora,
   então uma seguidora que lê a sequência depois também fica sabendo. Apagar
   tira o texto cifrado da mensagem de toda instância que guarda uma cópia.
   Os apps não mudam nada. **Depois arquivos**
   (`Dissonance.Federation.DirectFiles`): um app envia o arquivo selado à
   própria instância e o cita na mensagem, como antes. Uma seguidora que
   repassa uma mensagem assim primeiro oferece os arquivos ao hub
   (`POST /api/federation/v1/dm/:id/files`); o hub busca cada um nela
   (`GET /api/federation/v1/dm/:id/uploads/:upload_id`, servido só para
   aquele hub, por dez minutos, e do tamanho exato oferecido) e responde com
   os caminhos dele, que a mensagem passa a citar. Todo item que o hub
   entrega lista os arquivos da mensagem pelo tamanho; uma seguidora os
   busca (`GET /api/federation/v1/dm/:id/messages/:message_id/files/:index`)
   antes de guardar o item, fora da requisição que o entregou e uma vez por
   conversa de cada vez, então os itens seguintes esperam e a ordem se
   mantém. Um arquivo que ela ainda não consegue buscar é tentado de novo.
   Cada instância serve a sua cópia com os próprios links, uma cópia vai
   embora junto com a mensagem, e a instância de quem enviou fica com o
   upload dela em vez de buscá-lo de volta. Os apps não mudam nada.
   **Depois grupos** (`Dissonance.Federation.DirectGroups`): um grupo com
   amigos de outras instâncias fica na instância de quem o criou, e cada
   instância deles fica com a sua cópia antes de o grupo existir
   (`POST /api/federation/v1/dm` com `kind: "group"`; todas, ou nada é
   criado). O mesmo quando a primeira pessoa de outra instância é
   adicionada depois, o que só um grupo criptografado permite
   (`group_not_encrypted`). Depois de qualquer mudança o hub manda a cada
   seguidora o grupo inteiro, com a linha que ficou (`dm.group`), e também
   à instância de quem saiu, que apaga a cópia quando era a última pessoa
   dela. Uma seguidora só mantém as próprias pessoas quando são amigas de
   quem as adicionou (e, quando esse alguém é de uma terceira instância, só
   com o que a origem dele assinou). As pessoas dela mudam o grupo por ela:
   ela pede ao hub como elas (`POST /api/federation/v1/dm/:id/group`; ao
   adicionar, ela confere a amizade, que o hub não consegue, e assina quem
   adiciona quem), o hub aplica as regras de
   sempre, e a seguidora guarda a resposta. Entre instâncias as pessoas
   são nomeadas pela instância de origem e pelo id lá, então alguém de uma
   terceira instância também é um cartão na seguidora, e a seguidora lê os
   aparelhos e key packages dessa pessoa pelo hub
   (`GET /api/federation/v1/e2ee/devices` aceita `domain`). Abrir,
   adicionar e o hub sem responder agora têm mensagens próprias nos dois
   apps (`remote`, `unreachable`, `dm_conflict`, `group_not_encrypted`); os
   apps não mudam mais nada. A imagem de um grupo fica no hub dele: trocá-la
   de outra instância é recusado. Chamadas são o passo 8.
8. **Status e digitação** entre amigos; **chamadas** nessas conversas.
   **Começou: digitação** (`Dissonance.Federation.Typing`). Quando alguém
   digita numa conversa entre instâncias, as outras ficam sabendo uma vez,
   sem fila: a seguidora avisa o hub, e o hub as seguidoras dele
   (`POST /api/federation/v1/dm/:id/typing`, com a pessoa nomeada pela
   instância de origem e pelo id lá). Os apps avisam "digitando" a cada
   tecla, então outra instância fica sabendo no máximo a cada 3 segundos por
   pessoa, e quando a pessoa para. Um aviso de parada perdido, ou que chega
   antes do de início, deixaria o aviso na tela, então a instância que recebe
   o encerra sozinha 8 segundos depois do último início que ouviu. Os apps
   não mudam nada. **Depois o status** (`Dissonance.Federation.Presence`).
   O status de uma pessoa (online, ausente, não perturbe; offline nos outros
   casos, invisível incluído) vai só para as instâncias onde ela tem amigos,
   e só enquanto "Mostrar meu status para amigos de outras instâncias" está
   ligado (`users.federated_presence`, um cartão nas configurações da conta
   dos dois apps). O jogo que ela joga vai junto, pelo nome, quando ela
   mostra a atividade de jogo. Sem fila: uma mudança sai em até dois
   segundos, e a cada minuto cada uma dessas instâncias recebe a lista
   inteira (`POST /api/federation/v1/presence {people, full}`), o que
   compensa o que se perder. A instância que recebe mostra o status como
   mais uma conexão do cartão da pessoa em `presence:global`, marcada
   `remote`, então os apps e o `PresenceVisibility` funcionam sem mudar; só
   para cartões que são amigos de alguém de lá. Uma lista inteira tira quem
   não está mais nela, e uma instância calada por três minutos deixa as
   pessoas dela offline. **Depois as chamadas**
   (`Dissonance.Federation.DirectCalls`), numa conversa direta com alguém de
   outra instância. O hub hospeda a chamada no LiveKit dele, com as regras
   de sempre (`Dissonance.DmCalls`); os apps de uma seguidora ligam,
   atendem, voltam, recusam e saem pela própria instância como antes, e ela
   pede ao hub como aquela pessoa (`POST /api/federation/v1/dm/:id/call`). A
   resposta do hub traz um token para a sala dele em que a pessoa aparece
   com o id de origem, para o próprio app dela se reconhecer, e os webhooks
   do LiveKit voltam para o cartão dela. O endereço da sala para outras
   instâncias é `LIVEKIT_PUBLIC_URL`, senão `LIVEKIT_URL`, senão, quando
   esse está numa rede privada, o próprio endereço da instância (onde o app
   web também encontra o LiveKit). Toda mudança da chamada vai à seguidora
   na hora, sem fila (um toque não pode esperar cinco segundos pelo
   outbox), com a hora em que saiu, para uma atrasada nunca desfazer uma
   mais nova (`POST …/dm/:id/call-state`); a seguidora avisa os apps das
   pessoas dela nos ids delas, faz o celular tocar e guarda a linha da
   chamada quando ela acaba. Enquanto guarda uma chamada, a seguidora
   pergunta ao hub a cada 20 segundos como ela está (`GET …/dm/:id/call`);
   uma que o hub não tem mais acabou. A chamada continua criptografada com
   a chave do grupo da conversa (e2ee.md, seção 16): o LiveKit do hub vê
   quem está nela, e nenhum áudio ou vídeo. Os apps não mudam; na chamada,
   a pessoa da outra instância aparece com o nome que vem no token e uma
   letra no lugar da foto.
9. **Notificações** pela instância de origem; repassar denúncias.
   As notificações das conversas entre instâncias não precisaram de nada
   novo: a seguidora guarda cada mensagem que o hub aceitou como qualquer
   mensagem, o que avisa as pessoas dela e os celulares delas. **Menções num
   servidor de outra instância** (`Dissonance.Federation.Notify`): quando
   uma mensagem avisaria um convidado, o menciona (pelo nome, ou
   @everyone/@here) e ele não está usando o app lá, aquela instância pede à
   instância de origem dele que o avise
   (`POST /api/federation/v1/notify {person, kind, server, serverId,
   channelId}`): o nome do servidor e onde, nunca o texto. A instância de
   origem só avisa quando a pessoa ligou isso para aquela instância (uma
   lista das instâncias que ela visita, nas configurações da conta dos dois
   apps; `federation_guest_grants.notify`, desligado por padrão), no máximo
   120 por minuto vindos de uma instância e 10 por minuto para uma pessoa.
   Tocar no aviso abre aquele canal por `/app/federation/go`. **Denúncias de
   mensagens criptografadas**, como são todas as conversas entre instâncias,
   agora levam o texto: o app de quem denuncia envia o que leu da cópia
   (docs/e2ee.md, seção 9), marcado como dele na tela de administração dos
   dois apps. **Repassar uma denúncia** (`Dissonance.Federation.Reports`):
   uma denúncia contra alguém de outra instância pode ser repassada pela
   equipe desta à equipe da instância de origem da pessoa
   (`POST /api/admin/reports/:id/pass-on`, registrado no log, uma vez só),
   pela tela de administração dos dois apps. Vão o motivo e a cópia (a
   pessoa denunciada e as mensagens dela pelo id de lá), nunca quem
   denunciou nem os arquivos (`POST /api/federation/v1/reports`). Lá ela é
   uma denúncia como qualquer outra, marcada com a instância de onde veio e
   sem quem denunciou; a mesma denúncia repassada duas vezes é uma só, e uma
   instância repassa no máximo 20 por hora.
10. **Reforço:** o protocolo escrito como especificação com os seus casos,
    a seção nova no security.md, o guia de quem opera no deployment.md, uma
    revisão independente. Até lá o padrão continua `off` e o recurso é
    experimental. **Feito, menos a revisão:** duas revisões internas (o
    transporte, e as conversas entre instâncias) e as correções delas;
    listas de aparelhos assinadas pela origem (seção 9.3); o
    [federation-protocol.md](federation-protocol.md) com casos em
    `design/federation/` que o backend e uma implementação separada em Node
    conferem; o [security.md](security.md), seção 8; e o
    [deployment.md](deployment.md), seção 5. A revisão independente precisa
    vir de fora do projeto.

Tamanho: os passos 2 a 5 são comparáveis aos passos 4 a 6 da criptografia;
os passos 6 a 8, ao resto dela.

**Ao lado deles, o assistente de instalação** (seção 17.3). Ele é útil sem
federação e não depende dela, então pode ser construído a qualquer momento;
deve existir antes da primeira versão do passo 5, que é quando as pessoas
começam a rodar instâncias para se encontrar.

## 16. Fora disto (e o que pode vir depois)

- **Mudar uma conta** para outra instância. A chave da conta da seção 15 do
  e2ee.md é uma chave que a pessoa guarda e que nenhuma instância consegue
  criar. Uma mudança seria uma declaração assinada com ela ("agora sou
  `ana@new.example`") que as instâncias dos amigos e as instâncias dos
  servidores aceitam. Isso precisa que toda pessoa tenha essa chave, que
  hoje só vem com o backup.
- **Um modo de repasse** para convidados: a instância de origem carrega os
  pedidos da sessão de convidado, então a outra instância não vê o endereço
  IP da pessoa, ao preço de a instância de origem ver o que passa. Para quem
  prefere essa troca.
- **Uma ponte para o Matrix** (ou outra rede): uma instância liga canais
  escolhidos a salas de outro lugar, como um programa separado que usa a API
  comum. Dá alcance sem mudar como as instâncias funcionam.
- **O próprio MIMI.** A seção 9 segue o modelo dele para que falar o padrão
  com outros serviços de mensagens continue possível quando ele for
  publicado.
- **Um diretório** de instâncias e servidores públicos.
- **Criptografia dos canais de servidor**: um desenho separado, como diz o
  e2ee.md.

## 17. Instâncias em casa ou numa VPS

O projeto quer que qualquer pessoa rode a própria instância: num PC ou numa
placa pequena em casa, ou numa VPS alugada. Foi diante disso que a decisão
2 foi pesada.

### 17.1 Por que a conexão direta serve a instâncias pequenas

| | Conexão direta (decidida) | Tudo pela instância de origem |
| --- | --- | --- |
| O que uma instância em casa carrega | Só os próprios servidores e as entradas das suas pessoas | Tudo o que as suas pessoas fazem em todas as outras instâncias: mensagens, histórico, arquivos |
| Disco | O próprio conteúdo | Cópias de cada servidor remoto em que as suas pessoas estão |
| Um upload doméstico de 10 a 20 Mbit/s | Suficiente para uma família ou um grupo de amigos | O gargalo de todas as suas pessoas, em todo lugar |
| Instância de origem desligada (falta de luz, PC desligado, internet caída) | As suas pessoas continuam usando servidores em outros lugares até as sessões de convidado vencerem (24 horas) | As suas pessoas perdem todos os servidores, em todo lugar, de uma vez |
| Código | Cada recurso existe uma vez | Cada recurso existe duas vezes (seção 3) |

O que o outro modelo daria, esconder o endereço IP de uma pessoa das
instâncias que ela visita, pesa menos aqui: numa instância em casa as
pessoas costumam ser da mesma casa, e a seção 16 guarda um modo de
retransmissão para quem quiser isso depois.

Uma instância em casa que fica desligada por mais de um dia: as sessões de
convidado das suas pessoas vencem, e elas as recuperam quando ela volta.
Nada se perde: as outras instâncias guardam as entregas por sete dias
(seção 6).

### 17.2 O que toda instância que federa precisa

Em qualquer modelo, as outras instâncias precisam alcançar esta (para
conferir os tokens dela, entregar pedidos de amizade, seguir as conversas
dela). Então:

- **Um domínio que nunca muda** (seção 4). Um domínio próprio, ou um nome de
  DNS dinâmico para uma conexão de casa cujo endereço muda. Um subdomínio
  gratuito pode ser tomado de volta por quem o empresta, e com ele todos os
  endereços da instância.
- **HTTPS na porta 443 com um certificado válido.** O Caddy, que a
  instalação de produção já usa, consegue um sozinho.
- **Alcançável pela internet.** Em casa, uma porta redirecionada no
  roteador. Muitas conexões domésticas (CGNAT, comum no Brasil) não recebem
  conexões de jeito nenhum; aí um túnel até uma VPS pequena, feito com
  WireGuard, as traz. Serviços de túnel que terminam o TLS nas próprias
  máquinas (como o Cloudflare Tunnel) veem tudo o que passa, então não são
  oferecidos.
- **Voz.** O LiveKit precisa das suas portas UDP, ou da TCP 7881,
  redirecionadas do mesmo jeito ([livekit-setup.md](livekit-setup.md)); sem
  elas, as chamadas nos servidores da instância falham para quem está fora
  da casa.
- **O endereço IP da casa** fica visível para todos que se conectam a uma
  instância em casa. O túnel pela VPS o esconde; o assistente avisa.
- **Backups.** O banco de dados, e o `.env` com a `DATA_ENCRYPTION_KEY`, que
  cifra a chave da instância. Perder a chave da instância faz todos os pares
  pausarem esta instância ("a chave mudou", seção 5) até quem os opera
  aceitar a nova.
- **Atualizações.** Os pares recusam versões do protocolo que não falam
  mais, então uma instância deixada sem atualizar por muito tempo vai
  ficando fora da federação.

### 17.3 O assistente de instalação

Um programa que monta uma instância com essas práticas, para que ninguém
precise ler esta página para acertar. O desenho dele é o
[setup-wizard.md](setup-wizard.md); em resumo:

- **Roda na máquina, pelo terminal** (`dissonance setup`). Não uma página
  servida por uma instalação recém-feita: uma instância na internet
  esperando ser configurada é a corrida que o código de configuração existe
  para impedir ([security.md](security.md), seção 1).
- **Pergunta** onde roda (um PC em casa, uma placa pequena, uma VPS), o
  domínio, quem pode se cadastrar, e se e como federa (`off` por padrão).
- **Confere**, e explica cada falha: o domínio aponta para esta máquina; as
  portas 443 e as do LiveKit são alcançáveis de fora (por uma verificação
  que a pessoa escolhe fazer, já que ela conta o endereço a quem verifica);
  memória e disco; um endereço atrás de CGNAT, e então oferece o túnel pela
  VPS.
- **Escreve** o `.env` com segredos novos do tamanho certo (o backend recusa
  os curtos ou os de desenvolvimento), o `compose.prod.yaml`, as
  configurações do Caddy e do LiveKit, e um backup diário do banco e do
  `.env`, cifrado, para um lugar que a pessoa escolhe.
- **Sobe** a instalação e mostra o código de configuração da primeira
  conta.
- **Plataformas:** Linux com Docker ou Podman primeiro; Windows pelo WSL;
  placas ARM pequenas precisam de imagens feitas também para arm64.
- Nunca envia nada para lugar nenhum sem que peçam: sem telemetria, sem
  conta no projeto.
