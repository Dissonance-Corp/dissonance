# Mensagens com criptografia de ponta a ponta: desenho

[English](../e2ee.md) · **Português (Brasil)**

**Situação:** construído no servidor, no app nativo (desde a 0.11.0) e no
web: mensagens e seus arquivos, números de segurança, o backup e a chave da
conta, e chamadas criptografadas (experimental até uma revisão independente,
seção 11). As decisões da seção 2 foram combinadas em 15/11/2026. O protótipo
([`desktop-native/prototypes/e2ee`](../../desktop-native/prototypes/e2ee/README.md))
verificou os pontos que a primeira versão desta página deixou em aberto; a
seção 13 diz o que ele encontrou e o que mudou aqui por causa disso. A crate
compartilhada é
[`desktop-native/crates/dissonance-e2ee`](../../desktop-native/crates/dissonance-e2ee/README.md).

Esta página diz o que a criptografia de ponta a ponta (E2EE) vai proteger no
Dissonance, o que não vai, como funciona e em que ordem é construída. Foi
escrita antes do código para que o desenho possa ser revisado sozinho.

---

## 1. Objetivo

Numa conversa criptografada, o servidor guarda e repassa mensagens e
arquivos que ele não consegue ler. Só os aparelhos das pessoas da conversa
têm as chaves. Quem administra a instância, ou consegue uma cópia do banco,
dos backups ou do disco, vê texto cifrado.

Isso pesa mais no Dissonance do que num serviço central: cada instância é
administrada por alguém que os usuários conhecem, e o código é aberto, então
"confie em quem opera" é uma resposta mais fraca aqui.

## 2. Decisões

| Pergunta | Decisão |
| --- | --- |
| O que é criptografado | Mensagens diretas e grupos de DM (até 10 pessoas). Canais de servidor, não. |
| Protocolo | MLS ([RFC 9420](https://www.rfc-editor.org/rfc/rfc9420)) |
| Implementação | Uma crate Rust sobre o [OpenMLS](https://github.com/openmls/openmls), usada por todos os clientes: ligada ao app nativo, compilada para WebAssembly no web, no Electron e no mobile |
| Ligada ou desligada | Por conversa, ligada por um membro. Sem volta: não dá para desligar. Vira o padrão das conversas novas quando estiver estável. Até o nativo 0.11.0, que lê mensagens criptografadas, o app web só oferecia ligar a quem pediu isso em Configurações › Sessões (o web é publicado a cada merge, e um app de antes da criptografia só consegue dizer "atualize para ler"); agora os dois apps oferecem em toda mensagem direta. A confirmação diz que é experimental (seção 11). |
| Histórico num aparelho novo | Nenhum na primeira versão. Backup com chave de recuperação na segunda. |
| Verificar contatos | Avisos quando os aparelhos de alguém mudam, na primeira versão. Números de segurança logo depois. |
| Chamadas | O modo com senha continua nos canais de voz e chega ao web. Chaves vindas do grupo MLS, para chamadas dentro de uma conversa criptografada, ficam para depois. |

**Por que MLS.** É um padrão da IETF feito para grupos. Cada aparelho é um
membro, então vários aparelhos por pessoa não pedem nada a mais. Remover um
aparelho ou uma pessoa troca a chave do grupo, e toda atualização também, o
que dá sigilo futuro (as chaves antigas são apagadas, então as chaves de
hoje não abrem as mensagens de ontem) e recuperação após comprometimento
(uma chave roubada deixa de valer na atualização seguinte). A alternativa,
sessões no estilo do Signal entre cada par de aparelhos, é mais simples para
duas pessoas, mas pede mais peças para grupos e para vários aparelhos.

**Por que uma implementação só.** Duas implementações de um protocolo
criptográfico se afastam com o tempo, e cada erro é uma falha de segurança.
Uma crate só também é uma coisa só para auditar.

**Por que não os canais de servidor.** Um canal tem muitos membros, os
cargos decidem quem lê e quem chega espera ver o histórico. É outro desenho
(e outra promessa), diferente de uma conversa entre poucas pessoas.

## 3. O que é protegido, e o que não é

**Protegido, numa conversa criptografada:**

- O texto das mensagens e das edições, e o conteúdo dos anexos com nome,
  tipo e dimensões: ilegíveis para o servidor, o banco, os backups e quem
  administra.
- Um aparelho que saiu da conversa (saiu da conta, sessão revogada, pessoa
  removida) não lê o que for enviado depois da remoção.
- Roubar as chaves atuais de um aparelho não dá as chaves das mensagens
  anteriores. (O que aquele aparelho já decifrou e guardou no disco é outra
  questão: veja a seção 8.)

**Não protegido:**

- **Metadados.** O servidor continua sabendo quem fala com quem, quando, com
  que frequência, o tamanho de cada mensagem e arquivo, quem está num grupo,
  o nome e o ícone do grupo, quais mensagens foram fixadas ou apagadas, quem
  está digitando e a presença.
- **Um servidor que mente sobre os aparelhos.** O servidor é o diretório das
  chaves públicas, então poderia incluir um aparelho dele na lista de
  alguém. A seção 6 diz como isso é percebido (primeira versão) e impedido
  (verificação).
- **Um servidor que entrega um app web modificado.** O navegador roda o
  JavaScript que o servidor entrega. Um servidor que queira ler mensagens
  pode entregar código que vaza as chaves. O app nativo não tem esse
  problema: é um binário assinado, compilado de código público. O web é o
  cliente prático, e o nativo é o cliente em que confiar quando importa.
- **O próprio aparelho.** Malware, um computador desbloqueado ou o acesso de
  outra pessoa à conta do sistema operacional.
- **As outras pessoas da conversa.** Elas podem copiar, tirar print ou
  denunciar o que recebem.
- **Canais de servidor, enquetes e tudo o que fica fora das conversas
  criptografadas.**

Os apps precisam dizer isso com palavras simples no lugar onde a
criptografia é ligada. Um cadeado que promete mais do que esta lista é pior
que nenhum cadeado.

## 4. Como funciona

### 4.1 As peças

- **Aparelho.** Um app instalado ou um perfil de navegador, com a conta
  aberta. Cada aparelho cria o seu par de chaves de assinatura (Ed25519) na
  primeira vez que entra, e nunca envia a parte privada a lugar nenhum.
- **Pacotes de chave.** Pequenos pacotes assinados que o aparelho publica
  com antecedência, cada um para um uso só. Quem quer incluir aquele
  aparelho numa conversa pega um no servidor. É assim que um aparelho é
  incluído enquanto está desligado. Um pacote de chave vale por 84 dias,
  então o aparelho troca os que ninguém pegou. Ele também publica um pacote
  de "último recurso", que pode ser usado mais de uma vez, para quando os
  outros acabarem.
- **Grupo.** Cada conversa criptografada é um grupo MLS. Os membros são
  aparelhos, não pessoas: uma DM de duas pessoas em que cada uma tem celular
  e PC é um grupo de quatro.
- **Época.** A geração das chaves do grupo. Toda mudança de membros (um
  commit) começa uma época nova, com chaves novas.
- **Servidor.** Guarda as chaves públicas e os pacotes de chave, armazena o
  texto cifrado e põe tudo o que a conversa recebe numa ordem só. Nunca tem
  uma chave privada.

Conjunto de cifras: `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`, o que
toda implementação de MLS precisa suportar. Fica registrado no grupo, então
uma versão futura pode escolher outro sem quebrar as conversas antigas.

### 4.2 Ligar a criptografia

1. Um membro escolhe "criptografar esta conversa". O app dele pede ao
   servidor os aparelhos de cada membro e um pacote de chave de cada um.
2. Se algum membro não tem aparelho com suporte à criptografia, o app diz
   quem é e para. Ninguém fica de fora em silêncio.
3. O app cria o grupo, inclui todos os aparelhos e envia ao servidor o
   commit e uma mensagem de boas-vindas por aparelho.
4. O servidor marca a conversa como criptografada (a versão do protocolo e a
   primeira época) e, daí em diante, recusa texto aberto nela.
5. Cada aparelho recebe a sua mensagem de boas-vindas e entra. As mensagens
   de antes ficam como estavam, legíveis para o servidor; os apps mostram
   uma linha no ponto em que a criptografia começou.

### 4.3 Enviar e receber

O app de quem envia monta um envelope (seção 5), cifra como mensagem de
aplicação do MLS e envia o texto cifrado com a época em que foi feito. O
servidor dá a cada item da conversa, mensagem ou commit, o próximo número de
**uma sequência única por conversa**, e:

- recusa uma mensagem cuja época não é a atual da conversa (o app se
  atualiza e envia de novo);
- aceita um commit por época: o primeiro vence, o outro recebe um conflito,
  se atualiza e tenta de novo.

Cada aparelho lê a sequência em ordem, a partir do último número que
processou, e nunca pula. Por causa dessa ordem ele não precisa guardar
chaves de épocas passadas, e é isso que torna o sigilo futuro real.

O mesmo vale para o que o aparelho envia. Um commit viaja com a informação
do grupo da época que ele começa, e o autor só o aplica quando o servidor o
devolve, no lugar dele na sequência: aplicado na hora, ele deixaria o autor
sem ler uma mensagem que chegou ao servidor logo antes. Uma mensagem espera
do mesmo jeito, numa caixa de saída no aparelho, até voltar com o número e o
id que o servidor deu a ela.

Na primeira versão o servidor não interpreta o MLS: guarda bytes opacos e
confia na época que o cliente declara. Um membro que minta sobre ela só
consegue quebrar uma conversa em que ele está, e os apps rejeitam o que não
confere. Para esse caso, e para qualquer estado que não dê para consertar,
existe "reiniciar a criptografia": um grupo novo para a mesma conversa,
mostrado a todos como um aviso.

### 4.4 Aparelhos e pessoas que entram e saem

| Evento | O que acontece |
| --- | --- |
| Aparelho novo de um membro | Entra em cada conversa por um commit externo, usando a informação pública do grupo que o servidor guarda (todo commit envia uma cópia nova). Os outros veem um aviso. |
| Sair da conta | O aparelho pede para sair dos grupos e apaga as chaves e o armazenamento local. O próximo app de qualquer membro que ficar online faz o commit da remoção (no MLS um membro não se remove sozinho). |
| Sessão revogada ou vencida | O servidor deixa de listar o aparelho e para de entregar a ele. Nada na sequência avisa disso, então os apps comparam o grupo com a lista do servidor quando uma conversa é aberta, quando o grupo muda e a cada dez minutos de uso: o primeiro a notar faz o commit da remoção. |
| Pessoa adicionada a um grupo | O app de quem adiciona faz o commit dos aparelhos dela, junto com o pedido de "adicionar membro" que já existe. |
| Pessoa removida ou que sai | O app de quem remove faz o commit que tira todos os aparelhos dela, junto com o pedido. Quem sai pede para sair, e o próximo app de um membro que fica faz o commit. |
| Sem mudança por um tempo | Cada app renova as próprias chaves nos grupos de tempos em tempos (um commit vazio), para que uma chave roubada antes deixe de valer. |

Os membros que o servidor mostra (a lista de membros, as linhas "Ana
adicionou Bruno") continuam como hoje, escritos pelo servidor. O grupo MLS é
o que decide quem consegue ler. Se os dois discordarem, o app mostra um
alerta em vez de esconder.

Um pedido de saída precisa virar commit antes que qualquer um que o viu
escreva de novo: o MLS não deixa um membro enviar depois de uma proposta
pendente. Então o primeiro app que for enviar uma mensagem faz o commit, e
depois envia.

## 5. O envelope da mensagem

O que é cifrado é um pequeno documento JSON com versão:

```json
{
  "v": 1,
  "type": "text",
  "text": "até as 9",
  "attachments": [
    {
      "url": "/uploads/a/3f0c….bin",
      "key": "base64, 32 bytes",
      "sha256": "base64, do arquivo cifrado",
      "name": "mapa.png",
      "contentType": "image/png",
      "size": 48213,
      "width": 800,
      "height": 600
    }
  ]
}
```

- `type` é `text` ou `edit` (com o id da mensagem que substitui) na primeira
  versão. Tipos desconhecidos aparecem como "atualize o app para ver esta
  mensagem", nunca são descartados.
- Apagar, fixar e responder continuam sendo fatos do servidor (quem, qual
  mensagem), como hoje. Apagar também elimina o texto cifrado do servidor.
- O texto cifrado é completado até um múltiplo de 256 bytes, para que o
  comprimento diga menos sobre o texto: toda mensagem de até uns 140
  caracteres tem o mesmo tamanho na rede.
- Os campos exatos, com exemplos que todo cliente precisa ler do mesmo
  jeito, ficam em `design/e2ee/envelope.json`, como os casos de markdown e
  de comandos.
- O app confere o que decifra, como o servidor fazia quando conseguia ler a
  mensagem: no máximo 4000 caracteres de texto e 10 arquivos, e o endereço
  de um arquivo precisa ser um upload do próprio servidor (`/uploads/…`).
  Sem essa última checagem, uma mensagem poderia fazer o app de quem lê
  buscar qualquer endereço.

## 6. Confiar nas chaves

O servidor distribui as chaves públicas de todos, então a pergunta é como
uma pessoa sabe que as chaves são mesmo do amigo.

- **Primeira versão: aviso na mudança.** O app lembra os aparelhos que já
  viu de cada contato. Quando um aparelho entra ou sai, a conversa mostra
  uma linha ("Ana adicionou um aparelho"). Um aparelho que ninguém reconhece
  é o sinal de que algo está errado.
- **Logo depois: números de segurança.** Um número (e um QR code) calculado
  com as chaves dos dois lados, comparado pessoalmente ou por outro canal.
  Depois de comparado, uma mudança aparece como alerta, não só como linha.
  A construção é a impressão numérica do Signal, sobre o conjunto de chaves
  dos aparelhos de uma pessoa (`dissonance_e2ee::safety`, com casos em
  `design/e2ee/safety.json`): cada pessoa tem 30 dígitos, e o número é a
  junção dos dígitos das duas, o menor id de conta primeiro, para que as
  duas leiam os mesmos 60. As chaves vêm do grupo MLS da conversa, não da
  lista do servidor. Até existir a chave da conta, um aparelho novo de
  qualquer uma das pessoas muda o número. Um aparelho próprio muda só a
  própria metade, então o que o app guarda quando a pessoa diz "bateu" é a
  metade da outra pessoa: uma mudança do lado dela é avisada uma vez, como
  uma linha de alerta, e a pessoa compara de novo.
- **Com o backup: uma chave da conta.** Cada pessoa ganha uma chave de
  assinatura própria que assina os seus aparelhos, guardada sob a chave de
  recuperação. Os contatos então verificam a pessoa uma vez, não cada
  aparelho, e um aparelho inventado pelo servidor é rejeitado por não ter a
  assinatura. (O registro do aparelho ainda não tem campo para essa
  assinatura; a seção 15 acrescenta um.)

## 7. Anexos

- O app cria uma chave aleatória de 256 bits por arquivo e cifra com
  AES-256-GCM, em pedaços de 64 KiB encadeados pela construção STREAM (a
  implementação da RustCrypto), de modo que um pedaço alterado, retirado,
  repetido ou trocado de lugar, ou um arquivo cortado, não abre. O formato é
  um byte de versão, sete bytes aleatórios e os pedaços com suas etiquetas;
  ele está descrito, com casos contra os quais qualquer implementação pode
  se conferir, em `design/e2ee/attachment.json`.
- Envia o resultado como bytes opacos. O servidor não vê o tipo, então pula
  a detecção de tipo, a otimização de imagem e as miniaturas, e aplica um
  limite de tamanho só.
- A chave, o hash do arquivo cifrado, o nome, o tipo e as dimensões viajam
  dentro do envelope da mensagem. O aparelho confere o hash e depois
  decifra.
- O tipo no envelope é a palavra de quem enviou, e as regras do servidor para
  uploads (sem SVG, sem HTML, nada servido como página) nunca o veem. O web
  só o mantém para o que um navegador apenas pinta ou toca: imagens raster,
  áudio e vídeo (`frontend/src/e2ee/fileTypes.ts`). Qualquer outro arquivo é
  `application/octet-stream`: oferecido para baixar, nunca aberto pelo app.
  Um arquivo decifrado é um endereço `blob:` da própria origem do app, e um
  com tipo SVG ou HTML, aberto numa aba, rodaria os scripts dele como o app.
- A mensagem também diz, fora do texto cifrado, quais uploads ela carrega
  (os caminhos deles no servidor). O servidor apaga um upload para o qual
  nenhuma mensagem aponta, e os arquivos de uma mensagem junto com ela, e não
  consegue ler os caminhos no texto cifrado. Com isso ele fica sabendo
  quantos arquivos uma mensagem tem e o tamanho deles, o que os próprios
  uploads já mostravam.
- Um arquivo é cifrado e aberto inteiro, na memória: um upload tem no máximo
  25 MB. O formato permite fazer isso pedaço a pedaço depois, sem mudar.
- No servidor (`Dissonance.E2ee.Attachments`): o app envia o arquivo cifrado
  como `application/octet-stream`, que é guardado como chegou, e manda o
  caminho do upload junto com a mensagem. O servidor o guarda na mensagem
  como um anexo do qual não sabe mais nada, então a limpeza de uploads, a
  exclusão da mensagem e os links assinados o tratam como qualquer outro.
  Com os links assinados ligados, o caminho guardado é um novo, privado: para
  baixar um arquivo, o app usa o link da mensagem como o servidor a entrega
  (os anexos estão na ordem dos do envelope), não o caminho de dentro do
  envelope. O hash no envelope é o que diz que o download é o arquivo certo.
- As imagens são reduzidas no aparelho antes de cifrar (o web já faz isso em
  `frontend/src/lib/imageOptimize`).
- Os links assinados de anexos (`Dissonance.AttachmentLinks`) continuam
  valendo: protegem o download do texto cifrado.

## 8. Chaves e histórico no aparelho

Hoje nenhum cliente guarda mensagens: os dois pedem o histórico ao servidor
toda vez. O MLS apaga a chave de uma mensagem depois de usar, então uma
mensagem criptografada só pode ser decifrada uma vez. **Cada cliente precisa
de um armazenamento local** com as mensagens decifradas das conversas
criptografadas (inclusive as que ele enviou, que não consegue decifrar de
volta) e o estado do MLS.

| Cliente | Chaves e estado | Armazenamento local |
| --- | --- | --- |
| Nativo | Uma chave aleatória no cofre de senhas do sistema, uma por conta, ao lado do token de sessão (`dissonance-core/src/secrets.rs`) | Um arquivo SQLite por conta na pasta de dados do app (`e2ee/<conta>.db`). O app cifra cada valor com a chave do armazenamento antes de gravar (XChaCha20-Poly1305; sem SQLCipher: veja a seção 13). Os ids e os números da sequência ficam legíveis: o servidor já os conhece |
| Web, Electron, mobile | Uma chave WebCrypto não extraível no IndexedDB, que cifra o estado do MLS | IndexedDB, cifrado com a mesma chave; o app pede armazenamento persistente ao navegador |

- Limpar os dados do navegador, ou perder a entrada do cofre, faz daquela
  instalação um aparelho novo: ela entra de novo e não vê as mensagens
  anteriores (até o backup existir).
- Sair da conta apaga o armazenamento local.
- Um navegador pode ter várias abas da mesma conta abertas, e dois motores
  sobre o mesmo estado do aparelho avançariam cada um do seu jeito. Por isso
  só uma aba roda o motor: a que tem a trava da conta (Web Locks). As outras
  pedem a ela, e são avisadas do que mudou. Quando ela fecha, outra assume a
  partir do armazenamento, como o mesmo aparelho. Um navegador sem Web
  Locks, IndexedDB ou WebCrypto não roda o motor.
- O estado do MLS é um mapa de chave e valor. Os apps gravam as entradas que
  mudaram, não o mapa inteiro, e gravam **antes** de enviar a mensagem a que
  elas pertencem: uma queda nunca pode deixar o servidor à frente do
  aparelho.
- A busca nas conversas criptografadas roda no armazenamento local.
- A primeira versão guarda o histórico só nos aparelhos que estavam lá. A
  segunda traz o backup: as chaves das mensagens e a chave da conta cifradas
  com uma chave de recuperação **gerada** (não uma senha escolhida por
  alguém), mostrada uma vez para a pessoa anotar.

## 9. Recursos que hoje leem o texto

| Recurso | Hoje | Numa conversa criptografada |
| --- | --- | --- |
| Notificações push (`Dissonance.Push`) | O corpo é o começo da mensagem | O nome do autor e um texto fixo ("Nova mensagem") |
| Prévia na lista de conversas | O servidor envia a última mensagem | Preenchida pelo app, do armazenamento local |
| Prévias de links (`Dissonance.LinkPreviews`) | O servidor busca a página | Nenhuma no começo. Depois, feita pelo app de quem envia e mandada dentro do envelope |
| Denúncias (`Dissonance.Reports`) | O servidor copia a mensagem e as anteriores (50 ao todo) | O app de quem denuncia envia o texto decifrado, marcado como fornecido por quem denunciou. Depois, verificável pela assinatura de quem enviou |
| Lembretes (`Dissonance.Reminders`) | O servidor guarda uma prévia do texto | O servidor guarda só o id da mensagem; o app mostra o texto |
| Busca | Só canais de servidor | No aparelho, sobre o armazenamento local |
| Enquetes em DMs | Guardadas pelo servidor | Indisponíveis até serem criptografadas também, para que nada aberto apareça sob o cadeado |
| Números de uso (`docs/analytics.md`) | Contagens, autores e horários | Sem mudança: nunca leem o conteúdo |
| Apps antigos | — | O servidor envia um texto fixo no lugar do conteúdo: "Mensagem criptografada. Atualize o Dissonance para ler." |

## 10. Onde entra no código

| Área | Onde | O quê |
| --- | --- | --- |
| Criptografia compartilhada | `desktop-native/crates/dissonance-e2ee` (e `dissonance-e2ee-wasm`, o pacote WebAssembly dela), vetores de teste em `design/e2ee/` | Grupos, envelope, cifra de anexos, números de segurança, e o motor: quando perguntar ao servidor, o que gravar, o que fazer quando o servidor diz "agora não". Sem interface; cada cliente traz como chega ao servidor e onde guarda as coisas. Compilada para o app nativo e como pacote WebAssembly |
| Aparelhos e pacotes de chave | contexto novo no backend, ao lado de `Dissonance.Accounts.Session` | Um aparelho pertence a uma sessão; os pacotes de chave saem um por vez; limite de velocidade para pegá-los |
| Armazenamento | `Dissonance.DirectMessaging` (`Conversation`, `DirectMessage`) | Versão do protocolo, época e sequência na conversa; texto cifrado, época e aparelho de origem na mensagem; texto aberto recusado quando criptografada |
| Repasse | `DissonanceWeb.DmChannel`, `DmEvents`, `DmController` | Texto cifrado na entrada e na saída, a ordem única, um commit por época, boas-vindas no tópico de cada pessoa |
| App nativo | `dissonance-core` (`session.rs`, `store.rs`, `secrets.rs`), `views/chat.rs` | Cifrar e decifrar onde as DMs são enviadas e recebidas, o armazenamento local, o cadeado, os avisos e o "não foi possível decifrar" |
| App web | `frontend/src/e2ee` (o pacote, o armazenamento do navegador, o worker, `session.ts`, `dm.ts`), `frontend/src/hooks/useDmChannel.ts`, `components/dm/EncryptButton.tsx` | O mesmo, com a criptografia num Web Worker |
| Chamadas | `dissonance-core/src/voice.rs`, a sala LiveKit do web | O web ganha o modo com senha que o nativo já tem |

O build do web não pode compilar Rust toda vez (cada servidor compila o app
web ele mesmo quando se atualiza). O pacote WebAssembly é
compilado quando a crate muda, na máquina de um mantenedor (um build limpo leva de um a três minutos), e vai para o repositório
ao lado do código do app web, junto com um hash dos fontes de que saiu. O CI
do web só compara esse hash com os fontes, o que leva segundos.
`node frontend/scripts/build-e2ee.mjs` compila o pacote em
`frontend/src/e2ee/pkg`; um teste do app web e um da crate falham enquanto o
hash não corresponde ao código.

## 11. Regras para a implementação

- **Nenhuma criptografia própria.** O protocolo e as primitivas vêm do
  OpenMLS e das bibliotecas de criptografia em que ele se apoia. O nosso
  código é o envelope, o armazenamento e o transporte.
- **As chaves privadas nunca saem do aparelho** e nunca são enviadas ao
  servidor, escritas em log ou incluídas em diagnósticos.
- **Nenhum texto aberto em logs.** Isso inclui o console do navegador: hoje
  o web registra o conteúdo das DMs que chegam (`useDmChannel.ts`), o que
  acaba para todas as DMs. No app nativo, um comando é impresso só pelo nome,
  então o texto digitado numa conversa criptografada e a chave de recuperação
  do backup não chegam ao arquivo de log (até a 0.25.0, um comando descartado
  com a conexão caída ia inteiro para o log; veja
  [security.md](security.md), seção 5).
- **As identidades são conferidas.** No MLS é o aparelho que diz quem ele é.
  Sempre que um aparelho entra ou um commit chega, o app confere a identidade
  e a chave de assinatura de cada membro com a lista de aparelhos do
  servidor, e mostra o que não bate.
- **Nenhum rebaixamento silencioso.** Uma conversa criptografada nunca
  aceita nem mostra texto aberto como se fosse criptografado. O app e o
  servidor recusam. No app nativo isso não depende da palavra do servidor:
  - **Quais conversas são criptografadas fica guardado no aparelho**
    (`encrypted_conversations` no armazenamento dele, e
    `Store::known_encrypted`): as que a lista do servidor disse que eram em
    algum momento, e as de que o aparelho guarda alguma coisa. A criptografia
    nunca é desligada, então uma conversa listada depois como comum, ou
    deixada fora da lista, continua criptografada aqui: o que é digitado vai
    criptografado ou não vai, uma chamada pega a chave do grupo, e o cadeado
    continua na tela. O aparelho as lê do seu armazenamento assim que ele
    abre, antes de perguntar qualquer coisa ao servidor: se o aparelho depois
    não abre (o servidor recusa, ou não responde), elas continuam
    criptografadas e o que é digitado nelas é recusado. Sair da conta
    esquece; um aparelho novo na conta aprende de novo na primeira lista que
    receber.
  - **Texto nunca vai aberto para ela por outra porta.** A primeira mensagem
    a partir de um perfil e o anúncio de uma enquete passam pelo mesmo envio
    criptografado do campo de mensagem.
  - **Texto aberto não é mostrado como parte dela.** Uma mensagem escrita que
    chega sem criptografia, ou que está no histórico depois de uma
    criptografada, aparece como uma nota dizendo isso, sem o que ela diz. O
    que foi escrito antes de a conversa ser criptografada continua legível.
  - **O servidor não muda o texto de uma mensagem criptografada.** O
    `message_edited` dele só vale para uma mensagem que não é criptografada;
    uma criptografada é editada pela sequência da conversa, pelo aparelho de
    quem a escreveu.
  - **Nem põe prévias de link nela.** O `message_embeds` dele só vale para
    uma mensagem que não é criptografada, e as prévias e os links de imagem
    da cópia do servidor de uma mensagem criptografada são descartados quando
    o app preenche o texto dela. Até o nativo 0.27.1 elas apareciam embaixo
    do texto decifrado. O cliente web também ignora `message_edited` e
    `message_embeds` de uma mensagem criptografada.

  O que isto não cobre: um servidor que lista uma conversa como comum para um
  aparelho que nunca a viu criptografada (uma instalação nova), e texto
  aberto posto no histórico antes da primeira mensagem criptografada de uma
  página.
- **As falhas aparecem.** Uma mensagem que não pôde ser decifrada aparece
  como tal, com um jeito de tentar de novo. Nunca é escondida.
- **Tudo tem versão:** o envelope, o nome do protocolo na conversa, o
  conjunto de cifras no grupo.
- **Os segredos são apagados da memória** quando deixam de ser necessários
  (`zeroize`).
- **Poucas dependências, com versão fixa.** Os lockfiles ficam no
  repositório; `cargo audit` e `npm audit` rodam antes de cada release.
- **Testes:** vetores compartilhados em `design/e2ee/`, lidos pelos dois
  clientes; um teste em que o build nativo e o build WebAssembly conversam
  entre si; testes do backend para a ordem (dois commits na mesma época, uma
  mensagem atrasada) e para os pacotes de chave (nunca entregues duas vezes).

Para um projeto de código aberto:

- O desenho é público, e nada depende de o código ser secreto.
- Um `SECURITY.md` na raiz, com um canal privado para relatar uma
  vulnerabilidade, entra antes da primeira versão com criptografia.
- O histórico do git é varrido atrás de segredos antes de o repositório
  abrir.
- Os releases são assinados, e reproduzíveis onde der, para que as pessoas
  possam conferir que o app que rodam foi compilado do código que leram.
- O recurso é chamado de **experimental** nos apps e no
  [security.md](security.md) até alguém independente revisar.

## 12. Ordem do trabalho

Um pull request (ou alguns) por passo: backend primeiro, depois o nativo,
depois o web.

1. Este documento.
2. Protótipo da crate compartilhada: um grupo, uma mensagem e uma troca de
   aparelho entre um build nativo e um build WebAssembly. **Feito:**
   `desktop-native/prototypes/e2ee`, resultados na seção 13.
3. Crate compartilhada, com vetores de teste. **Feito** para grupos, pacotes
   de chave, a conferência com a lista de aparelhos, o envelope e a gravação
   do estado: `desktop-native/crates/dissonance-e2ee`. A cifra de anexos e os
   números de segurança entram nela nos seus passos (7 e 8).
4. Backend: aparelhos, pacotes de chave, armazenamento cifrado, ordem.
   **Feito:** `Dissonance.E2ee` e `Dissonance.E2ee.Conversations`; a API está
   na seção 14. As denúncias de mensagens criptografadas (o app de quem
   denuncia enviando o texto) vêm com os clientes. **Feito** no passo 9 da
   federação: o app de quem denuncia envia o que leu das mensagens
   criptografadas da cópia (`texts` em `POST /api/dm/:id/report`), que a
   cópia guarda marcado `provided`; a janela da denúncia avisa antes.
5. Nativo: armazenamento local, DMs entre duas pessoas, depois grupos.
   **Feito para mensagens de texto**, em conversas entre duas pessoas e em
   grupos (`dissonance-core`, módulo `e2ee`, e a tela da conversa):
   - um cadeado no cabeçalho da conversa liga a criptografia, depois de um
     diálogo que diz o que ela protege e o que não protege; ele fica fechado
     daí em diante;
   - mensagens e edições saem cifradas e são mostradas a partir do
     armazenamento local; uma mensagem que este aparelho não consegue mostrar
     diz por quê (enviada antes de ele entrar, não pôde ser decifrada, enviada
     por um app mais novo);
   - uma linha na conversa quando um aparelho entra ou sai, e uma linha de
     alerta quando um que não deveria estar ali foi removido;
   - sair da conta deixa os grupos e apaga o armazenamento e a chave dele.

   Ainda não dá para enviar arquivos numa conversa criptografada (passo 7).
6. Web: o mesmo por WebAssembly (o Electron e o mobile vêm junto).
   **Começou:** o motor que o app nativo roda foi para a crate compartilhada
   (`dissonance_e2ee::engine`), e a API do servidor também
   (`dissonance_e2ee::rest`), então o web roda a mesma lógica em vez de uma
   segunda cópia dela. O pacote WebAssembly exporta o motor como `Engine`: a
   página traz uma função que faz uma requisição e um armazenamento. Ele
   roda os fluxos do app nativo contra o servidor de verdade, pelo Node, e
   divide lá uma conversa com o motor de um app nativo. O pacote está no
   frontend (`frontend/src/e2ee`), com o armazenamento do navegador
   (IndexedDB, cada valor cifrado com uma chave WebCrypto que não pode ser
   exportada), o worker que mantém um motor por conta entre as abas, e o
   cliente da página. **Feito:** as telas. Uma conversa criptografada tem um
   cadeado no cabeçalho; as mensagens dela são enviadas, editadas e lidas
   pelo motor; uma mensagem para a qual este navegador não tem texto diz por
   quê; mudanças nos aparelhos da conversa aparecem como linhas; a lista de
   conversas mostra o texto que este navegador tem. Só texto, como no app
   nativo. Rodou no Chromium pelas telas: duas pessoas, uma edição, duas
   abas, uma aba fechada, uma recarga, um segundo navegador da mesma pessoa.
   Ligar ficou atrás de uma opção em Configurações › Sessões até o nativo
   0.11.0 ler mensagens criptografadas; a opção saiu.
7. Anexos. **Feito:** o formato de um arquivo cifrado na crate
   compartilhada (`dissonance_e2ee::attachment`), com os casos dele e uma
   segunda implementação que concorda com ela byte a byte, e o motor dizendo
   ao servidor quais uploads uma mensagem carrega. O servidor guarda os
   arquivos de uma mensagem nela. O app nativo envia e abre arquivos em
   conversas criptografadas: uma imagem aparece no lugar, decifrada na
   memória; outro arquivo é decifrado quando a pessoa o salva, na pasta de
   downloads. O web faz o mesmo no worker de criptografia: imagens, áudio e
   vídeo aparecem da memória (endereços `blob:`), outro arquivo é decifrado
   ao baixar, e uma imagem é reduzida antes de ser cifrada. Um app nativo e o
   web leem os arquivos um do outro.
8. Avisos de aparelhos, depois números de segurança. **Primeira versão,
   experimental.** **Começou:** os números de segurança na crate
   compartilhada, com seus casos e uma segunda implementação em Node puro; o
   motor calcula o número a partir do grupo, guarda quem a pessoa verificou
   e avisa quando os aparelhos de alguém verificado mudam. O nativo e o web
   calculam o mesmo número contra o servidor de verdade. O app nativo mostra
   os números: o cadeado no cabeçalho de uma conversa criptografada abre o
   número com cada outra pessoa, com o jeito de dizer que bateu. O web
   mostra a mesma tela a partir do cadeado. Falta um QR code para ler em vez
   de comparar dígitos.
9. Chave de recuperação, backup e chave da conta. **Segunda versão.**
   Desenhado na seção 15. **Começou:** as chaves e os registros do backup na
   crate compartilhada, a parte do servidor, a do motor (envio, abrir num
   aparelho novo, os armazenamentos do navegador e do app nativo) e as telas
   do web e do app nativo. A chave da conta: as chaves e assinaturas na
   crate compartilhada, a parte do servidor e a do motor (os dois apps
   assinam, conferem assinaturas, deixam de fora aparelhos sem assinatura e
   calculam o número de segurança pela chave da conta) e o que as telas
   dizem disso. O passo 9 está completo.
10. Chamadas: modo com senha no web; depois, chaves vindas do grupo.
    **Começou:** o web entra em canais de voz criptografados com a mesma senha
    do app nativo (a chave PBKDF2 do LiveKit, igual nos dois), pelo menu do
    canal; a senha fica no navegador, cifrada como o armazenamento da
    criptografia. Chamadas dentro de uma conversa criptografada, com chaves
    vindas do grupo (seção 16): construídas nos dois apps. O passo 10 está
    completo.

## 13. O que o protótipo resolveu

O protótipo está em `desktop-native/prototypes/e2ee`; o README dele tem os
comandos e todos os números. Rodou no Windows, no Node e no Chromium.

**Confirmado:**

- **Uma crate para todos os clientes.** O mesmo código compila para o app
  nativo e para WebAssembly, e os dois builds trocam mensagens, mudanças de
  aparelho e estado salvo nos dois sentidos.
- **OpenMLS em WebAssembly, num Web Worker.** O pacote tem 1,6 MiB, 393 KiB
  com brotli: pequeno o bastante para carregar só quando uma conversa
  criptografada é aberta. Carrega em uns 15 ms; criar um grupo leva uns 15 ms
  e uma mensagem, 0,2 ms. O estado fica no IndexedDB sob uma chave WebCrypto
  que não pode ser exportada, e sobrevive a fechar o navegador.
- **Commits externos para o aparelho novo de um membro.** Funcionam sem
  ninguém mais online. O servidor guarda a informação pública do grupo de
  cada conversa (1 a 4 KiB), e quem faz um commit envia uma cópia nova.
- **As regras de ordem da seção 4.3.** Um commit de uma época passada é
  rejeitado por todos os aparelhos, e uma mensagem de uma época passada não
  pode ser lida depois do commit seguinte, então o servidor precisa recusar
  os dois.
- **Preenchimento:** passo de 256 bytes (seção 5).

**Mudou por causa do protótipo:**

- **Sem SQLCipher** (seção 8). Ele precisa do OpenSSL compilado do código, o
  que falhou na máquina de build do Windows por falta de um Perl completo, e
  seria uma exigência nova para todo build e todo colaborador. O SQLite puro
  compila sem nada a mais; o app cifra os valores.
- **O estado é gravado entrada por entrada**, antes de a mensagem ser enviada
  (seção 8). Salvar o estado inteiro a cada mensagem não escala além de
  poucas conversas.
- **As identidades precisam ser conferidas com a lista de aparelhos** (seção
  11). O MLS sozinho aceita o que o aparelho disser sobre si mesmo.

**Ainda a resolver:**

- No web, só conversas entre duas pessoas rodaram pelas telas, e um app
  nativo e o web dividiram uma conversa no nível dos motores (passo 6), ainda
  não com os dois apps na tela.
- Firefox, Safari e o WebView do mobile: só o Chromium rodou. O Chromium não
  concedeu armazenamento persistente quando pedido, então uma instalação que
  teve os dados do navegador apagados precisa ser tratada como aparelho novo
  desde o começo. (Passo 6.)
- O build nativo no Linux e no macOS: não se espera problema (a crate compila
  para WebAssembly sem compilador C), mas só o Windows rodou. A crate está no
  workspace do app, então o job de release do Linux roda os testes dela.
- O pacote WebAssembly que vai para o repositório é um binário que ninguém
  consegue revisar lendo. O hash ao lado dele diz de quais fontes ele afirma
  ter saído, não que saiu: a checagem é compilar de novo e comparar, e o
  build ainda não é reproduzível byte a byte.
- Os pacotes de chave valem 84 dias. O motor do nativo repõe os que são
  usados, mas ainda não troca os que estão para vencer.
- Quando uma pessoa é adicionada a um grupo ou removida dele, o servidor muda
  a lista de membros e os apps depois fazem o commit da mudança no grupo MLS.
  Entre uma coisa e outra, os aparelhos de quem foi removido ainda estão no
  grupo, mas o servidor não entrega mais nada a eles.

---

## 14. API do servidor

Com o que os apps falam (passos 5 e 6). Tudo fica em `/api`, para uma sessão
aberta. Os bytes viajam em base64. O servidor não lê nenhum deles.

O `GET /health` lista os protocolos que o servidor consegue carregar:
`"e2ee": ["mls1"]`. Um app só oferece a criptografia se conhecer um deles.

### Aparelhos e pacotes de chave

Um aparelho é uma sessão que registrou a chave pública de assinatura. Ele
acaba com a sessão (saída, revogação, vencimento), e os pacotes de chave
dele também.

| Rota | O quê |
| --- | --- |
| `GET /e2ee/device` | O aparelho desta sessão; `404 no_device` se não tem |
| `POST /e2ee/device` | Registra: `{"id", "signatureKey"}` (32 bytes). `id` é um UUID que o app escolheu: o aparelho assina a própria identidade, `user/device`, antes de poder pedir um (`user@domain/device` para alguém de outra instância que não o hub da conversa: [federation.md](federation.md) 9.3, `design/e2ee/identity.json`). O mesmo pedido de novo devolve o mesmo aparelho; outra chave ou outro id, ou um id em uso, dá `409 device_exists`. Depois que a sessão acaba, o app registra o mesmo id e a mesma chave e continua sendo o mesmo aparelho |
| `DELETE /e2ee/device` | Deixa de ser um aparelho |
| `POST /e2ee/device-signatures` | `{"signatures": [{"device", "signature"}]}`, no máximo 100: assinaturas dos aparelhos da conta pela chave da conta (seção 15), guardadas todas ou nenhuma. O servidor confere cada uma com a chave da conta; `409 no_account_key`, `422 invalid` |
| `GET /e2ee/key-packages` | `{count, lastResort, max}`: o que o servidor ainda tem, para repor |
| `POST /e2ee/key-packages` | `{"keyPackages": […], "lastResort"}`: acrescenta pacotes de uso único (no máximo 100 guardados), substitui o de último recurso |
| `GET /dm/:id/e2ee/devices` | Os aparelhos de quem está na conversa, como `{user, device, signatureKey, accountSignature, accountKey}` (as duas últimas nulas para quem não tem chave da conta): aquilo com que o app confere o grupo |
| `POST /dm/:id/e2ee/key-packages` | `{"devices": [ids]}`: um pacote de chave para cada um, como `{user, device, signatureKey, keyPackage, lastResort}`; `missing` lista os que não receberam nenhum |

### Conversas

| Rota | O quê |
| --- | --- |
| `GET /dm/:id/e2ee` | `{protocol, generation, group, epoch, seq, since, groupInfo}`, ou `null` quando a conversa não é criptografada |
| `POST /dm/:id/e2ee` | Liga a criptografia: `{"generation": 0, "epoch", "groupInfo", "welcome", "devices": [ids]}`. `409 conflict` com o estado se alguém ligou antes; `422 members_without_devices` com quem. Numa conversa já criptografada, `generation` + 1 reinicia (um grupo novo) |
| `GET /dm/:id/e2ee/events?after=<seq>&limit=<n>` | A sequência depois de um número, em ordem: `{events, hasMore, state}` |
| `POST /dm/:id/e2ee/events` | Acrescenta à sequência (abaixo) |
| `GET /e2ee/welcomes` | As boas-vindas esperando este aparelho: `{id, conversationId, generation, seq, welcome}`. Ele lê a sequência depois de `seq` |
| `DELETE /e2ee/welcomes/:id` | O aparelho entrou: o servidor descarta as boas-vindas |
| `GET /e2ee/backup` | O backup da conta (seção 15): `null`, ou `{version, wrappedRoot, accountKey, records, bytes, maxBytes}` |
| `PUT /e2ee/backup` | `{"version": 1, "wrappedRoot", "accountKey"}`: começa o backup, ou mantém os registros e guarda a chave-raiz embrulhada sob uma chave de recuperação nova. `accountKey` (32 bytes) pode ficar de fora para manter a que está lá; outra anula as assinaturas dos aparelhos da conta |
| `DELETE /e2ee/backup` | Desliga: apaga o backup, todos os registros, a chave da conta e as assinaturas feitas por ela |
| `POST /e2ee/backup/records` | `{"records": [{"id", "data"}]}`, no máximo 100, gravados juntos ou nenhum; `data` nulo remove um registro. Um id tem de 1 a 200 caracteres ASCII imprimíveis, um registro no máximo 64 KiB. `409 no_backup`; `413 backup_full` com `maxBytes` (`E2EE_BACKUP_MAX_BYTES`, 100 MB por padrão) |
| `GET /e2ee/backup/records?after=<seq>&limit=<n>` | Os registros gravados depois de um número, na ordem em que foram gravados: `{records: [{id, data, seq}], hasMore}`. Um registro gravado de novo vai para o fim |

O id do grupo é `<id da conversa>:<generation>`. O que é enviado para
`POST /dm/:id/e2ee/events`, sempre com `generation` e a `epoch` em que foi
feito:

| `kind` | Mais | O que o servidor faz |
| --- | --- | --- |
| `message` | `data`, `replyToId`, `attachments` | Cria a mensagem (quem, quando, a que responde) e dá o número. `attachments` é a lista de caminhos (`/uploads/<uuid>.bin`, no máximo 10) dos arquivos cifrados que ela carrega, enviados antes como `application/octet-stream`: eles viram os anexos da mensagem, com nome e tipo neutros |
| `edit` | `data`, `messageId` | Só do autor. Marca a mensagem como editada e numera a edição |
| `proposal` | `data` | Numera (um pedido de saída) |
| `commit` | `data`, `groupInfo`, e `welcome` com `devices` quando adiciona algum | Numera, começa a época seguinte, guarda a informação do grupo, deixa as boas-vindas |

- `201` com o item: `{seq, generation, kind, epoch, data, senderId,
  senderDevice, messageId, message, insertedAt}`.
- `409 wrong_epoch`, com o estado da conversa: não foi feito na época atual,
  ou outro commit venceu, ou o grupo foi reiniciado. O app lê a sequência até
  ali e envia de novo.
- `409 not_encrypted`, `404 no_device`, `403 not_friends` (só mensagens e
  edições: commits e propostas continuam possíveis, para os aparelhos
  poderem sair).

### Entre instâncias

Uma conversa com alguém de outra instância ([federation.md](federation.md)
seção 9) usa as mesmas rotas. O que muda para um app:

- A conversa diz `e2eeRequired: true` e `hub` (a instância que a hospeda;
  null quando é esta). Texto puro é recusado nela desde o início: o app liga
  a criptografia antes da primeira mensagem.
- Membros (`GET /dm/:id`) e aparelhos também têm `person`, como a conversa
  os nomeia (`user`, ou `user@domain` para alguém de outra instância que não
  o hub); aparelhos também têm `domain`. Itens têm `senderPerson`;
  `GET /dm/:id/e2ee` tem `you`. Um app dá esses nomes à crate, e continua
  mostrando as pessoas pelo id da conta aqui.
- `GET /e2ee/key-packages` e o registro do aparelho também dizem
  `federated: {count, lastResort, domain}` enquanto a instância conversa
  com outras: um segundo conjunto de key packages, publicado com
  `POST /e2ee/key-packages {"federated": true, …}`, cuja credencial é
  `user@domain/device`. É o que uma instância que hospeda uma conversa
  recebe.
- Só as pessoas do hub ligam a criptografia ou a reiniciam: `403 hub_only`
  nas outras. `502 unreachable` quando o hub não responde.

### O que os apps escutam

- Em `dm:<id>`: `e2ee_event`, cada item quando é aceito.
- Em `user:<id>`: `e2ee_welcome` (`{conversationId, device}`): há boas-vindas
  esperando aquele aparelho.
- Uma mensagem também sai como antes (`new_message`, `new_dm`,
  `new_group_dm`) com `encrypted: true` e uma linha fixa no lugar do texto,
  para as marcas de não lida e para os apps de antes da criptografia. O app
  que decifra ignora um `new_message` com `encrypted` e usa o `e2ee_event`.
- Apagar e fixar funcionam como antes (`delete_message`, `pin_message` no
  socket). Apagar também elimina o texto cifrado do servidor.
- Um `new_message` ou `edit_message` em texto aberto numa conversa
  criptografada é recusado com `encrypted`.

### O que o servidor ainda vê

Numa conversa criptografada o servidor guarda, em aberto: quem enviou cada
mensagem e de qual aparelho, quando, a que ela responde, se foi editada,
fixada ou apagada, e o tamanho de tudo. Ele não guarda o texto, os nomes ou
as chaves dos anexos, nem o que uma edição mudou.

### Limites

- Tamanhos, antes do base64: uma mensagem ou edição 72 KiB, uma proposta 16
  KiB, um commit e a informação do grupo 128 KiB cada, umas boas-vindas 256
  KiB, um pacote de chave 4 KiB.
- Por pessoa: mensagens e edições dividem os limites de sempre; commits e
  propostas 60 por minuto; pegar pacotes de chave 30 por minuto; ligar ou
  reiniciar a criptografia 20 por hora.

## 15. Backup e chave da conta (passo 9)

**Situação:** decidido em 2026-11-15, com as recomendações abaixo: o backup
oferecido uma vez depois da primeira conversa criptografada e sempre nas
configurações; um aparelho novo sem assinatura de quem tem chave da conta
fica fora até ser assinado; primeiro o backup, depois a chave da conta;
nada expira, e quem opera o servidor define um limite de tamanho.
**Construído:** as chaves e os registros na crate compartilhada
(`dissonance_e2ee::backup`), com casos em `design/e2ee/backup.json` e uma
segunda implementação que concorda com eles byte a byte; a parte do servidor
(`Dissonance.E2ee.Backup`, rotas na seção 14); a parte do motor (abaixo, "O
que o motor faz"); as telas do web e do app nativo (abaixo, "Telas").

### Para que serve

1. **Histórico num aparelho novo.** Hoje um aparelho que entra numa conversa
   criptografada não vê nada de antes (ele não estava no grupo), e um
   navegador que teve os dados apagados começa do zero. Com um backup, um
   aparelho novo da mesma pessoa recebe as mensagens que os outros aparelhos
   dela tinham lido.
2. **Uma verificação por pessoa, não por aparelho.** Hoje um número de
   segurança cobre todos os aparelhos de uma pessoa, então cada aparelho novo
   o muda (seção 6). Com uma chave da conta, o número cobre uma chave por
   pessoa, que assina os aparelhos dela.

### A chave de recuperação

- 256 bits aleatórios gerados pelo app, nunca uma senha escolhida pela
  pessoa. Mostrada uma vez, como 52 caracteres em base32 Crockford, em 13
  grupos de 4, para a pessoa anotar ou guardar num gerenciador de senhas.
- Ela não sai do aparelho que a mostra, e o servidor nunca a vê. Um aparelho
  que a conhece, ou que já tem o backup aberto, pode gerar uma nova (a antiga
  deixa de valer); não existe outro jeito de voltar. Perder todos os
  aparelhos e a chave quer dizer que ninguém consegue ler o backup: a pessoa
  só pode começar um novo, vazio.

### Chaves

```text
chave de recuperação (256 bits, anotada)
  └─ HKDF ─▶ chave de embrulho ── embrulha ─▶ chave-raiz do backup (256 bits, aleatória)
                                                ├─ HKDF ─▶ chave dos registros (cifra cada registro)
                                                └─ HKDF ─▶ semente da chave da conta (a de assinatura, abaixo)
```

- A **chave-raiz do backup** é a que cifra o backup. O servidor só a guarda
  embrulhada (XChaCha20-Poly1305) sob a chave derivada da chave de
  recuperação. Uma chave de recuperação nova embrulha de novo a mesma chave-
  raiz: nada mais é cifrado de novo.
- Cada aparelho que tem o backup aberto guarda a chave-raiz no seu
  armazenamento local (cifrada como o resto, seção 8).

### O que vai no backup

- **As mensagens que os aparelhos da pessoa decifraram**, como estão no
  armazenamento local (texto, as chaves dos arquivos, edições): um registro
  por mensagem, cifrado com a chave dos registros, com o id dele como dado
  associado. Não as linhas sobre aparelhos: elas contam o que aconteceu com
  os grupos do aparelho que viu, e um aparelho novo tem as dele. Os arquivos não são
  copiados: as chaves deles estão nos registros, e os arquivos ficam no
  servidor enquanto a mensagem existir (seção 7).
- **Quem essa pessoa verificou** (seção 6).
- **Não o estado do MLS.** Ele é de cada aparelho e não é feito para ser
  copiado: um aparelho novo entra nos grupos como membro novo, como hoje.
- Cada aparelho envia um registro depois de gravar a mensagem no próprio
  armazenamento. A mesma mensagem lida por dois aparelhos da pessoa é o mesmo
  registro (o servidor guarda um).

### O que o motor faz

- **Registros.** Cada um é JSON, cifrado como `dissonance_e2ee::backup`
  diz, sob um id que o servidor vê: `m:<id da mensagem>` guarda
  `{"t": "message", "message": …}` (a mensagem como o armazenamento local a
  guarda), `v:<id da conta>` guarda `{"t": "verified", "user",
  "fingerprint"}`, e `check` guarda `{"t": "check"}`. Uma mensagem apagada,
  ou uma verificação removida, remove o registro dela.
- **Envio.** Com o backup aberto, a gravação que guarda uma mensagem (ou uma
  verificação) também põe o registro dela na fila, no armazenamento do
  próprio aparelho; ler e enviar depois sobem o que está na fila, alguns
  lotes de 100 por vez, então um histórico longo sobe aos poucos (o app
  chama `back_up` de vez em quando para terminar). Um envio que falha fica na
  fila e é tentado de novo um minuto depois. Uma mensagem que este aparelho
  não conseguiu decifrar nunca sobe: ela substituiria o que outro aparelho
  da pessoa leu.
- **Ligar** gera a chave-raiz e a chave de recuperação, guarda a chave-raiz
  embrulhada, grava o registro `check` e põe na fila tudo o que o aparelho
  guarda. É recusado quando a conta já tem um backup: abra com a chave de
  recuperação, ou desligue antes.
- **Abrir** em outro aparelho: a chave de recuperação desembrulha a chave-
  raiz, e o aparelho lê todos os registros e grava o que não tem (uma
  mensagem que ele não tem ou não conseguiu decifrar, uma verificação que
  ele não tem). O que ele tem e o backup não tem vai para a fila.
- **Desligado ou trocado em outro lugar.** O servidor responde `no_backup` a
  um envio depois que o backup foi desligado: o aparelho esquece a chave-
  raiz. Quando o backup foi desligado e ligado de novo, o primeiro registro
  (o `check`) não abre mais com a chave-raiz que um aparelho tem: ao pedir a
  situação do backup, ele a esquece, e o backup aparece como trancado ali.

### Num aparelho novo

1. O app abre como um aparelho novo, como hoje.
2. Vê que a conta tem um backup e pede a chave de recuperação (dá para pular
   e pedir de novo nas configurações).
3. Com a chave ele desembrulha a chave-raiz, baixa os registros, abre e grava
   no armazenamento local. As conversas criptografadas passam a mostrar o
   histórico; o que chegou enquanto o aparelho era configurado chega como
   sempre.

### Telas

As mesmas no web e no app nativo.

- **Configurações › Sessões**, em criptografia de ponta a ponta, um cartão
  do backup: desligado (ligar), ligado (quanto ele guarda do que o servidor
  permite, o que ainda está subindo, uma nova chave de recuperação,
  desligar) ou trancado (a conta tem um backup que este aparelho ainda não
  lê: digitar a chave de recuperação; "Perdeu a chave?" desliga, para
  começar um novo).
- **A chave de recuperação** aparece uma vez, em grupos de quatro, com um
  botão para copiar; a janela só fecha depois que a pessoa marca "Guardei
  minha chave de recuperação". Uma chave nova avisa que a anterior parou de
  funcionar.
- **Perguntado uma vez pelo próprio app**, por conta e navegador: a oferta
  de ligar o backup, na primeira vez que uma conversa criptografada aparece
  na tela e a conta não tem backup; e, num navegador de uma conta que tem
  um, o pedido da chave de recuperação. Os dois podem ficar para depois
  ("Agora não"); o cartão tem os dois a partir daí. O app nativo guarda
  quais mostrou no arquivo de configuração, o web no navegador.
- O que uma restauração traz de volta aparece numa conversa aberta, sem
  recarregar.
- Ligar o backup nunca ficou atrás da opção que ligar a criptografia teve no
  web até o nativo 0.11.0: um backup serve a quem já tem conversas
  criptografadas.
- **A chave da conta na tela.** O número de segurança de cada pessoa diz o
  que cobre: todos os aparelhos dela (vem da chave da conta) ou os aparelhos
  dela na conversa (um aparelho novo muda o número). Num aparelho que fica
  de fora até a chave de recuperação ser digitada, o pedido da chave diz
  isso, e uma mensagem criptografada que ele não consegue ler manda abrir o
  backup, em vez de "enviada antes de este aparelho entrar".

### A chave da conta

- Uma chave Ed25519 derivada da chave-raiz, então todo aparelho que abre o
  backup tem a mesma. A metade pública vai para o servidor.
- A chave de assinatura de cada aparelho é **assinada pela chave da conta**.
  O servidor guarda a assinatura com o aparelho (o registro do aparelho ainda
  não tem campo para ela: um é acrescentado).
- Os apps das outras pessoas, para quem tem chave da conta, só aceitam os
  aparelhos dessa pessoa com assinatura válida. Um aparelho inventado pelo
  servidor não tem: é removido com um aviso, como um não listado hoje.
- **Os números de segurança usam a chave da conta** de quem tem uma, e o
  conjunto de aparelhos de quem não tem. Quando alguém liga o backup, o número
  dessa pessoa muda uma vez; quem a tinha verificado vê "mudou" e compara de
  novo. Depois disso, aparelhos novos dela não o mudam mais.
- Um aparelho novo se assina depois que a pessoa digita a chave de
  recuperação. Até lá, os outros veem um aparelho sem assinatura de alguém
  que tem chave da conta: **(decidido: fica fora)** se ele fica fora das conversas até
  ser assinado (mais seguro, mas um aparelho novo não lê nada até a chave ser
  digitada) ou entra com uma linha de aviso.

### A chave da conta, em detalhe

Construída na crate compartilhada (`dissonance_e2ee::account`), com casos em
`design/e2ee/account.json` e uma segunda implementação em Node puro que
concorda com eles byte a byte. A parte do servidor (seção 14) e a do motor
estão construídas como abaixo; um aparelho sem a assinatura é removido com a
linha de aparelho que não deveria estar ali (problema `unsigned`), e um app
que tenta criptografar uma conversa num aparelho ainda não assinado ouve que
precisa abrir o backup antes.

- **A chave.** Ed25519 (RFC 8032), com a semente de 32 bytes
  HKDF-SHA256(salt `dissonance-e2ee backup v1`, a chave-raiz, info
  `account`). Uma chave de recuperação nova mantém a chave-raiz, então mantém
  a chave da conta. Desligar o backup apaga a chave da conta junto; um backup
  novo tem chave-raiz nova, e portanto chave da conta nova.
- **A assinatura de um aparelho.** Ed25519 pela chave da conta sobre
  `dissonance-e2ee device v1`, um byte zero, depois o id da conta, o id do
  aparelho e a chave de assinatura MLS do aparelho, cada um precedido do seu
  tamanho (2 bytes, big endian). Ela prende a chave àquele aparelho daquela
  conta. Conferida com as regras estritas do Ed25519.
- **O número de segurança** de quem tem chave da conta é a construção da
  seção 6 sobre essa única chave, com versão 1 na entrada em vez de 0, então
  nunca é o número de um conjunto de aparelhos.
- **Quem assina.** O aparelho que liga o backup assina a si mesmo e os
  outros aparelhos da pessoa que estão nos grupos dele naquele momento (ele
  já confiava neles). Um aparelho que abre o backup com a chave de
  recuperação assina a si mesmo. Um aparelho cuja conta tem chave da conta e
  que não se assinou (o backup está trancado nele) não entra em nenhum grupo
  até se assinar: os outros o removeriam.
- **Os apps dos outros**, para quem tem chave da conta, só acrescentam
  aparelhos com assinatura válida, e removem de um grupo um que não tem (uma
  linha na conversa avisa, como para um aparelho que o servidor não lista).
  Quando a chave da conta de alguém muda, quem a tinha verificado é avisado,
  como hoje quando os aparelhos mudam.
- **Uma chave da conta que muda ou some é sempre avisada.** Que alguém *tem*
  chave da conta é a palavra do servidor: é ele quem lista as chaves. Um app
  lembra a chave que viu para cada pessoa, e quando a lista depois mostra
  outra, ou nenhuma, a conversa ganha uma linha sobre isso
  (`AccountKeyChanged`: "A chave que confirma os aparelhos de Ana mudou ou
  foi removida. Confirme com a pessoa."), para todo mundo, não só para quem
  comparou números (esses recebem a linha do número de segurança). A linha
  vai, uma vez, para toda conversa criptografada com essa pessoa em que o
  aparelho está, não só para aquela em que a mudança foi vista: é o servidor
  quem escolhe qual conversa é conferida primeiro, e o aparelho que ele põe
  pode entrar em outra. É a cara
  de quem desligou o backup ou fez um novo, e também o que um servidor faz
  antes de pôr um aparelho dele no nome de alguém: o app não consegue
  distinguir os dois, então nunca deixa passar sem dizer.
- **Nada é enviado a um grupo que mudou antes de ele ser conferido.** Um
  commit é aplicado quando é lido, e a conferência de quem está no grupo vem
  logo depois. Se essa conferência falha (o servidor não respondeu), a
  conversa fica marcada, e o app não envia nada para ela até uma conferência
  terminar: um aparelho que não deveria estar ali é removido antes de a
  próxima mensagem ser cifrada para o grupo. A marca não é salva, então
  depois que o app abre de novo toda conversa conta como marcada até a
  primeira conferência dela terminar; uma conferência que falhou antes de
  reiniciar ainda segura a próxima mensagem.
- **O servidor** guarda a chave pública da conta com o backup
  (`PUT /api/e2ee/backup` recebe `accountKey`) e a assinatura de cada
  aparelho com o aparelho (uma rota recebe assinaturas da conta da sessão e
  as confere com a chave da conta); a lista de aparelhos de uma conversa dá
  as duas. Ele não consegue fazer uma assinatura, então não consegue
  acrescentar um aparelho seu sob uma chave que os outros conhecem; pode
  omitir assinaturas, o que deixa um aparelho de fora mas não acrescenta
  nenhum.
- **O que isto não impede.** Um servidor pode parar de listar a chave da
  conta de alguém (ou listar uma dele, com assinaturas feitas por ela) e
  então pôr um aparelho no nome dessa pessoa. Os apps dos outros dizem que a
  chave mudou antes de esse aparelho aparecer, ou junto; não o deixam de
  fora, porque uma mudança honesta parece igual para eles. Um app a quem o
  servidor ainda mostra a chave de verdade (da própria pessoa, ou de
  qualquer outra) remove esse aparelho quando olha de novo; um a quem o
  servidor também mente não remove, nem o da própria pessoa: ele lê a mesma
  lista. Fechar isso exige que uma troca de chave da conta seja atestada por
  um aparelho em que os outros já confiam (uma mensagem dentro do grupo, ou
  uma assinatura pela chave antiga): não está construído, e é uma das coisas
  a decidir com a revisão externa.

### Servidor

- `GET/PUT /api/e2ee/backup`: se a conta tem backup, a chave-raiz embrulhada
  e seus parâmetros, a chave pública da conta. Desligar o backup apaga tudo.
- `POST /api/e2ee/backup/records` (um lote) e `GET
  /api/e2ee/backup/records?after=<cursor>` (páginas): registros opacos, com um
  tamanho máximo cada, guardados por conta.
- O registro de aparelho aceita, opcionalmente, a assinatura da chave da
  conta.
- O servidor fica sabendo quantos registros uma conta tem, o tamanho e quando
  são gravados: o mesmo que já vê das mensagens. Nunca vê a chave de
  recuperação, a chave-raiz ou o conteúdo de um registro.

### O que foi decidido (2026-11-15: as recomendações)

1. Backup ligado por padrão depois da primeira conversa criptografada, com a
   chave de recuperação mostrada nesse momento, ou só quando a pessoa ligar
   nas configurações. Recomendação: oferecido uma vez, com a chave mostrada,
   e sempre disponível nas configurações.
2. Um aparelho novo de quem tem chave da conta, antes de ser assinado: fica
   fora (recomendado) ou entra com aviso.
3. Ordem: primeiro o backup (histórico em aparelhos novos), depois a chave da
   conta, em duas séries de pull requests. Recomendação: nessa ordem. O
   backup é útil sozinho, e a chave da conta se apoia na chave-raiz dele.
4. Um limite por conta para o tamanho do backup (o servidor guarda), e se
   registros antigos expiram. Recomendação: nenhum expira; o limite é a mesma
   ideia dos uploads, definido por quem opera o servidor.

### Trabalho, depois de decidido

1. Crate compartilhada: chave de recuperação (codificação, derivação,
   embrulho), registros, casos em `design/e2ee/`, e a parte do motor (enviar
   depois de gravar, restaurar).
2. Servidor: as rotas do backup e a assinatura nos aparelhos.
3. Nativo e web: a tela de configurações (ligar, mostrar a chave, gerar uma
   nova, desligar) e a restauração num aparelho novo.
4. A chave da conta: assinar aparelhos, conferir assinaturas, números de
   segurança pela chave da conta.

### Fora disto

- O QR code do número de segurança (seção 6). Em computadores ele exigiria
  apontar uma webcam para outra tela; é mais útil com um app de celular.
  Fica para quando houver um.

## 16. Chamadas em conversas criptografadas (passo 10)

**Situação:** decidido em 2026-11-15, com as recomendações do fim: apps que
não criptografam chamadas não recebem token para uma chamada numa conversa
criptografada; toda chamada assim é criptografada, sem opção de desligar; a
chamada mostra o cadeado. **Construído:** o exportador e a chave da chamada
na crate compartilhada (`Engine::call_key`, `call_key_if_encrypted`), a
recusa do servidor (`409 update_required` sem `{"e2ee": "mls1"}`) e os dois
apps: a chave no índice da sua época, acompanhada durante a chamada (o app
nativo confere o grupo a cada 2 segundos; o web quando o motor lê uma
mudança). Os canais de voz continuam com o modo de senha (o web também
tem); isto é sobre chamadas dentro de uma mensagem direta ou grupo
criptografado de ponta a ponta. Hoje as chamadas são entre duas pessoas:
grupos ainda não têm.

### Para que serve

Hoje uma chamada numa conversa criptografada não é criptografada de ponta a
ponta: o áudio e o vídeo passam pelo LiveKit como são, e quem o opera poderia
ouvir. O grupo da conversa já dá a cada aparelho das pessoas dela um segredo
em comum, então a chamada pode ser criptografada com ele, sem digitar nada.

### Chaves

- **A chave da chamada** é um segredo exportado do grupo MLS da conversa
  (RFC 9420 §8.5): `export_secret("dissonance call v1", id da conversa,
  32 bytes)`, da época atual do grupo. Todo aparelho do grupo calcula a
  mesma; ninguém mais consegue, nem o servidor.
- **No LiveKit** ela entra como chave compartilhada, escrita em base64,
  então os dois SDKs derivam a chave dos quadros como já fazem para senhas
  (PBKDF2, a derivação que o app nativo e o web compartilham).
- **Quando o grupo muda durante uma chamada** (um aparelho entra ou sai), a
  época muda e a chave também. Cada app põe a chave nova num índice novo do
  chaveiro do LiveKit (a época módulo o tamanho dele, 16) e passa a enviar
  com ela; cada quadro diz com que índice foi feito, então um aparelho ainda
  na chave antiga continua decifrando até se atualizar. Um aparelho que saiu
  do grupo não recebe a chave seguinte: para de ouvir a chamada.

### O que protege, e o que não

- Áudio, vídeo, transmissões de tela e chat da chamada, como com senha.
- Não quem está na chamada, quando, nem por quanto tempo: o servidor vê
  isso, como hoje.
- Os números de segurança (seção 6) valem para as chamadas também: a chave
  vem do mesmo grupo das mensagens.

### Apps que não sabem fazer isso

Um app de antes disto entraria sem criptografia: não ouviria nada, e os
outros não ouviriam nada dele. Dois caminhos:

1. O servidor só dá o token de chamada numa conversa criptografada a um app
   que diz que criptografa chamadas (o pedido do token diz isso), e os
   outros veem "atualize para entrar nesta chamada".
2. Apps antigos entram mesmo assim, e a chamada mostra "sem criptografia"
   ao lado deles, como os canais de voz fazem quando a senha não bate.

### Decisões (2026-11-15: as recomendações)

1. Apps antigos: **(recomendado) 1**, recusar o token, ou 2.
2. Toda chamada numa conversa criptografada é criptografada, sem opção de
   desligar: **(recomendado) sim**. Uma opção seria mais uma coisa para
   explicar, e a conversa já escolheu a criptografia.
3. A chamada mostra que é criptografada como os canais de voz (o cadeado no
   cabeçalho): **(recomendado) sim**.

### Trabalho, depois de decidido

1. Crate compartilhada: o exportador no `Device`, o `call_key` do motor,
   casos.
2. Servidor: o pedido do token de chamada diz se o app criptografa chamadas
   (se for a decisão 1).
3. Nativo e web: entrar com a chave, trocá-la quando a época muda, o cadeado
   na chamada, "atualize para entrar" para apps antigos.
4. Teste: dois apps nativos numa chamada (o web não conecta mídia no
   navegador sem tela desta máquina), e um web e um nativo à mão.
