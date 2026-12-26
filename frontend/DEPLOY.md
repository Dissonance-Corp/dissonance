# Frontend em produção

O frontend é um site estático (Vite) servido por nginx. O mesmo nginx encaminha
`/api`, `/auth`, `/uploads` e `/socket` (WebSocket) para o backend Phoenix.

**Não use** `npm run dev` nem o `Dockerfile` desta pasta em produção: ele é só para
desenvolvimento (Vite com hot reload) e causa o erro `EISDIR` e telas vazias.

## Build da imagem

```
cd frontend
podman build -f Dockerfile.prod -t dissonance-frontend .
```

(`docker build` funciona igual.)

## Executar

```
podman run -d --name dissonance-frontend \
  --read-only --cap-drop=ALL --security-opt no-new-privileges \
  -e BACKEND_URL=http://backend:4000 \
  -p 127.0.0.1:8080:8080 \
  dissonance-frontend
```

- `BACKEND_URL`: endereço do Phoenix **visto de dentro do container** (obrigatório).
  O container precisa estar na mesma rede do backend, ou use o IP/host do backend.
- Porta interna: `8080`. O container roda como usuário não root (uid 1001).
- Health check: `GET /healthz` responde `200 ok`.

Se o domínio é servido por um proxy na frente (Cloudflare, Caddy etc.), aponte-o
para a porta `8080` deste container. O proxy deve enviar `X-Forwarded-Proto: https`.

## O que o nginx faz

| Caminho | Destino |
|---|---|
| `/api/*`, `/auth/*`, `/uploads/*` | Backend (`BACKEND_URL`) |
| `/socket` | Backend, com WebSocket |
| `/assets/*` | Arquivos do build, cache de 1 ano |
| `/healthz` | Resposta fixa `ok` |
| qualquer outro caminho | `index.html` (rotas do React: `/app`, `/invite/...`) |

## Atualizar o site

```
git pull origin main
cd frontend
podman build -f Dockerfile.prod -t dissonance-frontend .
podman rm -f dissonance-frontend
# rodar de novo com o comando de "Executar"
```

## Variáveis do backend (conferir)

Devem apontar para o domínio público, não para `localhost`:

- `FRONTEND_URL`
- `APP_URL`
- `GOOGLE_REDIRECT_URI` (`https://SEU-DOMINIO/auth/google/callback`, também cadastrado
  no Google Cloud Console)

Reinicie o backend depois de mudar o `.env`.

## Testar sem o domínio

```
podman run --rm -p 127.0.0.1:8080:8080 -e BACKEND_URL=http://host.containers.internal:4000 dissonance-frontend
```

Abra http://127.0.0.1:8080 : deve aparecer a página inicial com o botão de entrar.
