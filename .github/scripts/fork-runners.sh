#!/bin/sh
# =============================================================================
# A pull request from a fork is code nobody here has read. It must not run on the
# self-hosted runners: they are the owner's PC, and the same folders the release jobs use
# (docs/self-hosted-runner.md, "Pull requests from forks").
#
# So no job of a public repository goes to them: every line that names `self-hosted` as the
# machine also asks `!github.event.repository.private`, and sends a public one to GitHub's
# machines. And, for a private repository that allows forks, in a workflow that runs on
# pull requests, every `runs-on` is either one of GitHub's machines (`ubuntu-latest`, ...)
# or an expression that sends a fork there:
#
#   runs-on: ${{ (!github.event.repository.private || github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository) && 'ubuntu-latest' || fromJSON('["self-hosted","Linux","X64"]') }}
#
#   sh .github/scripts/fork-runners.sh [folder of the repository]
#
# This only keeps a new workflow from forgetting it. It is not what stops a hostile pull
# request, which can rewrite the workflow it runs: that is GitHub's "require approval"
# setting, in the same page of the docs.
# =============================================================================
set -eu

root=${1:-$(cd "$(dirname "$0")/../.." && pwd)}
guard="github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name != github.repository"

status=0
for file in "$root"/.github/workflows/*.yml "$root"/.github/workflows/*.yaml; do
  [ -f "$file" ] || continue
  # `self-hosted` as a label ("..", a list or the whole value), not in a comment, a
  # description or a `runner.environment` comparison.
  found=$(grep -nE '^[^#]*("self-hosted"|\[[[:space:]]*.?self-hosted|runs-on:[[:space:]]*.?self-hosted)|^[[:space:]]*-[[:space:]]*.?self-hosted' "$file" |
    grep -vF '!github.event.repository.private' || true)
  if [ -n "$found" ]; then
    echo "$found" | sed "s|^|${file#"$root"/}:|"
    status=1
  fi
  # Only workflows a pull request starts (`pull_request` outside a comment).
  grep -qE '^[^#]*pull_request' "$file" || continue
  found=$(grep -nE '^[[:space:]]*runs-on:' "$file" |
    grep -vE 'runs-on:[[:space:]]*(ubuntu|windows|macos)-[a-z0-9.-]+[[:space:]]*(#.*)?$' |
    grep -vF "$guard" || true)
  if [ -n "$found" ]; then
    echo "$found" | sed "s|^|${file#"$root"/}:|"
    status=1
  fi
done

if [ "$status" -ne 0 ]; then
  echo
  echo "These jobs can run a public repository's code, or a fork's pull request, on a self-hosted runner (see the top of .github/scripts/fork-runners.sh)."
  exit 1
fi
echo "No public repository's job, and no pull request from a fork, is sent to a self-hosted runner."
