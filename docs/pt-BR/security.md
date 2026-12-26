# Segurança do Dissonance

[English](../security.md) · **Português (Brasil)**

O que protege o servidor e os usuários hoje, onde isso está no código e o
que precisa estar configurado em produção. Revisado em novembro de 2026.

Se mudar alguma destas regras, atualize esta página no mesmo PR.

Encontrou um problema? O [SECURITY.md](../../SECURITY.md) (em inglês) diz como avisar.

---

## 1. Contas e sessões

**Entrar**
- Usuário e senha (`/auth/password/*`). A senha é guardada com **Argon2**.
  Usuário inexistente também gasta um Argon2 (`Argon2.no_user_verify/0`), para
  o tempo de resposta não revelar quem existe.
- Google: o botão está escondido em produção (`GOOGLE_LOGIN_ENABLED` não
  definido). Uma conta Google nova segue a mesma regra de cadastro que a de
  senha.
- Contas que só tinham Google definem uma senha pelo link enviado por e-mail
  (`Dissonance.Accounts.PasswordRecovery`). O link vale 60 minutos, é de uso
  único e só o hash dele fica no banco.
- **Dois fatores** (`Dissonance.Accounts.TwoFactor`, 9.7): um app autenticador
  (TOTP, RFC 6238, códigos de 6 dígitos a cada 30 s).
  - Ligar pede a senha de novo e um primeiro código do app. Saem 10 códigos de
    reserva de uso único, guardados só como hash e mostrados uma vez.
  - O segredo fica cifrado no banco com uma chave própria, `DATA_ENCRYPTION_KEY`,
    separada do `SECRET_KEY_BASE`. Uma cópia do banco sozinha não dá os códigos.
    Para trocar a chave, a antiga vai para `DATA_ENCRYPTION_OLD_KEYS`; cada
    segredo é cifrado de novo com a atual quando é usado. Sem
    `DATA_ENCRYPTION_KEY`, vale o `SECRET_KEY_BASE`, como antes.
  - Com dois fatores ligado, todo login com senha pede o código, **também nos
    apps nativos**: eles recebem a etapa na resposta (`challenge`), já que não
    têm cookie. Um navegador que passou fica confiável por 30 dias, como depois
    do código por e-mail, e substitui esse código.
  - Cada código do app vale uma vez (o passo de 30 s aceito fica guardado), e a
    tolerância é de um passo para cada lado.
  - Desligar e gerar novos códigos de reserva pedem um código atual. O admin vê
    se está ligado, nunca o segredo.
  - Quem perdeu o celular e os códigos de reserva: um **admin** (a equipe
    `staff` não) desliga os dois fatores da conta (`DELETE
    /api/admin/users/:id/2fa`), só de contas abaixo do seu nível. A ação fica
    no log do admin e a pessoa recebe um e-mail avisando, para que um pedido
    falso não passe despercebido. Confira quem pede antes de desligar.
  - Tentativas: o mesmo limite dos códigos de login, e 5 erros encerram a etapa.
  - Um papel da equipe (staff, admin) só vai para uma conta que já tem os dois
    fatores ligados (`Accounts.set_role/3`, `platform_two_factor`). Os poderes
    do papel exigem isso de qualquer jeito, e ligar pede só a senha: uma conta
    que recebia o papel antes ficava a um passo desses poderes para quem
    tivesse a senha dela (onde não há código por e-mail, ou com acesso à caixa
    de e-mail). Contas que entraram na equipe antes disso, e uma cujos dois
    fatores um admin desligou, continuam nesse estado até ligarem.
- **Aparelho novo** (`Dissonance.Accounts.DeviceChallenge`): com a senha certa
  num aparelho que a conta não conhece, o login pede um código de 6 dígitos
  enviado por e-mail. Vale para **todo cliente**: navegador (cookie do
  aparelho), apps nativos (`device` no corpo) e qualquer outro. Antes, um
  pedido sem `Origin` e sem `device` (ex.: `curl`) entrava só com a senha.
  Apps nativos até a 0.9.0 não mandam `device` e passam a cair nessa etapa.
- **Um aparelho deixa de ser confiável** quando o acesso dele é encerrado de
  outro lugar, porque aparelho confiável mais a senha entra sem código. Cada
  sessão guarda de qual aparelho foi aberta (`sessions.device_hash`, o hash,
  nunca o segredo), e:
  - encerrar uma sessão em Configurações › Sessões esquece o aparelho dela;
  - "sair de todos os outros" esquece todos os aparelhos menos o que fez o
    pedido, inclusive os que não têm mais sessão;
  - o admin revogando o acesso, uma suspensão e a troca de senha por e-mail
    esquecem todos;
  - ligar os dois fatores esquece todos menos o aparelho onde foi ligado, para
    que um aparelho confiável por código de e-mail não pule o código do app.

  Sair do próprio navegador mantém a confiança nele. Antes, só a troca de senha
  encerrava a confiança: um aparelho desconectado de outro lugar voltava só
  com a senha, mesmo depois de ligados os dois fatores. As sessões de antes
  disso não têm aparelho registrado: encerrar uma delas não esquece o aparelho
  ("sair de todos os outros" esquece).
- Apps nativos: o login no navegador termina num código de uso único, com PKCE
  e validade de 2 minutos (`Dissonance.Accounts.NativeAuth`), trocado pelo token
  em `/auth/desktop/exchange`. O modo antigo, em que `/auth/desktop/google` sem
  parâmetros mandava o token de sessão para `dissonance://auth?token=…`, foi
  removido: qualquer app que registrasse esse esquema receberia o token.
- O app nativo de desktop não aceita token vindo de um link `dissonance://`:
  um link só traz a janela dele para a frente
  (`dissonance-core/src/single.rs`). O login termina num servidor local
  (loopback) que só responde a um pedido que o próprio app fez
  (`dissonance-core/src/login.rs`). Até a 0.25.0 ele ainda aceitava
  `dissonance://auth?token=…`, que o servidor não produz mais: qualquer página
  web conseguia pôr o app numa conta à escolha dela, encerrando a sessão que
  ele tinha e trocando a que estava salva.
- Depois do login com Google no web, o redirecionamento vai para o endereço
  configurado (`GOOGLE_REDIRECT_URI` ou `FRONTEND_URL`), nunca para o
  `X-Forwarded-Host` do pedido (que viraria um redirecionamento aberto).

**Cadastro** (`REGISTRATION`)
- `invite` (padrão): só e-mails da lista de permitidos (`allowed_emails`) ou com
  convite de conta.
- `open`: qualquer um. `closed`: ninguém.
- `SERVER_INVITE_SIGNUP=on` (desligado por padrão) faz o link de convite de um
  servidor de chat também criar conta, já dentro daquele servidor
  (`Accounts.server_invite_signup?/0`). A escolha de quem entra passa dos
  admins da instância para **quem pode criar convites em qualquer servidor**, e
  qualquer pessoa com conta pode criar um servidor. Os links que já existem
  valem, e por padrão não expiram nem têm limite de usos: um publicado
  abertamente abre a instância para todo mundo até alguém revogá-lo. Quem foi
  banido de um servidor pode voltar pelo link dele com uma conta nova. O
  convite feito por um convidado de outra instância, ou por alguém suspenso,
  não cria conta. A página do membro mostra quem o convidou. Não tem efeito com
  `closed`, na primeira conta nem na entrada pelo Google.
- **Primeira conta** (banco vazio): vira a dona da instância e precisa do
  **código de instalação** que o backend escreve no log ao subir
  (`[Accounts] No accounts yet …`), no campo do código de convite
  (`Accounts.setup_code/0`). O código é um HMAC do `SECRET_KEY_BASE`, então é o
  mesmo depois de reiniciar e não fica guardado em lugar nenhum. Sem ele, quem
  achasse uma instalação nova antes do dono ficaria com ela.
- `FIRST_ADMIN_EMAIL` entra pelo Google sem convite. Uma conta Google qualquer
  não entra mais só porque o banco está vazio: antes ela entrava como membro, e
  o dono de verdade, cadastrado depois, nunca virava dono. No modo `open` isso
  só passou a valer agora: ali a primeira conta Google ainda entrava. Um e-mail
  da lista de permitidos entra, porque um admin (ou quem opera) o pôs ali.

**Sessões**
- Token aleatório. O banco guarda só o SHA-256 dele (`Dissonance.Accounts`).
  Vale 30 dias (`SESSION_MAX_AGE`).
- Web: cookie `HttpOnly`, `SameSite=Lax` e, em produção, `Secure`
  (`config/prod.exs`). Apps nativos: `Authorization: Bearer`.
- O token nunca chega ao JavaScript do web: `/api/me` não o devolve, o
  login só o devolve a quem não é navegador (sem `Origin`) e o websocket entra
  pelo cookie. O socket lê a sessão sem token CSRF (`check_csrf: false`); quem
  barra outros sites é o `check_origin`.
- Um convidado de outra instância nunca abre o socket dos membros (`/socket`),
  com o token dele ou com cookie: ele tem o seu (`/socket/guest`). Antes, o
  token em `?token=` era aceito.
- A única exceção é um convidado de outra instância (seção 4 e
  [federation.md](federation.md), 7.4): o token da sessão de convidado fica
  no `sessionStorage` daquela aba e vai como `Authorization: Bearer`, porque
  esta instância nunca dá cookie a um convidado. Dura no máximo um dia, a
  origem da pessoa pode encerrá-la a qualquer momento, e ele só faz o que o
  `GuestGuard` deixa um convidado fazer. A sessão de origem da pessoa
  continua no cookie `HttpOnly`.
- Sair, "sair de todos os aparelhos" e o admin revogando o acesso apagam a
  sessão **e** derrubam os websockets abertos com ela.
- **O token de push de um celular dura enquanto durar a sessão que o
  registrou** (`push_tokens.session_id`, `Dissonance.Push`). Um push mostra o
  nome de quem escreveu e o começo da mensagem na tela do celular, então:
  - quando a sessão acaba, do jeito que for, a linha do token some junto;
  - um token cuja sessão venceu, ou de uma conta suspensa, não recebe nada.

  Antes, o token pertencia só à conta: um celular desconectado de outro
  lugar, ou com o acesso revogado por um admin, continuava recebendo prévias
  das mensagens. Os tokens de antes disso não têm sessão. Continuam valendo
  até o app abrir de novo (ele registra o token a cada abertura, agora com a
  sessão), por no máximo um tempo de sessão, e são removidos quando qualquer
  sessão da conta é encerrada de outro lugar.
- **Configurações › Sessões** (9.7): lista onde a conta está conectada. Mostra
  o aparelho ou navegador, descrito pelo `User-Agent` no servidor
  (`Accounts.UserAgent`), quando entrou e quando foi usado pela última vez
  (`last_seen_at`, gravado no máximo a cada 5 minutos). Não mostra IP nem
  local. Dá para sair de uma sessão (menos a atual, que é o "sair") ou de todas
  as outras; as duas ações derrubam os websockets delas.
- **Bloqueio** (`Dissonance.Blocks`, 9.7): bloquear alguém acaba com a amizade
  ou o pedido pendente entre os dois. Com isso acabam também as DMs e as
  cutucadas, que exigem amizade. Pedidos de amizade ficam recusados nos dois
  sentidos, com a recusa de sempre (não conta que houve bloqueio). Quem foi
  bloqueado não vê isso em lugar nenhum. Nos servidores em comum, os clientes
  escondem as mensagens da pessoa bloqueada, e o servidor não avisa quem
  bloqueou: nada de não lidas, menção ou push pelas mensagens dela, nem push
  quando ela começa uma chamada (`Blocks.without_blockers/2`).

**Limites de tentativas** (`DissonanceWeb.AuthRateLimit`)

| O quê | Limite |
| --- | --- |
| Login, por IP | 20 por minuto |
| Login, por conta (de qualquer IP; usuário e e-mail contam juntos) | 10 a cada 5 minutos |
| Cadastro, por IP | 10 a cada 10 minutos |
| Recuperação de senha, por IP | 20 a cada 10 minutos |
| E-mails de recuperação, por endereço | 3 por hora |

- Um aparelho em que a conta já confia (o cookie do aparelho no navegador, o
  `device` dos apps nativos) não entra no limite por conta. Assim, quem tenta
  adivinhar a senha não tranca o dono fora do próprio computador ou celular. O
  limite por IP continua valendo para todos.
- O IP é o do visitante (`DissonanceWeb.ClientIP`). Em produção o pedido passa
  pelo Caddy do frontend, que põe o IP em `X-Forwarded-For`, e o backend só
  confia nele com `TRUST_PROXY=true`. Sem isso, todos os usuários
  dividiriam o mesmo IP e um só travaria o login de todos.
- Mesmo com `TRUST_PROXY=true`, o `X-Forwarded-For` só vale quando o pedido vem
  de um endereço local ou de rede privada (o container do proxy ou o host). Um
  pedido que chega direto na porta do backend pela internet (`PUBLISH_IP`
  deixado em `0.0.0.0`) não escolhe o próprio IP pelo cabeçalho.
- As contagens ficam no Redis (`Dissonance.RateLimit.Storage`): um reinício do
  backend não as zera, e várias instâncias dividiriam as mesmas. Se o Redis
  cair, cada backend volta a contar na própria memória até ele voltar.

---

## 2. Quem acessa o quê

**Servidores e canais**
- Permissões por cargo, em bits (`Dissonance.Servers.Permissions`). O backend
  confere a permissão em toda ação, pela API e pelo socket. O que o app mostra
  ou esconde é só conforto.
- Hierarquia de cargos:
  - um cargo só é dado ou tirado por quem está acima de quem o recebe;
  - ninguém entrega permissões que não tem;
  - ninguém mexe em cargo de alguém do mesmo nível ou acima.
- Convites, cargos e categorias só valem dentro do próprio servidor.
- Um link de convite (`/app/invite/<código>`) mostra o servidor e só entra
  quando a pessoa diz. Antes, entrava assim que a página abria, então
  qualquer site podia mandar alguém conectado para lá e pô-lo num servidor.
  O app nativo só entra pela janela de entrar num servidor. Vale o mesmo
  para um convite de outra instância (`/app/federation/go?…&join=<código>`):
  ele abre a página de convite daquela instância, que pergunta, a não ser
  que a pessoa o tenha digitado em "entrar num servidor" na origem, que já
  é a pergunta.
- O ícone de um servidor só pode ser um arquivo guardado por este servidor
  (`/uploads/...`), como o de um grupo. Antes, qualquer endereço era aceito, e
  todo app que mostrava o servidor ia buscá-lo: um jeito de saber o endereço
  de quem é membro. Um ícone definido antes fica até ser trocado.
- Pelo socket, editar, apagar, fixar, reagir e responder só valem para
  mensagens do canal em que se entrou. Fixar exige "gerenciar
  mensagens".
- Expulsão, banimento ou saída fecham na hora os canais abertos naquele
  servidor e tiram a pessoa das chamadas. Ela também deixa de seguir os
  tópicos do servidor (`Threads.forget_member/2`), e a mensagem de um tópico
  só vai para quem o segue e ainda é membro (`Threads.audience/3`). Antes, quem
  seguia um tópico continuava recebendo as mensagens dele depois de sair.
- **Castigo** (timeout, `Servers.timeout_member/4`): até a hora marcada, a
  pessoa lê, mas não envia (socket e REST), não edita o que escreveu, não
  reage, não cria nem vota em enquetes do servidor, não abre tópico nem
  renomeia ou arquiva um, e não pega token de voz. Antes, editar e os tópicos
  ficavam abertos. Quem estava numa chamada sai
  dela na hora. Tudo é conferido no banco a cada ação, então vale mesmo para
  conexões já abertas. Termina sozinho. Mesma regra de nível da expulsão.
- A lista de banidos (com o motivo) e o desbanir exigem "gerenciar membros".
- `Dissonance.ChatAccess` é o lugar único que responde "esse usuário vê esse
  chat?" para enquetes, lembretes, busca e modo foco, e "ele pode escrever
  nele?" (`can_write?/3`) para enquetes: criar uma, sugerir opção e comentar
  exigem o mesmo que uma mensagem, "enviar mensagens" no servidor e a amizade
  na mensagem direta. Votar não exige, como uma reação. Antes, ver o chat
  bastava.

**Mensagens diretas**
- Conversa a dois: só abre conversa nova e só envia quem é amigo.
- Desfazer a amizade fecha o envio para os dois lados. O histórico continua
  legível.
- Uma conversa é aberta só pelo id da outra pessoa (`POST /api/dm`). Ela
  aceitava também um e-mail, e "não encontrado" contra "não são amigos"
  dizia a qualquer um se um endereço tinha conta aqui.
- Um pedido de amizade (`POST /api/friends/requests`) aceita nome de usuário,
  id ou, com a federação ligada, `nome@instância`. Aceitava também um e-mail,
  com o mesmo vazamento: um endereço sem conta respondia "não encontrado" e um
  com conta recebia o pedido. Um e-mail agora responde como um usuário
  desconhecido.

**DMs em grupo** (9.14, `Dissonance.DirectMessaging`)
- Até 10 pessoas. Só se adiciona um **amigo seu**: ninguém é colocado num
  grupo por um desconhecido. Quem bloqueou você (ou foi bloqueado) não é mais
  amigo, então não consegue adicionar você.
- Dentro do grupo, **todo membro escreve**, amigo dos outros ou não. É o único
  lugar onde chega mensagem de um amigo de um amigo. Quem não quer, sai: sair é
  sempre permitido.
- Mensagens de quem você bloqueou: o servidor não avisa (nada de não lidas nem
  push, `Blocks.without_blockers/2`) e os clientes as escondem, como nos
  servidores.
- Só o dono remove outra pessoa. Qualquer membro adiciona amigos, renomeia e
  troca o ícone. Quando o dono sai, vira dono quem está há mais tempo; quando
  sai o último, a conversa e as mensagens são apagadas.
- Quem saiu ou foi removido perde o acesso ao histórico na hora: as rotas
  conferem a participação a cada pedido, e o websocket aberto na conversa é
  encerrado pelo servidor (`DmEvents.removed/2`).
- O ícone do grupo só pode ser um arquivo guardado por este servidor
  (`/uploads/...`), como os anexos.
- O status de um membro que não é seu amigo nem divide servidor com você não
  aparece (a regra de presença, abaixo).
- Apps antigos não veem grupos: `GET /api/dm` só os devolve com
  `?groups=true`, e as mensagens de grupo usam um evento próprio
  (`new_group_dm`).

**Presença**
- `presence:global` é um tópico só, mas cada conexão recebe apenas quem pode
  ver: ela mesma, amigos e quem divide servidor. A regra é a mesma do perfil
  (`Dissonance.PresenceVisibility`).
- Isso vale para o estado inicial, para cada atualização e para
  `/api/presence`. Status em pedidos de amizade e DMs também.
- O cliente não escolhe o que publica:
  - a sala de voz precisa ser um canal em que ele pode entrar;
  - "silenciado pelo servidor" vem do banco;
  - nome e foto vêm do perfil salvo.
- O jogo só aparece com "mostrar atividade de jogo" ligado.
- O ícone do jogo (`GET /api/users/:id/game-icon`) segue a mesma regra.
  Antes, qualquer pessoa conectada podia pedir o ícone de qualquer um para um
  jogo que ela nomeasse, e saber se a pessoa joga aquilo.

**Admin da instância**
- `/api/admin/*` exige `role == "admin"` (`RequireAdminPlug`).
- Tudo o que o admin muda fica registrado em `admin_logs`: promover,
  revogar acesso, lista de e-mails e convites de cadastro, com quem fez, em
  quem e de qual IP. `GET /api/admin/logs` lista as 200 últimas entradas. Se a
  conta do admin for apagada, as entradas ficam, sem o autor.
- Um admin da plataforma pode entrar num servidor oculto. Aí ele não está em
  nenhuma contagem nem lista do servidor: membros, a contagem de cada cargo, o
  tamanho do servidor na agenda e as pessoas que um evento pode convidar.
  Antes, a contagem dos cargos e a agenda o mostravam.
- O admin vê a lista de usuários e as métricas. Ele não lê conversas pela API,
  mas quem tem o banco lê toda mensagem fora de uma conversa com
  criptografia de ponta a ponta (veja a seção 6).

**Planos de hospedagem** (onde a instância cobra, `docs/hosting-plans.md`)
- Só o dono torna um servidor pago. Antes, qualquer membro podia: o limite
  de membros de um servidor pago é o número de vagas, então um membro
  pagando 5 vagas travava em 5 um servidor gratuito de 5 (limite 20) até o
  período pago acabar, e o dono não conseguia cancelar. Um membro acrescenta
  vagas a um servidor que já é pago.
- Um servidor pago só mantém o plano pago enquanto as vagas cobrem os
  membros (`Plans.seats_short/1`). Antes, as vagas eram conferidas quando o
  checkout era criado e nunca mais: 20 vagas, depois mais 1, com as 20
  canceladas, mantinham um servidor de 20 pago pelo preço de uma, e um
  checkout pago depois de o servidor crescer fazia o mesmo.
- O limite de membros de um servidor pago nunca fica abaixo do plano
  gratuito (`Plans.limits/2`: o maior entre as vagas e o limite gratuito).
  Antes, quando as vagas do próprio dono acabavam, as 5 vagas de um apoiador
  mantinham pago um servidor de 5 com limite 5 (o do gratuito é 20) até o
  período pago dele acabar, e o dono não conseguia cancelar. Apoiadores
  ainda podem manter um servidor pago; as vagas deles só abrem espaço.

**Respostas da API**
- O e-mail de uma pessoa não aparece para as outras: amigos, DMs e membros
  mostram o nome de usuário.
- O e-mail só aparece para a própria pessoa e para o admin.

---

## 3. Arquivos enviados

- **Tipo:** só a lista de `Dissonance.Storage` (imagens, vídeo, áudio, PDF,
  texto, zip). SVG, HTML e executáveis são recusados. A extensão salva vem do
  servidor, nunca do nome enviado.
- **Anexos de mensagem** (canal e DM): só arquivos guardados por este servidor
  (`/uploads/<nome>`), de um tipo aceito e dentro do limite. Nunca um endereço
  de fora (imagem de rastreio) ou um link `javascript:`. Os da DM saem sempre no
  mesmo formato (`DirectMessage.clean_attachment/1`).
- **Seus próprios sons do app** (`Dissonance.AppSounds`, `POST /api/me/sounds`):
  só MP3, Ogg ou WAV, reconhecidos pelos primeiros bytes do arquivo (o tipo que
  o cliente manda é ignorado), até 1 MiB e 32 por pessoa. Apagar um remove o
  arquivo na hora.
- **Nome e caminho:** cada arquivo ganha um nome aleatório, sem nada vindo do
  usuário, então não há como escrever fora da pasta.
- **Imagens:** são decodificadas e regravadas no servidor
  (`Dissonance.ImageOptimizer`). Arquivo que não é imagem de verdade falha. O
  maior lado fica em 2048 px, e EXIF e GPS saem. GIF e WebP animado passam
  como estão.
  - O original fica quando o WebP não sairia ao menos 10% menor, mas só se
    ele não tem metadados (EXIF, XMP, IPTC). Antes, uma foto nesse caso era
    guardada como enviada, com o lugar onde foi tirada.
- **Tamanho:**
  - imagens até 10 MB e demais arquivos até 25 MB (`Dissonance.UploadLimits`,
    `MAX_IMAGE_UPLOAD_BYTES` e `MAX_UPLOAD_BYTES`);
  - medido no arquivo recebido, não no que o cliente diz;
  - um `Content-Length` acima do limite é recusado antes de ler o corpo.
- **Ao servir** `/uploads` (`DissonanceWeb.UploadHeaders`):
  `nosniff`, uma CSP com `sandbox` e `Content-Disposition: attachment` para o
  que não é imagem, vídeo ou áudio. Um arquivo nunca roda como página no
  domínio do app.
- Os arquivos ficam no disco do servidor (`backend/priv/static/uploads`), com
  cópia opcional num bucket S3.
- **Arquivos sem uso** (`Dissonance.UploadSweeper`): apagar uma mensagem (canal
  ou DM) tira os anexos e as prévias dela. A cada 6 horas, um arquivo da pasta
  com mais de 7 dias que nenhuma coluna do banco cita (`uploads/<nome>`) é
  apagado, junto com a cópia no S3. O banco é varrido inteiro em vez de uma
  lista de campos, então um recurso novo que guarde o endereço de um arquivo já
  fica protegido. `UPLOAD_SWEEP`: `report` (padrão, só escreve no log quantos
  sairiam), `delete` ou `off`. Subpastas (`desktop/`) nunca são tocadas.
- **Clipes de uma live** (`Dissonance.ClipExpiry`): um anexo enviado com
  `"expires": "1d"` é apagado um dia depois, junto com o arquivo (a cópia
  privada e o upload de onde ela veio). Quem envia a mensagem escolhe o arquivo
  e que ele expira, e qualquer upload pode ser anexado; por isso um arquivo só
  sai quando nenhuma outra coluna do banco o cita (`UploadSweeper.referenced/1`,
  consultado depois que os anexos vencidos são removidos). Um avatar, um ícone
  ou um arquivo de outra mensagem anexado como "clipe" fica. O `id` de um anexo
  só é aceito do cliente quando é o id do upload para onde a própria `url`
  aponta (`Attachment.own_id/1`): antes, qualquer id era aceito, e o upload com
  aquele id era apagado junto com o clipe.
- **Links assinados** (`Dissonance.AttachmentLinks`, em andamento): os anexos de
  mensagem ficam em `/uploads/a/`, servida só com link assinado e dentro da
  validade (`DissonanceWeb.PrivateUploadPlug`; 403 `link_expired` fora disso).
  A pasta é reconhecida do jeito que o servidor de arquivos a abre, não como o
  pedido a escreve: `/uploads/%61/<arquivo>` (o servidor de arquivos decodifica
  `%61` para `a`), outra caixa de letra ou um ponto no final passam pela mesma
  conferência, e só a escrita simples pode levar uma assinatura válida. Antes,
  a escrita codificada pulava a conferência e abria o arquivo sem link.
  O link vale até o fim do dia UTC seguinte (24 a 48 horas) e é o mesmo o dia
  todo; o banco guarda só o caminho, e a assinatura é feita na saída (REST,
  websocket, biblioteca de GIFs, denúncias). `POST /api/attachments/links` dá
  links novos só para arquivos de mensagens que a pessoa pode ler. Quem já tem
  um link válido (por exemplo, expulso hoje) abre o arquivo até ele vencer.
- **`SIGNED_ATTACHMENTS=true`** (`Dissonance.PrivateAttachments`): ao enviar uma
  mensagem, cada anexo `/uploads/<arquivo>` ganha um nome novo em `a/` (hard link
  para os mesmos bytes; cópia onde não dá). O arquivo nunca é movido: qualquer um
  pode anexar um upload público, inclusive o avatar de alguém. Quando a mensagem
  é salva (canal, tópico, DM, DM criptografada), o original público é apagado se
  nada mais o cita (`UploadSweeper.referenced/1`): todo leitor recebe o id do
  anexo, que é o nome do original, e sem isso poderia abrir `/uploads/<id>.<ext>`
  sem assinatura depois de perder o acesso. Os originais de mensagens enviadas
  antes desta mudança saem pelo `UploadSweeper` (que também limpa `a/`) só com
  `UPLOAD_SWEEP=delete`.
  Ao subir com a opção ligada, as mensagens antigas (canais, DMs e cópias das
  denúncias) ganham o nome privado uma vez. Um link assinado que sai de uma
  mensagem (GIF da biblioteca do servidor mandado no texto, ou salvo nos
  favoritos) vira uma cópia pública, para continuar funcionando. Avatares, emoji,
  figurinhas, sons e ícones continuam públicos.
- O web renova um link de anexo dez minutos antes de vencer, ou quando o
  arquivo não carrega, pelo `POST /api/attachments/links`
  (`frontend/src/lib/attachmentLinks.ts`). Cada link é pedido uma vez só, então
  um arquivo que a pessoa não pode mais ver não fica em laço.

---

## 4. Pedidos HTTP e websocket

**Tamanho** (`DissonanceWeb.RequestSizePlug`)
- Em toda rota, um corpo acima do limite recebe 413 antes de ser lido: o maior
  upload mais a moldura, cerca de 26 MB.
- Só `POST /api/desktop/releases` aceita até `MAX_REQUEST_BYTES` (300 MB, para
  os instaladores).
- JSON, formulários e os campos de texto enviados com um arquivo: até 1 MB.
  Corpo sem tamanho (chunked) recebe 411.
- Frames do websocket: até 1 MB.

**Origem: CSRF** (`DissonanceWeb.OriginCheck`)
- `POST`, `PUT`, `PATCH` e `DELETE` com `Origin` de outro site recebem 403,
  mesmo com o cookie de sessão. Isso também impede que um formulário de outro
  site faça login na conta do atacante (login CSRF).
- Endereços aceitos: `FRONTEND_URL`, com e sem `www.`.
- Pedidos **sem** `Origin` passam: apps nativos, o workflow de versões e o
  webhook. Eles não são navegadores e usam token ou assinatura, não cookie.
- O websocket aceita só essas mesmas origens (`check_origin`, em
  `config/runtime.exs`).
- O websocket só abre com uma sessão válida (o cookie no web, `?token=` nos
  apps nativos, `DissonanceWeb.UserSocket`). Antes, sem sessão, ele abria sem
  usuário e só os canais recusavam a entrada.
- Um pedido cujo `Origin` é outro site nunca é autenticado pelo cookie de
  sessão, leituras inclusive (`AuthPlug`): para ele só vale o cabeçalho
  `Authorization`.
- Federação ([federation.md](federation.md), só com `FEDERATION` ligado): os
  apps web das instâncias com que esta conversa (a origem `web` dos cartões
  delas) passam no CORS, e o `OriginCheck` só deixa passar as escritas delas
  com o token de uma sessão de convidado em `Authorization` (antes, qualquer
  cabeçalho `Authorization`, o que abria a essas páginas as rotas que não
  pedem sessão). As páginas delas abrem o socket de
  convidado (`/socket/guest`, `DissonanceWeb.GuestSocket`), que aceita o
  token de uma sessão de convidado e nunca um cookie; o `/socket` continua
  aceitando só as páginas desta instância. Uma sessão de convidado nunca é
  aceita pelo cookie.

**Limites por usuário** (`Dissonance.RateLimit`, `DissonanceWeb.Throttle`)

| O quê | Limite |
| --- | --- |
| Mensagens (canais e DMs juntos, websocket ou REST) | 10 a cada 10 segundos |
| Edições de mensagem | 20 por minuto |
| Reações (pôr e tirar) | 20 a cada 10 segundos |
| Pedidos de amizade | 20 por hora |
| Uploads | 30 por minuto |
| Servidores criados | 10 por hora |
| Convites de servidor criados | 30 por hora |
| DMs em grupo criadas | 10 por hora |

- Recusado: REST recebe 429 com `Retry-After` e
  `{"error": "rate_limited", "retry_after": segundos}`; no websocket a resposta
  é `{reason: "rate_limited", retry_after}`. Nada é gravado.
- **Modo lento** do canal: agora o servidor o aplica (antes só existia o
  campo). Uma mensagem a cada `slowmode_seconds` por pessoa; a resposta é a
  mesma com `"slowmode"`. Dono e quem pode gerenciar canais ou apagar
  mensagens não esperam.
- Os números mudam por `config :dissonance, Dissonance.RateLimit` e ficam no
  mesmo Redis dos limites de login.

**Prévias de link** (`Dissonance.LinkPreviews`)
- Quem busca a página é o servidor, nunca os apps: o IP de quem lê não chega ao
  site do link. A imagem da prévia também passa pelo servidor
  (`/api/link-previews/image`), e só com URL assinada por ele (HMAC com
  `SECRET_KEY_BASE`); a rota não serve para buscar outra coisa.
- **Uma imagem com link numa mensagem** (`https://…/x.png`) passa pela mesma
  rota: cada mensagem leva os links de imagem dela já assinados (`images`,
  `LinkPreviews.image_links/1`), e os apps mostram esses. Antes, o app de
  cada leitor buscava a imagem no site dela, e quem postou o link ficava
  sabendo o endereço de quem leu. Ficam diretos: os hosts do GIPHY e do
  KLIPY, de onde o seletor de GIFs já carrega. Os dois apps leem o host
  como o navegador ou o cliente HTTP se conecta a ele (análise de URL do
  WHATWG), então `https://media.giphy.com:x@evil.example/…` ou
  `https://evil.example\.giphy.com/…` contam como evil.example; o app
  nativo também nunca busca direto um link com nome de usuário ou senha. Um
  link de imagem sem endereço assinado (uma mensagem cifrada, cujo texto o
  servidor não tem) aparece só como link.
- Contra SSRF:
  - só http(s), nas portas 80, 443, 8080 e 8443;
  - o nome é resolvido uma vez e todos os endereços precisam ser públicos (fora
    loopback, redes privadas, link-local, CGNAT, multicast, faixas de
    documentação, metadados de nuvem e IPv6 que embute IPv4). A conexão vai
    para o endereço já conferido, com o nome real só no `Host` e no TLS, então
    o DNS não pode trocar a resposta entre a checagem e a conexão;
  - redirecionamentos seguidos à mão, no máximo 3, cada um conferido;
  - 5 s no total, até 2 MB de HTML e 5 MB de imagem (PNG, JPEG, GIF ou WebP;
    nunca SVG); nenhum cookie enviado.
- Até 3 links por mensagem; links dentro de código ou escritos como `<…>` não
  geram prévia. Cada URL fica um dia em cache no Redis.
- O autor pode tirar as prévias da própria mensagem (`suppress_embeds`).

**Conferências de fora para quem hospeda** (`Dissonance.SelfhostCheck`,
`/api/selfhost/*`): públicas, para o `./dissonance setup` em outra máquina
perguntar, com o consentimento da pessoa, o endereço de onde ela chama e se
o domínio dela responde de fora (docs/setup-wizard.md, decisão 4).
Desligadas com `SELFHOST_CHECKS=off`.
- `GET /api/selfhost/ip` responde o endereço de quem chamou, e nada mais.
- `POST /api/selfhost/reach {domain}` só conecta quando todo endereço IPv4
  do domínio é o de quem chamou, e público: não dá para apontá-la para a
  máquina de outra pessoa. Aí exatamente duas coisas: um pedido HTTPS a
  `/api/health` pelo cliente protegido da federação, preso ao endereço já
  conferido (com o certificado verificado), e uma conexão TCP na porta
  7881. A resposta é uma palavra curta para cada uma (`ok`, `refused`,
  `timeout`, `certificate`…), nunca o que o outro lado mandou.
- 30 por hora por IP, e nada sobre quem chamou é guardado além desse
  contador.
- Do outro lado, o `./dissonance` não confia no que essa rota responde
  (docs/setup-wizard.md, decisão 4): um valor por resposta, um conjunto
  pequeno de caracteres, um endereço só quando o valor inteiro é um, e o
  `.env` regravado sem programa de sed. Antes, uma resposta de várias linhas
  passava na conferência do endereço com uma linha boa: o resto ia para o
  `.env` e, no `restore`, para um programa de `sed` rodado como root (o `e`
  do GNU sed o executava como comando). Quem controlasse a instância que
  confere conseguia fazer isso com qualquer pessoa instalando ou restaurando
  com as conferências de fora ligadas.
- O `./dissonance restore` passa a frase dos backups e o segredo do S3 para o
  contêiner do backup pelo nome (`-e NOME`), do ambiente do comando
  (`read_backup`). Antes, eles iam na linha de comando, onde qualquer usuário
  da máquina os lia no `ps` enquanto o backup era lido.

**CORS:** só `FRONTEND_URL`, com credenciais (`DissonanceWeb.Endpoint`).

**Cabeçalhos** (`frontend/Caddyfile`)
- HSTS de 1 ano, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
  `frame-ancestors 'none'` e `Referrer-Policy: strict-origin-when-cross-origin`.

**Webhook do Resend:** a assinatura (svix) é conferida com
`RESEND_WEBHOOK_SECRET`. Eventos antigos ou com assinatura errada são
recusados.

**Banco:** toda consulta passa pelo Ecto, com parâmetros. A busca de mensagens
escapa os curingas do `LIKE`.

**Logs:** produção loga em nível `info`, sem os parâmetros dos pedidos (o
Phoenix só os mostra em `debug`). A conexão do websocket, porém, é logada em
`info` com os parâmetros, e o app nativo entra com `?token=`. Por isso
`filter_parameters` (`config/config.exs`) esconde `password`, `token`,
`secret`, `code`, `code_verifier`, `challenge` e `device` (qualquer chave que
contenha um deles). Até essa correção, os tokens de sessão do app nativo iam
para o log do backend. Tokens, senhas e códigos não são logados. O
login com Google registra o e-mail de quem entrou.

---

## 5. Clientes

**Web**
- O React escapa todo texto. Não há `dangerouslySetInnerHTML` no app.
- Um arquivo de mensagem criptografada é mostrado com um tipo de uma lista
  fixa (imagens raster, áudio, vídeo) ou como um download opaco
  (`frontend/src/e2ee/fileTypes.ts`). O tipo vem de quem enviou, dentro do
  texto cifrado, então as regras de upload do servidor não o alcançam. Antes,
  um arquivo enviado como SVG virava um `blob:` da origem do app que rodava o
  script dele ao ser aberto numa aba nova.

**Electron (aposentado)**
- A 0.4.2 foi a última versão. As cópias instaladas continuam funcionando,
  mas não recebem atualizações: uma falha encontrada nelas fica lá. O app
  nativo o substitui.
- `contextIsolation`, `sandbox` e `webSecurity` ligados; `nodeIntegration`
  desligado.
- Só navega dentro do endereço do app. O resto abre no navegador do sistema,
  e só `http`/`https`.

**Nativo (`desktop-native/`)** e **mobile (Capacitor)**
- O nativo usa o token Bearer, guardado no cofre de senhas do sistema
  (keyring).
- "Iniciar com o Windows" (a opção do app e a caixa do instalador) grava o
  caminho do app entre aspas na chave Run. Sem aspas, um caminho com espaço
  (`C:\Users\Ana Maria\…`) é tentado por partes, `C:\Users\Ana.exe`
  primeiro. O app regrava uma vez, ao abrir, um valor de antes.
- O arquivo de log do nativo (`dissonance.log`, o que o "Relatar um problema"
  anexa) nunca guarda o que um comando carrega. Um comando, que é o que a
  pessoa digitou a caminho do núcleo, é impresso só pelo nome
  (`dissonance-core/src/cmd.rs`). Até a 0.25.0, um comando descartado com a
  conexão caída ia inteiro para o log: texto de mensagem (também de conversas
  criptografadas), senhas, a chave de recuperação do backup criptografado, a
  senha de um canal. Ao abrir, o app corta essas linhas dos arquivos de log
  que já estão no disco (`diagnostics::scrub_log`), e um relatório mascara
  senhas, chaves de recuperação e senhas de canal além dos tokens.
- O app nativo decide sozinho que uma conversa tem criptografia de ponta a
  ponta, depois de vê-la assim uma vez ([e2ee.md](e2ee.md), "Nenhum
  rebaixamento silencioso"). Até a 0.25.0 ele perguntava à lista do servidor
  a cada vez: um servidor que listasse uma conversa criptografada como comum
  recebia as mensagens seguintes em texto aberto, sem aviso; também podia pôr
  texto aberto no meio das mensagens criptografadas, e trocar o texto de uma
  mensagem criptografada por uma edição dele. Até a 0.27.1 o aparelho só lia
  o que sabia depois de abrir, o que depende da resposta do servidor: um
  servidor que o recusasse (ou respondesse como um sem criptografia de ponta
  a ponta) e listasse a conversa como comum ainda recebia as mensagens
  seguintes em texto aberto.
  Até a 0.27.1 ele também
  mostrava as prévias de link do servidor embaixo de uma mensagem
  criptografada (um título, um link e uma imagem escolhidos pelo servidor
  embaixo das palavras reais de alguém); o cliente web também aceitava as
  edições e prévias do servidor numa mensagem criptografada. Os dois agora as
  ignoram.
- O app nativo só instala uma versão nova quando o job de release do projeto
  a assinou: uma assinatura Ed25519 sobre a versão, a plataforma, o nome do
  arquivo, o tamanho e o SHA-256, conferida com uma chave compilada no app, e
  depois o download contra esse tamanho e esse hash
  ([desktop-code-signing.md](desktop-code-signing.md), "A assinatura da
  atualização"). Até a 0.25.0 nada era assinado: o tamanho e o hash vinham na
  mesma resposta que o endereço do arquivo, e eram opcionais. Quem
  controlasse o servidor com que um app fala (qualquer instância), ou tivesse
  o token que publica builds, escolhia o que o app baixava e, no Windows,
  rodava sem perguntar; o nome do arquivo, aceito como vinha, também escolhia
  onde ele era salvo. No Linux e no macOS, "Baixar" agora busca e confere o
  pacote ele mesmo, em vez de abrir o endereço do servidor num navegador.
- O app nativo só entrega duas coisas para o sistema abrir: uma pasta, e um
  vídeo com o nome que o servidor dá aos vídeos (`.mp4`, `.webm`), quando o
  player dele não consegue tocar (`dissonance-core/src/player.rs`). Que um
  anexo é um vídeo é a palavra de quem enviou (o `contentType`), e o nome do
  arquivo vem do endereço que o servidor dá; o sistema escolhe o programa
  pelo fim do nome. Até a 0.25.0, apertar play num "vídeo" cujo endereço
  terminasse em outra coisa salvava o arquivo com aquele nome e o abria: um
  documento no programa dele, com este servidor, e com um servidor que dá
  aos arquivos o nome que quiser, um `.bat` ou um `.lnk` que seria
  executado. Agora um anexo assim não é baixado para tocar, e o chat o
  mostra como um arquivo para baixar.
- O mobile carrega o site do próprio servidor, com a mesma origem do web.

**Criptografia de ponta a ponta, nos dois apps** (o motor compartilhado,
`dissonance-e2ee`; [e2ee.md](e2ee.md), seção 15)
- A chave da conta de uma pessoa que muda, ou deixa de ser listada, é sempre
  avisada na conversa, para todo mundo. Antes, só quem tinha comparado os
  números de segurança era avisado: para os outros, um servidor podia parar
  de listar a chave de alguém, o que faz todo aparelho no nome dessa pessoa
  valer, e pôr um dele com nada além da linha comum "acrescentou um
  aparelho".
- Essa linha vai para toda conversa criptografada com a pessoa no aparelho.
  Antes, ia só para a primeira conferida depois da mudança (a chave é
  lembrada uma vez por pessoa): o servidor podia fazer dela uma conversa que
  ninguém tinha aberta e depois pôr o aparelho dele em outra, que mostrava só
  "acrescentou um aparelho".
- Nada é enviado a um grupo cujos membros mudaram até o app ter conferido
  quem está nele. Antes, uma conferência que falhava (o servidor não
  respondeu) só era tentada de novo dez minutos depois, e as mensagens
  continuavam indo para quem tinha acabado de entrar. Fechar o app também
  não esquece a conferência que falhou: depois de abrir de novo, nada vai
  para uma conversa antes da primeira conferência dela terminar.
- Não fechado: o servidor ainda consegue fazer o primeiro, com a linha
  aparecendo. Veja "O que isto não impede" naquela seção.

**Como os apps são construídos (os workflows de versão)**
- Os jobs que constroem e publicam o app de desktop (`desktop-release.yml`,
  `ffmpeg-helper.yml`) rodam com o token que
  publica uma versão para todo app instalado (`DESKTOP_RELEASE_TOKEN`), com
  escrita nas releases do GitHub e, quando configurados, com os segredos de
  assinatura de código.
- Num workflow, toda action que não é do próprio GitHub (`actions/*`) é
  nomeada por um commit inteiro, com a versão num comentário, nunca por uma
  tag ou um branch. Antes, quatro delas eram `@v3`, `@v0`, `@v2` e `@stable`:
  quem controlasse um desses repositórios, ou tomasse a conta do dono, podia
  apontar a tag para outro código, e a versão seguinte o rodaria com esses
  segredos e com os arquivos prestes a ser publicados.
- O `.github/scripts/pinned-actions.sh` recusa tag ou branch. Ele roda em
  todo pull request que muda algo em `.github/` (`ci-workflows.yml`). Para
  atualizar uma action: leia o que mudou e escreva o commit da versão nova.
- Num repositório público, todo job roda nas máquinas do GitHub. Os jobs de
  build de uma tag de release esperam ali a aprovação de um mantenedor, e só
  então recebem esses segredos (o environment `release`).
- Num repositório privado, esses jobs e as verificações dos pull requests
  dividem os runners self-hosted (o PC do dono), menos o pull request de um
  fork, que vai para as máquinas do GitHub. O
  `.github/scripts/fork-runners.sh` recusa um workflow que mandaria para
  esses runners o job de um repositório público, ou o de um fork.
- Nenhum dos dois funciona só pelos arquivos: um fork pode reescrever o
  workflow que roda, e o GitHub cria sem revisores um environment que não
  existe. O que precisa ser configurado no GitHub está em
  [self-hosted-runner.md](self-hosted-runner.md), "Num repositório público".

---

## 6. Voz e vídeo

- O LiveKit roda na VPS. O backend só emite o token de sala
  (`Dissonance.Voice.issue_token/2`) para quem é membro do servidor e tem
  "conectar".
- Falar e vídeo dependem das permissões e do silêncio imposto por moderador.
- Um som do soundboard é uma mensagem de dados na chamada, que qualquer um
  nela pode mandar. Os apps só o tocam se vier de quem o LiveKit deixa
  publicar microfone: o servidor tira isso de quem não tem "falar" ou foi
  silenciado por moderador, e todo mundo na chamada vê (`maySpeak` no web,
  `soundboard::may_speak` no nativo). Antes, só o app de quem mandava
  conferia.
- O token vale 10 minutos. Os apps conectados recebem um novo antes de vencer.
- **A moderação nas chamadas pergunta ao LiveKit onde a pessoa está**, nunca à
  presença, que o próprio app informa. Silenciar no servidor, mudar cargos,
  desconectar, mover e castigar agem nas salas de voz do servidor como o
  LiveKit as vê (`Dissonance.Voice`). Antes, quem entrava numa sala sem avisar
  na presença não era silenciado, desconectado nem derrubado. Quem está numa
  chamada e perde "conectar" por uma mudança de cargos (um cargo tirado,
  editado ou apagado) é tirado dela, com o espectador do Cast junto. Antes, só
  mudava o que podia transmitir, e a pessoa continuava ouvindo a chamada.
- **Quem entra numa chamada do servidor é conferido de novo.** Um token não
  pode ser tomado de volta: um de antes de uma expulsão, um banimento, um
  castigo ou um silenciamento ainda abre a sala até vencer. Quando o LiveKit
  avisa da chegada (`POST /api/webhooks/livekit`,
  `Voice.participant_joined/2`), quem não é mais membro, perdeu "conectar",
  está de castigo ou suspenso é tirado da sala, e quem tem alguma restrição
  recebe as permissões de agora no lugar das do token. Isso depende do webhook
  do LiveKit apontado para o backend (`infra/livekit/livekit*.yaml` já faz);
  sem ele, um token desses funciona até vencer.
- **O espectador do Cast** (uma TV tocando a tela compartilhada de uma call,
  oculto para os outros) só existe ao lado da pessoa dele: ela precisa estar
  naquela call, como o LiveKit diz, para consegui-lo, e ele é tirado quando ela
  sai, perde "conectar" ou é expulsa, banida, castigada, desconectada ou
  suspensa. Detalhes em
  [cast.md](cast.md).
- A mídia vai cifrada entre cada app e o servidor (DTLS-SRTP). **Não** é ponta
  a ponta: o LiveKit decifra para repassar aos outros. As exceções são um canal
  de voz em que as pessoas definiram a mesma senha e uma chamada numa conversa
  criptografada: ali a mídia vai cifrada entre os apps, e o LiveKit só repassa.
- As mensagens ficam legíveis no banco, menos nas mensagens diretas e grupos
  com a criptografia de ponta a ponta ligada ([e2ee.md](e2ee.md)).

---

## 7. Produção: o que precisa estar configurado

| Variável / arquivo | Por quê |
| --- | --- |
| `FRONTEND_URL` | Origens aceitas (CORS, `OriginCheck`, socket) e host dos links. Sem ela, o backend de produção não sobe. |
| `TRUST_PROXY=true` (`compose.prod.yaml`) | IP real do visitante nos limites de login. |
| `X-Forwarded-For {client_ip}` (`frontend/Caddyfile`) | Manda só o IP do visitante ao backend. |
| `SECRET_KEY_BASE` | Assina o cookie de sessão. Trocar desloga todos. |
| `DATA_ENCRYPTION_KEY` | Cifra os segredos de dois fatores e a chave da federação. Quase nunca muda; para trocar, a antiga vai para `DATA_ENCRYPTION_OLD_KEYS`. Sem ela, vale o `SECRET_KEY_BASE`, e trocar aquela faria quem tem dois fatores entrar com um código de reserva. |
| `RESEND_WEBHOOK_SECRET` | Confere os eventos de e-mail. |
| `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET` | Assinam os tokens de chamada e conferem o webhook do LiveKit. Em produção o backend **não sobe** sem eles, com o par de desenvolvimento (`devkey`/`secret`) ou com segredo de menos de 32 bytes (`Dissonance.LiveKit.Credentials`): `/rtc` e `/twirp` são públicos, e com o par padrão qualquer um entraria em qualquer chamada sem aparecer. |
| `MIX_ENV=prod` (release) | Sem páginas de erro detalhadas, cookie `Secure`. |
| `REGISTRATION` | `invite` por padrão. |
| `SERVER_INVITE_SIGNUP` | `off` por padrão: o convite de um servidor de chat não cria contas. |

Os segredos ficam no `.env` da VPS (`/opt/dissonance`), nunca no repositório.

Nenhuma chave do servidor fica no GitHub: ele busca a `main` sozinho e se
atualiza quando as verificações dos pull requests mesclados passaram
([deployment.md](deployment.md), seção 7). Ou seja, quem pode mesclar na
`main` pode rodar código no servidor, e um segredo roubado do GitHub não o
abre. Enquanto o repositório é privado, o servidor guarda um token que só
consegue lê-lo, em `/etc/dissonance-github-token` (só o root lê). Antes, um
workflow entrava no servidor por SSH, com a chave e o `.env` de produção
inteiro guardados como segredos do GitHub.

---

## 8. Federação entre instâncias

Desligada por padrão (`FEDERATION=off`) e **experimental**: passou por duas
revisões de segurança internas (novembro de 2026) e ainda
nenhuma independente. O desenho é o [federation.md](federation.md); o
contrato, com o que cada lado confere, é o
[federation-protocol.md](federation-protocol.md). Como operar:
[deployment.md](deployment.md), seção 5.

**Contra quem nos defendemos.** Outra instância (um par) hostil ou tomada
por alguém; alguém na rede entre duas instâncias; alguém que nem é uma
instância e chama as rotas da federação. Não contra a instância que guarda a
conta da própria pessoa (veja "Não protegido" abaixo).

| Proteção | Onde |
| --- | --- |
| Todo pedido entre instâncias é assinado (RFC 9421, Ed25519) sobre o método, o endereço inteiro e o digest do corpo, com no máximo 5 minutos, e um nonce que nunca é aceito duas vezes. Uma só forma é aceita; qualquer outra é recusada, não adivinhada. | `Federation.Signature`, `FederationPlug` |
| As chaves de um par são aprendidas no primeiro contato (ou conferidas com uma impressão digital que a equipe colou), e uma chave nova só é aceita se uma lembrada a assinou. Uma chave que muda de outro jeito pausa o par até a equipe confiar nela. Com impressão digital, só essa chave e as que ela assinou são lembradas. | `Federation.Peers` |
| O limite de pedidos de um par só conta pedidos cuja assinatura confere; pedidos que fazem esta instância buscar uma chave são limitados por IP; por que uma chave não foi obtida nunca é dito a quem chamou. | `FederationPlug` |
| Chamadas a outras instâncias passam pelo cliente protegido: o nome resolvido uma vez, só endereços públicos (IPv4 dentro de IPv6 e Teredo contam como privados), sem redirecionamentos, respostas com tamanho e tempo limitados. | `Federation.Http` (seção 4) |
| Um convidado entra com um token de uso único da origem dele, válido por dois minutos, só para esta instância. A sessão é um token bearer (nunca um cookie), dura 24 horas e é conferida a cada pedido: bloquear, pausar ou remover a origem, a chave dela mudar, ou desligar a federação a encerra. | `Federation.Guests`, `Accounts.get_user_by_session_token/1` |
| Um convidado não pode ser dono de servidores, fazer amizades, abrir mensagens diretas nem chegar ao painel de administração, aqui ou pelo socket. | `GuestGuard`, `GuestSocket` |
| Outra instância não consegue aceitar um pedido de amizade por alguém daqui, e os pedidos dela para uma pessoa são limitados antes de guardar qualquer coisa. | `Federation.Friends` |
| Numa conversa entre instâncias, o hub não consegue citar, chamar nem adicionar quem não está nela, não mexe numa mensagem de outra conversa, e não põe alguém daqui num grupo a não ser como amigo de quem adicionou. Quem adicionou é a palavra do hub só para as pessoas dele: para alguém de uma terceira instância, a origem dessa pessoa precisa ter assinado que ela adicionou aquela pessoa àquele grupo (antes, um hub que soubesse de um amigo de alguém daqui, numa terceira instância, podia citar esse amigo como quem adicionou e pôr a pessoa em qualquer grupo). Toda seguidora recebe essa declaração, então, pelos 7 dias e uma hora dela, esta instância lembra um grupo que descartou ou que acabou (o hub e quem saiu): nenhuma outra instância hospeda aqui um grupo com aquele id, e uma declaração de antes da saída de alguém não traz a pessoa de volta (antes, outra seguidora podia repeti-la, sumida a cópia daqui, e pôr a pessoa de volta num grupo dela). Só a instância da própria pessoa renomeia o cartão dela. | `Federation.Direct`, `DirectGroups`, `GroupAdds`, `DirectCalls`, `Cards` |
| Listas de aparelhos de pessoas de uma terceira instância só são aceitas por um hub como a origem delas assinou, com no máximo um dia: um hub não consegue inventar um aparelho nem uma chave de conta para elas. A chave da origem é a lembrada para ela (`Peers.public_key/2`); antes, um id de chave que esta instância não conhecia era tirado do cartão da origem como ele estava. | `Federation.DeviceLists` |
| O bloqueio vale por uma terceira instância: um hub não consegue trazer alguém de uma instância bloqueada, nem as linhas dela, para um grupo aqui. | `DirectGroups.resolve/2` |
| Mensagens entre instâncias são sempre cifradas de ponta a ponta (MLS); os arquivos são selados pelos apps; as chamadas usam uma chave do grupo da conversa. Nenhuma instância consegue lê-los. | [e2ee.md](e2ee.md) |
| Limites por par e por pessoa: pacotes de chave (também por aparelho), arquivos nos dois sentidos, toques, notificações, denúncias, tokens de identidade. | `RateLimit` (`federation_*`) |
| Uma denúncia repassada a outra instância não leva quem a fez, nem o nome de ninguém além das pessoas da instância denunciada. | `Federation.Reports` |

**Não protegido:**

- **Uma pessoa diante da própria instância de origem.** Ela guarda a conta
  e pode agir como a pessoa em qualquer lugar. Não consegue ler as
  conversas cifradas dela, e um aparelho que inventar para ela é pego pela
  chave da conta e pelos números de segurança (e2ee.md, seções 6 e 15), não
  pelos servidores.
- **Metadados.** O hub e as seguidoras de uma conversa sabem quem fala com
  quem, quando e quanto. A origem de uma pessoa sabe quais instâncias ela
  visita. A instância que um convidado visita, e o LiveKit do hub durante
  uma chamada, veem o endereço IP dele.
- **Disponibilidade.** Um servidor fica fora do ar enquanto a instância dele
  estiver; uma conversa para enquanto o hub dela estiver.
- **O que já foi entregue** a outra instância (um cartão, texto cifrado)
  pode ser pedido para apagar, não forçado.
- **O modo `open`** aceita qualquer instância que não esteja bloqueada.
  Todo limite continua valendo por par, mas quem tem muitos domínios vira
  muitos pares. O modo recomendado é `allowlist`, com impressões digitais.

---

## 9. Ainda não coberto

- Dois fatores não vale para o login com Google (o Google tem a sua própria
  etapa).
- As mensagens dos canais de servidor não têm criptografia de ponta a ponta.
  Nas mensagens diretas e grupos ela é ligada em cada conversa, e é
  experimental até uma revisão independente ([e2ee.md](e2ee.md)).
- As chamadas só têm criptografia de ponta a ponta numa conversa criptografada
  ou num canal de voz em que as pessoas definiram a mesma senha.
