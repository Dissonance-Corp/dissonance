# Guia rápido: rodar o Dissonance no Windows

[English](../windows-quickstart.md) · **Português (Brasil)**

Tempo estimado: 20 a 30 minutos (a maior parte é download e build na primeira vez).

## 1. Instalar os programas

1. **Git**: https://git-scm.com/download/win
2. **Podman** (v5 ou superior): https://podman.io/ — instale o *Podman CLI* para Windows.
3. **Docker Desktop**: https://www.docker.com/products/docker-desktop/ — é necessário só porque o `podman compose` usa o `docker-compose` dele. Não precisa deixá-lo aberto.
4. Reinicie o computador se algum instalador pedir.

> Requisito: virtualização ativada na BIOS e WSL2 disponível (`wsl --install` no PowerShell como administrador, se necessário).

## 2. Baixar o projeto

```powershell
git clone <URL-DO-REPOSITORIO> dissonance
cd dissonance
```

(Se você recebeu o projeto em um .zip, extraia e entre na pasta que contém o arquivo `compose.yaml`.)

## 3. Iniciar a máquina virtual do Podman (uma única vez)

```powershell
podman machine init
podman machine start
```

Depois de reiniciar o PC, rode só `podman machine start`.

## 4. Criar o arquivo `.env`

```powershell
copy .env.example .env
```

Abra o `.env` no Bloco de Notas ou no VS Code e ajuste:

| Variável | O que colocar |
|---|---|
| `SECRET_KEY_BASE` | Um texto aleatório longo (64+ caracteres). Para gerar: `[Convert]::ToBase64String((1..64 \| % { Get-Random -Max 256 }))` |
| `REDIS_URL` | Troque para `redis://redis:6379` |
| `FIRST_ADMIN_EMAIL` | O seu e-mail do Google |
| `GOOGLE_CLIENT_ID` e `GOOGLE_CLIENT_SECRET` | Veja o passo 5 |
| `LIVEKIT_URL`, `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET` | Voz e vídeo. Veja o passo 6 |

> **Nunca envie o seu `.env` para ninguém** (nem por mensagem, nem por git). Ele guarda senhas e chaves. Cada pessoa cria o próprio a partir do `.env.example`.
>
> **Depois de qualquer mudança no `.env`, recrie o backend**, senão ele continua usando os valores antigos:
> ```powershell
> podman compose up -d --force-recreate backend
> ```
> (Rode dentro da pasta que contém o `compose.yaml`.)

## 5. Criar as credenciais do Google (necessário para o login)

O login só funciona com Google. Cada pessoa que roda o projeto precisa das próprias credenciais.

1. Acesse https://console.cloud.google.com/ e crie um projeto.
2. Vá em **APIs e Serviços > Tela de consentimento OAuth**:
   - Tipo de usuário: **Externo**.
   - Preencha o nome do app e os e-mails.
   - Em **Usuários de teste**, adicione o seu e-mail e o de quem mais for entrar.
3. Vá em **Credenciais > Criar credenciais > ID do cliente OAuth**:
   - Tipo: **Aplicativo da Web**.
   - Origens JavaScript autorizadas: `http://localhost:5173` e `http://localhost:4000`.
   - URI de redirecionamento autorizado: `http://localhost:4000/auth/google/callback`.
4. Copie o **Client ID** e o **Client Secret** para o `.env`.

Mais detalhes: `docs/google-oauth-setup.md`.

## 6. Voz e vídeo (LiveKit Cloud)

Para voz, vídeo e compartilhamento de tela, o jeito mais simples é o **LiveKit Cloud**, que tem plano gratuito e não exige abrir portas no firewall.

1. Crie uma conta em https://cloud.livekit.io/ e um projeto.
2. No projeto, vá em **Settings > Keys** e crie uma chave. **O Secret só aparece uma vez**, então copie a API Key e o Secret juntos na hora.
3. Copie a URL do projeto (começa com `wss://` e termina com `.livekit.cloud`).
4. Preencha no `.env`, **sem aspas e sem espaços**:

```
LIVEKIT_URL=wss://SEU-PROJETO.livekit.cloud
LIVEKIT_API_KEY=APIxxxxxxxxxxxx
LIVEKIT_API_SECRET=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
```

A API Key e o Secret precisam ser do **mesmo projeto** da URL. Se criar uma chave nova, atualize os dois.

**Relógio do Windows:** o LiveKit recusa tokens se o relógio do PC estiver adiantado ou atrasado. Mantenha a hora automática ligada (Configurações > Hora e idioma > Data e hora > "Definir a hora automaticamente"). Se estiver errado, sincronize com um PowerShell **como administrador**:

```powershell
Start-Service w32time
w32tm /resync /force
```

O `compose.yaml` também sobe um LiveKit local (container `livekit`). Com o LiveKit Cloud ele não é usado e pode ser parado com `podman compose stop livekit`.

## 7. Subir tudo

```powershell
podman compose up -d --build
```

A primeira vez baixa as imagens e compila o projeto (vários minutos). Para acompanhar:

```powershell
podman compose logs -f backend
```

Verifique se tudo está de pé:

```powershell
podman ps
```

Os containers `postgres`, `redis`, `localstack` e `backend` devem aparecer como `healthy`.

## 8. Abrir o app

- App: http://localhost:5173
- API: http://localhost:4000/health (deve responder 200)

Clique em **Entrar com Google** usando o e-mail definido em `FIRST_ADMIN_EMAIL`. Esse usuário vira administrador. Para liberar outras pessoas, use o painel `/admin` (allowlist) ou links de convite.

## Comandos do dia a dia

```powershell
podman machine start          # depois de reiniciar o PC
podman compose up -d          # ligar
podman compose down           # desligar (mantém os dados)
podman compose down -v        # desligar e APAGAR banco e arquivos
podman compose logs -f backend
```

## Problemas comuns

| Sintoma | Solução |
|---|---|
| Mudei o `.env` e nada mudou | Recrie o backend: `podman compose up -d --force-recreate backend` |
| `failed to connect to the docker API` | Rode `podman machine start` |
| `no configuration file provided: not found` | Você está na pasta errada. Entre na pasta que contém o `compose.yaml` (`cd dissonance`) e rode o comando de novo |
| `Failed to resolve import "..."` no navegador (Vite) | Falta uma dependência no volume `node_modules` do frontend. Rode `podman exec dissonance-frontend-1 npm install` e depois `podman restart dissonance-frontend-1` |
| Porta já em uso (4000, 5173, 5433, 4566, 7880) | Feche o programa que usa a porta ou rode `podman compose down` |
| `redirect_uri_mismatch` no login | A URI no Google Cloud precisa ser exatamente `http://localhost:4000/auth/google/callback` |
| `access_denied` no login | O e-mail não está em "Usuários de teste" do Google, ou não está na allowlist do app |
| Backend reinicia sem parar | Veja `podman compose logs backend`. Normalmente falta alguma variável no `.env` |
| Voz: `could not establish signal connection: invalid token` (ou `401` para `livekit.cloud`) | Há duas causas comuns. **1)** `LIVEKIT_API_KEY` e `LIVEKIT_API_SECRET` não pertencem ao projeto da `LIVEKIT_URL`, ou o backend não foi recriado depois de mudar o `.env`. Crie uma chave nova no LiveKit Cloud, atualize as duas variáveis e recrie o backend. **2)** O relógio do Windows está adiantado ou atrasado: sincronize a hora (veja o passo 6) |
| Voz: pede permissão e não conecta | Permita o microfone no navegador (ícone de cadeado ao lado do endereço) |
| Voz com LiveKit local não funciona | Confira `LIVEKIT_NODE_IP` (IP atual do PC) e libere as portas 7880, 7881 e UDP 7882 no firewall. Não recomendamos: use o LiveKit Cloud |

## Observação importante

Esta configuração é de **desenvolvimento local**: o app só abre em `localhost`, no próprio computador. Para outras pessoas usarem o seu servidor pela internet, é preciso hospedar em um servidor com domínio e HTTPS e atualizar `APP_URL`, `FRONTEND_URL` e as URIs do Google. Isso está descrito em `docs/deployment.md`.
