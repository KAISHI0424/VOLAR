# The coverage job: its time and its disk

The other jobs' times are in [ci-mac-jobs.md](ci-mac-jobs.md). The coverage
job (`.github/workflows/coverage.yml`) runs every test with LLVM's counters
in the code and gives a report. It is no gate.

## Measured on December 25, 2026

The job prints `df -h /` once its tests have ended. GitHub's Linux machine
had 145 GB of disk in each run:

| Pull request | Tests | Whole job | Disk used after the tests | Free |
|--------------|-------|-----------|---------------------------|------|
| [#741](https://github.com/KAISHI0424/VOLAR/actions/runs/51775535957) | 111 min | 1 h 52 min | 67 GB (46%) | 79 GB |
| [#739](https://github.com/KAISHI0424/VOLAR/actions/runs/51719949896) | 165 min | 2 h 46 min | 67 GB (46%) | 79 GB |
| [#743](https://github.com/KAISHI0424/VOLAR/actions/runs/51828709794) | 33 min | 42 min | 67 GB (47%) | 78 GB |
| [#744](https://github.com/KAISHI0424/VOLAR/actions/runs/51853527900) | 28 min | 36 min | 67 GB (47%) | 78 GB |

#743's is the first run of the test programs side by side (below). Its time
is too good: 187 of volar-cli's test programs stopped at once, because the
script did not name the `volar` program to them as cargo does (T3043), so
that run's report lacks what they cover. #744's is the first with all 1008
test programs passing, and four times as fast as #741's. The last program ended
51 seconds after the one before it, so there is little to win by starting the
slowest ones first. The report counts 97.1% of the lines. The build takes 7 to 8 minutes, the
reports one.

So the disk no longer fills up (T2715 gave each test program a few shared
profiles instead of one a process; before, #734's job stopped on a full disk).
There is no line from before the tests, so the job's own part of the 67 GB is
not known.

The time is not steady: two runs earlier on the same day took 4 h 32 min and
4 h 39 min for the same tests, every program about 2.6 times as long.

## Why it is slow

With coverage each branch adds one to a counter, and a program's threads share
the counters without a lock. In the solver's innermost loops the cores then
take the same piece of memory from each other all the time. `volar solve
b737.avl --alpha 3`, built as the job builds it, on four cores:

| Solver threads | Time |
|----------------|------|
| 1 | 2.8 s |
| 4 | 10.1 s |

Without coverage four threads are the faster ones.

So since T3023 the job builds the tests first and `tools/run_tests_apart.py`
runs the test programs side by side, one for each core, with one thread each:
programs of their own share no counters. The report is the same to the last
number. A test program that fails there does not stop the job; a warning on
the run's page gives their number, and the log their names. On this project's cloud machine with four cores:

| Crates | `cargo test` | Side by side |
|--------|--------------|--------------|
| volar-geom and volar-dyn | 68 s | 25 s |
| volar-lsp and volar-xtask | 63 s | 40 s |

## Snapshots

Many tests compare an output with a committed file. After a change that adds
or changes numbers on purpose, `tools/update_snapshots.py` (T3055) writes all
of those files again in about a minute and a half and names each changed one,
a JSON file with the keys that came, went or changed; look at them before
committing. `tools/update_snapshots.py --check` puts the files back and ends
with exit code 1 when one would change. #744's test jobs failed for one file
that a new JSON key had left behind.

## Windows' line ends

Git on Windows checks text files out with CR LF line ends, but for those
`.gitattributes` keeps as they are, and a test that reads a page or one of
AVL's samples byte by byte can fail there alone. On Linux,
`tools/crlf_tests.py -p CRATE --test NAME` (T2810; any arguments of
`cargo test`) gives the same files those line ends, runs the tests and puts the
files back. `tools/crlf_tests.py --run PROGRAM ARGUMENTS...` (T3544) does it
around any other program, such as the Python package's tests, and
`tools/vscode_tests.py --crlf` (T3543) for the extension's tests in a real VS
Code.

## Before a pull request

`tools/check_changes.py BASE` (T3642; BASE such as `origin/main`, without one the
last commit that all of it passed on, T3789) finds the
tests that a branch changed, and those that read a page it changed, and runs
them on Linux as GitHub's other machines see them: with musl's math library,
which rounds as Windows' and macOS' do, and with Windows' line ends. Then it
checks the snapshots. When a crate's source changed, every test of the programs'
crates runs (T3653): two of pull request 774's failed on GitHub alone, as no
changed test was among them. When the Python package or the extension changed,
or a crate that they are built from, their tests run too (T3644): plain, the
extension's in a real VS Code on two processors, and once more with Windows'
line ends. That needs a virtual environment with maturin and pytest
(`VIRTUAL_ENV`), `npm ci` in editors/vscode, and where VS Code can't be
downloaded its program (`VOLAR_TEST_CODE`). Every part runs, and the last line
names the ones that failed. Pull request 774's musl job was red for a test that
had failed here too, in a script that printed the failure and ended well.

Which part finds which error, by a test planted for each on December 30, 2026
(T3556), and how long each part took for the 17 tasks of pull request 775, an
hour in all with four processors:

| Part | Time | Planted | Red |
|---|---|---|---|
| `build` | 1:21 | | |
| `musl` | 6:41 | the last bits of glibc's `sin` and `exp` | `musl` alone |
| `cli` | 21:00 | | |
| `python-build`, `python` | 8:47 | | |
| `python-crlf` | 8:54 | a Python test that takes a page's lines to end as on Linux | `python-crlf` alone |
| `unit` | 0:37 | | |
| `unit-crlf` | 0:18 | the same in a unit test of the extension | `unit-crlf` alone |
| `vscode` | 5:48 | a test in VS Code that needs four processors | `vscode` alone |
| `vscode-crlf` | 4:19 | a test in VS Code that takes a file's lines to end as on Linux | `vscode-crlf` alone |
| `crlf` | 6:40 | the same in a changed Rust test | `crlf` alone |
| `snapshots` | 2:00 | a snapshot that its test takes for equal, with one more empty line | `snapshots` alone |

The parts without a planted error run the plain tests, or build what they need.
`musl` and `cli` run in turn beside `unit`, `vscode` and Python's tests, then the
parts with other line ends one after the other, as each writes the working tree
anew.

These times are from before T3666. Since then `cli` runs a test program per
processor at a time (`tools/run_tests_apart.py --cargo`), each on one thread:
most of its 288 programs have one long test, so with cargo, one program after
the other, the processors waited. The same 1778 tests take 9 minutes, not 20.
Python's tests, which followed `cli`, now run beside it.

## What the extension's package weighs

`scripts/check-vsix.mjs` refuses a `.vsix` whose files, the two programs left
out, weigh over a tenth more than a number written in it, so that no picture or
page is packed by mistake (T3149). `node scripts/bundle.mjs --sizes` in
editors/vscode, after `npm run compile`, prints what they are (T3741; 1 KB is
1000 bytes). On December 31, 2026:

| Part | KB | KB in the .vsix |
| --- | ---: | ---: |
| `dist/extension.js` | 1418 | 265 |
| - vscode-languageclient | 510 | |
| - the extension's own code | 457 | |
| - vscode-jsonrpc | 136 | |
| - vscode-languageserver-protocol | 108 | |
| - minimatch | 73 | |
| - vscode-languageserver-types | 65 | |
| - semver | 46 | |
| - vscode-languageserver-textdocument | 10 | |
| `media/`, the pages' scripts | 697 | 229 |
| three.js, what the 3D view uses of it | 546 | 136 |
| the schemas of the programs' JSON | 304 | 75 |
| README, package.json and the licences | 162 | 50 |
| `syntaxes/` | 8 | 2 |

That is 757 KB in all, 53 more than on December 28: the extension's own code
grew by 50 KB in the bundle, the schemas by the descriptions that VS Code shows
beside a saved answer's keys (T3142, T3836, T3837), and the pages' scripts and
the README with what was added. The schemas are packed without their line breaks
and indents (T3840), a third of their size and 11 KB packed. The programs beside it, `volar` and `volar-lsp`, are 20,000 KB before
they are packed ([what is in them](#what-the-programs-weigh)).

Nothing here is without a use. The language client makes an object of each of
its features when it starts, and minimatch, which volar-lsp's files never need,
would have to be replaced by a stand-in (T3486). Without its line breaks and
comments the bundle would be 49 KB smaller and the pages' scripts 84 KB, 1.5 %
of what a user downloads; they stay as they are, so that an error that
a user reports has the line it came from.

## What the programs weigh

A release build leaves the names of its functions out (`strip = "symbols"` in
`Cargo.toml`, T3790). In KB, on Linux on December 31, 2026, and packed as in the
`.vsix`:

| Program | with the names | without | and as one code unit |
|---|---:|---:|---:|
| `volar` | 18963 | 15004 | 13565 |
| `volar-lsp` | 6881 | 5028 | 4365 |
| both, packed | 8359 | 7538 | 6936 |

- What a crash prints, the message with its file and line, is part of the code and
  stays. Only the names in a backtrace (`RUST_BACKTRACE=1`) are gone, and
  callgrind's: build with `CARGO_PROFILE_RELEASE_STRIP=none` for those.
- One code unit (`codegen-units = 1`) would take another 8 % off the package, but
  the two programs then take 182 s to build here instead of 136, and every change
  of volar-cli builds the whole of it again. It is not on.
- Of the 15,004 KB, 12,258 are code. 1,500 KB of that is volar-cli's own, 1,120 the
  solver's (volar-aero), 1,000 the other crates of VOLAR, 640 the Parquet writer's,
  560 faer's and 320 the command line's (clap). Rust's own library, most of it lists
  and sorts made anew for each type, is 2,900 KB.

(`crates/volar-cli/tests/program_size.rs`.)

## Jobs that ended on the network

Of the last 1000 finished workflow runs on December 29, 2026 (back to December
12), 78 jobs failed, first tries of a re-run included. Their logs were searched
for time-outs, lost connections, names that could not be looked up and refused
downloads (T3546). Two ended so:

| Job | Step | Why |
|-----|------|-----|
| [extension (linux-x64)](https://github.com/KAISHI0424/VOLAR/actions/runs/52418295412/job/162147431876), December 29 | the extension's tests | `AggregateError [ETIMEDOUT]` while the test program looked up VS Code's version. The download is a step of its own with five tries now (T3545) |
| [wheel (macos-latest)](https://github.com/KAISHI0424/VOLAR/actions/runs/52271889736/job/161650670204), December 28 | `actions/upload-artifact` | `ENOTFOUND`, after the action's own tries; it passed when it ran again |

No job failed in `npm ci`, `pip install`, `rustup` or cargo's downloads, which
try again by themselves, so those steps stay as they are. Seven more jobs have no
failed step and no log: three Macs lost GitHub's server while they ran, and four
coverage jobs stopped, three of them on a full disk (see
[the times above](#measured-on-december-25-2026)). The others failed in a
test, or in the speed limits.

## Tests that failed twice or more

The same 78 jobs (T3555): 68 failed in a test, 41 of them in the extension's tests
in a real VS Code, 16 in Rust tests, 9 in the Python package's and 2 in the
extension's unit tests. One wrong test is red on three to five machines at once, so
the second column counts the runs, not the jobs. These failed in two runs or more:

| Test | Runs | Jobs | What was wrong | Mended by |
|------|-----:|-----:|----------------|-----------|
| Run All Cases runs and marks vanilla's five cases | 3 | 7 | it held words that the same push had changed, once a time-out while the panel loaded | d95f695, 06f731c, 817c655 |
| bd.avl's roots, limits, an overlay, a click and the SVG file | 4 | 6 | a screen of 1024 pixels, a box read before the drag had set it, a plot under the results | 71d8b59, 104c0c0, 4f3acdf |
| the Parquet tests of the Python package | 3 | 6 | the release workflow did not install pyarrow | 8fe2163 |
| Export STL, Run Sweep and Check Sweep File in a folder with an odd name | 3 | 5 | VS Code's own terminal ends without its exit code | f386fe2, 291a24d |
| `test_sweep_progress` | 4 | 4 | Windows' line ends in the expected text | 8fe2163 |
| saving the .avl file re-runs the shown case | 3 | 3 | a slow watcher sees two saves apart; the last one was an error of the extension | 0fb5479, cb30605 |
| the strongest dimensions, one of them swept | 3 | 3 | the model was too large for the time allowed on Windows | 3e8990d |
| a run of vanilla colours its panels by strip cl | 3 | 3 | a turn of 12 drawn frames on Intel Macs without a graphics card | 20bdeee, 5d8f8ea |
| Save frames writes a period | 2 | 2 | the same, and frames drawn twice | 50bab4e |
| editing the .run file updates the run cases | 2 | 2 | a slow start on Windows | found by the next push |

On December 29 another of its kind was red on `main`'s Apple chips: a test waited
until a saved file was no longer the old one and read it, which is empty for a
moment while VS Code writes it (T3558). A test that waits for a file waits for its
whole text.

None was mended by a looser number. Most came from three things that Linux
here can imitate before a push: a small screen, two slow cores
(`taskset -c 0,1`) and Windows' line ends (`--crlf`, above). Since December 26
nine runs of the extension's workflow were red, three of them for one of the
tests in this table.
