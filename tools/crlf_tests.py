#!/usr/bin/env python3
"""Runs tests with the text files as Windows checks them out (T2810).

    tools/crlf_tests.py CARGO TEST ARGUMENTS...
    tools/crlf_tests.py --run PROGRAM ARGUMENTS...

for example `tools/crlf_tests.py -p volar-cli --test polars_doc`. Git on
Windows gives every text file CR LF line ends, but those .gitattributes keeps
as they are (`-text` or `eol=lf`), so a test that reads a docs page or one of
AVL's samples byte by byte can fail there alone. This turns the same files to
CR LF, runs `cargo test --release --no-fail-fast` with the arguments and puts
the files back, also after a failed test or Ctrl-C. Its exit code is cargo's.
With `--run` (T3544) it runs any other program from the repository's root
instead, such as `--run python3 -m pytest python/volar-py/tests`.

Rust sources, scripts (also any file that begins with `#!`) and Cargo's files
stay as they are: the compiler takes both line ends, and a script would not
start on Linux. The
working tree must have no change of its own, since git puts the files back.
"""

import contextlib
import os
import shutil
import signal
import subprocess
import sys

ROOT = os.environ.get("VOLAR_CRLF_ROOT") or os.path.join(
    os.path.dirname(os.path.abspath(__file__)), ".."
)
KEPT = (".rs", ".sh", ".py", "Cargo.toml", "Cargo.lock")


def git(*args):
    """git's output as text, from the root."""
    done = subprocess.run(["git", *args], cwd=ROOT, check=True, stdout=subprocess.PIPE)
    return done.stdout.decode("utf-8", "surrogateescape")


def windows_files():
    """The committed files with LF line ends that Windows checks out with CR LF."""
    found = []
    for entry in git("ls-files", "--eol", "-z").split("\0"):
        info, _, path = entry.partition("\t")
        index, *_ = info.split() or [""]
        as_stored = "attr/-text" in info or "eol=lf" in info
        if index == "i/lf" and not as_stored and not path.endswith(KEPT):
            with open(os.path.join(ROOT, path), "rb") as file:
                if file.read(2) != b"#!":
                    found.append(path)
    return found


@contextlib.contextmanager
def windows_line_ends():
    """The files as Windows checks them out, and back again at the end.

    The working tree must be without changes.
    """
    files = windows_files()
    # Ctrl-C or a stop from outside puts the files back too.
    for stop in (signal.SIGINT, signal.SIGTERM):
        signal.signal(stop, lambda number, _: sys.exit(128 + number))
    try:
        for path in files:
            full = os.path.join(ROOT, path)
            with open(full, "rb") as file:
                text = file.read()
            with open(full, "wb") as file:
                file.write(text.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n"))
        print(f"{len(files)} files with CR LF line ends", flush=True)
        yield
    finally:
        git("checkout", "--", ".")


def main(args):
    if args in ([], ["--run"]):
        sys.exit("usage: crlf_tests.py CARGO TEST ARGUMENTS..., or --run PROGRAM ARGUMENTS...")
    tests = ["cargo", "test", "--release", "--no-fail-fast", *args]
    if args[0] == "--run":
        tests = args[1:]
        # A path with a folder is from the root, where the program runs.
        if shutil.which(os.path.join(ROOT, tests[0]) if "/" in tests[0] else tests[0]) is None:
            sys.exit(f"no program {tests[0]}")
    if git("status", "--porcelain"):
        sys.exit("needs a working tree without changes")
    with windows_line_ends():
        code = subprocess.run(tests, cwd=ROOT).returncode
    sys.exit(code)


if __name__ == "__main__":
    main(sys.argv[1:])
