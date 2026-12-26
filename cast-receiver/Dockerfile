# =============================================================================
# Dissonance Cast Receiver: arquivos estáticos servidos pelo Caddy, no próprio
# domínio do Receiver (CAST_RECEIVER_URL, ex.: https://cast.dissonance.com.br/receiver/).
#
#   docker build -f cast-receiver/Dockerfile \
#     --build-arg API_BASE=https://dissonance.com.br -t dissonance-cast-receiver .
#
# API_BASE é a origem pública do backend (a mesma de PUBLIC_URL). Vai para o
# config.js DENTRO da imagem; o Receiver nunca a recebe do Sender.
# =============================================================================
FROM caddy:2.10-alpine

ARG API_BASE
RUN test -n "$API_BASE" || (echo "Defina --build-arg API_BASE=https://seu-backend" >&2; exit 1)

COPY cast-receiver/Caddyfile /etc/caddy/Caddyfile
COPY cast-receiver/receiver /srv/receiver

# O único arquivo que muda por instalação.
RUN printf 'export var config = { apiBase: "%s" }\n' "${API_BASE%/}" > /srv/receiver/js/config.js

EXPOSE 8080
