#!/bin/sh
# =============================================================================
# Every action a workflow uses that isn't GitHub's own must be named by a full commit:
#
#   uses: softprops/action-gh-release@8a0cd651e5b2365bd640854a3fa5dfc70e4875f3 # v3.0.4
#
# A tag or a branch (`@v3`, `@stable`) is whatever its owner, or whoever takes the owner's
# account, points it at next; the release jobs run those actions with the token that
# publishes the app and the signing secrets. A commit can't be moved.
#
#   sh .github/scripts/pinned-actions.sh [folder of the repository]
#
# Left alone: `actions/*` and `github/*` (GitHub's own, by major version) and `./` (this
# repository's). To update one: read what changed, then put the new release's commit and its
# version in the comment (`gh api repos/<owner>/<name>/commits/<tag> --jq .sha`).
# =============================================================================
set -eu

root=${1:-$(cd "$(dirname "$0")/../.." && pwd)}

find "$root/.github" -type f \( -name '*.yml' -o -name '*.yaml' \) | sort | {
  status=0
  while IFS= read -r file; do
    awk -v name="${file#"$root"/}" '
      /^[ \t]*(-[ \t]+)?uses:[ \t]/ {
        value = $0
        sub(/^[ \t]*(-[ \t]+)?uses:[ \t]*/, "", value)
        sub(/[ \t]+#.*$/, "", value)
        gsub(/[ \t\r"\047]/, "", value)

        if (value ~ /^\.\// || value ~ /^(actions|github)\//) next

        at = 0
        for (i = length(value); i > 0; i--) if (substr(value, i, 1) == "@") { at = i; break }
        ref = at ? substr(value, at + 1) : ""
        # (No {40}: mawk, the awk of Debian, has no counted repeats.)
        if (length(ref) == 40 && ref ~ /^[0-9a-f]+$/) next

        printf "%s:%d: %s\n", name, FNR, value
        bad = 1
      }
      END { exit bad }
    ' "$file" || status=1
  done
  if [ "$status" -ne 0 ]; then
    echo
    echo "These actions are not named by a full commit (see the top of .github/scripts/pinned-actions.sh)."
    exit 1
  fi
  echo "Every third-party action is named by a commit."
}
