#!/bin/sh
# =============================================================================
# Checks of follow-main.sh without a server, Docker or GitHub (a few seconds):
#
#   sh infra/deploy/test.sh
#
# A real git repository stands for GitHub's, and small programs for `docker` and `curl`:
# the first writes down how it was called, the second answers from files.
# Needs git, jq and flock.
# =============================================================================
set -eu

script=$(cd "$(dirname "$0")" && pwd)/follow-main.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@localhost GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@localhost
export WORK="$work" BACKUP_DIR="$work/backups" TOKEN_FILE="$work/token"

mkdir "$work/bin" "$work/api"
cat >"$work/bin/docker" <<'EOF'
#!/bin/sh
echo "$*" | cut -c1-24 >>"$WORK/calls"
case "$*" in
  *pg_dump*) [ ! -e "$WORK/no-dump" ] || exit 1; echo "the database" ;;
  *prune*) [ ! -e "$WORK/no-prune" ] || exit 1 ;;
  *build*) [ ! -e "$WORK/no-build" ] || exit 1 ;;
esac
EOF
# commits/SHA/pulls -> api/SHA.pulls; actions/runs?head_sha=SHA&... -> api/SHA.runs
cat >"$work/bin/curl" <<'EOF'
#!/bin/sh
cat >"$WORK/curl-stdin"
for url in "$@"; do :; done
echo "$*" >>"$WORK/curl-args"
case "$url" in
  */commits/*/pulls) sha=${url%/pulls}; cat "$WORK/api/${sha##*/}.pulls" ;;
  *head_sha=*) sha=${url#*head_sha=}; cat "$WORK/api/${sha%%&*}.runs" ;;
esac
EOF
chmod +x "$work/bin/docker" "$work/bin/curl"
export PATH="$work/bin:$PATH"

failures=0
check() { # label, then the command: it must succeed
  label=$1
  shift
  if "$@"; then echo "ok    $label"; else echo "FAIL  $label"; failures=$((failures + 1)); fi
}
same() { [ "$1" = "$2" ] || { printf '      got: %s\n      expected: %s\n' "$1" "$2"; return 1; }; }

github=$work/github
server=$work/server

# A commit on main that changes FILE, as a merged pull request whose checks are the
# "status conclusion name" lines given. Its pull request's head gets a name of its own.
merge() { # file, checks...
  file=$1
  shift
  mkdir -p "$github/$(dirname "$file")"
  date +%N >>"$github/$file"
  git -C "$github" add -A
  git -C "$github" commit --quiet -m "$file"
  sha=$(git -C "$github" rev-parse HEAD)
  printf '[{"merged_at":"2026-12-25","base":{"ref":"main"},"head":{"sha":"pr%s"}}]' "$sha" >"$work/api/$sha.pulls"
  checks "$@"
}
checks() { # the last merge's checks
  for line in "$@"; do printf '%s\n' "$line"; done |
    jq -R 'capture("^(?<status>[^ ]+) (?<conclusion>[^ ]+) (?<name>.+)$")' |
    jq -s '{workflow_runs: .}' >"$work/api/pr$sha.runs"
}

# Runs it, then: `code` is how it ended, `calls` what it asked of Docker.
run() {
  : >"$work/calls"
  code=0
  sh "$server/infra/deploy/follow-main.sh" "$@" >"$work/out" 2>&1 || code=$?
  calls=$(tr '\n' ',' <"$work/calls")
}
deployed() { git -C "$server" rev-parse refs/deploy/current; }
tip() { git -C "$github" rev-parse main; }
updated="compose build,compose exec -T postgres,compose up -d --remove-o,builder prune --force --,"

git init --quiet -b main "$github"
mkdir -p "$github/infra/deploy"
cp "$script" "$github/infra/deploy/"
printf '.env\nuploads/\n' >"$github/.gitignore"
merge backend/a "completed success CI (backend)"

# --- the first time: a folder rsync filled, turned into a clone --------------------
mkdir -p "$server/uploads"
cp -r "$github/infra" "$github/backend" "$server/"
echo SECRET=1 >"$server/.env"
echo picture >"$server/uploads/p"
echo old >"$server/backend/a"
git init --quiet -b main "$server"
git -C "$server" remote add origin "$github"

run
check "without --now, the first time does nothing" same "$code $calls" "1 "
run --now
check "the first time: build, back up, restart" same "$code $calls" "0 $updated"
check "and that commit is the deployed one" same "$(deployed)" "$(tip)"
check "the files are the repository's" cmp -s "$github/backend/a" "$server/backend/a"
check ".env stays" same "$(cat "$server/.env")" SECRET=1
check "the uploads stay" same "$(cat "$server/uploads/p")" picture
check "the dump is kept" same "$(cat "$BACKUP_DIR"/before-*.dump)" "the database"
check "for its owner only" same "$(stat -c %a "$BACKUP_DIR") $(stat -c %a "$BACKUP_DIR"/before-*.dump)" "700 600"
run
check "nothing new: nothing done" same "$code $calls" "0 "

# --- checks ---------------------------------------------------------------------
merge backend/a "completed success CI (backend)" "completed skipped Other"
run
check "checks passed: updated" same "$code $calls $(deployed)" "0 $updated $(tip)"

merge backend/a "in_progress null CI (backend)"
run
check "checks running: waits" same "$code $calls" "0 "
checks "completed success CI (backend)"
run
check "and updates when they pass" same "$code $calls" "0 $updated"

merge backend/a "completed failure CI (backend)"
run
check "a failed check: held" same "$code $calls" "1 "
merge docs/a.md
run
check "a docs merge after it doesn't let it through" same "$code $calls" "1 "
merge frontend/a "completed success CI (web)"
run
check "nor does another check that passed" same "$code $calls" "1 "
merge backend/a "completed success CI (backend)" "completed failure CI (backend)"
run
check "the same check passing does (a re-run counts, not the run before)" same "$code $calls" "0 $updated"

for conclusion in cancelled timed_out action_required startup_failure; do
  merge backend/a "completed $conclusion CI (backend)"
  run
  check "a check that ended as $conclusion: held" same "$code $calls" "1 "
done
run --now
check "--now updates whatever the checks say" same "$code $calls $(deployed)" "0 $updated $(tip)"

merge backend/a
echo '[]' >"$work/api/$sha.pulls"
run
check "pushed to main without a pull request: held" same "$code $calls" "1 "
merge backend/a "completed success CI (backend)"
run
check "also under a later merge" same "$code $calls" "1 "
run --now

merge backend/a "completed success CI (backend)"
mv "$work/api/$sha.pulls" "$work/pulls"
run
check "GitHub doesn't answer: nothing done" same "$([ "$code" != 0 ] && echo failed) $calls" "failed "
mv "$work/pulls" "$work/api/$sha.pulls"
run
check "and the next run updates" same "$code $calls" "0 $updated"

# --- what the server doesn't run ---------------------------------------------------
merge docs/a.md
run
check "docs only: no restart, but recorded" same "$code $calls $(deployed)" "0  $(tip)"
merge backend/README.md
run
check "a .md anywhere too" same "$code $calls" "0 "
merge desktop-native/a "completed success CI (web)"
merge infra/a
run
check "a merge that matters under one that doesn't: updated" same "$code $calls" "0 $updated"

# --- failures ----------------------------------------------------------------------
before=$(deployed)
merge backend/a "completed success CI (backend)"
touch "$work/no-build"
run
check "the build fails: no backup, no restart" same "$([ "$code" != 0 ] && echo failed) $calls" "failed compose build,"
check "and the deployed commit is still the one before" same "$(deployed)" "$before"
rm "$work/no-build"
run
check "it isn't tried again by itself" same "$code $calls" "1 "
touch "$work/no-dump"
run --now
check "the backup fails: no restart" same "$([ "$code" != 0 ] && echo failed) $calls" \
  "failed compose build,compose exec -T postgres,"
rm "$work/no-dump"
merge backend/a "completed success CI (backend)"
run
check "the next merge updates" same "$code $calls $(deployed)" "0 $updated $(tip)"
check "no half dump is left" same "$(find "$BACKUP_DIR" -name '*.part')" ""

touch -d '20 days ago' "$BACKUP_DIR/before-old.dump" "$BACKUP_DIR/mine.dump"
run --now
check "dumps older than 14 days go" test ! -e "$BACKUP_DIR/before-old.dump"
check "other files in that folder don't" test -e "$BACKUP_DIR/mine.dump"

touch "$work/no-prune"
run --now
check "the build cache can't be trimmed: updated all the same" same "$code $calls" "0 $updated"
rm "$work/no-prune"

# --- the token -----------------------------------------------------------------------
echo s3cret >"$TOKEN_FILE"
merge backend/a "completed success CI (backend)"
run
check "with a token: updated" same "$code $calls" "0 $updated"
check "curl gets it from its standard input" grep -q 'Bearer s3cret' "$work/curl-stdin"
check "never as an argument" same "$(grep -c s3cret "$work/curl-args" || true)" 0

echo
if [ "$failures" -gt 0 ]; then
  echo "$failures check(s) failed."
  exit 1
fi
echo "All checks passed."
