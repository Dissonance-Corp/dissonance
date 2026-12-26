# Guia de Deploy em Produção (Dissonance)

[English](../deployment.md) · **Português (Brasil)**

Este guia orienta a preparação e implantação do Dissonance em um servidor ou provedor de nuvem (VPS, AWS, DigitalOcean, Hetzner, etc.).

---

## O jeito fácil: `./dissonance setup`

Para uma instância sua (para você e seus amigos), o assistente de
instalação faz o que o resto desta página explica: faz algumas perguntas,
confere a máquina, escreve a configuração com segredos novos, obtém o
certificado HTTPS, faz backup toda noite e mantém a instância atualizada. O
desenho dele é o [setup-wizard.md](setup-wizard.md).

**O que você precisa**

- Uma máquina Linux que fica ligada: uma VPS pequena ou um PC em casa
  (amd64). No Windows, pelo WSL 2. Uma placa como um Raspberry Pi 4/5
  (arm64, 4 GB ou mais) passa nos testes do assistente sob emulação, mas
  ainda não foi testada de verdade; a primeira compilação nela demora.
- Docker com Compose v2 (ou Podman 5 com `podman compose`), e `git`.
- Uns 2 GB de memória (swap conta: a compilação precisa, rodar ocupa uns
  300 MB) e 8 GB de disco livre.
- Um domínio (ou subdomínio) cujo registro A aponte para a máquina, e as
  portas 80, 443, 7881/tcp e 7882/udp abertas no firewall, ou
  redirecionadas no roteador em casa. Uma conexão atrás de CGNAT ainda não
  consegue hospedar.

**Instalando**

```bash
git clone https://github.com/Dissonance-Corp/dissonance.git
cd dissonance
./dissonance setup
```

Ele pergunta onde roda, o domínio, um e-mail para o certificado, o nome da
instância, quem pode se cadastrar, federação (`off` por padrão), para onde
vão os backups (uma pasta em outro disco, ou um bucket compatível com S3),
e se pode perguntar a www.dissonance.com.br o endereço desta máquina e
conferi-la de fora (aquele site fica sabendo o endereço). Toda pergunta tem
um padrão. Ele instala a versão do servidor mais nova, não o ramo de
desenvolvimento. No fim mostra:

- o endereço do app web, e o **código de configuração**: crie a primeira
  conta com ele no campo do código de convite, e essa conta é a dona da
  instância;
- a **frase dos backups**, uma vez: guarde-a no seu gerenciador de senhas.
  Com ela e onde os backups estão, o `./dissonance restore` traz tudo de
  volta em outra máquina.

O assistente só escreve o `.env` (modo 600) e nunca o sobrescreve. Ele não
manda nada para lugar nenhum, a não ser a conferência de fora, e só se
você concordar.

**No dia a dia**

| Comando | O que faz |
| --- | --- |
| `./dissonance status` | A versão (e se saiu uma mais nova), se a instância responde por HTTPS e de fora, o certificado, o último backup, o disco livre, os containers |
| `./dissonance update` | Mostra o que a versão mais nova muda ([server-releases.md](server-releases.md)), faz backup, vai para ela e reinicia |
| `./dissonance backup` | Um backup agora (um roda toda noite de qualquer jeito) |
| `./dissonance logs [SERVIÇO]` | As últimas linhas do log do backend (ou de outro serviço), para pedir ajuda |
| `./dissonance restore` | Numa máquina nova, num clone novo: o backup mais novo, com o mesmo domínio (aponte-o para a máquina nova) |

**O que ele monta diferente do jeito manual abaixo:** o proxy HTTPS
(Caddy) roda dentro da pilha e obtém o certificado sozinho
(`compose.selfhost.yaml`); não há LocalStack, já que os arquivos enviados
ficam no disco; o backend e o app web escutam só na própria máquina, então
só 80, 443 e as portas do LiveKit ficam na internet; e um serviço `backup`
roda toda noite. A federação, quando ligada, é operada como na seção 5.

O resto desta página é o jeito manual, que o servidor do próprio projeto
usa. Ele se atualiza sozinho a partir da `main` (seção 7).

---

## 1. Diferenças entre Desenvolvimento e Produção

| Recurso | Desenvolvimento (Local) | Produção |
|---|---|---|
| **Protocolo Web** | HTTP (`http://localhost:5173`) | **HTTPS** obrigatório (Let's Encrypt / Certbot / Cloudflare) |
| **Frontend** | Vite Dev Server (porta 5173) | Build estático (`npm run build`) servido por Caddy em `frontend/Dockerfile` (alvo `prod`), ligado por `compose.prod.yaml` |
| **Object Storage (S3)** | LocalStack S3 (`http://localstack:4566`) | Nenhum por padrão (os arquivos enviados ficam no disco); opcionalmente uma cópia no AWS S3, Cloudflare R2 ou MinIO com TLS |
| **LiveKit SFU** | LocalHost (`ws://localhost:7880`) | Domínio dedicado (`wss://livekit.seudominio.com`) com TURN |
| **Google OAuth** | Redirecionamento `localhost:4000` | Redirecionamento `https://api.seudominio.com/auth/google/callback` |

O `compose.yaml` sozinho é o ambiente de desenvolvimento. O servidor sobe com os dois arquivos (as atualizações da seção 7 já fazem isso):

```bash
docker compose -f compose.yaml -f compose.prod.yaml up -d --build
```

O frontend de produção é uma imagem com o site já compilado e um Caddy interno (`frontend/Caddyfile`, porta 5173) que comprime (zstd/gzip), guarda `assets/` e `emoji/` em cache por 1 ano, revalida só o `index.html` e faz o proxy de `/api`, `/auth`, `/socket`, `/uploads` (backend) e `/rtc` (LiveKit). O Caddy do host (HTTPS) continua apontando para `127.0.0.1:5173`, em todos os caminhos, inclusive a raiz: a página de apresentação mora em `/` (o Caddy interno serve o `home.html` ali e manda o antigo `/app/home.html` para `/`), então o Caddy do host não deve redirecionar `/` para `/app/`. Alterações no frontend só aparecem depois de um novo deploy (a imagem é refeita).

---

## 2. Variáveis de Ambiente de Produção

Crie o arquivo `.env.prod` seguro no servidor:

```bash
# Servidor & Segredos
SECRET_KEY_BASE="gere_uma_chave_segura_de_64_bytes_com_mix_phx_gen_secret"
# Cifra os segredos de dois fatores e a chave da federação. É separada do SECRET_KEY_BASE: trocar aquela só
# desloga todo mundo. Gere com mix phx.gen.secret e guarde; para trocar, ponha a antiga
# em DATA_ENCRYPTION_OLD_KEYS (separadas por vírgula) até todos entrarem de novo.
DATA_ENCRYPTION_KEY="gere_outra_chave_com_mix_phx_gen_secret"
APP_URL="https://api.seudominio.com"
FRONTEND_URL="https://seudominio.com"
FIRST_ADMIN_EMAIL="seu-email-admin@gmail.com"

# E-mail de conta (definir/redefinir senha, convites) via Resend: veja docs/email.md.
# Sem RESEND_API_KEY nenhum e-mail sai (o app continua funcionando).
# PUBLIC_URL precisa ser https:// (o backend recusa subir em produção se não for).
PUBLIC_URL="https://www.dissonance.com.br"
RESEND_API_KEY="re_..."   # painel do Resend -> API Keys (permissão "Sending access")
RESEND_FROM="Dissonance <noreply@dissonance.com.br>"
RESEND_WEBHOOK_SECRET="whsec_..."  # opcional, acompanha entregas (docs/email.md)

# Banco de Dados & Cache
DATABASE_URL="ecto://dissonance:SEU_PASSWORD_FORTE@postgres:5432/dissonance_prod"
REDIS_URL="redis://:SEU_REDIS_PASSWORD@redis:6379/0"

# Google OAuth 2.0
GOOGLE_CLIENT_ID="seu-google-client-id.apps.googleusercontent.com"
GOOGLE_CLIENT_SECRET="seu-google-client-secret"
GOOGLE_REDIRECT_URI="https://api.seudominio.com/auth/google/callback"

# Storage S3 / R2: opcional. Os arquivos enviados ficam no disco (backend/priv/static/uploads);
# com estas variáveis, cada novo arquivo também é copiado para o bucket (que já deve existir; os
# enviados antes não vão). Sem as duas chaves nada é copiado, nem com S3_ENDPOINT no LocalStack
# (só para desenvolvimento). Uma cópia que falha nunca faz o envio falhar: o log do backend diz
# "[Storage] S3 copy of ... failed" e o motivo.
S3_ACCESS_KEY="sua-access-key"
S3_SECRET_KEY="sua-secret-key"
S3_BUCKET="dissonance-uploads-prod"
S3_REGION="us-east-1"
# Só para MinIO, Cloudflare R2 e similares (sem ela, Amazon S3 em S3_REGION): S3_ENDPOINT="https://seu-id-r2.r2.cloudflarestorage.com"

# Atualizações do app desktop: o workflow de release publica os builds neste
# servidor (POST /api/desktop/releases) e os apps instalados buscam a versão
# nova aqui. Gere um segredo longo e guarde o mesmo valor no GitHub como
# DESKTOP_RELEASE_TOKEN (com DESKTOP_RELEASE_URL = a URL pública deste servidor).
# O token só deixa guardar builds aqui: o app nativo só instala um quando o job de
# release o assinou (docs/desktop-code-signing.md, "A assinatura da atualização").
DESKTOP_RELEASE_TOKEN="um-segredo-longo"
# Teto de uma requisição inteira (o instalador do app Electron, aposentado,
# tinha ~120 MB, por isso o padrão é 300 MiB); anexos do chat continuam limitados por
# MAX_UPLOAD_BYTES. Se houver proxy reverso na frente (nginx etc.), o limite de
# corpo dele também precisa comportar isso (nginx: client_max_body_size 300m).
MAX_REQUEST_BYTES=314572800

# LiveKit WebRTC
LIVEKIT_URL="https://livekit.seudominio.com"
LIVEKIT_API_KEY="sua-livekit-api-key"
LIVEKIT_API_SECRET="sua-livekit-api-secret-forte"

# Busca de GIFs no seletor (a API do Tenor acabou em junho de 2026).
# KLIPY (https://partner.klipy.com, grátis; exige o placeholder "Search KLIPY"
# na busca, que o app já mostra) ou GIPHY (https://developers.giphy.com; a
# chave beta grátis tem ~100 buscas/hora — o servidor guarda as respostas por
# 10 min no Redis para render mais). Sem chave, a busca some e o seletor
# continua com favoritos e os GIFs já postados no servidor.
KLIPY_API_KEY=""
GIPHY_API_KEY=""
# Com as duas chaves, qual usar: klipy | giphy
GIF_PROVIDER=""

# Moderação assistida (o dono liga em Configurações do servidor > Moderação assistida).
# As regras locais sempre rodam (palavras proibidas, links de golpe, spam, menções em
# massa). Com esta chave, as mensagens que as regras acharem suspeitas também são lidas
# pelo Claude (API da Anthropic), com as poucas mensagens antes delas; só essas mensagens
# saem do seu servidor. No máximo 200 por servidor por hora. Sem a chave, os servidores
# que ligarem a função ficam só com as regras.
ANTHROPIC_API_KEY=""
# O modelo usado (padrão claude-opus-5-5; o claude-haiku-5-5 custa bem menos).
AUTOMOD_MODEL="claude-opus-5-5"

# Federação com outras instâncias do Dissonance (seção 5; experimental).
# off (padrão): nada muda. allowlist: só as instâncias adicionadas no painel de administração.
# open: qualquer instância, menos as bloqueadas.
FEDERATION="off"
# O nome desta instância para as outras. Padrão: o host do FRONTEND_URL sem "www.".
# Nunca mude depois que a instância federar: todo endereço e toda chave lembrada apontam para ele.
FEDERATION_DOMAIN=""
# Onde está o código-fonte desta instância (o cartão que as outras instâncias leem mostra; AGPL).
SOURCE_URL="https://github.com/..."
# Por onde os apps de outras instâncias alcançam o LiveKit desta para chamadas hospedadas aqui,
# quando o LIVEKIT_URL é um endereço interno. Padrão: o endereço da própria instância (LiveKit
# atrás do mesmo proxy).
LIVEKIT_PUBLIC_URL=""

# Conferências de fora para quem monta a própria instância com o ./dissonance: o endereço de onde
# chamam, e se o domínio deles responde de fora (docs/security.md, seção 4). Ligadas por padrão;
# desligadas respondem 404.
SELFHOST_CHECKS="on"
```

---

## 3. Backup e Restauração do Banco de Dados PostgreSQL

### Backup Manual
```bash
# Executar dump do banco dentro do container
podman compose exec postgres pg_dump -U dissonance dissonance_prod | gzip > backup_dissonance_$(date +%Y%m%d_%H%M%S).sql.gz
```

### Restauração do Backup
```bash
# Descompactar e restaurar
gunzip -c backup_dissonance_20261028.sql.gz | podman compose exec -i postgres psql -U dissonance dissonance_prod
```

### Toda noite, cifrado, fora da máquina

O serviço `backup` do `compose.prod.yaml` ([`infra/backup`](../../infra/backup))
copia o banco, os arquivos enviados e o `.env` toda noite para um bucket
compatível com S3 (Cloudflare R2, Backblaze B2…). O restic cifra tudo antes
de sair da máquina. Ficam guardadas 7 cópias diárias, 4 semanais e 6
mensais. Sem um destino no `.env`, ele só espera.

**1. O bucket.** Crie um privado, e uma chave que possa ler e gravar objetos
**só nesse bucket**. No Backblaze B2, configure também o ciclo de vida do
bucket como "Keep only the last version", ou os arquivos apagados continuam
ocupando espaço.

**2. O `.env`**, no servidor:

```bash
cd /opt/dissonance
openssl rand -hex 20     # uma frase secreta: guarde no gerenciador de senhas AGORA
chmod 600 .env
nano .env                # acrescente as linhas abaixo
```

```bash
BACKUP_REPOSITORY=s3:https://<id da conta>.r2.cloudflarestorage.com/<bucket>
BACKUP_S3_KEY_ID=<id da chave de acesso>
BACKUP_S3_SECRET=<chave de acesso secreta>
BACKUP_PASSWORD=<a frase secreta>
# UTC
BACKUP_TIME=07:00
```

**Sem a frase secreta nenhum backup pode ser lido, por ninguém.** A que está
no `.env` se perde junto com a máquina.

**3. Ligue**, e faça a primeira cópia agora:

```bash
export COMPOSE_FILE=compose.yaml:compose.prod.yaml
docker compose up -d backup
docker compose exec backup backup run
docker compose exec backup restic snapshots
```

**Conferindo:** `cat .backup/last` diz quando o último terminou, e
`.backup/failed` existe quando o último falhou (o `docker compose logs backup`
diz por quê). Ninguém é avisado: olhe de vez em quando.

### Restaurando numa máquina nova

Num clone novo, antes de qualquer outra coisa rodar. Coloque onde os backups
estão num arquivo que só você possa ler, `/root/restore.env` (`chmod 600`):

```bash
RESTIC_REPOSITORY=s3:https://<id da conta>.r2.cloudflarestorage.com/<bucket>
RESTIC_PASSWORD=<a frase secreta>
AWS_ACCESS_KEY_ID=<id da chave de acesso>
AWS_SECRET_ACCESS_KEY=<chave de acesso secreta>
```

```bash
export COMPOSE_FILE=compose.yaml:compose.prod.yaml
docker build -t dissonance-backup infra/backup
docker run --rm --env-file /root/restore.env -v "$PWD:/host" dissonance-backup restore-files
nano .env                                  # LIVEKIT_NODE_IP: o endereço da máquina nova
docker compose run --rm backup restore-db
docker compose up -d --build
rm /root/restore.env
```

Uma instância feita com o `./dissonance setup` usa o `./dissonance restore`.

---

## 4. Reverse Proxy com HTTPS (Nginx / Caddy)

Exemplo de configuração Nginx com suporte a WebSockets (`/socket`) e LiveKit:

```nginx
server {
    listen 443 ssl http2;
    server_name seudominio.com;

    ssl_certificate /etc/letsencrypt/live/seudominio.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/seudominio.com/privkey.pem;

    # Frontend SPA
    location / {
        root /var/www/dissonance/dist;
        try_files $uri $uri/ /index.html;
    }

    # Backend API
    location /api/ {
        proxy_pass http://127.0.0.1:4000;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # Phoenix Channels WebSocket
    location /socket {
        proxy_pass http://127.0.0.1:4000/socket;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "Upgrade";
        proxy_set_header Host $host;
    }
}
```


---

### De olho em ataques

A aba **Ataques** do painel admin (só admins, no web e no app desktop)
mostra o que o backend recusou na última hora, minuto a minuto: limites de
entrada e por pessoa que foram atingidos, senhas e códigos errados,
requisições de endereços bloqueados, requisições grandes demais ou de
outros sites, e sockets abertos sem sessão. Ela lista os endereços que
mais causaram isso nos últimos 10 minutos e diz se está tudo calmo, se
vale ficar de olho ou se parece um ataque. Qualquer endereço da lista (ou
digitado) pode ser bloqueado por uma hora, um dia, uma semana ou até ser
desbloqueado: toda requisição e todo socket vindo dele são recusados com
403. Os bloqueios ficam no registro do admin.

- **Use `TRUST_PROXY=true`** atrás do proxy. Sem ele, toda requisição
  parece vir do proxy, a aba mostra um endereço só, e esse endereço não
  pode ser bloqueado (endereços privados e locais nunca podem: deixariam
  todo mundo de fora).
- **Ela não vê ataque de volume.** Uma enxurrada que enche a conexão do
  servidor nunca chega ao backend. Só uma proteção na frente do servidor
  segura isso: Cloudflare (ou outro proxy que absorva enxurradas) ou a
  proteção contra DDoS do provedor.
- As contagens ficam na memória do backend: reiniciar zera, e com vários
  backends cada um conta a sua parte.

## 5. Federação com outras instâncias (guia de quem opera)

A federação deixa as pessoas desta instância entrar em servidores de outras
instâncias do Dissonance como convidadas, ser amigas e conversar (sempre com
criptografia de ponta a ponta) com pessoas de lá
([federation.md](federation.md)). Ela é **experimental** e vem desligada:
passou por revisões de segurança internas e ainda nenhuma independente
([security.md](security.md), seção 8). Ligue só com instâncias cujos
operadores você conhece.

### O que ela precisa

- **Um domínio que nunca muda** (`FEDERATION_DOMAIN`, por padrão o host do
  `FRONTEND_URL` sem `www.`). Todo endereço e toda chave que as outras
  instâncias lembram apontam para ele.
- **HTTPS na porta 443** com um certificado válido, alcançável pela
  internet. As rotas da federação ficam em `/api/`, que o proxy da seção 4
  já passa para o backend; não há mais nada para abrir.
- **`TRUST_PROXY=true`** atrás do proxy, para os limites por endereço IP
  (entradas de convidados, pedidos que fazem esta instância buscar uma
  chave) verem o endereço real.
- **Voz para chamadas entre instâncias.** Pessoas de outras instâncias
  entram em chamadas hospedadas aqui pelo LiveKit desta instância. Defina
  `LIVEKIT_PUBLIC_URL` com o endereço pelo qual elas o alcançam (`wss://…`)
  quando o `LIVEKIT_URL` é interno; sem ele, vale o endereço da própria
  instância, que funciona quando o LiveKit está atrás do mesmo proxy
  (`/rtc`).
- **Backup do banco e da `DATA_ENCRYPTION_KEY`**, que cifra a chave da
  instância. Perder essa chave faz todo par pausar esta instância até os
  operadores dele confiarem na nova.

Em casa em vez de numa VPS: [federation.md](federation.md), seção 17.

### Ligando

1. Escolha um modo e coloque no `.env`, depois reinicie o backend:
   - `FEDERATION=allowlist` (recomendado): só as instâncias que a equipe
     adicionar no painel de administração.
   - `FEDERATION=open`: qualquer instância que não esteja bloqueada. Cada
     uma continua limitada, mas quem tem muitos domínios vira muitos pares.
2. Defina `SOURCE_URL` com o endereço do código da sua instância (a AGPL
   pede que você o ofereça a quem a usa, convidados incluídos).
3. Em **Painel de administração > Federação**, copie a **impressão digital
   da chave** desta instância e entregue à equipe da outra instância por um
   canal em que você confia (não o mesmo chat que vocês vão federar).

### Adicionando uma instância

1. **Painel de administração > Federação**: digite o domínio dela e cole a
   impressão digital que a equipe dela te deu, depois **Adicionar**. Com
   impressão digital, nem o primeiro contato é aceito na confiança; sem
   ela, a chave vem do cartão da instância.
2. Eles fazem o mesmo com a sua. Até fazerem, os pedidos para eles são
   recusados (`not_allowed`) e esperam na fila.
3. **Testar conexão** manda um pedido assinado e mostra a resposta.

### No dia a dia

- A lista mostra o status de cada instância, o último contato e quantos
  itens esperam entrega para ela. Os itens são tentados de novo por até 7
  dias (as esperas crescem até uma hora); depois disso a instância aparece
  como inalcançável desde aquela data.
- **Pausar** para de falar com uma instância por um tempo; **Bloquear**, de
  vez. Qualquer um dos dois, ou **Remover**, encerra na hora as sessões de
  convidado das pessoas dela aqui. O que espera por ela fica na fila
  enquanto está pausada.
- **Chave mudou.** Quando a chave de uma instância muda sem ser assinada
  pela antiga, ela é pausada e marcada. É uma reinstalação ou um ataque:
  pergunte à equipe dela, por um canal em que você confia, se reinstalaram
  e qual é a impressão digital nova, antes de **Confiar na chave nova**.
- **Nova chave** cria uma chave nova para esta instância, assinada pela
  atual, para as outras continuarem confiando. Só é preciso se você acha
  que a chave vazou.
- Donos de servidor podem deixar convidados de fora do servidor deles
  (configurações do servidor).
- Toda mudança neste painel vai para o registro de administração.

### Desligando

`FEDERATION=off` e reiniciar. Nada mais é mandado nem aceito, e toda sessão
de convidado aqui para de funcionar na hora. O que outras instâncias já têm
(cartões das suas pessoas, cópias de conversas cifradas) fica com elas.

### Desenvolvimento

Duas ou três instâncias na mesma máquina, por HTTP simples:
`FEDERATION_INSECURE_HTTP=true` e um `PORT` e um `FEDERATION_DOMAIN`
(`127.0.0.1:4001`) diferentes para cada uma. O backend se recusa a subir
com isso em produção.

## 6. Cobrar pela hospedagem (guia de quem opera)

Uma instância pode cobrar pela hospedagem de servidores: os servidores
novos começam num plano gratuito com limites, e os membros compram vagas
para tirá-los ([hosting-plans.md](hosting-plans.md)). Vem desligado, e uma
instância para você e seus amigos não precisa de nada disso.

### O que ela precisa

- **Uma empresa que o provedor de pagamentos aceite.** A AbacatePay é o
  único provedor por enquanto (cartão, em reais). Ela pede um CNPJ (um MEI
  basta) e uma conta verificada; até lá a conta fica em modo de teste.
- **HTTPS num endereço público.** O provedor manda quem pagou de volta para
  o `FRONTEND_URL` e chama `https://<seu domínio>/api/webhooks/abacatepay`,
  que o proxy da seção 4 já repassa ao backend.
- **E-mail funcionando** ([email.md](email.md)): os avisos de pagamento que
  falhou ou de vagas que acabaram também vão por e-mail.
- **Os seus termos, publicados em algum lugar** (`BILLING_TERMS_URL`): o
  que é vendido, como cancelar, reembolsos. Os aplicativos apontam para
  eles ao lado do botão que leva ao pagamento. O que eles precisam dizer é
  a lei do seu país, não este código: no Brasil, uma compra feita pela
  internet pode ser cancelada em até sete dias, e uma venda pede nota
  fiscal.
- **Backups do banco de dados:** quem paga o quê está nele.

### Ensaiando antes

`BILLING=test` funciona como `on` com a **chave de teste** do provedor
(`abc_dev_…`): o checkout é o deles, e o pagamento é simulado na página
deles. As duas coisas nunca se misturam: uma chave de teste não vende nada
com `BILLING=on`, e uma chave de produção não vende nada com
`BILLING=test`. O backend avisa no log quando sobe.

Ensaie numa **cópia da instância, com o próprio banco de dados**, não na
que as pessoas usam. No modo de teste qualquer um deixa o próprio servidor
pago de graça, os servidores criados nesse meio tempo ficam no plano
gratuito para sempre, e as assinaturas feitas ficam no banco presas à
conta de teste.

### Ligando

1. No painel do provedor, pegue a chave de produção e crie um webhook para
   `https://<seu domínio>/api/webhooks/abacatepay`, com todos os eventos
   que ele oferecer (os que este código não usa são ignorados) e um segredo
   de 32 caracteres aleatórios ou mais.
2. No `.env`: `BILLING=on`, `ABACATEPAY_API_KEY`,
   `ABACATEPAY_WEBHOOK_SECRET` e `BILLING_TERMS_URL`. Depois recrie o
   backend (`docker compose -f compose.yaml -f compose.prod.yaml up -d backend`):
   um restart simples não lê o `.env` de novo.
3. Confira:
   - o log do backend não tem nenhuma linha começando com `[Billing]` sobre
     a configuração, e o `/api/health` diz `"billing": true`;
   - a página Plano de um servidor novo mostra os preços e o formulário de
     compra;
   - compre uma vaga você mesmo, com um cartão de verdade. O servidor fica
     pago, e o painel do provedor mostra os webhooks dele respondidos com
     200. Depois reembolse por lá: o servidor encerra a assinatura sozinho.

### O que muda para as pessoas

- **Os servidores que existem quando você liga** são legados: sem limites,
  para sempre, e sem nada para comprar.
- **Os servidores novos** começam no plano gratuito, ou num teste de alguns
  dias se o dono aceitar. Os limites estão na seção 3 do
  [hosting-plans.md](hosting-plans.md).
- **Ninguém é removido e nada é apagado** por falta de pagamento: o
  servidor volta ao plano gratuito, e o que passa dos limites só não pode
  crescer.

### No dia a dia

- **Os preços** são linhas da tabela `billing_prices` (uma vaga por ciclo,
  em centavos). Um produto no provedor não pode ser alterado, então um
  preço novo é uma linha nova: insira e marque `active = false` na antiga.
  Quem já paga continua no preço em que comprou.
- **Os limites** são a coluna `limits` da tabela `plans`, lida a cada
  conferência: uma mudança vale na hora.
- **Reembolsos** são feitos no painel do provedor. Quando o provedor
  confirma um, a assinatura termina aqui e as vagas dela saem.
- **Problemas** aparecem no log, em linhas começando com `[Billing]`, e na
  tabela `billing_events`, onde cada webhook recebido tem o seu resultado.
  Um webhook que se perdeu é recuperado: o provedor é consultado de novo a
  cada hora sobre uma renovação vencendo, e uma vez por dia sobre o resto.

### Desligando

Para **parar de vender** e continuar atendendo quem já paga, deixe
`BILLING=on` e marque `active = false` em todos os preços: nada mais é
oferecido, e as assinaturas seguem até quem paga cancelar.

`BILLING=off` (e recriar o backend) tira todos os limites e para todo o
resto também: **a instância deixa de acompanhar as assinaturas, mas o
provedor continua cobrando.** Cancele-as antes no painel do provedor.

## 7. Um servidor que acompanha a `main`

Para um servidor que deve rodar sempre o código mais novo, e não as versões
que o `./dissonance update` instala. O servidor olha a `main` a cada cinco
minutos e se atualiza sozinho, então o GitHub não guarda nenhuma chave dele
([`infra/deploy/follow-main.sh`](../../infra/deploy/follow-main.sh)). O
servidor do próprio projeto é atualizado assim.

**Quando ele atualiza.** Todo commit que a `main` recebeu desde a última
atualização veio de um pull request mesclado, e o resultado mais novo de cada
verificação desses pull requests é bom. Se uma verificação ainda está
rodando, ele espera. Uma que falhou, ou um commit enviado direto para a
`main`, segura a atualização até um merge seguinte passar na mesma
verificação (no caso do envio direto, até você rodar à mão). Ou seja: **quem
pode mesclar na `main` pode rodar código no servidor.**

**O que ele faz.** Compila as imagens, salva o banco em
`/var/backups/dissonance` (guardado por 14 dias), reinicia e espera os
containers ficarem saudáveis. Depois reduz o cache de compilação do Docker a
10 GB (o da máquina toda, não só o do Dissonance). Se a compilação ou o backup falhar, nada do que
está rodando mudou. Uma atualização que falhou não é tentada de novo sozinha:
o próximo merge é, ou você roda à mão. Um merge que só muda documentação, os
apps de desktop ou o `.github/` não reinicia nada.

Essas cópias são só o caminho de volta de uma atualização ruim. Elas não têm
os arquivos enviados e ficam no mesmo disco: tenha também um backup toda
noite em outro lugar (seção 3).

### Configurando

Como root, com tudo já rodando em `/opt/dissonance` e o `.env` lá. O `.env` e
os arquivos enviados não são tocados; qualquer outro arquivo diferente da
`main` é substituído.

```bash
apt install git jq curl
cd /opt/dissonance
chown root:root .
git init -b main .
git remote add origin https://github.com/Dissonance-Corp/dissonance.git
git fetch origin main && git reset --hard FETCH_HEAD
sh infra/deploy/follow-main.sh --now     # a primeira atualização, com você olhando
cp infra/deploy/dissonance-follow-main.* /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now dissonance-follow-main.timer
```

Se o repositório for privado, antes coloque um token em
`/etc/dissonance-github-token` (`chmod 600`): um "fine-grained", só deste
repositório, que só possa **ler** Contents, Pull requests e Actions. O
`git fetch` acima pede um acesso: qualquer nome de usuário, e o token como
senha.

Nada mais pode fazer deploy na mesma pasta: desligue qualquer workflow que
faça. Guarde uma cópia do `.env` fora do servidor.

### No dia a dia

| Comando | O que faz |
| --- | --- |
| `journalctl -u dissonance-follow-main -n 50` | O que as últimas execuções fizeram, ou por que estão segurando |
| `systemctl list-timers dissonance-follow-main.timer` | Quando é a próxima |
| `sh infra/deploy/follow-main.sh --now` | Atualiza agora, digam o que disserem as verificações (também depois de uma que falhou) |
| `systemctl stop dissonance-follow-main.timer` | Para de acompanhar, até o `start` ou a próxima reinicialização (`disable --now`: de vez) |

Ninguém é avisado quando uma atualização falha: o site continua na versão
antiga, ou o `systemctl --failed` lista o serviço.

### Voltando atrás

Uma versão nova pode ter mudado o banco, então voltar significa restaurar a
cópia feita logo antes dela. **O que as pessoas escreveram desde então se
perde.**

```bash
cd /opt/dissonance
export COMPOSE_FILE=compose.yaml:compose.prod.yaml
systemctl disable --now dissonance-follow-main.timer
ls -t /var/backups/dissonance            # before-<a versão nova>-<quando>.dump
git reset --hard <a versão para a qual voltar>
docker compose stop backend
docker compose exec -T postgres sh -c 'dropdb --force -U "$POSTGRES_USER" "$POSTGRES_DB" && createdb -U "$POSTGRES_USER" "$POSTGRES_DB"'
docker compose exec -T postgres sh -c 'pg_restore --exit-on-error -U "$POSTGRES_USER" -d "$POSTGRES_DB"' < /var/backups/dissonance/<arquivo>
docker compose up -d --build --wait
```

Ligue o timer de novo quando a `main` tiver a correção.
