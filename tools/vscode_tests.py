#!/usr/bin/env python3
"""Runs the extension's tests in a real VS Code on this machine (T2923).

    tools/vscode_tests.py                         the sets "main" and "stand-in"
    tools/vscode_tests.py no-program              another set (or several)
    tools/vscode_tests.py --grep "Trefftz"        the tests with that in their name
    tools/vscode_tests.py --screen 1024x768       on a screen as small as GitHub's Windows machines have
    tools/vscode_tests.py --each                  every test alone, after a run of the whole set
    tools/vscode_tests.py --cpus 2                on two processors, as slow as a busy machine
    tools/vscode_tests.py --crlf                  with the text files as Windows checks them out

The sets are those of editors/vscode/.vscode-test.mjs. `npm test` runs all of
them; this adds what is needed where VS Code can't be downloaded or shown:

  --code FILE      VS Code's own program, for example `code` in an unpacked
                   .deb (else VOLAR_TEST_CODE, else VS Code is downloaded)
  --programs DIR   the folder with volar and volar-lsp (else target/release);
                   they are put in editors/vscode/server for the run, unless
                   that folder is there already, which is then used as it is
                   (with a note when its programs are not those of DIR)
  --logs DIR       where each set's log goes (else a new temporary folder)

With --crlf the files get their own line ends back after the run (see
tools/crlf_tests.py), so the working tree must have no change of its own.

On Linux the window opens on a screen of its own (`xvfb-run`). Needs
`npm install` in editors/vscode and `cargo build --release -p volar-lsp
-p volar-cli`. Prints each set's counts and failures. Exit code: 0 when all
passed, 1 when a test failed or none ran, 2 when something is missing.
"""

import argparse
import contextlib
import filecmp
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile

import crlf_tests

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXTENSION = os.path.join(ROOT, "editors", "vscode")
SETS = ("main", "stand-in", "no-program")
EXE = ".exe" if sys.platform == "win32" else ""


def other_program(path, server):
    """Whether `server` has no program like that at `path`, which is there."""
    there = os.path.join(server, os.path.basename(path))
    return os.path.isfile(path) and not (os.path.isfile(there) and filecmp.cmp(path, there, shallow=False))


def arguments(args):
    """The command line."""
    parser = argparse.ArgumentParser(
        prog="vscode_tests.py", description="Runs the extension's tests in a real VS Code."
    )
    parser.add_argument("sets", nargs="*", metavar="SET", help=f"of {', '.join(SETS)} (main and stand-in)")
    parser.add_argument("--grep", metavar="TEXT", help="only the tests whose name matches (a regular expression)")
    parser.add_argument("--each", action="store_true", help="then every test of the run alone")
    parser.add_argument("--screen", metavar="WxH", help="the screen's size, such as 1024x768 (Linux)")
    parser.add_argument("--cpus", metavar="N", type=int, help="on the first N processors only (Linux)")
    parser.add_argument("--crlf", action="store_true", help="with the text files as Windows checks them out")
    parser.add_argument("--code", metavar="FILE", default=os.environ.get("VOLAR_TEST_CODE"), help="VS Code's program")
    parser.add_argument("--programs", metavar="DIR", default=os.path.join(ROOT, "target", "release"))
    parser.add_argument("--logs", metavar="DIR")
    parser.add_argument("--timeout", metavar="S", type=float, default=900.0, help="seconds for a run (900)")
    asked = parser.parse_args(args)
    for name in asked.sets:
        if name not in SETS:
            parser.error(f'no set "{name}" (the sets are {", ".join(SETS)})')
    if asked.screen is not None and not re.fullmatch(r"[1-9]\d*x[1-9]\d*", asked.screen):
        parser.error(f'--screen "{asked.screen}" is not a size such as 1024x768')
    if asked.cpus is not None and asked.cpus < 1:
        parser.error("--cpus needs at least 1")
    if not sys.platform.startswith("linux") and (asked.screen or asked.cpus):
        parser.error("--screen and --cpus work on Linux only")
    asked.sets = asked.sets or ["main", "stand-in"]
    return asked


def missing(what):
    """Ends the script: something it needs is not there."""
    print(f"vscode_tests.py: {what}", file=sys.stderr)
    sys.exit(2)


def tool(name):
    """The full path of a program (Windows starts npx.cmd by it alone)."""
    return shutil.which(name) or missing(f"{name} not found")


def command(asked, label, grep):
    """The command of one run."""
    words = [tool("npx"), "vscode-test", "--label", label]
    if grep is not None:
        words += ["--grep", grep]
    if sys.platform.startswith("linux"):
        screen = ["-s", f"-screen 0 {asked.screen}x24"] if asked.screen else []
        words = [tool("xvfb-run"), "-a", *screen, *words]
    if asked.cpus is not None:
        words = [tool("taskset"), "-c", f"0-{asked.cpus - 1}", *words]
    return words


def run(asked, label, grep, log, profile):
    """Runs a set's tests and returns its (exit code, log text); None for a run that was stopped."""
    env = {k: v for k, v in os.environ.items() if k not in ("NODE_OPTIONS", "ELECTRON_RUN_AS_NODE")}
    env.update(VOLAR_EXPECT_BUNDLED="1", VOLAR_TEST_PROFILE=profile)
    if asked.code:
        env["VOLAR_TEST_CODE"] = os.path.abspath(asked.code)
    if sys.platform.startswith("linux"):
        # The tests type in a terminal, which starts this shell.
        env["SHELL"] = "/bin/bash"
    own_group = {} if sys.platform == "win32" else {"start_new_session": True}
    with open(log, "wb") as out:
        child = subprocess.Popen(
            command(asked, label, grep), cwd=EXTENSION, env=env, stdout=out, stderr=subprocess.STDOUT, **own_group
        )
        try:
            code = child.wait(timeout=asked.timeout)
        except BaseException as stopped:
            # xvfb-run and VS Code start programs of their own, which go too.
            if own_group:
                os.killpg(child.pid, signal.SIGTERM)
            else:
                child.kill()
            child.wait()
            if not isinstance(stopped, subprocess.TimeoutExpired):
                raise
            code = None
    with open(log, encoding="utf-8", errors="replace") as text:
        return code, text.read()


def count(text, word):
    """Mocha's count before `word` ("passing", "failing"); 0 without one."""
    found = re.findall(rf"^ +(\d+) {word}\b", text, re.M)
    return int(found[-1]) if found else 0


def titles(text):
    """The names of the tests that passed, as mocha lists them."""
    return [re.sub(r" \(\d+ms\)$", "", t) for t in re.findall(r"^ +(?:✔|√) (.+?)\s*$", text, re.M)]


def failures(text):
    """Each failed test's name and message (12 lines), from the end of the log."""
    lines = text[text.rfind(" failing") :].splitlines() if " failing" in text else []
    shown, left = [], 0
    for line in lines:
        if re.match(r" +\d+\) ", line):
            left = 13
        if left > 0:
            shown.append(line)
            left -= 1
    return shown


def alone(title):
    """The pattern (JavaScript's) that only the test `title` matches."""
    return re.sub(r"([.*+?^${}()|\[\]\\/])", r"\\\1", title) + "$"


def run_sets(asked, logs, profile):
    """Runs what was asked for and returns the exit code."""
    bad, passed = False, 0
    for label in asked.sets:
        log = os.path.join(logs, f"{label}.log")
        code, text = run(asked, label, asked.grep, log, profile)
        good, failed = count(text, "passing"), count(text, "failing")
        stopped = f", stopped after {asked.timeout:g} s" if code is None else ""
        print(f"{label}: {good} passing, {failed} failing{stopped} ({log})", flush=True)
        for line in failures(text):
            print(line)
        if code != 0 and failed == 0 and code is not None:
            print(f"  vscode-test ended with {code}: see the log")
        bad |= code != 0
        passed += good
        for number, title in enumerate(titles(text) if asked.each else [], 1):
            log = os.path.join(logs, f"{label}-{number}.log")
            code, text = run(asked, label, alone(title), log, profile)
            if code == 0 and count(text, "passing") > 0:
                os.remove(log)
                continue
            bad = True
            print(f"  fails alone: {title} ({log})", flush=True)
        if asked.each:
            print(f"{label}: each of {good} run alone", flush=True)
    if passed == 0 and not bad:
        print("no test ran" + (f': none has "{asked.grep}" in its name' if asked.grep else ""))
        bad = True
    return 1 if bad else 0


def main(args):
    asked = arguments(args)
    if not os.path.isdir(os.path.join(EXTENSION, "node_modules")):
        missing("no editors/vscode/node_modules: run npm install there first")
    if asked.code and not os.path.isfile(asked.code):
        missing(f"no VS Code at {asked.code}")
    server, out = os.path.join(EXTENSION, "server"), os.path.join(EXTENSION, "out")
    programs = [os.path.join(asked.programs, name + EXE) for name in ("volar", "volar-lsp")]
    own_server, own_out = not os.path.exists(server), not os.path.exists(out)
    if own_server:
        for path in programs:
            if not os.path.isfile(path):
                missing(f"no {path}: cargo build --release -p volar-lsp -p volar-cli")
    else:
        old = [os.path.basename(p) for p in programs if other_program(p, server)]
        if old:
            print(
                f"note: {' and '.join(old)} in {server} not the same as in {os.path.dirname(programs[0])}:"
                f" the tests run with what is in {server}; remove that folder to test the others",
                flush=True,
            )
    if asked.crlf and crlf_tests.git("status", "--porcelain"):
        missing("--crlf needs a working tree without changes")
    logs = asked.logs or tempfile.mkdtemp(prefix="volar-vscode-tests-")
    os.makedirs(logs, exist_ok=True)
    line_ends = crlf_tests.windows_line_ends() if asked.crlf else contextlib.nullcontext()
    try:
        if own_server:
            os.mkdir(server)
            for path in programs:
                shutil.copy2(path, server)
        with line_ends:
            if subprocess.run([tool("npm"), "run", "-s", "compile"], cwd=EXTENSION).returncode != 0:
                return 2
            # Short, as VS Code's socket is in it and a socket's path has a limit.
            with tempfile.TemporaryDirectory(prefix="vt-", ignore_cleanup_errors=True) as profile:
                return run_sets(asked, logs, profile)
    finally:
        for folder, own in ((server, own_server), (out, own_out)):
            if own:
                shutil.rmtree(folder, ignore_errors=True)


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except KeyboardInterrupt:
        sys.exit(130)
