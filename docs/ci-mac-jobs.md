# The Mac jobs GitHub drops

A pull request starts up to seven jobs on GitHub's Mac machines. Since
December 21, GitHub cancels many of them before they start, with the message
"The job was not acquired by Runner of type hosted even after multiple
attempts". Such a job says nothing about the code, but its pull request is
not green, and VOLAR merges only green ones. This page counts the drops and
lists what could be done. Kaishi picked the first option on December 23: retry
dropped jobs until they run (see `CLAUDE.md`). On December 25 the fourth one
came on top of it (see "Which Mac a job runs on").

## Which Mac a job runs on

| Started by | Machine | What it can miss |
|------------|---------|------------------|
| a pull request | `macos-15-intel`, an Intel Mac | a fault that only an Apple chip shows, less those of any ARM processor (below) |
| a merge into `main`, a release tag, a manual run | `macos-latest`, an Apple chip | nothing, but `main` already has the change |

Apple's chips are ARM processors, and GitHub has other machines with one that
it does not drop jobs for. So since T3326 the job `test on ARM (musl libm)`
of `ci.yml` runs the tests of the solver, the command line and the language
server on `ubuntu-26.04-arm` in every pull request, with the sines and cosines
that VOLAR has on a Mac. The fault it is there for: the solver's matrix
library orders eigenvalues differently on ARM processors, so the curves of a
root locus changed places (T3325), which only `main`'s Apple Mac jobs showed.

The jobs keep their names on both, `clippy + test (macos-latest)` too: the
rules of `main` ask for a check of that name before a merge. Both kinds of
machine build the packages for both kinds of Mac, and each machine tests the
one it can run.

After a merge, look at `main`'s Mac jobs (`tools/mac_jobs.py main` lists
them, and the warnings that any job of the newest merge left though it
passed): retry a dropped one, and fix a real
failure before the next merge. A new merge cancels the run of the one before;
its own run then covers both.

## The counts

From before that change, all on Apple chips: every Mac job created from 2026-12-10 to 2026-12-24 22:00 UTC, retries
included. "Ran" is a job that ended in success or failure on a machine.
Jobs that a newer push or a person cancelled are left out.

| Job | Workflow | Runs on pull requests that change | Ran | Dropped | Share dropped |
|-----|----------|-----------------------------------|-----|---------|---------------|
| clippy + test (macos-latest) | `ci.yml` | anything | 105 | 38 | 27% |
| wheel (macos-latest) | `python.yml` | anything | 57 | 26 | 31% |
| extension (darwin-arm64) | `vscode.yml` | the extension, the crates it needs, the samples | 100 | 44 | 31% |
| extension (darwin-x64) | `vscode.yml` | the same | 110 | 31 | 22% |
| release wheel (macos-latest) | `release-py.yml` | `release-py.yml`, `pyproject.toml` | 8 | 12 | 60% |
| build (aarch64-apple-darwin) | `release.yml` | `release.yml` | 4 | 7 | 64% |
| build (x86_64-apple-darwin) | `release.yml` | `release.yml` | 5 | 6 | 55% |

By the day a job was created:

| Day | Ran | Dropped |
|-----|-----|---------|
| December 11 to 20 | 195 | 5 |
| December 21 | 73 | 11 |
| December 22 | 30 | 24 |
| December 23 | 52 | 83 |
| December 24, to 22:00 UTC | 39 | 41 |

So the drops are recent: 5 of 200 jobs up to December 20, 124 of 215 since
December 23. GitHub marks the dropped jobs itself with "Due to capacity
constraints, jobs targeting macOS arm64 runners may experience longer queue
times", and all seven of these jobs ask for such a machine (`macos-latest`).
The packaging jobs are short (1 to 9 minutes in the middle case), the test job
takes about 132 minutes.

A dropped job that was run again until it ran took:

| Retries | Jobs |
|---------|------|
| 1 | 29 |
| 2 | 6 |
| 3 | 4 |
| 4 | 1 |
| 6 | 1 |
| 7 | 2 |

From the drop until the job started, that took 1.0 hour in the middle case and
11.4 hours at most. The other 73 dropped jobs never ran in that run: most
were not tried again.

### After it: December 25 to 29

The same count for the five days after pull requests went to the Intel Macs
(T2949; the jobs are saved in `tests/data/ci/mac-jobs-after.json`):

| Machine | Ran | Dropped | Share dropped |
|---------|-----|---------|---------------|
| Apple | 154 | 100 | 39% |
| Intel | 237 | 9 | 4% |

The jobs that every pull request or merge starts, on each:

| Job | Ran, Apple | Dropped, Apple | Ran, Intel | Dropped, Intel |
|-----|------------|----------------|------------|----------------|
| clippy + test (macos-latest) | 35 | 26 | 40 | 1 |
| wheel (macos-latest) | 38 | 24 | 53 | 2 |
| extension (darwin-arm64) | 40 | 23 | 64 | 2 |
| extension (darwin-x64) | 40 | 27 | 65 | 4 |

So a pull request seldom waits for a dropped job any more, while two of five
jobs on Apple chips are still dropped. Of the 65 jobs that GitHub dropped at
least once, 54 ran in the end: 32 of them at the first retry, and none needed
more than 6. That took 1.0 hour after the drop in the middle case and 3.7 hours
at most. The other 11 were not tried again, or never ran in that run.

The Intel Macs are slower. The test job took 82 minutes on them in the middle
case (58 to 118) and 44 on Apple chips (36 to 61).

## What could be done

| Option | What it gives | What it costs |
|--------|---------------|---------------|
| Leave the rules, retry dropped jobs | Every pull request is checked on Mac in full | A dropped job can be dropped again; pull requests wait for hours |
| Mac packaging on `main` only (`wheel`, both `extension` jobs) | Up to three fewer Mac jobs a pull request; the Mac tests stay | A packaging fault that only a Mac shows is found after the merge |
| Mac packaging only with a label on the pull request | The same, and a pull request that changes packaging can still ask for it | Someone has to remember the label |
| GitHub's Intel Mac machines (`macos-15-intel`) for the pull requests' Mac jobs, and the Apple chip ones on `main` | GitHub names only the Apple chip machines as short; the jobs stay as they are | The numbers are tested on an Apple chip only after the merge; GitHub offers these machines [until August 2027](https://github.com/actions/runner-images/issues/13045) |
| A dropped packaging job doesn't hold a merge, if the Mac tests passed | No change to the workflows; the tests still decide | The same fault as above can slip through, but only when a drop happens |

The Mac test job is in none of these: it is the job that finds Mac faults in
the numbers, so it should always have to pass.

GitHub re-runs a job only once every job of its run has ended. The coverage
report, which is no gate, takes about two hours, so since December 24 it is a
workflow of its own (`coverage.yml`) and a dropped Mac test no longer waits
for it.

## Why the Mac tests took hours

On December 24 the tests of one run took 219 minutes on the Mac and 31 on
Linux. `tools/slow_tests.py` compares the logs of two jobs file by file:

```text
tools/slow_tests.py jobs RUN
tools/slow_tests.py log JOB mac.log
tools/slow_tests.py compare mac.log linux.log
```

`tools/slow_tests.py slowest` lists one log's ten slowest test programs. The
Linux job writes that list into its summary on GitHub (T3427): one recipe test
had grown to two minutes there before anybody saw it.

The files that solve many linear systems stood out: `bordered_lu.rs` took 269
seconds on the Mac and 8 on Linux. The solver multiplies matrices with the
crate `gemm` on Apple chips, and with an assembly kernel on x86. Debug builds,
which the tests are, left `gemm` unoptimised: a product of two 600 x 600
matrices took 1.97 seconds, and 0.026 optimised. `Cargo.toml` now optimises
each crate that does the solver's arithmetic. Release builds always did.

The first full run after that, on
[December 25](https://github.com/KAISHI0424/VOLAR/actions/runs/51719949901):

| Test programs' time | Mac | Linux |
|---------------------|-----|-------|
| December 24 | 219 minutes | 31 minutes |
| December 25 | 32 minutes | 33 minutes |
| `bordered_lu.rs`, December 24 | 269 seconds | 8 seconds |
| `bordered_lu.rs`, December 25 | 10 seconds | 6 seconds |

The whole Mac job, with its builds, then took 51 minutes. No file takes the
Mac twice as long as Linux any more, of those that cost it ten seconds or
more. That frees the machines sooner, but a job that GitHub drops never gets
one, so the choice of machine matters as before.

### Could the test programs run side by side?

On an Intel Mac the job was slow again: 97 minutes for pull request 777 on
December 30, 77 on Windows and 51 on Linux (T3725, T2950). This time no file
stood out:

| Part of the job | Mac | Windows | Linux |
|-----------------|-----|---------|-------|
| clippy | 8 minutes | 2 minutes | 1 minute |
| Building the tests | 23 minutes | 22 minutes | 9 minutes |
| The 1141 test files that all three run | 64 minutes | 52 minutes | 41 minutes |

Of the files that cost the Mac ten seconds more than Linux, none took it more
than 3.4 times as long. But cargo runs one test program after the other, and
many programs have one long test, so processors wait.
`tools/run_tests_apart.py --threads 2 --cargo --workspace` runs a test program
per processor at a time, with two threads for the solver, and the same tests.
For volar-cli's tests on four processors, optimised:

| Test files | One after the other | Side by side |
|------------|---------------------|--------------|
| The 29 of `stall_*` and `sweep_*`, which take the longest | 235 seconds | 244 seconds |
| The other 225 | 508 seconds | 366 seconds |

So it saves a part of the time only, as those 29 files keep every processor
busy by themselves. Kaishi decided on December 30 that the Mac and the Windows
job try it, and that it goes again where it saves less than five minutes
(T3728). The step that builds and runs the tests took, in minutes:

| Machine | One after the other | Side by side | Saved |
|---------|---------------------|--------------|-------|
| Windows, pull requests 777, 781, then 782, 783, 784 | 75, 75 | 67, 40, 55 | 21 |
| Intel Mac, the same pull requests | 87, 101 | 89, 85, 100 | 3 |
| Apple Mac, the three merges before and after | 54, 60, 58 | 48, 53, 53 | 6 |

So Windows keeps it. On the Macs together it is about four minutes, less than one
run differs from the next, and the Intel Macs are the ones that a pull request
waits for: they run the tests as cargo does again. Linux always did, with the
tests of one program beside each other and a solver thread per processor, so that a
fault that only shows so is still found.

A program's time in such a log is with one processor, so `slow_tests.py compare`
fits two logs that were both written so best.

## What the two kinds of Mac calculate

The first test run on an Intel Mac (December 25, pull request #740) failed 14
tests that pass on Apple chips, Windows and Linux. Apple has one library of
sines and cosines for its own chips and another for Intel's, and the last
digit of an angle's sine differed: AVL's nearly singular samples `d81` and
`gap` turn that into the eleventh digit of a load, past what the tests allow.

Since then VOLAR takes those functions from the crate `libm` on every system
without glibc (`crates/volar-math`), so Windows, both kinds of Mac and musl
give the same numbers bit for bit, and what the CI job `test off glibc (musl
libm)` finds on Linux holds for all of them. Linux keeps glibc's, with which
AVL's reference outputs were made.

## The extension's test window on an Intel Mac

One of the extension's 124 tests, the 3D view's turn to a strip, failed on
the Intel Macs only: the page's timers and animation frames both stood still
until something outside the page woke it, which was the test's own limit of 20
seconds. Nobody looks at that window, so Chromium lowers the priority of its
page. The test was run on such a machine with one change at a time:

| Change | The test |
|--------|----------|
| none | fails |
| `--disable-renderer-backgrounding` | passes |
| `--disable-background-timer-throttling` | fails |
| `--disable-backgrounding-occluded-windows` | fails |
| macOS kept awake (`caffeinate`) | fails |
| macOS's App Nap turned off | fails |
| all three flags | passes, twice; so do all 124 tests |

`editors/vscode/.vscode-test.mjs` starts VS Code with the first flag. A window
that someone works in is in front, so the extension itself needs nothing.

## How it was counted

`tools/mac_jobs.py` counts them, from a file of the jobs that it asks GitHub for:

```text
tools/mac_jobs.py fetch 2026-12-10 jobs.json
tools/mac_jobs.py count jobs.json 2026-12-24T22:00
```

For each of the five workflows it asks for the runs and then their jobs, with
every attempt:

```text
GET /repos/KAISHI0424/VOLAR/actions/workflows/WORKFLOW/runs?per_page=100&page=N&created=>=2026-12-10
GET /repos/KAISHI0424/VOLAR/actions/runs/RUN/jobs?filter=all&per_page=100
```

keeping the jobs whose name holds `macos` or `darwin`. A cancelled job
without a machine (`runner_name` empty) was dropped if its annotations hold
"not acquired":

```text
GET /repos/KAISHI0424/VOLAR/check-runs/JOB/annotations
```

A re-run lists the jobs that had passed before once more, with their old
times: those count once.
