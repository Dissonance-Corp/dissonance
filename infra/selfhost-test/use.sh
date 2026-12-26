#!/bin/sh
# Inside the end-to-end test's container (run.sh): leaves something on the instance before a
# backup, and finds it again after a restore.
#
#   use.sh before   signs in as the owner, uploads a file, makes a server
#   use.sh after    signs in again, and reads the file and the server back
set -eu

base=https://wizard.localhost
state=/tmp/use.state

token() {
  curl -sk -H 'content-type: application/json' \
    -d '{"username":"owner","password":"correct horse battery"}' "$base/auth/password/login" |
    sed -n 's/.*"token":"\([^"]*\)".*/\1/p'
}

case "$1" in
  before)
    t=$(token)
    [ -n "$t" ]
    printf 'kept across the restore' >/tmp/kept.txt
    file=$(curl -sk -H "authorization: Bearer $t" -F file=@/tmp/kept.txt "$base/api/upload" |
      sed -n 's/.*"url":"\([^"]*\)".*/\1/p')
    server=$(curl -sk -H "authorization: Bearer $t" -H 'content-type: application/json' \
      -d '{"name":"Restored server"}' "$base/api/servers" | sed -n 's/.*"id":"\([^"]*\)".*/\1/p' | head -n 1)
    [ -n "$file" ] && [ -n "$server" ]
    printf '%s %s\n' "$file" "$server" >"$state"
    ;;
  after)
    read -r file server <"$state"
    t=$(token)
    [ -n "$t" ] || { echo "the owner can't sign in"; exit 1; }
    [ "$(curl -sk "$base$file")" = "kept across the restore" ] || { echo "the file is gone"; exit 1; }
    curl -sk -H "authorization: Bearer $t" "$base/api/servers" | grep -q "$server" ||
      { echo "the server is gone"; exit 1; }
    ;;
esac
