# Merging pull requests into main

VOLAR's work runs as one branch and one pull request per task, and tasks
often build on each other, so pull requests form *stacks*: each one's
base is the head of the one below it. Kaishi's rules (CLAUDE.md,
"Reviews"):

- A pull request merges into `main` once its tests and CI are green on
  all three systems (Linux, Windows, macOS), with a merge commit (not a
  squash), in stack order.
- **One-step stack merge** (Kaishi, 2026-12-07): retarget every pull
  request of a stack to `main`, make the top branch hold every commit
  below it and the current `main`, and merge the top pull request once
  its CI is green on all three systems. GitHub then marks the lower pull
  requests merged, because their heads are inside the merged top. The top
  pull request's run covers them all.

## How it goes now

Since pull request 712 (December 20, 2026) there is one stack at a time
and its tasks have no pull requests of their own: a *train* is a chain of
task branches, and one pull request from its top branch carries its 5 to
25 tasks.

1. Each task's branch starts from the one before it, is checked for
   itself (CLAUDE.md, rule 3) and pushed.
2. The top one becomes `plan/train-Txxx`. `tools/check_changes.py BASE`,
   with the last commit it passed on as `BASE`, runs what GitHub's other
   machines would find there: musl's math library, every test of the
   programs' crates, the Python package, the extension in a real VS Code,
   all of them once more with Windows' line ends, and the snapshots. It
   takes about an hour ([ci.md](ci.md), "Before a pull request"), and its
   last line names the parts that failed.
3. When the train before it has merged, `main` goes into the top branch.
   `NOPUSH=1 LOCAL=1 tools/merge-train/cascade.sh ONE.tsv` does it with a file of
   one row, `0`, `main` and the branch with tabs between: rows of
   `TASKS.md` from both sides stay, and `README.md`'s table is written again.
4. One pull request, base `main`, lists the tasks and what was decided on
   the way.
5. It merges with a merge commit once Linux, Windows, macOS and the musl
   job are green (the coverage report is no gate). A Mac job that GitHub
   dropped is started again ([ci-mac-jobs.md](ci-mac-jobs.md)).
6. A pull request's Mac jobs run on Intel Macs, `main`'s on Apple chips:
   `tools/mac_jobs.py main` says how `main`'s went, before the next merge.

The other scripts of `tools/merge-train/` are not used for this. They stay for the
day when several people or threads have stacks of pull requests open again,
as in the first half of December 2026:

## Several stacks in one train

Several stacks (and other threads' stacks) can ride one *train*: their
tops are chained so that the last branch holds them all and `main`, and
one pull request from that branch (base `main`) carries the whole train
through one CI run. The scripts in `tools/merge-train/` do the
mechanical part; each answers `--help`.

1. `open_prs.sh > /tmp/open_prs.tsv` lists the open pull requests
   (number, base, head, updated, draft).
2. `stacks.py /tmp/open_prs.tsv` groups them into stacks and prints each
   stack's top, root base and members bottom to top. Two pull requests on
   one head are reported as `BRANCHING`, and the stack follows the first
   one listed.
3. `train.py /tmp/open_prs.tsv 12,20 > TRAIN.tsv` writes the train file
   (tab separated: number, base, head), one row per pull request of each
   listed stack top's stack, bottom to top, the stacks in the order given
   (T1289). It refuses (exit 2) a number that tops no stack and a stack
   based on neither `main` nor an earlier top's head. With `--order 31,32`
   the pull requests on one head all go in, in that order (T1576).
4. `NOPUSH=1 cascade.sh TRAIN.tsv` merges `origin/main` into the first
   head, then each head into the next. Conflicts in `TASKS.md` are
   resolved by task ID (a `done` row wins, rows from both sides are
   kept, `resolve_tasks.py`); conflicts that only add `mod`/`use` lines or
   Cargo entries are resolved by `resolve_union.py` and then
   `cargo check`ed; `README.md`'s status table is regenerated. Any other
   conflict stops the script with exit 2 and the file names: resolve it in
   the work tree, commit, and restart from the next row with that head as
   `PREV`.
5. Add the train's own `TASKS.md` commit on a new top branch if needed,
   push only the top, and open one pull request with base `main`.
6. Retarget the lower pull requests to `main` (their remote heads stay
   ancestors of the top) and tell other threads to leave their branches
   alone until the train merges.
7. `ci_state.sh TRAIN.tsv` prints each pull request's state and the
   conclusion of its test jobs. Merge the top with a merge commit once
   Linux, Windows, macOS and the musl job are green.

## Things that went wrong before

- `cargo test --workspace` stops at the first failing test binary, so a
  red run can hide later failures; most red trains in December 2026 were
  only `readme_status` (README not regenerated after a `TASKS.md` merge).
  CI passes `--no-fail-fast` since December 25, so its log lists them all.
- A push to a pull request that conflicts with its base starts no
  workflow run.
- Windows checks out text files with CRLF; byte-for-byte test data is
  marked `-text` in `.gitattributes`.
- The Mac test job is the last to end, on a small train too
  ([ci-mac-jobs.md](ci-mac-jobs.md) has its minutes).

## Testing the scripts

`tools/merge-train/selftest.sh` runs every script's `--help`, checks
`stacks.py` on `fixtures/prs.tsv`, and runs `cascade.sh` on a scratch
repository whose `TASKS.md` edits conflict, with two branches and with the
one row of step 3 above (no network, no push, no
cargo). `crates/volar-xtask/tests/merge_train.rs` runs it (and
`shellcheck` when installed) on Linux.
