#!/bin/sh
# Renders the nginx config from nginx.conf.template, then starts nginx.
# BACKEND_URL (e.g. http://backend:4000) is read when the container starts,
# so the same image works in every environment.
set -eu

: "${BACKEND_URL:?BACKEND_URL must be set (e.g. http://backend:4000)}"

# Only http(s) URLs without whitespace, quotes or nginx metacharacters:
# the value is written into nginx.conf.
case "$BACKEND_URL" in
  http://*|https://*) ;;
  *) echo "BACKEND_URL must start with http:// or https://" >&2; exit 1 ;;
esac
case "$BACKEND_URL" in
  *[[:space:]\"\'\;\{\}\$\\]*) echo "BACKEND_URL contains invalid characters" >&2; exit 1 ;;
esac

# Strip a trailing slash so proxy_pass keeps the original request path.
BACKEND_URL="${BACKEND_URL%/}"
export BACKEND_URL

envsubst '${BACKEND_URL}' \
  < /opt/app-root/etc/nginx.conf.template \
  > /tmp/nginx.conf

nginx -t -c /tmp/nginx.conf
exec nginx -c /tmp/nginx.conf -g 'daemon off;'
