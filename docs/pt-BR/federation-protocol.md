# Protocolo de federação: especificação (versão 1)

[English](../federation-protocol.md) · **Português (Brasil)**

Isto é o que uma instância precisa fazer para federar com instâncias do
Dissonance: os pedidos entre instâncias, os corpos e as respostas deles, e o
que cada lado confere. O [federation.md](federation.md) é o desenho (por que
funciona assim, o que foi considerado); esta página é o contrato. Onde os
dois diferem, esta página diz o que roda.

**Situação: experimental.** A federação vem desligada (`FEDERATION=off`) até
uma revisão independente (federation.md, seção 15, passo 10). A versão 1
ainda pode mudar antes dessa revisão.

"Precisa" e "não pode" são requisitos; "deveria" é uma recomendação forte.
Os casos em `design/federation/` (seção 14) fazem parte da especificação:
uma implementação que discorda deles está errada.

## 1. Convenções

- **Transporte.** Só HTTPS, para `https://<domínio>` (porta 443, ou a porta
  que está no domínio). Os corpos são JSON em UTF-8
  (`Content-Type: application/json`), menos os downloads de arquivos da
  seção 8.6. Os nomes dos campos são em camelCase.
- **Erros** são `{"error": "<código>"}` com o status que a seção diz. Quem
  recebe não pode repetir num erro o que recebeu.
- **Bytes** nos corpos (texto cifrado, informação do grupo, boas-vindas,
  pacotes de chave, chaves de aparelho) vão em base64 padrão, com
  preenchimento. Chaves do cartão, assinaturas de chave e tokens vão em
  base64url sem preenchimento.
- **Ids** de contas, conversas, mensagens, aparelhos e uploads são UUIDs em
  minúsculas. Uma conta é sempre nomeada pelo id dela **na instância de
  origem**.
- **Horários** nos corpos são ISO 8601 em UTC; em assinaturas e tokens,
  segundos Unix.
- **Domínios** são normalizados: minúsculas, sem esquema, sem caminho, sem
  ponto no fim; porta só quando não é 443 (8443 é a única outra que
  produção aceita). O domínio de uma instância nunca pode mudar depois que
  ela federa.
- **Uma pessoa** é descrita como
  `{"id", "username", "displayName", "avatar"}`: o id e o nome de usuário
  dela na origem (`[a-z0-9_.]{3,32}`, sem `@domínio`), um nome de exibição
  (no máximo 100 caracteres) e `avatar`, um endereço `https` no `/uploads/`
  da própria origem, ou `null`. Onde um corpo pode citar pessoas de várias
  instâncias ele acrescenta `"domain"` (uma **referência**, "ref" abaixo).

## 2. O cartão da instância

`GET https://<domínio>/api/federation/instance`, sem assinatura, público.
404 enquanto a federação está desligada.

```json
{
  "protocol": "dissonance-federation",
  "versions": [1],
  "domain": "a.example",
  "name": "Casa da Ana",
  "web": "https://www.a.example",
  "keys": [
    {"id": "Pq5Od1P8tqCA", "publicKey": "<32 bytes, base64url>", "createdAt": "…",
     "retiredAt": null, "signedBy": {"key": "<id da chave anterior>", "signature": "…"}}
  ],
  "accepts": {"guests": true, "friends": true, "dm": ["direct", "group"]},
  "software": {"name": "dissonance", "version": "…", "source": "https://…"}
}
```

- `domain` precisa ser igual ao domínio de onde o cartão foi lido.
- `web`: a origem do app web da instância. As outras instâncias deixam
  páginas dessa origem chamá-las com o token de uma sessão de convidado,
  nunca com cookies (federation.md, seção 7.4).
- `keys`: a chave atual e as aposentadas nos últimos 7 dias.
- `accepts`: o que a instância aceita das outras. Informativo: todo pedido
  continua sendo conferido.

## 3. Chaves

- Ed25519. O **id** de uma chave são os 12 primeiros caracteres do base64url
  do SHA-256 da chave pública de 32 bytes. A **impressão digital**, para
  pessoas compararem, é o SHA-256 em hexadecimal minúsculo, em grupos de
  quatro.
- **Primeiro contato.** Uma instância aprende as chaves de um par lendo o
  cartão dele por HTTPS, ou as confere com uma impressão digital que a
  equipe colou ao adicionar o par. Com impressão digital, só essa chave e as
  que ela assinou (veja a troca, abaixo) são lembradas; outras chaves do
  mesmo cartão não.
- **Troca.** Uma chave nova é assinada pela que ela substitui, sobre:

  ```
  "dissonance-federation key v1" || 0x00 || uint16_be(len(domínio)) || domínio || chave_pública_nova
  ```

  e listada com `signedBy`. A chave antiga fica no cartão, aposentada, por 7
  dias. Quem recebe só aceita uma chave nova quando uma chave que já lembra a
  assinou.
- **Uma chave que muda de qualquer outro jeito** pausa o par
  (`key_changed`): nenhum pedido dele é aceito até a equipe de quem recebe
  confiar na chave nova. É uma reinstalação ou um ataque, e uma pessoa
  decide qual.
- Quem recebe e encontra um id de chave desconhecido lê o cartão de novo, no
  máximo a cada 10 segundos por par, e no máximo 30 vezes por minuto para
  pedidos vindos de um mesmo endereço IP.

## 4. Pedidos assinados

Todo pedido em `/api/federation/v1/` é assinado com HTTP Message Signatures
([RFC 9421](https://www.rfc-editor.org/rfc/rfc9421)), exatamente assim:

```
Content-Digest: sha-256=:<base64 do SHA-256 do corpo>:
Signature-Input: sig1=("@method" "@target-uri" "content-digest");created=<segundos unix>;nonce="<16–64 ASCII visíveis>";keyid="<domínio>#<id da chave>";alg="ed25519"
Signature: sig1=:<base64 da assinatura Ed25519>:
```

- Um pedido sem corpo assina o digest de um corpo vazio.
- `@target-uri` é `https://<domínio de quem recebe><caminho>[?<query>]`. Quem
  recebe o remonta a partir do **próprio domínio**, nunca do cabeçalho
  `Host`.
- A base da assinatura (RFC 9421, seção 2.5) são quatro linhas unidas por
  `\n`, sem quebra de linha no fim:

  ```
  "@method": POST
  "@target-uri": https://b.example/api/federation/v1/inbox
  "content-digest": sha-256=:…:
  "@signature-params": ("@method" "@target-uri" "content-digest");created=…;nonce="…";keyid="a.example#…";alg="ed25519"
  ```

- O rótulo é `sig1`; uma assinatura só; exatamente estes três componentes e
  estes quatro parâmetros, nesta ordem. Qualquer outra coisa é recusada, não
  adivinhada.

Quem recebe confere, nesta ordem, e responde a primeira falha:

| Conferência | Recusa |
| --- | --- |
| Os cabeçalhos se leem como acima | 401 `missing_signature` / `bad_signature_input` / `bad_signature` |
| O domínio do `keyid` está normalizado e não é o de quem recebe | 401 `bad_key_id` / 403 `self` |
| Quem recebe fala com esse domínio (modo, nem pausado nem bloqueado) | 403 `not_allowed` |
| O id da chave é uma chave desse domínio que quem recebe lembra, ou aprende agora pelo cartão (seção 3), dentro do limite por endereço IP | 401 `unknown_key`; 429 `rate_limited` |
| `Content-Digest` é o digest do corpo recebido | 401 `digest_mismatch` |
| `created` está no máximo 60 s à frente e tem no máximo 300 s | 401 `from_the_future` / `expired` |
| A assinatura confere | 401 `bad_signature` |
| O nonce nunca foi visto daquele domínio (guardado por pelo menos 5 minutos) | 401 `replayed` |
| Dentro do limite do par (600 pedidos por minuto) | 429 `rate_limited`, `Retry-After` |

- O limite do par só conta um pedido cuja assinatura confere: ninguém mais
  consegue gastá-lo em nome do par.
- Por que uma chave não foi obtida (cartão fora do ar, endereço privado,
  chave trocada…) nunca é dito a quem chamou: a resposta é `unknown_key`.
  Quem recebe guarda o motivo para a equipe.

As respostas não são assinadas: o TLS as protege. Quem mandou um pedido é o
domínio do `keyid` dele, escrito `domain` abaixo.

## 5. A caixa de entrada

O que precisa chegar é enfileirado por quem manda e entregue em
`POST /api/federation/v1/inbox`:

```json
{"id": "<id único, 1–64 caracteres>", "kind": "<tipo>", "body": {…}, "at": "<quando foi enfileirado>"}
```

- **200** `{"ok": true, "duplicate": false}`: feito. Quem recebe lembra os
  ids dos itens por 8 dias; o mesmo id de novo responde `duplicate: true` e
  não muda nada.
- **422** `{"error": …}` (`unknown_kind`, `invalid`, `not_found`, …): recusado
  pelo que é. Quem manda não pode mandar de novo.
- **Regras de quem manda.** Para cada par, os itens vão um de cada vez, na
  ordem em que foram enfileirados: um item espera o anterior para o mesmo par
  ser entregue. Depois de erro de rede, 5xx, 401, 403, 404, 408, 425 ou 429,
  ele espera 10 s, depois 20, 40… até uma hora, e tenta de novo; depois de 7
  dias desiste e marca o par como inalcançável.

| Tipo | Corpo | Seção |
| --- | --- | --- |
| `ping` | `{}` | (teste de quem administra) |
| `guest.revoke` | `{"account"}` | 6 |
| `friend.request`, `friend.accept`, `friend.remove` | veja a seção 7 | 7 |
| `dm.state`, `dm.event`, `dm.welcome` | veja a seção 8.2 | 8.2 |
| `dm.message` | `{"conversation", "message", "action"}` | 8.5 |
| `dm.group` | veja a seção 8.7 | 8.7 |

Digitação, status, estados de chamada, notificações e os pedidos das seções
6 a 11 **não** são enfileirados: vão uma vez.

## 6. Convidados

Uma pessoa entra num servidor de outra instância com a conta que já tem
(federation.md, seção 7).

**Na origem.** O app dela pede `POST /api/federation/identity-token`
`{"audience": "<domínio, ou o host do app web dele>"}` (com a sessão dela) e
recebe `{"token", "expiresAt", "domain", "web"}`. O token é um JWT:

- cabeçalho `{"alg": "EdDSA", "typ": "JWT", "kid": "<id da chave da origem>"}`;
- claims `iss` (domínio de origem), `aud` (o domínio visitado), `sub` (id da
  conta), `use: "guest"`, `jti` (16–64 caracteres, uso único), `iat`, `exp`
  (a origem emite com 120 s; quem recebe recusa mais de 300 s), `username`,
  `displayName`, `avatar`;
- assinado com a chave da instância de origem, sobre
  `base64url(cabeçalho) "." base64url(claims)`.

A origem lembra para quais instâncias deu tokens: a lista de instâncias
conectadas das pessoas dela (`GET /api/federation/connections`) e para onde
mandar `guest.revoke`. Uma pessoa recebe no máximo 30 tokens por minuto.

**Na instância visitada.** O app manda `POST /api/federation/guest-session`
`{"token"}`, sem assinatura (limitado por endereço IP). A instância confere:
se aceita convidados; se fala com `iss`; `use`, `aud`, `exp`/`iat` (60 s de
diferença de relógio), os formatos das claims; a assinatura com a chave que
`kid` nomeia; se `jti` nunca foi usado. Aí encontra ou cria a conta de
convidado da pessoa (nome de usuário `<username>@<iss>`) e responde
`{"token", "expiresAt", "user": {"id", "username", "displayName", "avatarUrl", "homeDomain"}, "homeWeb"}`.
A sessão dura 24 horas, é usada só como `Authorization: Bearer` (nunca um
cookie) e se renova pela origem do mesmo jeito. Ela só vale enquanto a
instância visitada aceita convidados de `iss`: bloquear, pausar ou remover
esse par, a chave dele mudar sem assinatura, ou a federação ser desligada a
encerra, e ela é conferida de novo a cada pedido.

Recusas: 404 `not_accepting`; 403 `not_allowed` / `suspended` /
`key_changed`; 401 `invalid` / `wrong_audience` / `expired` /
`from_the_future` / `bad_signature` / `replayed`; 429 `rate_limited`.

**`guest.revoke`** `{"account": "<id na origem>"}`: a origem encerrou as
sessões daquela pessoa (suspensa, acesso revogado, saiu de todos os
lugares); a instância visitada encerra as sessões do convidado. Sem isso uma
sessão de convidado ainda termina em até 24 horas.

Uma conta de convidado não pode, na instância visitada: criar nem ser dona de
servidores, fazer amizades, abrir mensagens diretas (nem entrar nos tópicos
de socket delas), nem chegar ao painel de administração.

## 7. Amizades

- `GET /api/federation/v1/users/:username`: a pessoa (seção 1) quando alguém
  de quem recebe tem esse nome de usuário, aceita pedidos de amizade de
  outras instâncias e não está suspenso; senão 404.
- `friend.request` `{"from": pessoa, "to": "<id em quem recebe>"}`. Se a
  pessoa de quem recebe já tinha pedido a de quem manda, quem recebe aceita
  na hora e responde com um `friend.accept`. No máximo 5 por hora de uma
  instância para uma pessoa, contados antes de guardar qualquer coisa.
- `friend.accept` `{"from": pessoa, "to"}`: quem recebe só aceita um pedido
  que a própria pessoa (`to`) fez para `from`, e nunca enquanto uma tiver
  bloqueado a outra. `friend.remove` `{"from": {"id"}, "to"}`.
- Quem recebe guarda a pessoa da outra instância como um **cartão**: uma
  linha de conta com o domínio e o id de origem dela, nome de usuário
  `<username>@<domínio>`, sem senha.

## 8. Conversas entre instâncias

Conversas a dois e grupos com pessoas de várias instâncias, sempre com
criptografia de ponta a ponta (federation.md, seção 9; e2ee.md).

- **Hub e seguidoras.** A instância de quem criou a conversa é o **hub**
  dela. Ele numera a sequência da conversa, guarda a informação do grupo e as
  boas-vindas, e decide apagamentos, fixações, quem está no grupo e
  chamadas. Toda outra instância com alguém na conversa é uma **seguidora**:
  guarda uma cópia com os mesmos ids e números, os apps das pessoas dela
  falam só com ela, e ela fala só com o hub. Duas seguidoras nunca se falam.
- **Nomes no grupo.** Dentro de uma conversa as pessoas são nomeadas como o
  hub as nomeia: as do próprio hub pelo id, todas as outras como
  `id@domínio`. A credencial MLS de um aparelho é `user/device` ou
  `user@domain/device`, conforme o caso. Cada aparelho publica um segundo
  conjunto de pacotes de chave cuja credencial leva o próprio domínio, para
  conversas hospedadas em outro lugar.
- **Quem fala por quem.** Num pedido para o hub, `as` precisa ser alguém da
  instância que manda e que está na conversa. Num pedido para uma seguidora,
  só o hub dela fala. Um par sem ninguém numa conversa recebe 404 para ela.
- **O que um hub pode citar.** As pessoas que um item, uma chamada ou uma
  linha do grupo citam precisam estar naquela conversa; uma seguidora ignora
  qualquer outra (a mensagem de um item de alguém que não está nela, nem
  mandou um item antes, não é guardada).
- **Cartões.** Quem recebe só atualiza o cartão de uma pessoa (nomes,
  foto) a partir da instância da própria pessoa. Um hub que cita alguém de
  uma terceira instância pode criar o cartão dela, nunca mudá-lo; e um cartão
  criado assim nunca toma o nome de usuário que o cartão da origem teria
  (`<username>@<domínio>`): o da origem toma, e o outro é renomeado para o
  lado.

### 8.1 Abrindo

- A dois: `POST /api/federation/v1/dm`
  `{"conversation": "<id novo>", "from": pessoa, "to": "<id em quem recebe>"}`.
  A pessoa de quem recebe precisa ser amiga de `from`. **201**
  `{"conversation"}`; **409** `{"error": "exists", "conversation"}` (elas já
  têm uma); **403** `not_friends`; 404. O hub só cria a conversa depois de um
  201.
- Um grupo: a mesma rota com
  `{"conversation", "kind": "group", "from": ref, "group": {"name", "owner": ref, "members": [ref…]}}`.
  Quem recebe guarda, das próprias pessoas, só as que são amigas de `from`;
  sem nenhuma, 403 `not_friends`. Quando `from` é de uma terceira instância
  (nem a do hub, nem a de quem recebe), o corpo leva também `signed`, e só
  ficam as pessoas que ele cita (seção 8.7). O hub só cria o grupo quando
  toda instância com alguém nele respondeu 201.

### 8.2 A sequência

- `dm.state` `{"conversation", "state"}`: a criptografia foi ligada ou
  reiniciada. `state` é
  `{"protocol": "mls1", "generation", "group": "<conversa>:<geração>", "epoch", "seq", "since", "groupInfo"}`.
- `dm.event` `{"conversation", "event", "state"}`: um item que o hub aceitou.
  `event` é
  `{"seq", "generation", "kind", "epoch", "data", "sender": {"domain", "id"}, "senderDevice", "messageId", "message"}`.
  `kind` é `message`, `edit`, `proposal` ou `commit`. `message` (num item
  `message`) é
  `{"id", "replyToId", "insertedAt", "editedAt", "deleted", "pinned", "files": [{"size"}]}`,
  como a mensagem está quando o item é entregue.
- O `messageId` de um item, ou a mensagem de um item `edit`, precisa ser uma
  mensagem daquela conversa: um id que outra conversa já tem é guardado como
  o item sem mensagem, e aquela outra mensagem nunca é tocada.
- Uma seguidora só guarda o item *n* depois do *n − 1*. Num buraco ela pede
  `GET /api/federation/v1/dm/:id/events?after=<seq>` →
  `{"events": […], "hasMore", "state"}` (páginas de 200).
- `dm.welcome` `{"conversation", "generation", "seq", "device", "welcome"}`:
  um aparelho de quem recebe foi adicionado ao grupo; quem recebe guarda as
  boas-vindas para aquele aparelho.

### 8.3 Mandando de uma seguidora

`POST /api/federation/v1/dm/:id/events` para o hub:

```json
{"as", "device", "kind", "generation", "epoch", "data",
 "replyToId", "messageId", "groupInfo", "welcome", "devices", "attachments"}
```

- `device` precisa ser um aparelho de `as` (o hub lê de novo a lista de
  aparelhos da pessoa uma vez se não o conhece). `attachments` são caminhos
  no hub, da seção 8.6.
- **201** `{"event", "state"}`: numerado. A seguidora o guarda como qualquer
  `dm.event`.
- **409** `{"error": "wrong_epoch", "state"}`: não foi feito na época atual;
  o app se atualiza e tenta de novo. 409 `not_encrypted`.
- **403** `not_friends` / `not_author`; **422** `unknown_devices` /
  `invalid`; **429** `{"error": "rate_limited", "retry_after"}`; 404.
- Só as pessoas do hub ligam a criptografia ou reiniciam um grupo.

### 8.4 Aparelhos e pacotes de chave

- `GET /api/federation/v1/e2ee/devices?user=<id na origem>&domain=<origem>&conversation=<id>`
  → `{"devices": [{"device", "signatureKey", "accountSignature"}], "accountKey", "signed"}`.
  Sem `domain`, ou com o de quem recebe, é uma das pessoas de quem recebe. O
  hub pergunta à origem de cada pessoa; uma seguidora pergunta ao hub sobre
  todos que não são dela. Um hub responde sobre a pessoa de uma terceira
  instância com o que espelhou da origem dela, com o `signed` da origem sem
  mudança.
- **`signed`** é a lista como a origem da pessoa a assinou:
  `{"list": "<bytes em base64url>", "key": "<id da chave>", "signature": "<base64url>"}`.
  Os bytes são o JSON
  `{"v": 1, "domain", "user", "accountKey", "devices": [...], "at": <segundos unix>}`,
  com os aparelhos em ordem de id, e a assinatura, com a chave da instância
  de origem, é sobre

  ```
  "dissonance-federation devices v1" || 0x00 || bytes
  ```

  Uma instância que lê alguém **por um hub** só pode aceitar o que `signed`
  diz: feito por uma chave da origem daquela pessoa (uma que ela lembra, ou
  lida do cartão da origem por HTTPS), sobre aquele `domain` e `user`, com
  `at` de no máximo um dia e no máximo 60 s à frente. Sem um `signed` válido
  ela fica com o que tinha. Lendo da própria origem da pessoa, a resposta
  basta (TLS). Assim um hub não consegue inventar um aparelho nem uma chave
  de conta para alguém de outra instância; uma instância ainda pode mentir
  sobre as próprias pessoas, e é isso que a chave da conta e os números de
  segurança pegam (e2ee.md, seções 6 e 15).
- `POST /api/federation/v1/e2ee/key-packages`
  `{"conversation", "devices": [ids]}` →
  `{"keyPackages": [{"device", "keyPackage", "lastResort"}]}`. Uma instância
  dá os pacotes dos próprios aparelhos, do conjunto cuja credencial serve
  para a conversa (seção 8). Um hub também dá os de uma terceira instância,
  pedidos à origem deles. No máximo 300 por minuto por par, e 10 por minuto
  para um aparelho: um aparelho pedido mais vezes não dá nenhum por um
  tempo.

### 8.5 Apagando e fixando

- `POST /api/federation/v1/dm/:id/messages/:message_id`
  `{"as", "action": "delete" | "pin" | "unpin"}` para o hub → 200
  `{"ok": true}`, 403 `not_author` (só o autor apaga uma mensagem), 404. A
  seguidora faz a mudança quando o hub concorda.
- `dm.message` `{"conversation", "message", "action"}`: o hub fez; vai para
  todas as seguidoras menos a que pediu. Apagar descarta o texto cifrado e os
  arquivos da mensagem.

### 8.6 Arquivos

Os arquivos são selados pelos apps (e2ee.md, seção 7); nenhuma instância
consegue lê-los.

- **Para o hub.** Antes de repassar uma mensagem com arquivos, a seguidora
  os oferece: `POST /api/federation/v1/dm/:id/files`
  `{"as", "files": [{"id": "<id do upload>", "size"}]}` (de 1 a 10, cada um
  no máximo do limite de upload). O hub busca cada um,
  `GET /api/federation/v1/dm/:id/uploads/:upload_id` na seguidora, que só
  serve um upload para o hub a quem o ofereceu, por 10 minutos. O hub guarda
  exatamente o tamanho oferecido e responde **200** `{"paths": […]}`, os
  caminhos dele na mesma ordem. 403 `not_friends`, 422 `invalid`, 429, 502
  `unreachable`.
- **Para as seguidoras.** Um item lista os arquivos da mensagem pelo
  tamanho. Uma seguidora os busca antes de guardar o item:
  `GET /api/federation/v1/dm/:id/messages/:message_id/files/:index` → os
  bytes (`application/octet-stream`), 404 para uma mensagem apagada. No
  máximo o tamanho listado, em até 5 minutos. Um arquivo que ela não consegue
  buscar segura o item, e os seguintes, até conseguir.
- No máximo 300 arquivos por hora em cada sentido por par: o que uma
  seguidora oferece ao hub, e o que um hub faz uma seguidora buscar.
- Cada instância serve a própria cópia às próprias pessoas, com os próprios
  links.

### 8.7 Grupos

- `dm.group` `{"conversation", "group": {"name", "owner": ref, "members": [ref…]}, "by": ref, "line"}`
  depois de qualquer mudança: o grupo inteiro, quem fez a mudança, e a linha
  que ela deixou (`{"id", "kind", "author": ref, "meta", "insertedAt"}`,
  `kind` um de `member_added`, `member_removed`, `member_left`, `renamed`).
  Vai também para a instância de quem saiu, e `"members": []` diz a uma
  instância para descartar a cópia dela. Uma seguidora só guarda uma pessoa
  dela recém-adicionada quando ela é amiga de `by` (`from` na seção 8.1), e
  `by` precisa ser um dos membros do grupo, de outra instância que não a
  seguidora: as pessoas da própria seguidora só mudam um grupo por ela. O
  `author` da linha precisa estar no grupo (ou ter acabado de sair). As
  pessoas citadas em `meta.users` levam uma `ref`.
- **Quem adicionou quem, quando não foi alguém do hub.** Para uma pessoa do
  próprio hub, o `by` dele é tudo que existe. Para alguém de uma **terceira**
  instância não basta: um hub que soubesse de um amigo, em outro lugar, da
  pessoa da seguidora poderia citar esse amigo e pôr a pessoa em qualquer
  grupo. Por isso o `dm.group` (e o grupo da seção 8.1) leva então `signed`,
  feito pela origem de quem adicionou e repassado pelo hub sem mudar:
  `{"add": "<bytes em base64url>", "key": "<id da chave>", "signature": "<base64url>"}`.
  Os bytes são o JSON
  `{"v": 1, "domain", "by", "conversation", "users": [{"domain", "id"}…], "at": <segundos unix>}`
  (`domain` e `by`: a origem de quem adicionou e o id dela lá; `users`
  ordenado por domínio, depois id), e a assinatura, com a chave de instância
  dessa origem, é sobre

  ```
  "dissonance-federation group add v1" || 0x00 || bytes
  ```

  Uma seguidora só guarda uma pessoa dela recém-adicionada por alguém de uma
  terceira instância quando o `signed` é válido: feito por uma chave de uma
  instância com que ela fala, sobre aquele `domain`, `by` e `conversation`,
  `at` de no máximo 7 dias e uma hora (o tempo em que o hub continua
  entregando a mudança) e no máximo 60 s à frente, e citando aquela pessoa
  em `users`. Senão a pessoa fica de fora, como se não fosse amiga de `by`.

  O hub repassa o `signed` a todas as seguidoras, então uma seguidora que
  descarta a cópia (ou um hub cujo grupo acabou) lembra, por esses 7 dias e
  uma hora, o id do grupo, o hub e quem saiu. Nesse tempo ela recusa o grupo
  vindo de qualquer outra instância (404 `not_found`), e um `signed` cujo
  `at` não é posterior à saída de alguém não traz essa pessoa de volta: outra
  seguidora não consegue hospedar ali um grupo com esse id e pôr a pessoa de
  volta, nem o hub com uma declaração antiga.
- As pessoas de uma seguidora mudam o grupo por ela:
  `POST /api/federation/v1/dm/:id/group`
  `{"as", "action": "add", "users": [ref…]}` |
  `{"as", "action": "remove", "user": ref}` (a si mesma, para sair) |
  `{"as", "action": "rename", "name"}` → **200** `{"group", "line"}`. A
  seguidora confere que as pessoas que adiciona são amigas de `as`, e o hub
  confere isso para as pessoas dele; o hub aplica as regras de sempre (só
  quem é dono remove outra pessoa). Ao adicionar, a seguidora manda também o
  `signed` (acima), sobre `as` e cada pessoa de `users`; o hub o repassa, e
  recusa adicionar alguém de uma terceira instância que ele não cite (422
  `unsigned`). Da resposta, a seguidora só aceita, das próprias pessoas, as
  que `as` pediu para adicionar. 403 `not_owner` / `not_friends` /
  `not_a_member`, 404, 422 `too_many` / `nothing_to_add` / `remote` /
  `not_encrypted` / `unsigned` / `invalid`, 502 `unreachable`.
- Alguém de outra instância só entra num grupo criptografado.

### 8.8 Digitação

`POST /api/federation/v1/dm/:id/typing` `{"person": ref, "typing": true | false}`
→ 204, 404. Para o hub, de uma seguidora (só as pessoas dela); do hub para as
seguidoras (qualquer um menos as pessoas da própria seguidora). Quem manda
envia `true` no máximo a cada 3 segundos por pessoa e conversa, e `false` só
depois de um `true`. Quem recebe encerra um `true` sozinho 8 segundos depois
do último.

### 8.9 Chamadas

Só conversas a dois; o LiveKit do hub hospeda a chamada.

- `POST /api/federation/v1/dm/:id/call`
  `{"as", "action": "start" | "accept" | "join" | "decline" | "leave", "video"}`
  → **200** `{"call", "version", "voice": {"token", "url", "room", "canSpeak", "canVideo", "serverMuted"}}`
  para `start`, `accept` e `join`; 204 para as outras; 404 `no_call` /
  `not_found`; 403 `not_friends`; 422 `not_direct`. Na sala a pessoa aparece
  pelo id dela na origem. `url` precisa ser alcançável pelas outras
  instâncias.
- `call` é
  `{"conversationId", "state": "ringing" | "active" | "ended", "caller": ref, "callee": ref, "video", "startedAt", "answeredAt", "participants": [ref…], "reason"}`.
  Uma seguidora só cita pessoas da conversa, e faz um telefone tocar no
  máximo 30 vezes por minuto para um hub e 6 por minuto para uma pessoa.
- `POST /api/federation/v1/dm/:id/call-state` `{"call", "version", "line"}`
  do hub, depois de toda mudança: `version` é quando foi mandado
  (microssegundos); uma seguidora ignora um que não seja mais novo que o
  último que guardou. `line` é a linha da chamada quando ela termina.
- `GET /api/federation/v1/dm/:id/call` → `{"call", "version"}` ou 404
  `no_call`: uma seguidora que guarda uma chamada pergunta a cada 20
  segundos, e uma chamada que o hub não tem mais terminou.
- A chamada é cifrada com uma chave do grupo da conversa (e2ee.md, seção
  16): o LiveKit do hub vê quem está nela, não o que dizem.

## 9. Status

`POST /api/federation/v1/presence`
`{"people": [{"id", "status": "online" | "away" | "dnd" | "offline", "game": {"name", "since"} | null}], "full"}`
→ 204.

- Quem manda só avisa instâncias onde a pessoa tem amigos, e só enquanto ela
  mostra o status lá. Invisível é `offline`. `game` só para quem mostra a
  atividade de jogo.
- Mudanças vão em segundos (`full: false`); a cada minuto cada uma dessas
  instâncias recebe a lista inteira (`full: true`).
- Quem recebe só mostra o status de cartões amigos de alguém dela; uma lista
  inteira tira quem não está mais nela; uma instância calada por três
  minutos deixa as pessoas dela offline.

## 10. Notificações

`POST /api/federation/v1/notify`
`{"person": "<id em quem recebe>", "kind": "mention", "server", "serverId", "channelId"}`
→ 204, 429 `rate_limited`, 422 `invalid`.

- A instância visitada manda quando uma mensagem menciona um convidado (pelo
  nome, ou @everyone/@here) que não está usando o app lá. Nunca o texto da
  mensagem.
- A origem só notifica a pessoa quando ela ligou isso para aquela instância.
  Responde 204 de qualquer jeito. No máximo 120 por minuto de uma instância e
  10 por minuto para uma pessoa.

## 11. Denúncias

`POST /api/federation/v1/reports`
`{"report": "<id em quem manda>", "person": "<id em quem recebe>", "messageId", "reason", "messages": [cópia…]}`
→ 201 `{"report"}`, 404 (não é uma das pessoas de quem recebe), 422, 429.

- Uma equipe repassa uma denúncia sobre alguém de outra instância para a
  origem dessa pessoa. Ela não pode incluir quem denunciou, nem arquivos.
- Cada mensagem da cópia é
  `{"id", "authorId", "authorName", "content", "deleted", "editedAt", "insertedAt", "encrypted", "provided"}`
  (no máximo 50, `content` com no máximo 4000 caracteres). `authorId` e
  `authorName` só vão para pessoas de quem recebe (nunca os de quem
  denunciou, nem os de mais ninguém); `provided: true` marca um texto que o
  app de quem denunciou deu para uma mensagem cifrada.
- Quem recebe a guarda como uma denúncia sobre a pessoa dela, marcada com a
  instância que mandou, sem quem denunciou. O mesmo `report` de novo é a
  mesma denúncia. No máximo 20 por hora de uma instância.

## 12. Limites

| O quê | Limite |
| --- | --- |
| Pedidos assinados | 600 por minuto por par, contados quando a assinatura confere |
| Pedidos cuja chave precisa ser buscada antes | 30 por minuto por endereço IP |
| Corpos JSON | 1 MB |
| Uma resposta lida pelo cliente protegido | 1 MB, em até 10 s (um arquivo: o tamanho dele, em até 5 minutos) |
| Pacotes de chave | 300 por minuto por par, 10 por minuto por aparelho |
| Pedidos de amizade | 5 por hora de uma instância para uma pessoa |
| Arquivos das conversas | 300 por hora em cada sentido por par |
| Chamadas tocando um telefone | 30 por minuto por par, 6 por minuto por pessoa |
| Notificações | 120 por minuto por par, 10 por minuto por pessoa |
| Denúncias | 20 por hora por par |
| Sessões de convidado | por endereço IP, como logins |
| Idade da assinatura | 300 s para trás, 60 s à frente |
| Tokens de identidade | emitidos por 120 s, recusados acima de 300 s; 30 por minuto por pessoa |
| Listas de aparelhos por um hub | assinadas pela origem, com no máximo um dia |
| Quem adicionou quem, por um hub | assinado pela origem de quem adicionou, com no máximo 7 dias e uma hora |
| Arquivos | 10 por mensagem, cada um no máximo do limite de upload (25 MB por padrão) |
| Itens de uma conversa entregues de uma vez | 200 |
| Fila de saída | 7 dias por item, esperas de até uma hora; até 8 pares de uma vez, os vencidos primeiro |

O cliente protegido usado em todo pedido entre instâncias resolve o nome uma
vez, só se conecta a endereços públicos e não segue redirecionamentos
(security.md, seção 4).

## 13. Versões

O cartão lista as versões que uma instância fala; as rotas levam a delas
(`/api/federation/v1/`). Quem recebe precisa ignorar campos que não
conhece. Acrescentar um campo ou uma rota mantém a versão 1; tirar ou mudar
um faz a versão 2. Um tipo desconhecido na caixa de entrada é recusado com
422 `unknown_kind`.

## 14. Casos

`design/federation/` tem os casos, escritos a partir de chaves fixas por
`design/federation/cases.exs`:

- `signature.json`: duas chaves de `a.example` (a segunda, uma troca da
  primeira) e uma de `b.example`, cada uma com a semente dela; pedidos
  assinados com os cabeçalhos exatos e a base da assinatura; pedidos que
  precisam ser recusados, cada um com o motivo; a mensagem e a assinatura de
  uma troca de chave.
- `identity-token.json`: um token de identidade, o cabeçalho e as claims
  dele, e claims que precisam ser recusadas, com o motivo.
- `device-list.json`: uma lista de aparelhos assinada pela origem, os bytes
  dela e a mensagem assinada, e listas que precisam ser recusadas (outra
  pessoa, outra chave, velha demais, do futuro), com o motivo.
- `group-add.json`: quem adicionou quem a um grupo, assinado pela origem de
  quem adicionou, os bytes e a mensagem assinada, e os que precisam ser
  recusados (outra pessoa adicionando, outro grupo, outra chave, velho
  demais, do futuro), com o motivo.

O backend se confere com eles
(`backend/test/dissonance/federation_cases_test.exs`), e uma segunda
implementação, em Node, que não divide código com ele, também
(`node design/federation/check.mjs`). Uma implementação em outra linguagem
deveria fazer o mesmo.
