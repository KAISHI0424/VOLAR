#!/usr/bin/env python3
"""Runs what a branch changed the way GitHub's other machines see it (T3642).

    tools/check_changes.py BASE [--logs DIR]

BASE is the commit the branch started from, such as `origin/main`. Three parts,
one after the other, each on Linux with glibc:

    musl       the changed Rust tests with musl's math library, which rounds
               as Windows' and macOS' do
    crlf       those, and the tests that read a changed page or data file,
               with Windows' line ends (tools/crlf_tests.py)
    snapshots  every file that a test writes again
               (tools/update_snapshots.py --check)

A changed test is one whose own file, or a file of a folder beside it that it
takes in with `mod`, differs from BASE. Every part runs, also after one that
failed. Each has a line with its outcome, the failed tests below it (or its last
words) and its whole output in DIR (a new folder without --logs). The exit code is 1 when a
part failed, and the last line names it. The working tree must have no change of
its own. The rest of the Rust tests, the Python package's and the extension's are
not run.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.environ.get("VOLAR_CHECK_ROOT") or os.path.join(HERE, ".."))
MUSL = "x86_64-unknown-linux-musl"
USAGE = "usage: check_changes.py BASE [--logs DIR]"
FAILED = re.compile(r"^test (.+?) (?:- should panic )?\.\.\. FAILED$|^    ([\w:]+)$", re.M)


def git(*args):
    """The paths a git command lists with -z; a refused one ends the script."""
    done = subprocess.run(["git", *args], cwd=ROOT, stdout=subprocess.PIPE)
    if done.returncode:
        sys.exit(USAGE)
    return [os.fsdecode(name) for name in done.stdout.split(b"\0") if name]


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


def run(name, command, logs, env):
    """Whether part `name` passes; its outcome is printed."""
    log = os.path.join(logs, f"{name}.txt")
    with open(log, "wb") as file:
        code = subprocess.run(
            command, cwd=ROOT, env={**os.environ, **env}, stdout=file, stderr=subprocess.STDOUT
        ).returncode
    with open(log, encoding="utf-8", errors="replace") as file:
        text = file.read()
    if code == 0:
        print(f"{name}: passed", flush=True)
        return True
    print(f"{name}: failed (exit code {code}), {log}", flush=True)
    tests = [a or b for a, b in FAILED.findall(text)]
    # Without a failed test, such as one that doesn't build, its last words.
    for line in dict.fromkeys(tests) or [x.strip() for x in text.splitlines() if x.strip()][-3:]:
        print(f"    {line}", flush=True)
    return False


def main(args):
    logs = None
    if len(args) == 3 and args[1] == "--logs":
        logs = os.path.abspath(args.pop())
        args.pop()
    if len(args) != 1 or args[0].startswith("-"):
        sys.exit(USAGE)
    base = args[0]
    changed = git("diff", "-z", "--name-only", "--no-renames", "--diff-filter=AM", f"{base}...HEAD", "--")
    if git("status", "-z", "--porcelain"):
        sys.exit("needs a working tree without changes")
    if logs is None:
        logs = tempfile.mkdtemp(prefix="volar-check-")
    os.makedirs(logs, exist_ok=True)
    own, readers = changed_tests(set(changed), rust_tests())
    print(f"{len(own)} changed tests, {len(readers)} that read a changed file", flush=True)

    # Its tests need no compiler of its own; build scripts ask for one.
    cc = "CC_x86_64_unknown_linux_musl"
    env = {cc: os.environ.get(cc) or shutil.which("musl-gcc") or "gcc"}
    # Only for a test of this script: the tests of the two others name their own.
    other = "VOLAR_CHECK_ROOT" in os.environ
    roots = {"VOLAR_CRLF_ROOT": ROOT, "VOLAR_SNAPSHOTS_ROOT": ROOT} if other else {}
    parts = []
    if own:
        cargo = ["cargo", "test", "--release", "--no-fail-fast", f"--target={MUSL}"]
        parts.append(("musl", [*cargo, *arguments(own)], env))
    if own or readers:
        crlf = [sys.executable, os.path.join(HERE, "crlf_tests.py")]
        parts.append(("crlf", [*crlf, *arguments(own + readers)], roots))
    snapshots = [sys.executable, os.path.join(HERE, "update_snapshots.py"), "--check"]
    parts.append(("snapshots", snapshots, roots))
    failed = [name for name, command, more in parts if not run(name, command, logs, more)]
    if failed:
        print(f"FAILED: {', '.join(failed)}")
        sys.exit(1)
    print("all passed")


if __name__ == "__main__":
    main(sys.argv[1:])
