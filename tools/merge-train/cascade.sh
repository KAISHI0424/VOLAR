#!/bin/bash
# usage: cascade.sh TRAIN.tsv|BRANCH [PREV]
#
# Chains merge-train branches: merges PREV (default origin/main) into the
# first row's head, then each head into the next, so the last head holds
# every commit of the train and main.  TRAIN.tsv rows (tab separated):
# number, base, head.  TASKS.md conflicts are resolved by resolve_tasks.py,
# declaration-only conflicts by resolve_union.py (then `cargo check`);
# README.md is regenerated with `readme-status`.  Any other conflict stops
# the script (exit 2): resolve it by hand, commit, and restart from the
# next row with PREV set to that head.  BRANCH, a local branch's name in
# place of a file, is a train of that branch alone: main (or PREV) goes
# into it, and it stays local (T3789).
#
# Environment: WT the work tree (default: current directory); NOPUSH=1
# keeps every head local (push only the top yourself); LOCAL=1 uses local
# branches that exist instead of fetching; NOREADME=1 skips the README
# step and the cargo check (for the dry-run test); NOFETCH=1 skips fetching
# main (a repository without origin).
set -u
case "${1:-}" in -h|--help|'') sed -n '2,23s/^# \{0,1\}//p' "$0"; [ -n "${1:-}" ]; exit $? ;; esac
here=$(cd "$(dirname "$0")" && pwd)
rows=
if [ -e "$1" ]; then rows=$(cat "$1") || exit 1; fi
cd "${WT:-.}" || exit 1
if [ -z "$rows" ]; then
  if ! git rev-parse -q --verify "refs/heads/$1" >/dev/null; then
    echo "cascade.sh: $1 is neither a train file with rows nor a local branch" >&2
    exit 1
  fi
  rows=$(printf '0\tmain\t%s' "$1") LOCAL=1 NOPUSH=1
fi
[ -n "${NOFETCH:-}" ] || git fetch -q origin main
trailer="${TRAILER:-}"
readme() {
  [ -n "${NOREADME:-}" ] && return 0
  cargo run -q -p volar-testdata --bin readme-status >/dev/null
}
prev=${2:-origin/main}
while IFS=$'\t' read -r pr _base head _rest; do
  case "$pr" in ''|'#'*) continue ;; esac
  if [ -z "${LOCAL:-}" ] || ! git rev-parse -q --verify "refs/heads/$head" >/dev/null; then
    git fetch -q origin "$head" || { echo "FETCH FAIL $head"; exit 1; }
    git checkout -q -B "$head" "origin/$head"
  else
    git checkout -q "$head"
  fi
  if ! git merge -q --no-edit "$prev" >/dev/null 2>&1; then
    if git diff --name-only --diff-filter=U | grep -qx TASKS.md; then
      python3 "$here/resolve_tasks.py" TASKS.md && git add TASKS.md
    fi
    mapfile -t files < <(git diff --name-only --diff-filter=U | grep -v '^README.md$')
    if [ "${#files[@]}" -gt 0 ] && python3 "$here/resolve_union.py" "${files[@]}"; then
      git add "${files[@]}"
      if [ -z "${NOREADME:-}" ]; then
        cargo check -q --workspace --all-targets >/dev/null 2>&1 || { echo "CHECK FAIL $pr"; exit 5; }
      fi
    fi
    others=$(git diff --name-only --diff-filter=U | grep -v '^README.md$')
    if [ -n "$others" ]; then echo "CONFLICT at $pr $head: $others"; exit 2; fi
    if git diff --name-only --diff-filter=U | grep -qx README.md; then git checkout -q --theirs README.md; fi
    readme || { echo "README FAIL $pr"; exit 3; }
    if [ -f README.md ]; then git add README.md; fi
    git commit -q --no-edit || { echo "COMMIT FAIL $pr"; exit 4; }
  fi
  readme || { echo "README FAIL $pr"; exit 3; }
  if ! git diff --quiet -- README.md; then
    git commit -q -m "Regenerate README status after merging $prev${trailer:+

$trailer}" -- README.md
  fi
  if [ -z "${NOPUSH:-}" ]; then
    for k in 1 2 3 4; do git push -q origin "$head" && break; sleep $((k * 2)); done
  fi
  echo "$pr $head $(git rev-parse --short HEAD)"
  prev=$head
done <<< "$rows"
