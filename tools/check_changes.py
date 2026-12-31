#!/usr/bin/env python3
"""Runs what a branch changed the way GitHub's other machines see it (T3642).

    tools/check_changes.py [BASE] [--logs DIR]

BASE is the commit the branch started from, such as `origin/main`; without one,
the last commit that all of this passed on (T3789), which the file
`volar-check-passed` in git's own folder names for every working tree. On Linux
with glibc, first those that leave the files alone, in two rows side by side:

    musl         the changed Rust tests with musl's math library, which rounds
                 as Windows' and macOS' do
    cli          every test of the programs' crates, volar-cli and volar-lsp,
                 a test program per processor at a time
                 (tools/run_tests_apart.py)
    python       the Python package's tests
    unit         the extension's tests without VS Code
    vscode       its tests in a real VS Code, on two processors, as slow as
                 GitHub's machines (tools/vscode_tests.py; VOLAR_TEST_CODE names
                 VS Code's program)

then one after the other, with the text files as Windows checks them out
(tools/crlf_tests.py), `crlf`: the changed Rust tests and those that read a
changed page or data file, `python-crlf`, `unit-crlf` and `vscode-crlf`; and

    snapshots    every file that a test writes again
                 (tools/update_snapshots.py --check)

A changed test is one whose own file, or a file of a folder beside it that it
takes in with `mod`, differs from BASE. The Python package's tests run when its
folder or the source of a crate it is built from changed, the extension's
likewise, and the programs' with their own or such a crate's source. The first
two need the programs, which the part `build` makes; Python's also a virtual
environment with maturin and pytest (VIRTUAL_ENV), the extension's `npm ci` in
editors/vscode. Every part runs, also after one that failed, and one whose
tools are missing counts as failed. Each has a line with its outcome and its
time, the failed tests below it (or its last words) and its whole output in DIR
(a new folder without --logs). The exit code is 1 when a part failed, and the
last line names it. The working tree must have no change of its own. The rest
of the Rust tests are not run.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.environ.get("VOLAR_CHECK_ROOT") or os.path.join(HERE, ".."))
MUSL = "x86_64-unknown-linux-musl"
USAGE = "usage: check_changes.py [BASE] [--logs DIR]"
# How cargo, pytest, node and VS Code's test program name a failed test.
FAILED = re.compile(
    r"^test (.+?) (?:- should panic )?\.\.\. FAILED$|^    ([\w:]+)$"
    r"|^FAILED (\S+)|^not ok \d+ - (.+)$|^  \d+\) (.+(?:\n +\S.*)*)$",
    re.M,
)
# The crates that neither the Python module nor the extension's programs are built from.
FOR_TESTS = ("volar-testdata", "volar-xtask")


def git(*args):
    """The paths a git command lists with -z; a refused one ends the script."""
    done = subprocess.run(["git", *args], cwd=ROOT, stdout=subprocess.PIPE)
    if done.returncode:
        sys.exit(USAGE)
    return [os.fsdecode(name) for name in done.stdout.split(b"\0") if name]


def passed():
    """The file that names the last commit all parts passed on."""
    done = subprocess.run(["git", "rev-parse", "--git-common-dir"], cwd=ROOT, stdout=subprocess.PIPE, text=True)
    if done.returncode:
        sys.exit(USAGE)
    return os.path.join(ROOT, done.stdout.rstrip("\n"), "volar-check-passed")


def last_passed():
    """That commit, which HEAD must hold: its tests and the changes since are then the branch's."""
    try:
        with open(passed(), encoding="ascii") as file:
            commit = file.read().strip()
    except FileNotFoundError:
        sys.exit("no commit has passed here yet: name a BASE")
    holds = subprocess.run(["git", "merge-base", "--is-ancestor", commit, "HEAD"], cwd=ROOT, stderr=subprocess.DEVNULL)
    if holds.returncode:
        sys.exit(f"the last commit that passed, {commit[:12]}, is not in this branch: name a BASE")
    return commit


def rust_tests():
    """Each `crates/CRATE/tests/NAME.rs` with its text."""
    tests = {}
    for path in git("ls-files", "-z", "crates"):
        parts = path.split("/")
        if len(parts) == 4 and parts[2] == "tests" and path.endswith(".rs"):
            with open(os.path.join(ROOT, path), encoding="utf-8") as file:
                tests[path] = file.read()
    return tests


def changed_tests(changed, tests):
    """The tests of `tests` that are changed, and those that read a changed file."""
    folders = {tuple(p.split("/")[1:4:2]) for p in changed if re.match(r"crates/[^/]+/tests/[^/]+/", p)}
    texts = [p for p in changed if not p.endswith((".rs", ".toml", ".lock"))]
    own, readers = [], []
    for path, text in tests.items():
        crate = path.split("/")[1]
        takes = re.findall(r"^(?:pub )?mod (\w+);", text, re.M)
        if path in changed or any((crate, name) in folders for name in takes):
            own.append(path)
        elif any(name in text for name in texts):
            readers.append(path)
    return own, readers


def arguments(paths):
    """cargo's arguments for the tests of `paths`, crate by crate."""
    crates = sorted({p.split("/")[1] for p in paths})
    names = sorted({p.split("/")[3][: -len(".rs")] for p in paths})
    return [f"--package={c}" for c in crates] + [f"--test={n}" for n in names]


def builds_on(changed, folder, without):
    """Whether a file of `folder`, or the source of a crate not in `without`, is in `changed`."""
    crates = [re.match(r"crates/([^/]+)/(?:src/|Cargo\.toml$)", p) for p in changed]
    return any(p.startswith(folder) for p in changed) or any(c and c[1] not in without for c in crates)


def run(name, command, logs, env):
    """Whether part `name` passes; its outcome is printed. A `command` of text is why it can't run."""
    if isinstance(command, str):
        print(f"{name}: not run, {command}", flush=True)
        return False
    start = time.monotonic()
    log = os.path.join(logs, f"{name}.txt")
    with open(log, "wb") as file:
        code = subprocess.run(
            command, cwd=ROOT, env={**os.environ, **env}, stdout=file, stderr=subprocess.STDOUT
        ).returncode
    with open(log, encoding="utf-8", errors="replace") as file:
        text = file.read()
    minutes, seconds = divmod(round(time.monotonic() - start), 60)
    took = f"{minutes} min {seconds:02} s"
    if code == 0:
        print(f"{name}: passed, {took}", flush=True)
        return True
    said = [f"{name}: failed (exit code {code}), {took}, {log}"]
    # VS Code's: its suites and the test, a line each, and a colon.
    tests = [re.sub(r"\n +", ": ", "".join(found)).rstrip(":") for found in FAILED.findall(text)]
    # Without a failed test, such as one that doesn't build, its last words.
    for line in dict.fromkeys(tests) or [x.strip() for x in text.splitlines() if x.strip()][-3:]:
        said.append(f"    {line}")
    # In one piece: another row may print too.
    print("\n".join(said), flush=True)
    return False


def python_tests():
    """The two commands of the Python package's tests, to build it and to run them, or why they can't run."""
    home = os.environ.get("VIRTUAL_ENV")
    python = os.path.join(home, "bin", "python") if home else None
    has = python and os.path.exists(python)
    if not has or subprocess.run([python, "-c", "import maturin, pytest"], stderr=subprocess.DEVNULL).returncode:
        return "it needs a virtual environment with maturin and pytest (VIRTUAL_ENV)"
    package = "python/volar-py"
    build = [python, "-m", "maturin", "develop", "--release", "--manifest-path", f"{package}/Cargo.toml"]
    return build, [python, "-m", "pytest", "-q", "-W", "error::UserWarning", f"{package}/tests"]


def main(args):
    logs = None
    if len(args) in (2, 3) and args[-2] == "--logs":
        logs = os.path.abspath(args.pop())
        args.pop()
    if len(args) > 1 or any(a.startswith("-") for a in args):
        sys.exit(USAGE)
    base = args[0] if args else last_passed()
    head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, stdout=subprocess.PIPE, text=True).stdout
    changed = git("diff", "-z", "--name-only", "--no-renames", "--diff-filter=AM", f"{base}...HEAD", "--")
    if git("status", "-z", "--porcelain"):
        sys.exit("needs a working tree without changes")
    if logs is None:
        logs = tempfile.mkdtemp(prefix="volar-check-")
    os.makedirs(logs, exist_ok=True)
    own, readers = changed_tests(set(changed), rust_tests())
    if not args:
        print(f"since {base[:12]}, the last commit that passed", flush=True)
    print(f"{len(own)} changed tests, {len(readers)} that read a changed file", flush=True)

    # Its tests need no compiler of its own; build scripts ask for one.
    cc = "CC_x86_64_unknown_linux_musl"
    env = {cc: os.environ.get(cc) or shutil.which("musl-gcc") or "gcc"}
    # Only for a test of this script: the tests of the two others name their own.
    other = "VOLAR_CHECK_ROOT" in os.environ
    roots = {"VOLAR_CRLF_ROOT": ROOT, "VOLAR_SNAPSHOTS_ROOT": ROOT} if other else {}
    crlf = [sys.executable, os.path.join(HERE, "crlf_tests.py")]
    # Rows beside each other, then the parts that change the working tree.
    rows, last = [[], []], []
    if own:
        cargo = ["cargo", "test", "--release", "--no-fail-fast", f"--target={MUSL}"]
        rows[0].append(("musl", [*cargo, *arguments(own)], env))
    if own or readers:
        last.append(("crlf", [*crlf, *arguments(own + readers)], roots))
    of_python = builds_on(changed, "python/", (*FOR_TESTS, "volar-lsp"))
    of_editor = builds_on(changed, "editors/", FOR_TESTS)
    built, python = True, []
    if of_python or of_editor:
        programs = ["cargo", "build", "--release", "--package=volar-cli", "--package=volar-lsp"]
        built = run("build", programs, logs, {})
    target = os.path.join(ROOT, os.environ.get("CARGO_TARGET_DIR") or "target", "release")
    if builds_on(changed, "crates/volar-cli/src/", FOR_TESTS):
        apart = [sys.executable, os.path.join(HERE, "run_tests_apart.py"), "--cargo", "--release"]
        rows[0].append(("cli", [*apart, "--package=volar-cli", "--package=volar-lsp"], {}))
    if of_python:
        tests = python_tests()
        volar = {"VOLAR_BIN": os.path.join(target, "volar")}
        if not built or isinstance(tests, str):
            why = tests if built else "the programs don't build"
            last += [("python", why, {}), ("python-crlf", why, {})]
        else:
            # The module once, for both, after the extension's.
            python = [("python-build", tests[0], {}), ("python", tests[1], volar)]
            last.append(("python-crlf", [*crlf, "--run", *tests[1]], {**roots, **volar}))
    if of_editor:
        npm = shutil.which("npm")
        unit = [npm, "--prefix", "editors/vscode", "run", "test:unit"]
        code = [sys.executable, os.path.join(ROOT, "tools", "vscode_tests.py"), f"--programs={target}"]
        sets = ["main", "stand-in", "no-program"]
        ours = [
            ("unit", unit, {}),
            ("vscode", [*code, "--cpus=2", *sets], {}),
            ("unit-crlf", [*crlf, "--run", *unit], roots),
            ("vscode-crlf", [*code, "--crlf", *sets], {}),
        ]
        if not built or npm is None:
            why = "it needs npm" if built else "the programs don't build"
            ours = [(name, why, {}) for name, _, _ in ours]
        rows[1] += ours[:2]
        last += ours[2:]
    rows[1] += python
    snapshots = [sys.executable, os.path.join(HERE, "update_snapshots.py"), "--check"]
    last.append(("snapshots", snapshots, roots))
    failed = [] if built else ["build"]

    def in_turn(parts):
        failed.extend([name for name, command, more in parts if not run(name, command, logs, more)])

    threads = [threading.Thread(target=in_turn, args=(row,)) for row in rows]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    in_turn(last)
    order = ["build", *(part[0] for part in rows[0] + rows[1] + last)]
    failed.sort(key=order.index)
    if failed:
        print(f"FAILED: {', '.join(failed)}")
        sys.exit(1)
    with open(passed(), "w", encoding="ascii") as file:
        file.write(head)
    print("all passed")


if __name__ == "__main__":
    main(sys.argv[1:])
