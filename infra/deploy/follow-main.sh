#!/bin/sh
# =============================================================================
# A server that updates itself from the main branch (docs/deployment.md, "A server that
# follows main"). It runs on the server, every five minutes (the .timer beside this file),
# so GitHub holds no key to the machine.
#
#   follow-main.sh         moves to origin/main if it is new and its checks passed
#   follow-main.sh --now   moves to origin/main whatever the checks say (the first time, or
#                          to try again after an update that failed)
#
# In order: build the images, back the database up, restart. A failure stops there: before
# the restart nothing that runs has changed. A commit that failed is not tried again by
# itself; the next merge, or --now, is.
#
# Needs git, jq, curl, flock and Docker with Compose. What is deployed, and what failed, are
# the refs refs/deploy/current and refs/deploy/failed of this clone.
# =============================================================================
set -eu

BACKUP_DIR=${BACKUP_DIR:-/var/backups/dissonance}
# Only while the repository is private: a token that can read it, alone in this file.
TOKEN_FILE=${TOKEN_FILE:-/etc/dissonance-github-token}
export COMPOSE_FILE="${COMPOSE_FILE:-compose.yaml:compose.prod.yaml}"

log() { echo "[follow-main] $*"; }
stop() {
  log "$*" >&2
  exit 1
}

short() { git rev-parse --short "$1"; }
ref() { git rev-parse --verify --quiet "refs/deploy/$1" || true; }

# The token goes in the environment and in curl's standard input, never in an argument
# (which `ps` shows to everyone on the machine).
fetch_main() {
  if [ -n "$token" ]; then
    GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=http.https://github.com/.extraHeader \
      GIT_CONFIG_VALUE_0="Authorization: Basic $(printf 'x-access-token:%s' "$token" | base64 -w 0)" \
      git fetch --quiet origin main
  else
    git fetch --quiet origin main
  fi
}

api() {
  if [ -n "$token" ]; then printf 'header = "Authorization: Bearer %s"\n' "$token"; fi |
    curl -fsS --max-time 30 --config - "https://api.github.com/repos/$repo/$1"
}

# Stops unless every commit main got after $1, up to $2, came from a merged pull request and
# the newest result of each check is good. CI runs on pull requests, not on main, so a
# merge's checks are those of its pull request; and each one runs only for the files it
# cares about, so a check the last merge didn't run still counts as an earlier one left it.
require_checks() {
  results=""
  for commit in $(git rev-list --first-parent "$1..$2"); do
    answer=$(api "commits/$commit/pulls")
    head=$(printf '%s' "$answer" |
      jq -r '[.[] | select(.merged_at != null and .base.ref == "main")][0].head.sha // empty')
    [ -n "$head" ] || stop "$(short "$commit") is on main without a merged pull request: not updating (--now does)"
    answer=$(api "actions/runs?head_sha=$head&event=pull_request&per_page=100")
    results="$results$(printf '%s' "$answer" | jq -r '.workflow_runs[] | "\(.status) \(.conclusion) \(.name)"')
"
  done

  # Newest first, so the first line of each check is the one that counts.
  verdict=$(printf '%s' "$results" | awk '
    NF {
      status = $1; conclusion = $2; name = $0
      sub(/^[^ ]+ [^ ]+ /, "", name)
      if (name in seen) next
      seen[name] = 1
      if (status != "completed") waiting = name
      else if (conclusion !~ /^(success|skipped|neutral)$/) failed = name " (" conclusion ")"
    }
    END { if (failed) print "failed " failed; else if (waiting) print "waiting " waiting }')
  case "$verdict" in
    failed*) stop "$(short "$2"): ${verdict#failed } didn't pass, so not updating (--now does)" ;;
    waiting*)
      log "$(short "$2"): waiting for ${verdict#waiting }"
      exit 0
      ;;
  esac
}

# Migrations only go forward: this is the way back. The database only (updates don't touch
# the uploads), on this machine only: it doesn't replace a nightly backup kept elsewhere.
back_up() {
  rm -f "$BACKUP_DIR"/*.part
  dump=$BACKUP_DIR/before-$(short "$1")-$(date -u +%Y%m%d-%H%M%S).dump
  (
    umask 077
    mkdir -p "$BACKUP_DIR"
    # shellcheck disable=SC2016 # The container's own variables.
    docker compose exec -T postgres sh -c 'exec pg_dump --format=custom -U "$POSTGRES_USER" "$POSTGRES_DB"' >"$dump.part"
  )
  mv "$dump.part" "$dump"
  find "$BACKUP_DIR" -name 'before-*.dump' -mtime +14 -delete
  log "database saved in $dump"
}

# All in a function that ends the program: an update replaces this very file.
main() {
  now=no
  case "${1:-}" in
    "") ;;
    --now) now=yes ;;
    *) stop "usage: follow-main.sh [--now]" ;;
  esac

  cd "$(dirname "$0")/../.."
  for tool in git jq curl flock docker; do
    command -v "$tool" >/dev/null || stop "$tool is not installed"
  done
  token=""
  if [ -r "$TOKEN_FILE" ]; then token=$(cat "$TOKEN_FILE"); fi
  repo=$(git remote get-url origin | sed 's|^https://github.com/||; s|\.git$||')

  # One at a time: --now by hand waits for the timer's run, and the other way round.
  exec 9>.git/follow-main.lock
  flock 9

  fetch_main
  new=$(git rev-parse FETCH_HEAD)
  old=$(ref current)

  if [ "$now" = no ]; then
    [ "$new" != "$old" ] || exit 0
    [ -n "$old" ] || stop "nothing deployed from here yet: the first time, run it with --now"
    [ "$new" != "$(ref failed)" ] || stop "the update to $(short "$new") didn't finish: see what happened, then run it with --now"
    require_checks "$old" "$new"
  fi

  log "${old:+from $(short "$old") }to $(short "$new")"
  # Until it is done, so that a run cut short isn't started over every five minutes.
  git update-ref refs/deploy/failed "$new"
  # Leaves what git ignores: .env and the uploads.
  git reset --quiet --hard "$new"

  if [ "$now" = no ] && git diff --quiet "$old" "$new" -- . ':(exclude)desktop-native' \
    ':(exclude)desktop' ':(exclude)docs' ':(exclude,glob)**/*.md' ':(exclude).github'; then
    log "nothing the server runs has changed"
  else
    docker compose build
    back_up "$new"
    docker compose up -d --remove-orphans --wait
    # Every build leaves its layers behind, more than 1 GB a day on the project's server.
    docker builder prune --force --max-used-space 10gb >/dev/null || log "couldn't trim the build cache"
  fi

  git update-ref refs/deploy/current "$new"
  git update-ref -d refs/deploy/failed
  log "on $(short "$new")"
  exit 0
}

main "$@"
