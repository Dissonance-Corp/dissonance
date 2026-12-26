#!/bin/sh
# =============================================================================
# End-to-end test of ./dissonance setup (docs/setup-wizard.md, step 3).
#
#   infra/selfhost-test/run.sh
#
# Runs the wizard from `answers` inside a privileged Docker-in-Docker container, so
# the instance it builds takes no port of this machine. The domain is
# wizard.localhost, for which Caddy issues its own certificate (no Let's Encrypt);
# everything else is what a person gets: the checks, the .env, the build, HTTPS
# through the edge, and the first account made with the setup code.
# The copy inside is a git repository with two releases, server-v0.0.1 and
# server-v0.0.2: setup installs the older one, then `status`, `update` and `logs` run.
# Last, a backup, the instance wiped, and `restore` into a fresh clone. The outside checks
# go to a stand-in (checker.Caddyfile) instead of www.dissonance.com.br.
# Needs Docker on this machine; takes several minutes (the images are built inside,
# twice).
#
#   SELFHOST_TEST_PLATFORM=linux/arm64 infra/selfhost-test/run.sh
#
# builds and runs everything inside as arm64 (a Raspberry Pi's), under QEMU on an amd64
# machine: register it first with `docker run --privileged --rm tonistiigi/binfmt --install
# arm64`. Much slower (an hour or more), but the same checks.
# =============================================================================
# The commands in single quotes run inside the container, where they expand.
# shellcheck disable=SC2016

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
name=dissonance-selfhost-test
failures=0

check() { # label, then the command
  label=$1
  shift
  if "$@"; then echo "ok    $label"; else echo "FAIL  $label"; failures=$((failures + 1)); fi
}

in_box() { docker exec "$name" sh -c "$1"; }

# What the commands print, in a folder of this run's own: a fixed path in /tmp could be
# a file another user left, which a redirection can't overwrite (and then the command
# doesn't run at all).
out=$(mktemp -d)

docker rm -f -v "$name" >/dev/null 2>&1 || true
docker run -d --privileged --name "$name" -v "$root:/src:ro"   -e DOCKER_DEFAULT_PLATFORM="${SELFHOST_TEST_PLATFORM:-}" docker:29-dind >/dev/null
trap 'docker rm -f -v "$name" >/dev/null 2>&1 || true; rm -rf "$out"' EXIT

in_box 'until docker info >/dev/null 2>&1; do sleep 1; done'
in_box 'apk add --no-cache curl git iproute2 musl-utils openssl >/dev/null'
# What a clone of the repository has, without anything built or configured here.
in_box 'mkdir /work && cd /src && tar cf - --exclude=./frontend/node_modules --exclude=./frontend/dist \
  --exclude=./backend/_build --exclude=./backend/deps --exclude=./backend/priv/static/uploads \
  compose.yaml compose.prod.yaml compose.selfhost.yaml dissonance infra backend frontend \
  docs/server-releases.md docs/pt-BR/server-releases.md | tar xf - -C /work'
# Two releases, as the maintainers would tag them: each sets the backend's version, and
# the second has notes.
in_box 'cd /work && git init -q && git config user.email test@example.com && git config user.name test \
  && sed -i "s/version: \"[^\"]*\"/version: \"0.0.1\"/" backend/mix.exs \
  && git add -A && git commit -qm one && git tag server-v0.0.1 \
  && sed -i "s/version: \"0.0.1\"/version: \"0.0.2\"/" backend/mix.exs \
  && printf "\n## 0.0.2\n\nA test release: nothing to do.\n" >>docs/server-releases.md \
  && git commit -qam two && git tag server-v0.0.2'

in_box 'docker run -d --name checker -p 127.0.0.1:8099:8099 \
  -v /work/infra/selfhost-test/checker.Caddyfile:/etc/caddy/Caddyfile:ro caddy:2.10-alpine >/dev/null \
  && for i in $(seq 1 60); do curl -fs http://127.0.0.1:8099/api/selfhost/ip >/dev/null && break; sleep 1; done'

echo "== ./dissonance setup (of server-v0.0.1)"
in_box 'grep -v "^RELEASE=" /work/infra/selfhost-test/answers >/tmp/answers && echo RELEASE=server-v0.0.1 >>/tmp/answers'
if in_box 'cd /work && ./dissonance setup --answers /tmp/answers' >"$out/setup" 2>&1; then
  echo "ok    setup finished"
else
  echo "FAIL  setup"
  tail -n 30 "$out/setup"
  in_box 'cd /work && docker compose -f compose.yaml -f compose.prod.yaml -f compose.selfhost.yaml logs --tail 40' || true
  exit 1
fi

check ".env is readable by its owner only" in_box '[ "$(stat -c %a /work/.env)" = 600 ]'
check "no development secrets in .env" in_box '! grep -Eq "^(LIVEKIT_API_KEY=devkey|LIVEKIT_API_SECRET=secret)$" /work/.env'
check "the backend and the frontend listen on 127.0.0.1 only" \
  in_box '! ss -lntH | awk "{print \$4}" | grep -Eq "^(0\.0\.0\.0|\*|\[::\]):(4000|5173)$"'
check "HTTP redirects to HTTPS" \
  in_box '[ "$(curl -s -o /dev/null -w "%{http_code}" http://wizard.localhost/app/)" = 308 ]'
check "the web app answers over HTTPS" \
  in_box '[ "$(curl -sk -o /dev/null -w "%{http_code}" https://wizard.localhost/app/)" = 200 ]'

code=$(in_box 'cd /work && docker compose -f compose.yaml -f compose.prod.yaml -f compose.selfhost.yaml logs backend 2>/dev/null' |
  grep -Eo 'invite code field: [A-Z0-9-]+' | tail -n 1 | sed 's/.*: //')
check "the setup code is in the backend's log" [ -n "$code" ]
body="{\"username\":\"owner\",\"password\":\"correct horse battery\",\"password_confirmation\":\"correct horse battery\",\"invite_code\":\"$code\"}"
check "the first account is made with it, over HTTPS" \
  in_box "[ \"\$(curl -sk -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '$body' https://wizard.localhost/auth/password/register)\" = 201 ]"
check "a second setup leaves the .env alone" \
  in_box 'cd /work && sum=$(md5sum .env) && ! ./dissonance setup --answers /tmp/answers >/dev/null 2>&1 && [ "$(md5sum .env)" = "$sum" ]'
check "setup made the first backup" grep -q "First backup made" "$out/setup"
check "setup took the public address from the outside check" \
  grep -q "Public address: 203.0.113.10 (as 127.0.0.1:8099 sees it)" "$out/setup"
check "setup says HTTPS answers from outside" grep -q "https://wizard.localhost answers from outside" "$out/setup"
check "setup explains what to do about LiveKit's port" grep -q "port 7881/tcp doesn't answer from outside (timeout)" "$out/setup"
check "the consent is kept in .env" in_box 'grep -qx "WIZARD_OUTSIDE_CHECKS=yes" /work/.env'
check "setup installed the release it was asked for" \
  in_box '[ "$(git -C /work describe --tags --exact-match)" = server-v0.0.1 ] && curl -sk https://wizard.localhost/api/health | grep -q "\"version\":\"0.0.1\""'

echo "== ./dissonance status"
in_box 'cd /work && ./dissonance status' >"$out/status" 2>&1 || true
sed 's/^/    /' "$out/status" | head -12
check "status says a newer release is out" grep -q "server-v0.0.2 is out" "$out/status"
check "status says the instance answers, and its version" grep -q "answers (version 0.0.1)" "$out/status"
check "status checks from outside again" grep -q "answers from outside" "$out/status"

echo "== ./dissonance update --yes"
in_box 'cd /work && ./dissonance update --yes' >"$out/update" 2>&1 || true
grep -Ev '^ *#[0-9]|^ *(Container|Image|Network|Volume) ' "$out/update" | sed 's/^/    /' | head -16
check "update showed the new release's notes" grep -q "A test release: nothing to do." "$out/update"
check "update moved to server-v0.0.2, which answers" grep -q "answers, on server-v0.0.2" "$out/update"
check "the clone is on server-v0.0.2" in_box '[ "$(git -C /work describe --tags --exact-match)" = server-v0.0.2 ]'
check "the account made before is still there" \
  in_box "[ \"\$(curl -sk -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{\"username\":\"owner\",\"password\":\"correct horse battery\"}' https://wizard.localhost/auth/password/login)\" = 200 ]"
check "a second update has nothing to do" in_box 'cd /work && ./dissonance update --yes | grep -q "newest release, server-v0.0.2"'
check "logs shows the backend's log" in_box 'cd /work && ./dissonance logs | grep -q "Running database migrations"'

echo "== backup, a wiped instance, restore"
check "a file and a server, made before the backup" in_box 'sh /work/infra/selfhost-test/use.sh before'
check "./dissonance backup" in_box 'cd /work && ./dissonance backup | grep -q "Backup made"'
check "status shows the last backup" in_box 'cd /work && ./dissonance status | grep -q "Last backup: "'
# The machine is lost: its containers, its database and its folder go. Only the backups
# folder and the passphrase are left.
in_box 'grep "^BACKUP_PASSWORD=" /work/.env >/tmp/restore-answers \
  && printf "BACKUP=folder\nBACKUP_FOLDER=/backups\nPUBLIC_IP=203.0.113.10\nSKIP_DNS_CHECK=yes\n" >>/tmp/restore-answers \
  && printf "OUTSIDE_CHECKS=yes\nCHECK_URL=http://127.0.0.1:8099\n" >>/tmp/restore-answers \
  && cp /work/.env /tmp/old.env \
  && git clone -q /work /work2 && git -C /work2 -c advice.detachedHead=false checkout -q server-v0.0.2 \
  && cd /work && docker compose -f compose.yaml -f compose.prod.yaml -f compose.selfhost.yaml down -v >/dev/null 2>&1 \
  && rm -rf /work'
if in_box 'cd /work2 && ./dissonance restore --answers /tmp/restore-answers' >"$out/restore" 2>&1; then
  echo "ok    ./dissonance restore"
else
  echo "FAIL  ./dissonance restore"
  failures=$((failures + 1))
  tail -n 30 "$out/restore"
fi
check "the .env came back, readable by its owner only" \
  in_box 'cmp -s /work2/.env /tmp/old.env && [ "$(stat -c %a /work2/.env)" = 600 ]'
check "the owner signs in, and the file and the server are there" in_box "sh /work2/infra/selfhost-test/use.sh after"

if [ "$failures" -gt 0 ]; then
  echo "$failures failed"
  exit 1
fi
echo "all ok"
