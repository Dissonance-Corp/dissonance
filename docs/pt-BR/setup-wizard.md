# Assistente de instalação: desenho

[English](../setup-wizard.md) · **Português (Brasil)**

**Situação:** as decisões da seção 2 foram tomadas em 18/11/2026, todas como
recomendado. **Construído:** os sete passos da seção 8. O `./dissonance
setup` monta uma instância que funciona, o `status`, o `update` e o `logs` a
mantêm entre versões do servidor, ela tem backup toda noite e volta em outra
máquina com o `restore`, confere de fora que a instância é alcançável, e o
[deployment.md](deployment.md) começa por ele. A seção 9 lista o que vem
depois. Detalha a seção 17.3 do [federation.md](federation.md).

Um programa que instala uma instância do Dissonance numa máquina, com as
práticas da seção 17.2 do federation.md, para ninguém precisar ler o
[deployment.md](deployment.md) para acertar. É para quem tem uma VPS
pequena, um PC em casa ou uma placa pequena, sabe abrir um terminal e colar
um comando, mas nunca rodou Phoenix, LiveKit nem Caddy.

## 1. O que ele faz

```
$ git clone https://github.com/…/dissonance && cd dissonance
$ ./dissonance setup
```

1. **Pergunta**, uma coisa de cada vez, cada uma com um padrão:
   - onde roda: uma VPS, um PC em casa, uma placa pequena;
   - o domínio (`chat.exemplo.com`) e um e-mail para o certificado
     (Let's Encrypt);
   - quem pode se cadastrar: `invite` (padrão), `open`, `closed`
     (`SERVER_INVITE_SIGNUP=on`, posto no `.env` à mão, faz os links de convite
     dos servidores de chat também criarem contas: [security.md](security.md));
   - o nome da instância;
   - federação: `off` (padrão), `allowlist`, `open`, com o que cada um quer
     dizer;
   - para onde vão os backups (seção 5).
2. **Confere**, e explica cada falha em palavras simples, com o que fazer:

   | Conferência | Como |
   | --- | --- |
   | Docker com Compose v2, ou Podman 5 com `podman compose` | `docker compose version` / `podman compose version` |
   | Memória e disco | `/proc/meminfo`, `df`; os mínimos medidos no passo 1 da seção 8 |
   | Portas 80, 443, 7881/tcp, 7882/udp livres nesta máquina | `ss -lntu` |
   | O domínio aponta para esta máquina | os registros A/AAAA do domínio contra o endereço público desta máquina |
   | O endereço público desta máquina | perguntado a um serviço de fora quando a pessoa concorda (decisão 4); senão o endereço público nas interfaces da própria máquina (uma VPS), ou digitado (em casa) |
   | Atrás de CGNAT | o endereço do roteador está em `100.64.0.0/10`, ou é diferente do público |
   | Alcançável de fora na 443 e na 7881 | só se a pessoa concordar: uma conferência de fora conecta de volta (decisão 4) |

   Uma conferência que falha para a instalação, menos "alcançável de fora",
   que pode ser pulada (uma VPS cujo firewall do provedor ainda está sendo
   aberto).
3. **Escreve**, na pasta de onde roda:
   - o `.env` com segredos novos, modo `600` (seção 4), e o endereço
     público desta máquina para o LiveKit (`LIVEKIT_NODE_IP`);
   - a configuração do backup (seção 5).

   A pilha em si, o `compose.selfhost.yaml`, é um arquivo do repositório
   (seção 3), não escrito pelo assistente.
4. **Sobe** a pilha, espera o `/health` e mostra:
   - o endereço do app web;
   - o **código de configuração** da primeira conta (o que o backend escreve
     no log, `Accounts.setup_code/0`);
   - a frase de recuperação do backup, **uma vez**, com para que serve.

Outros comandos, todos no mesmo programa:

| Comando | O que faz |
| --- | --- |
| `./dissonance status` | Containers, `/health`, validade do certificado, último backup, disco livre |
| `./dissonance update` | Vai para a próxima versão (decisão 3), recompila ou baixa (decisão 2), reinicia; o banco migra ao subir |
| `./dissonance backup` | Um backup agora |
| `./dissonance restore` | Restaura o backup mais novo num clone novo, numa máquina nova: só pergunta onde os backups estão e a frase |
| `./dissonance logs` | O log do backend, para pedir ajuda |

Ele fala inglês, ou português quando o sistema fala (`LANG`), como esta
documentação. Ele nunca manda nada para lugar nenhum sem a pessoa pedir: sem telemetria,
sem conta no projeto. A única chamada para fora é a conferência opcional de
alcance, e o programa diz o que manda antes de mandar.

Ele **não** é uma página servida por uma instalação nova: uma instância
esperando na internet para ser configurada é a corrida que o código de
configuração existe para impedir ([security.md](security.md), seção 1).

## 2. Decisões

Tomadas em 18/11/2026, as quatro como recomendado (a primeira opção de
cada uma).

1. **Em que ele é escrito.**
   - **Script de shell POSIX no repositório** (`./dissonance`), recomendado.
     Roda onde o Docker roda, não precisa de nada instalado, e a pessoa
     consegue ler o que ele faz. É conferido com o ShellCheck, e com um teste
     de ponta a ponta num container (seção 8).
   - Um binário em Rust: erros e testes melhores, mas precisa ser compilado
     para cada plataforma e publicado, e ninguém consegue lê-lo antes de
     rodá-lo como root.
   - Um comando da release Elixir: precisa do backend compilado antes da
     primeira pergunta.
2. **De onde vêm as imagens.**
   - **Compiladas na máquina, como a produção faz hoje** (recomendado para a
     primeira versão). Não precisa de CI nova nem de registro. A compilação
     demora e precisa de mais memória do que rodar; numa placa pequena pode
     não caber (medido no passo 1).
   - Imagens prontas, publicadas pelo workflow de release no GitHub
     Container Registry para amd64 e arm64. Instala em um minuto, placas
     pequenas funcionam, mas cada versão passa a compilar quatro imagens (as
     arm64 em emulação ou num runner arm64), o que custa tempo de runner, e o
     registro fica público quando o repositório ficar.
3. **Para onde uma atualização vai.**
   - **Versões do servidor**: uma tag `server-vX.Y.Z` na `main`, cortada
     como as do nativo (vários PRs mesclados de uma vez), com notas dizendo o
     que quem opera precisa fazer (recomendado). O `update` vai para a tag
     mais nova e nunca para uma `main` pela metade.
   - Seguir a `main`, como o servidor de produção faz: todo merge chega a
     toda instância, inclusive o que foi mesclado há uma hora.
4. **As conferências de fora** (o endereço público desta máquina, e se a
   443 e a 7881 estão alcançáveis).
   - **Uma rota pequena na instância do próprio projeto** (recomendado):
     `GET /api/selfhost/ip` responde o endereço de quem chamou; `POST
     /api/selfhost/reach {domain}` conecta de volta àquele domínio na 443 e
     na 7881 e diz o que funcionou, com limite por IP. A pessoa é perguntada
     antes de cada uma, e avisada de que isso conta o endereço dela para
     www.dissonance.com.br. O que aquela instância responde é a palavra de
     outra máquina, e vai parar no `.env` e em comandos rodados como root.
     Por isso o assistente pega um valor só de uma resposta (não um por
     linha), só as letras, dígitos, pontos, traços e sublinhados dele, e só
     aceita um endereço quando o valor inteiro é um endereço IPv4. Ele grava
     o `.env` sem montar um programa de sed com um valor (`set_env`). O
     `infra/selfhost-test/unit.sh` roda essas funções contra respostas
     escritas para fazer estrago.
   - Um serviço de terceiros para o endereço (ifconfig.me e parecidos), e
     nenhuma conferência de alcance: a pessoa aprende a testar pelo celular
     nos dados móveis.

O resto da página segue essas respostas.

## 3. A pilha que ele escreve

`compose.yaml` + `compose.prod.yaml` + `compose.selfhost.yaml`, este último
no repositório, lendo o `.env`:

- **Um serviço `edge`: Caddy nas portas 80 e 443**, que obtém e renova o
  certificado sozinho (Let's Encrypt, com o e-mail dado). Faz o papel do
  Caddy que a VPS de produção roda fora da pilha, e passa tudo para o Caddy
  do frontend, sem mudança. O HSTS continua onde está.
- **Nada mais publicado:** o backend e o frontend escutam em `127.0.0.1`
  (`PUBLISH_IP`), e o Postgres já escuta. Portas publicadas pelo Docker
  passam por fora do `ufw`, então é o endereço de escuta que as mantém fora
  da internet.
- **Sem LocalStack.** Os arquivos enviados ficam no disco
  (`backend/priv/static/uploads`); o S3 é só uma cópia sem garantia. Uma
  mudança pequena no backend desliga a cópia quando `S3_ENDPOINT` está
  vazio, em vez de falhar em silêncio, e deixa as variáveis `S3_*`
  opcionais.
- **LiveKit** na rede do host com a configuração da produção, o endereço
  público em `LIVEKIT_NODE_IP`, `LIVEKIT_URL=wss://<domínio>` (a rota
  `/rtc`), e as regras de firewall para 7881/tcp e 7882/udp impressas.
- **`restart: unless-stopped`** em tudo, para a instância voltar depois de
  um reinício assim que o Docker voltar (o assistente liga o serviço do
  Docker).

## 4. O `.env`

Tudo sem o que o backend se recusa a subir, e nada que ele não precise:

| Variável | Valor |
| --- | --- |
| `SECRET_KEY_BASE` | 64 bytes aleatórios, em hexadecimal |
| `DATA_ENCRYPTION_KEY` | 32 bytes aleatórios, em hexadecimal (no mínimo 32, `runtime.exs`) |
| `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET` | um nome aleatório, e 32 bytes aleatórios em hexadecimal (`LiveKit.Credentials` recusa o par de desenvolvimento e segredos menores) |
| `POSTGRES_PASSWORD`, `DATABASE_URL` | aleatória, e o endereço com ela (o padrão do compose tem uma senha fixa) |
| `FRONTEND_URL`, `PUBLIC_URL`, `APP_URL` | `https://<domínio>` |
| `REGISTRATION`, `SERVER_NAME` | as respostas |
| `FEDERATION`, `FEDERATION_DOMAIN`, `SOURCE_URL` | as respostas; o domínio é definitivo depois que federar |
| `TRUST_PROXY` | `true` |
| `PUBLISH_IP` | `127.0.0.1` |

Os segredos vêm de `/dev/urandom` (`od`, ou `openssl rand` quando existe).
O `.env` nunca é sobrescrito: rodar `setup` de novo numa pasta configurada
só oferece `status` e `update`.

## 5. Backups

**restic**, num container, toda noite num horário sorteado na instalação
(para nem toda instância bater num destino compartilhado ao mesmo tempo):

- **O quê:** um `pg_dump` do banco, a pasta dos arquivos enviados, e o
  `.env` (que guarda a `DATA_ENCRYPTION_KEY`, sem a qual a chave da
  federação e os segredos de dois fatores se perdem).
- **Para onde:** uma pasta (outro disco, montado), ou qualquer bucket
  compatível com S3 (Backblaze B2, Cloudflare R2…). O restic cifra antes de
  qualquer coisa sair da máquina. Um servidor SFTP vem depois: precisa de
  uma chave SSH entregue ao container do backup.
- **Como:** um serviço `backup` no `compose.prod.yaml` (`infra/backup`:
  `postgres:16-alpine`, para o `pg_dump` bater com o banco, e o restic),
  esperando o `BACKUP_TIME`. O `update` faz um antes de trocar de versão,
  já que as migrações só andam para a frente.
- **A frase** tem 30 caracteres em base32 de Crockford (150 bits), em
  grupos de cinco, gerada e mostrada uma vez; o assistente pede para a
  pessoa guardá-la no gerenciador de senhas e digitar de volta os últimos
  quatro caracteres. Ela também fica no `.env`, de que os backups da noite
  precisam, e que vai dentro de todo backup: então **onde os backups estão
  e a frase são tudo o que uma restauração precisa**.
- **Guardados:** 7 diários, 4 semanais, 6 mensais
  (`restic forget --prune`).
- O `status` mostra o último backup e avisa depois de dois dias sem nenhum,
  ou quando o último falhou.
- **Restauração**, num clone novo na máquina nova: a imagem do backup
  sozinha (ainda sem `.env`, então sem compose) traz de volta o `.env`, os
  arquivos e o dump; o LiveKit ganha o endereço da máquina nova; o dump
  entra no banco vazio antes de o backend subir pela primeira vez; depois a
  instância sobe como na instalação. O domínio precisa passar a apontar
  para a máquina nova; ela sobe mesmo assim e responde quando ele apontar.

## 6. Em casa

- **Atrás de CGNAT** a primeira versão para e explica: a instância não pode
  ser alcançada, e a solução é um túnel por uma VPS pequena (WireGuard), que
  vem numa versão posterior (seção 9). Cloudflare Tunnel e parecidos não são
  oferecidos: eles terminam o TLS nas máquinas deles (federation.md, seção
  17.2).
- **Redirecionamento de portas**: o assistente não consegue abrir o
  roteador; ele imprime quais portas redirecionar (80, 443, 7881/tcp,
  7882/udp) para qual endereço da rede local, e confere de novo.
- **Um endereço de casa que muda**: o domínio precisa acompanhá-lo. O
  assistente explica DNS dinâmico e confere que o nome aponta para cá; ele
  mesmo não configura um cliente de DNS dinâmico.
- **O endereço de casa fica visível** para todo mundo que usa a instância.
  O assistente diz isso quando roda em casa.

## 7. Plataformas

- **Linux** com Docker ou Podman: Debian/Ubuntu, Fedora, Arch, em amd64.
- **arm64** (Raspberry Pi 4/5 com 4 GB ou mais): a compilação cabe em 2 GB
  (passo 1), e o teste de ponta a ponta inteiro passa em arm64 sob QEMU
  (`SELFHOST_TEST_PLATFORM=linux/arm64 infra/selfhost-test/run.sh`). Ainda
  não testado numa placa de verdade, onde a primeira compilação vai
  demorar.
- **Windows** pelo WSL 2 com Docker Desktop ou Podman: o mesmo script. Um PC
  que dorme ou reinicia para atualizar derruba a instância junto; o
  assistente avisa.
- macOS: não é alvo (uma instância precisa de uma máquina que fica ligada).

## 8. Ordem do trabalho

1. **Medir.** Feito em amd64 (18/11/2026), compilando em containers
   limitados a 2 CPUs e a um teto de memória, sem swap:

   | Teto | Frontend (`npm ci` + build) | Backend (deps + release) |
   | --- | --- | --- |
   | 2 GB | 69 s, pico 1,9 GiB (com cache de página) | 70 s, pico 1,0 GiB |
   | 1,5 GB | o Node aborta | cabe |
   | 1 GB | o Node aborta | cabe |

   Rodando, a pilha inteira ocupa uns 290 MiB (backend 160, Postgres 79, o
   resto menos de 16 cada); as imagens, cerca de 1 GB. Então as
   conferências pedem **2 GB de memória com swap** e **8 GB de disco
   livre** (imagens, cache de compilação, espaço para o banco e os
   arquivos). O processador era de desktop (Ryzen 7 5700X): uma VPS pequena
   compila várias vezes mais devagar.

   As mesmas compilações em **arm64**, sob QEMU naquela máquina (bem mais
   lento que uma placa de verdade, mas a memória é a da placa): o frontend
   em 771 s com pico de 2 GiB (com cache de página), o backend em 497 s com
   1,2 GiB. As duas cabem em 2 GB. O Redis se recusou a subir ali até ser
   avisado para ignorar a conferência de um bug de kernel arm64 que só
   atinge saves em segundo plano, que este Redis nunca faz
   (`compose.yaml`).
2. **A pilha:** `compose.selfhost.yaml` (Caddy `edge`, sem LocalStack,
   endereços de escuta), a mudança do S3 no backend, a configuração
   self-hosted do LiveKit. Testada à mão numa VM com um domínio de verdade.
3. **`setup`:** perguntas, conferências, `.env`, subir, código de
   configuração. Limpo no ShellCheck. Feito; o teste é o
   `infra/selfhost-test/run.sh`, com um domínio `*.localhost` (o
   certificado do próprio Caddy) em vez do Pebble, rodado pelo
   `.github/workflows/selfhost.yml`. Um teste de ponta a ponta roda o
   assistente sem interação (`--answers arquivo`) num container Debian com
   Docker dentro, contra um servidor ACME local (Pebble) em vez do Let's
   Encrypt, e entra com o código de configuração. Roda no runner Linux
   self-hosted, só quando o assistente ou os arquivos de compose mudam.
4. **`status`, `update`, `logs`**, com tags de versão do servidor
   (decisão 3). Feito. O `setup` instala a tag `server-vX.Y.Z` mais nova
   (ou `RELEASE`) em vez da `main`. O `update` busca as tags, mostra as
   notas das versões no meio ([server-releases.md](server-releases.md)),
   pergunta (ou `--yes`), recusa quando arquivos versionados foram mudados
   aqui, faz checkout da tag e passa a vez ao `./dissonance` daquela
   versão, que recompila, reinicia e confere que o `/api/health` informa a
   versão da tag. Voltar atrás é restaurar um backup: as migrações só vão
   para a frente. O teste de ponta a ponta instala uma versão de duas e
   atualiza para a outra.
5. **Backups:** `backup` e `restore`, e o teste de restauração (backup,
   apagar, restaurar num container novo, entrar, ler uma mensagem). Feito:
   o teste de ponta a ponta envia um arquivo e cria um servidor, faz
   backup, remove a instância com o banco e a pasta, restaura num clone
   novo, entra e acha os dois.
6. **As conferências de fora** (decisão 4), no backend e no assistente.
   Feito. `GET /api/selfhost/ip` e `POST /api/selfhost/reach {domain}`
   (`Dissonance.SelfhostCheck`) respondem em qualquer instância, a não ser
   com `SELFHOST_CHECKS=off`; como são protegidas está na seção 4 do
   security.md. O assistente pergunta antes (`OUTSIDE_CHECKS`; sim por
   padrão quando alguém vê a pergunta, não num arquivo de respostas que não
   diz), guarda a resposta no `.env`, tira o endereço dali, e depois do
   `setup` e do `restore`, e em todo `status`, diz se o HTTPS e a 7881/tcp
   do LiveKit respondem de fora e o que fazer quando não respondem. A
   7882/udp não dá para conferir de fora assim.
7. **Docs:** o deployment.md ganha "o jeito fácil" no topo, apontando para
   o assistente; o jeito manual fica abaixo. en + pt-BR. Feito, e o README
   aponta para ele para quem quer uma instância, e não desenvolver.

Cada passo é um PR. Os passos 2 e 3 são a primeira versão usável.

## 9. Fora da primeira versão

- O túnel WireGuard por uma VPS, para casas atrás de CGNAT: um desenho
  próprio (quem roda o lado da VPS, como as chaves são trocadas).
- Imagens prontas, se a decisão 2 começar compilando na máquina.
- Um cliente de DNS dinâmico.
- E-mail: o assistente deixa `RESEND_API_KEY` e `SMTP_*` vazios e diz o que
  não funciona sem eles (e-mails de redefinição de senha); o cadastro por
  `invite` funciona sem e-mail.
- Trazer uma instalação manual existente para debaixo do assistente.
