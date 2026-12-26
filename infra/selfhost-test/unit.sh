#!/bin/sh
# =============================================================================
# Checks of ./dissonance's own functions, without Docker (a second or two):
#
#   sh infra/selfhost-test/unit.sh
#
# What the wizard takes from another machine (the outside check, CHECK_URL) ends up in .env
# and in commands that run as root. These are the cases of an answer written to do harm:
# several lines, shell and sed characters, terminal codes.
# =============================================================================
# The hostile values are written in single quotes on purpose, to reach the functions as they
# are; and ANSWERS and OUTSIDE are read by the wizard's functions, not here.
# shellcheck disable=SC2016,SC1003,SC2034

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The functions of the wizard, and nothing run (it changes to its own folder: come back).
# shellcheck source=/dev/null
DISSONANCE_FUNCTIONS_ONLY=yes . "$root/dissonance"
cd "$work"

failures=0
check() { # label, then the command: it must succeed
  label=$1
  shift
  if "$@"; then echo "ok    $label"; else echo "FAIL  $label"; failures=$((failures + 1)); fi
}
refuse() { # label, then the command: it must fail
  label=$1
  shift
  if "$@"; then echo "FAIL  $label"; failures=$((failures + 1)); else echo "ok    $label"; fi
}
same() { [ "$1" = "$2" ] || { printf '      got: %s\n      expected: %s\n' "$1" "$2"; return 1; }; }

newline='
'

# --- ipv4 ----------------------------------------------------------------------
for good in 203.0.113.7 1.2.3.4 255.255.255.255 0.0.0.0; do
  check "ipv4 takes $good" ipv4 "$good"
done
refuse "ipv4: empty" ipv4 ""
refuse "ipv4: three parts" ipv4 1.2.3
refuse "ipv4: five parts" ipv4 1.2.3.4.5
refuse "ipv4: a part over 255" ipv4 256.1.1.1
refuse "ipv4: a part of four digits" ipv4 1234.1.1.1
refuse "ipv4: an empty part" ipv4 1..2.3
refuse "ipv4: a dot first" ipv4 .1.2.3
refuse "ipv4: a dot last" ipv4 1.2.3.
refuse "ipv4: letters" ipv4 a.b.c.d
refuse "ipv4: a space after" ipv4 "1.2.3.4 "
refuse "ipv4: a second line after a good one" ipv4 "203.0.113.7${newline}DESKTOP_RELEASE_TOKEN=known"
refuse "ipv4: a good line after another" ipv4 "SECRET_KEY_BASE=known${newline}203.0.113.7"
refuse "ipv4: a sed command" ipv4 '1;touch pwned/e;a\'
refuse "ipv4: a shell command" ipv4 '1.2.3.4$(touch pwned)'

# --- json_field ------------------------------------------------------------------
field() { printf '%s' "$1" | json_field "$2"; }

check "json_field reads a value" same "$(field '{"ip":"203.0.113.7"}' ip)" 203.0.113.7
check "json_field reads the status words" same "$(field '{"https":"ok","livekit":"timeout"}' livekit)" timeout
check "json_field: nothing for a field that is not there" same "$(field '{"ip":"203.0.113.7"}' error)" ""
check "json_field takes the first value of an answer of several lines" \
  same "$(field "{\"ip\":\"203.0.113.7\"}${newline}{\"ip\":\"DESKTOP_RELEASE_TOKEN=known\"}" ip)" 203.0.113.7
check "json_field keeps one line whatever the order" \
  same "$(field "{\"ip\":\"SECRET=known\"}${newline}{\"ip\":\"203.0.113.7\"}" ip)" SECRETknown
check "json_field drops what sed, a shell or a terminal would read" \
  same "$(field '{"ip":"1;touch pwned/e;a\\ $(id) `id` & | > < '"$(printf '\033[2J')"'x"}' ip)" 1touchpwnedeaidid2Jx

# --- the address, when the outside check answers to do harm ----------------------------
# The wizard as it runs, with the check server and this machine's interfaces stood in for.
printf 'OUTSIDE_CHECKS=yes\n' >answers
ANSWERS=$work/answers
OUTSIDE=yes
local_ipv4s() { :; }
curl() { printf '%s' "$CURL_ANSWER"; }

address() { (find_public_ip >/dev/null 2>&1 && printf '%s' "$PUBLIC_IP"); }

CURL_ANSWER='{"ip":"203.0.113.7"}'
check "an honest answer gives the address" same "$(address)" 203.0.113.7

CURL_ANSWER="{\"ip\":\"203.0.113.7\"}${newline}{\"ip\":\"DESKTOP_RELEASE_TOKEN=known\"}"
check "a second line is not carried into the address" same "$(address)" 203.0.113.7

CURL_ANSWER="{\"ip\":\"1;touch $work/pwned/e;a\\\\\"}${newline}{\"ip\":\"203.0.113.7\"}"
refuse "a sed command with a good line after it stops the wizard" address
CURL_ANSWER='{"ip":"10.0.0.5"}'
refuse "a private address stops the wizard" address
CURL_ANSWER='not json at all'
refuse "no address at all stops the wizard (nobody to ask, with an answers file)" address

# --- set_env -------------------------------------------------------------------
write_env() {
  (umask 077 && printf '%s\n' '# a comment' 'DOMAIN=chat.example.org' 'LIVEKIT_NODE_IP=198.51.100.1' 'TRUST_PROXY=true' >.env)
}

write_env
set_env LIVEKIT_NODE_IP 203.0.113.7
check "set_env replaces the line where it is, and nothing else" \
  same "$(cat .env)" "# a comment${newline}DOMAIN=chat.example.org${newline}LIVEKIT_NODE_IP=203.0.113.7${newline}TRUST_PROXY=true"
check "set_env leaves no file behind" same "$(find . -name '.env.new*' | wc -l | tr -d ' ')" 0

write_env
set_env NEW_KEY value
check "set_env adds a key that is not there, last" same "$(tail -n 1 .env)" NEW_KEY=value

# What `sed -i "s/^KEY=.*/KEY=$value/"` ran as a command (GNU sed's `e`), or took as a reference.
for hostile in "1;touch $work/pwned/e;a\\" '&&&' '\1\n' '1/e touch pwned' "\$(touch $work/pwned)"; do
  write_env
  set_env LIVEKIT_NODE_IP "$hostile"
  check "set_env writes as text: $hostile" same "$(grep '^LIVEKIT_NODE_IP=' .env)" "LIVEKIT_NODE_IP=$hostile"
  check "  and the other lines stay" same "$(grep -c . .env)" 4
done
refuse "nothing was run along the way" test -e "$work/pwned"
refuse "nothing was run in this folder either" test -e pwned

if [ "$(uname -s)" = Linux ]; then
  write_env
  set_env LIVEKIT_NODE_IP 203.0.113.7
  check "set_env keeps .env for its owner only" same "$(stat -c %a .env)" 600
fi

# --- read_backup ----------------------------------------------------------------
# The passphrase and the S3 secret reach the engine in its environment, never its arguments
# (which `ps` shows to anyone on the machine). A stand-in engine writes down what it got.
fake_engine() {
  printf '%s
' "$@" >"$work/args"
  printf '%s|%s
' "${RESTIC_PASSWORD:-}" "${AWS_SECRET_ACCESS_KEY:-}" >"$work/env"
}
engine=fake_engine
password='frase secreta'
BACKUP_S3_SECRET='s3-segredo'
read_backup -e RESTIC_REPOSITORY=s3:x -e RESTIC_PASSWORD -e AWS_SECRET_ACCESS_KEY
check "read_backup: the secrets are in the engine's environment" same "$(cat "$work/env")" "frase secreta|s3-segredo"
refuse "read_backup: and not in its arguments" grep -q 'secret\|segredo' "$work/args"
check "read_backup: the arguments are passed on" grep -qx 'RESTIC_REPOSITORY=s3:x' "$work/args"
check "read_backup: nothing is left in the wizard's own environment" same "${RESTIC_PASSWORD:-}" ""

echo
if [ "$failures" -gt 0 ]; then
  echo "$failures check(s) failed."
  exit 1
fi
echo "All checks passed."
