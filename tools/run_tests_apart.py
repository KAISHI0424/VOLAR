#!/usr/bin/env python3
"""Runs a workspace's test programs side by side, each test on one thread.

    cargo test --workspace --no-run --message-format=json > tests.json
    tools/run_tests_apart.py [--threads N] tests.json [PROGRAMS]
    tools/run_tests_apart.py [--threads N] --cargo CARGO-TEST-ARGS...

The second form (T3666) builds them itself, and after them runs the
documentation's tests, as `cargo test --no-fail-fast CARGO-TEST-ARGS` does.
With an argument that picks programs, `--test` or `--lib` say, cargo leaves the
documentation out, and so does this (T3729).
`--threads N` gives the solver N threads in place of one, so that what it
splits over threads is split there too (T3725).

For the coverage job (T3023). A program built with coverage counts every
branch in counters that its threads share without a lock, so in the solver's
loops the cores wait for each other: b737's solution takes four threads 3.6
times as long as one. Programs of their own share nothing, so PROGRAMS (the
number of cores) of them run at a time, with one test and one solver thread
each. Every program runs, as with `cargo test --no-fail-fast`, in its crate's
folder and with the variables of .cargo/config.toml, as cargo runs it. The
programs of a crate's tests/ folder find its binaries as cargo gives them, in
CARGO_BIN_EXE_<name> (T3043). A program's output comes when it ends, under a
line with its seconds; the last lines name the programs that failed, and the
exit code is then 1.
"""

import json
import os
import subprocess
import sys
import time
import tomllib
from concurrent.futures import ThreadPoolExecutor, as_completed

CONFIG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../.cargo/config.toml")
USAGE = """usage: run_tests_apart.py [--threads N] MESSAGES.json [PROGRAMS]
       run_tests_apart.py [--threads N] --cargo CARGO-TEST-ARGS..."""


def variables(threads):
    """The programs' environment: this one's wins over the file's, as in cargo."""
    with open(CONFIG, "rb") as file:
        config = tomllib.load(file)["env"]
    return {**config, **os.environ, "RAYON_NUM_THREADS": threads, "RUST_TEST_THREADS": "1"}


def programs(messages):
    """(name, program, crate's folder, its variables) of each test in cargo's
    messages."""
    found = []
    binaries = {}
    for line in messages.splitlines():
        # A build script's or a macro's own words are not cargo's messages.
        if not line.startswith("{"):
            continue
        message = json.loads(line)
        if message.get("reason") != "compiler-artifact" or not message["executable"]:
            continue
        folder = os.path.dirname(message["manifest_path"])
        target = message["target"]
        if message["profile"]["test"]:
            source = os.path.relpath(target["src_path"], folder)
            name = f"{os.path.basename(folder)}/{source}".replace("\\", "/")
            found.append((name, message["executable"], folder, target["kind"]))
        elif "bin" in target["kind"]:
            variable = f"CARGO_BIN_EXE_{target['name']}"
            binaries.setdefault(folder, {})[variable] = message["executable"]
    # As cargo does, for the tests of tests/ only.
    return [
        (name, program, folder, binaries.get(folder, {}) if "test" in kind else {})
        for name, program, folder, kind in found
    ]


def run(program, folder, env):
    start = time.monotonic()
    done = subprocess.run(
        [program],
        cwd=folder,
        env={**env, "CARGO_MANIFEST_DIR": folder},
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    return done.returncode, done.stdout.decode("utf-8", errors="replace").replace("\r\n", "\n"), time.monotonic() - start


# Cargo's arguments that pick programs, some with a name: `--test NAME`.
PICKS = ("--lib", "--bins", "--bin", "--examples", "--example", "--tests", "--test", "--benches", "--bench", "--all-targets")


def picks(args):
    """Whether cargo's arguments pick some of the programs."""
    return any(word.partition("=")[0] in PICKS for word in args)


def count(word):
    return word.isdecimal() and int(word) > 0


def main(args):
    # A Windows console has no letter for some of what the tests write.
    sys.stdout.reconfigure(encoding="utf-8")
    threads = "1"
    if args[:1] == ["--threads"]:
        if not args[1:] or not count(args[1]):
            sys.exit(USAGE)
        threads, args = args[1], args[2:]
    cargo = ["cargo", "test", *args[1:]] if args[:1] == ["--cargo"] else None
    if cargo:
        # Its own arguments alone: none goes to the programs.
        if not args[1:] or "--" in args:
            sys.exit(USAGE)
        done = subprocess.run([*cargo, "--no-run", "--message-format=json-render-diagnostics"], stdout=subprocess.PIPE)
        if done.returncode:
            sys.exit(done.returncode)
        messages, args = done.stdout.decode("utf-8"), args[:1]
    elif len(args) not in (1, 2) or not all(map(count, args[1:])):
        sys.exit(USAGE)
    else:
        with open(args[0], encoding="utf-8") as file:
            messages = file.read()
    tests = programs(messages)
    if not tests:
        sys.exit("no test program: are these the messages of `cargo test --no-run`?")
    env = variables(threads)
    failed = []
    with ThreadPoolExecutor(int(args[1]) if args[1:] else os.cpu_count()) as pool:
        waiting = {
            pool.submit(run, program, folder, {**env, **binaries}): name
            for name, program, folder, binaries in tests
        }
        for done in as_completed(waiting):
            code, output, seconds = done.result()
            print(f"== {waiting[done]}: {seconds:.1f} s\n{output}", end="", flush=True)
            if code:
                failed.append(f"{waiting[done]} (exit code {code})")
    print(f"{len(tests)} test programs, {len(failed)} failed", flush=True)
    if cargo and not picks(cargo) and subprocess.run([*cargo, "--doc"]).returncode:
        failed.append("the documentation's tests")
    if failed:
        sys.exit("\n".join(sorted(failed)))


if __name__ == "__main__":
    main(sys.argv[1:])
