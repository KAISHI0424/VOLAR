#!/bin/bash
# usage: selftest.sh
#
# Dry-run test of the merge-train scripts: every script answers --help,
# stacks.py groups fixtures/prs.tsv as fixtures/stacks.expected says, and
# cascade.sh chains two branches of a scratch repository whose TASKS.md
# edits conflict (no network, no push, no cargo).
set -eu
case "${1:-}" in -h|--help) sed -n '2,7s/^# \{0,1\}//p' "$0"; exit 0 ;; esac
here=$(cd "$(dirname "$0")" && pwd)
fail() { echo "selftest: $*" >&2; exit 1; }
for s in cascade.sh ci_state.sh open_prs.sh selftest.sh stacks.py train.py resolve_tasks.py resolve_union.py; do
  out=$("$here/$s" --help) || fail "$s --help exited $?"
  case "$out" in *usage:*) ;; *) fail "$s --help has no usage line" ;; esac
done
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
python3 "$here/stacks.py" "$here/fixtures/prs.tsv" > "$tmp/out" 2> "$tmp/err"
diff -u "$here/fixtures/stacks.expected" "$tmp/out" || fail "stacks.py output"
diff -u "$here/fixtures/stacks.stderr" "$tmp/err" || fail "stacks.py warnings"

# train.py (T1289): the train for tops 12,20 lists 10,11,12,20 in order;
# an unknown top and a top on an unlisted base each exit 2 with the reason.
python3 "$here/train.py" "$here/fixtures/prs.tsv" 12,20 > "$tmp/train" || fail "train.py exited $?"
printf '10\tmain\ta1\n11\ta1\ta2\n12\ta2\ta3\n20\tmain\tb1\n' | diff -u - "$tmp/train" || fail "train.py output"
expect2() {
  set +e
  python3 "$here/train.py" "$1" "$2" ${4:+--order "$4"} > "$tmp/out2" 2> "$tmp/err2"
  code=$?
  set -e
  [ "$code" = 2 ] || fail "train.py $2: exit $code, not 2"
  [ "$(cat "$tmp/err2")" = "$3" ] || fail "train.py $2: $(cat "$tmp/err2")"
  [ ! -s "$tmp/out2" ] || fail "train.py $2 wrote a train"
}
expect2 "$here/fixtures/prs.tsv" 12,99 "train.py: 99 is not the top of a stack"
{ cat "$here/fixtures/prs.tsv"; printf '50\tfeature\td1\n'; } > "$tmp/prs2.tsv"
expect2 "$tmp/prs2.tsv" 12,50 "train.py: top 50: its stack is based on feature, not main or an earlier top"
# --order (T1576): both pull requests on c1, in either order; without it the
# first one listed alone. One with others on top of it brings them along.
prs=$here/fixtures/prs.tsv
expect2 "$prs" 32 "train.py: 32 is not the top of a stack"
ordered() {
  got=$(python3 "$here/train.py" "$1" "$2" --order "$3" | cut -f1 | tr '\n' ' ') || fail "train.py --order $3"
  [ "$got" = "$4" ] || fail "train.py $2 --order $3: $got"
}
ordered "$prs" 32 31,32 "30 31 32 "
ordered "$prs" 31 32,31 "30 32 31 "
ordered "$prs" 12,32,20 31,32 "10 11 12 30 31 32 20 "
python3 "$here/train.py" "$prs" 32 --order 31,32 > "$tmp/train" || fail "train.py --order"
printf '30\tmain\tc1\n31\tc1\tc2\n32\tc1\tc3\n' | diff -u - "$tmp/train" || fail "train.py --order output"
{ cat "$prs"; printf '33\tc2\tc4\n34\tc1\tc5\n'; } > "$tmp/prs3.tsv"
ordered "$tmp/prs3.tsv" 32 34,31,32 "30 34 31 33 32 "
ordered "$tmp/prs3.tsv" 33 32,34,31 "30 32 34 31 33 "
expect2 "$tmp/prs3.tsv" 32 "train.py: --order leaves out 34, which is based on c1 too" 31,32
expect2 "$prs" 31 "train.py: 31 is not the top of a stack" 31,32
expect2 "$prs" 32 "train.py: --order leaves out 32, which is based on c1 too" 31
expect2 "$prs" 32 "train.py: --order: 11 has no pull request beside it" 31,32,11
expect2 "$prs" 32 "train.py: --order: 99 has no pull request beside it" 31,32,99

# Scratch repository: main has T1, T2 todo; x1 marks T1 done and adds
# T3; y1 marks T2 done and adds T4 at the same place (a conflict).
repo=$tmp/repo
git init -q -b main "$repo"
cd "$repo"
git config user.name selftest
git config user.email selftest@invalid
row() { printf '| %s | [auto] | S | task %s | - | check | %s |\n' "$1" "$1" "$2"; }
{ echo '# Tasks'; row T1 todo; row T2 todo; echo 'end'; } > TASKS.md
git add TASKS.md && git commit -q -m base
git checkout -q -b x1
{ echo '# Tasks'; row T1 'done x1'; row T2 todo; row T3 todo; echo 'end'; } > TASKS.md
echo x > x.txt
git add -A && git commit -q -m x1
git checkout -q -b y1 main
{ echo '# Tasks'; row T1 todo; row T2 'done y1'; row T4 todo; echo 'end'; } > TASKS.md
echo y > y.txt
git add -A && git commit -q -m y1
printf '1\tmain\tx1\n2\tmain\ty1\n' > "$tmp/train.tsv"
NOFETCH=1 NOREADME=1 NOPUSH=1 LOCAL=1 "$here/cascade.sh" "$tmp/train.tsv" main > "$tmp/cascade.out" \
  || fail "cascade.sh exited $?: $(cat "$tmp/cascade.out")"
[ "$(wc -l < "$tmp/cascade.out")" -eq 2 ] || fail "cascade.sh rows: $(cat "$tmp/cascade.out")"
git checkout -q y1
git merge-base --is-ancestor x1 y1 || fail "y1 does not hold x1"
[ -f x.txt ] && [ -f y.txt ] || fail "y1 lacks x1's or its own file"
want=$({ echo '# Tasks'; row T1 'done x1'; row T2 'done y1'; row T4 todo; row T3 todo; echo 'end'; })
[ "$(cat TASKS.md)" = "$want" ] || fail "TASKS.md after the cascade:
$(cat TASKS.md)"
# The one row of docs/merging.md's step 3 (T3161): main, which has moved on
# with a done row and a new one, goes into the top branch of a single train.
git checkout -q main
{ echo '# Tasks'; row T1 todo; row T2 todo; row T5 'done main'; echo 'end'; } > TASKS.md
echo m > m.txt
git add -A && git commit -q -m moved
git checkout -q -b top y1
printf '0\tmain\ttop\n' > "$tmp/one.tsv"
NOFETCH=1 NOREADME=1 NOPUSH=1 LOCAL=1 "$here/cascade.sh" "$tmp/one.tsv" main > "$tmp/one.out" \
  || fail "one row: cascade.sh exited $?: $(cat "$tmp/one.out")"
[ "$(cat "$tmp/one.out")" = "0 top $(git rev-parse --short top)" ] || fail "one row: $(cat "$tmp/one.out")"
git merge-base --is-ancestor main top || fail "top does not hold main"
[ -f m.txt ] && [ -f x.txt ] && [ -f y.txt ] || fail "top lacks a file"
want=$({ echo '# Tasks'; row T1 'done x1'; row T2 'done y1'; row T4 todo; row T3 todo; row T5 'done main'; echo 'end'; })
[ "$(cat TASKS.md)" = "$want" ] || fail "TASKS.md after main went in:
$(cat TASKS.md)"
# And by the branch's name alone (T3789), which needs no NOPUSH and no LOCAL.
git checkout -q -b plan/top y1
NOFETCH=1 NOREADME=1 "$here/cascade.sh" plan/top main > "$tmp/name.out" 2>&1 \
  || fail "a branch: cascade.sh exited $?: $(cat "$tmp/name.out")"
[ "$(cat "$tmp/name.out")" = "0 plan/top $(git rev-parse --short plan/top)" ] || fail "a branch: $(cat "$tmp/name.out")"
[ "$(git rev-parse 'plan/top^{tree}')" = "$(git rev-parse 'top^{tree}')" ] || fail "a branch: another tree than by the file"
: > "$tmp/empty.tsv"
for wrong in no-such "$tmp/empty.tsv" "$tmp"; do
  set +e
  NOFETCH=1 NOREADME=1 "$here/cascade.sh" "$wrong" main > "$tmp/wrong.out" 2> "$tmp/wrong.err"
  code=$?
  set -e
  [ "$code" -eq 1 ] && [ ! -s "$tmp/wrong.out" ] || fail "$wrong: exit $code, $(cat "$tmp/wrong.out")"
done
"$here/cascade.sh" no-such 2>&1 | grep -qx "cascade.sh: no-such is neither a train file with rows nor a local branch" \
  || fail "the message for a name that is neither"
[ "$(git rev-parse HEAD)" = "$(git rev-parse plan/top)" ] || fail "a refused name moved the work tree"
# A conflict outside TASKS.md stops the cascade with exit 2.
git checkout -q -b z1 main
echo z > x.txt && git add x.txt && git commit -q -m z1
printf '3\tmain\tz1\n' > "$tmp/train2.tsv"
set +e
NOFETCH=1 NOREADME=1 NOPUSH=1 LOCAL=1 "$here/cascade.sh" "$tmp/train2.tsv" y1 > "$tmp/c2.out"
code=$?
set -e
[ "$code" -eq 2 ] || fail "a real conflict should exit 2, got $code: $(cat "$tmp/c2.out")"
grep -q '^CONFLICT at 3 z1: x.txt$' "$tmp/c2.out" || fail "conflict message: $(cat "$tmp/c2.out")"
git merge --abort
echo "merge-train selftest: OK"
