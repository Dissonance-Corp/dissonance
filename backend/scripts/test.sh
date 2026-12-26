#!/usr/bin/env bash
# Runs the backend tests against a throwaway PostgreSQL started just for this
# run (needs the `postgres` server binaries: initdb, pg_ctl). Nothing is
# installed or left behind: the cluster lives in a temp dir and is removed on exit.
#
#   scripts/test.sh                                  # whole suite
#   scripts/test.sh test/dissonance/roles_test.exs   # any `mix test` arguments
#
# Already have a database? Point at it and this script just runs the tests:
#   POSTGRES_HOST=localhost POSTGRES_PORT=5433 scripts/test.sh   # compose's postgres
set -euo pipefail
cd "$(dirname "$0")/.."

# 96 random bytes → 128 base64 chars; stripping /+= can't drop it below the
# 64 Plug's cookie store requires.
export SECRET_KEY_BASE="${SECRET_KEY_BASE:-$(head -c 96 /dev/urandom | base64 | tr -d '\n/+=' | head -c 64)}"

if [[ -n "${POSTGRES_HOST:-}" ]]; then
  exec mix test "$@"
fi

for bin in initdb pg_ctl; do
  command -v "$bin" >/dev/null || {
    echo "No '$bin' found. Install PostgreSQL, or start compose's database and run:" >&2
    echo "  podman compose up -d postgres && POSTGRES_HOST=localhost POSTGRES_PORT=5433 $0" >&2
    exit 1
  }
done

port="${TEST_PG_PORT:-55432}"
dir="$(mktemp -d)"
cleanup() {
  pg_ctl -D "$dir/data" -m immediate stop >/dev/null 2>&1 || true
  rm -rf "$dir"
}
trap cleanup EXIT

echo dissonance >"$dir/pw"
initdb -D "$dir/data" -U dissonance --pwfile="$dir/pw" -A scram-sha-256 >"$dir/initdb.log"
# TCP only: Unix socket paths have a short length limit.
pg_ctl -D "$dir/data" -l "$dir/server.log" -w \
  -o "-p $port -c listen_addresses=127.0.0.1 -c unix_socket_directories='' -c fsync=off" start >/dev/null \
  || { cat "$dir/server.log" >&2; exit 1; }

export POSTGRES_HOST=127.0.0.1 POSTGRES_PORT="$port"
MIX_ENV=test mix ecto.create --quiet
mix test "$@"
