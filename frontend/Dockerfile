# =============================================================================
# Dissonance — Frontend Dockerfile
# Node 22.14.0 LTS — must match .tool-versions
#
# Alvos:
#   dev  — servidor Vite com hot reload (desenvolvimento local; compose.yaml)
#   prod — build estático servido pelo Caddy (produção; compose.prod.yaml)
# =============================================================================
FROM node:22.14.0-slim AS dev

WORKDIR /app

# Copy package manifests for layer caching
# (source is mounted as a volume in compose.yaml)
COPY package.json package-lock.json* ./
RUN npm install

# Vite dev server — bind to 0.0.0.0 so it's reachable from the host
ENV HOST=0.0.0.0
EXPOSE 5173

# node_modules lives in a named volume that keeps the first image's packages, so
# a dependency added later would be missing: install again on every start.
CMD ["sh", "-c", "npm install && npm run dev -- --host"]

# -----------------------------------------------------------------------------
# build — gera dist/ (tsc + vite build)
# -----------------------------------------------------------------------------
FROM node:22.14.0-slim AS build

WORKDIR /app

COPY package.json package-lock.json* ./
RUN npm ci

COPY . .
RUN npm run build

# -----------------------------------------------------------------------------
# prod — só arquivos estáticos + Caddy (compressão, cache e proxy da API)
# -----------------------------------------------------------------------------
FROM caddy:2.10-alpine AS prod

COPY Caddyfile /etc/caddy/Caddyfile
# O site inteiro vive em /app/ (Vite `base`): dist/ vai para /srv/app.
COPY --from=build /app/dist /srv/app

EXPOSE 5173
