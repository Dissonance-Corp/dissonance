#!/bin/sh
# =============================================================================
# The backups of a self-hosted instance (docs/setup-wizard.md, section 5), inside the
# `backup` container of compose.prod.yaml. `./dissonance` runs it, or the commands in
# docs/deployment.md, section 3.
#
#   backup daemon          every day at BACKUP_TIME (UTC), a backup (the container's command)
#   backup run             a backup now
#   backup restore-files   the newest backup's .env, uploads and database dump, into /host
#   backup restore-db      the dump restore-files left, into the (empty) database
#
# A backup is a restic snapshot of the database (pg_dump), the uploads and the .env, in
# RESTIC_REPOSITORY, encrypted with RESTIC_PASSWORD before anything leaves the machine.
# Kept: 7 daily, 4 weekly, 6 monthly. /state/last and /state/failed say how it went
# (`./dissonance status` reads them from ./.backup).
# =============================================================================
set -eu

log() { echo "[backup] $*"; }

configured() { [ -n "${RESTIC_REPOSITORY:-}" ] && [ -n "${RESTIC_PASSWORD:-}" ]; }

# The repository is made the first time. restic retries an unreachable destination for a
# long while; a minute is enough to say it can't be reached.
repository() {
  timeout 60 restic cat config >/dev/null 2>&1 && return
  timeout 60 restic init && return
  log "can't open or make the repository at $RESTIC_REPOSITORY: is it reachable, and the passphrase right?"
  return 1
}

run() {
  configured || { log "no destination: backups are off"; return 1; }
  repository
  rm -rf /dump && mkdir -p /dump
  pg_dump --format=custom --file=/dump/dissonance.dump
  restic backup --quiet --host "${DOMAIN:-dissonance}" --tag dissonance /dump /data
  restic forget --quiet --host "${DOMAIN:-dissonance}" --tag dissonance \
    --keep-daily 7 --keep-weekly 4 --keep-monthly 6 --prune
  rm -rf /dump
  date -u +%Y-%m-%dT%H:%M:%SZ >/state/last
  date -u +%s >/state/last.seconds
  rm -f /state/failed
  log "done"
}

# Seconds until the next BACKUP_TIME (HH:MM, UTC).
seconds_until() {
  now=$(date -u +'%H %M %S' | awk '{print $1 * 3600 + $2 * 60 + $3}')
  at=$(echo "$1" | awk -F: '{print $1 * 3600 + $2 * 60}')
  wait=$(( (at - now + 86400) % 86400 ))
  [ "$wait" -gt 0 ] || wait=86400
  echo "$wait"
}

daemon() {
  if ! configured; then
    log "no destination: backups are off"
    exec sleep 2147483647
  fi
  repository
  while true; do
    sleep "$(seconds_until "${BACKUP_TIME:-03:00}")"
    if ! run; then
      date -u +%Y-%m-%dT%H:%M:%SZ >/state/failed
      log "failed"
    fi
  done
}

# On a new machine: the newest backup's files, owned by whoever runs ./dissonance there.
restore_files() {
  configured || { log "no destination given"; exit 1; }
  rm -rf /restore
  restic restore latest --target /restore
  owner="${HOST_UID:-0}:${HOST_GID:-0}"
  cp /restore/data/.env /host/.env
  chown "$owner" /host/.env
  chmod 600 /host/.env
  mkdir -p /host/backend/priv/static/uploads /host/.backup
  cp -a /restore/data/uploads/. /host/backend/priv/static/uploads/
  cp /restore/dump/dissonance.dump /host/.backup/restore.dump
  rm -rf /restore
  log "files restored"
}

restore_db() {
  pg_restore --clean --if-exists --no-owner --dbname="$PGDATABASE" /state/restore.dump
  rm -f /state/restore.dump
  log "database restored"
}

case "${1:-daemon}" in
  daemon) daemon ;;
  run) run ;;
  restore-files) restore_files ;;
  restore-db) restore_db ;;
  *) echo "usage: backup daemon | run | restore-files | restore-db" >&2; exit 2 ;;
esac
