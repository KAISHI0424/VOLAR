#!/usr/bin/env node
// T1833: a stand-in for the `volar` program in the extension's CI tests
// (which have no real one): `volar solve|trim|derivs|modes FILE --case N --json ...`
// prints the volar-lsp test fixtures of bd.avl (crates/volar-lsp/tests/run:
// bd.json for case 1, bd-2.json for case 2; T1834: bd-modes.json for the
// modes of case 1) and fails for other cases,
// as `volar` does for a case it can't solve.
"use strict";
const fs = require("fs");
const path = require("path");

const [command, file, ...rest] = process.argv.slice(2);
// T1839: `volar sweep --summary stand-in.csv --json` prints test/stand-in/summary.json
// (T1840: with every row solved once a rerun has marked the CSV).
function summaryOf(csv) {
  const summary = JSON.parse(fs.readFileSync(path.join(__dirname, "summary.json"), "utf8"));
  if (fs.existsSync(csv) && fs.readFileSync(csv, "utf8").includes("# rerun")) {
    return { ...summary, solved: summary.solved + summary.failed, failed: 0, failed_rows: [] };
  }
  return summary;
}
if (command === "sweep" && file === "--summary" && rest.includes("--json")) {
  if (path.basename(rest[0] ?? "") !== "stand-in.csv") {
    process.stderr.write(`stand-in volar: no summary for ${rest[0]}\n`);
    process.exit(1);
  }
  process.stdout.write(`${JSON.stringify(summaryOf(rest[0]))}\n`);
  process.exit(0);
}
// T1840: `volar sweep FILE --rerun-failed stand-in.csv --output stand-in.csv --force --json`
// "solves" the failed rows (marks the CSV) and prints the counts and the new summary.
if (command === "sweep" && rest[0] === "--rerun-failed" && rest.includes("--json")) {
  const csv = rest[1] ?? "";
  if (path.basename(csv) !== "stand-in.csv" || !fs.existsSync(csv)) {
    process.stderr.write(`stand-in volar: no rerun for ${csv}\n`);
    process.exit(1);
  }
  const before = summaryOf(csv).failed;
  fs.appendFileSync(csv, "# rerun\n");
  process.stdout.write(
    `${JSON.stringify({ dropped_trims: [], rerun: { before, after: 0 }, summary: summaryOf(csv) })}\n`,
  );
  process.exit(0);
}
const n = Number(rest[rest.indexOf("--case") + 1]);
// T3385: beside a file `slow` it never answers: it writes its process id to
// `slow.pid` and waits until it is ended, or the shell that started it is
// (volar.cmd on Windows). T3504: or until there is a file `slow.go`, and then it answers.
const slow = path.join(path.dirname(path.resolve(file ?? "")), "slow");
if (fs.existsSync(slow)) {
  fs.writeFileSync(`${slow}.pid`, `${process.pid}\n`);
  const alive = (pid) => {
    try {
      process.kill(pid, 0);
      return true;
    } catch {
      return false;
    }
  };
  const go = () => fs.existsSync(`${slow}.go`);
  while (alive(process.ppid) && !go()) {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
  }
  if (!go()) {
    process.exit(1);
  }
}
// T1837: vanilla.avl case 1 from vanilla-strips.json (a solve answer with its strips, no derivatives).
const fixtures = { "bd.avl": { 1: "bd.json", 2: "bd-2.json" }, "vanilla.avl": { 1: "vanilla-strips.json" } };
const fixture = (fixtures[path.basename(file ?? "")] ?? {})[n];
if (fixture === undefined || !rest.includes("--json")) {
  process.stderr.write(`stand-in volar: no answer for ${command} ${file} case ${n}\n`);
  process.exit(1);
}
const dir = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");
const read = JSON.parse(fs.readFileSync(path.join(dir, fixture), "utf8"));
const answer = "cases" in read ? { result: read, derivatives: null } : read;
// T1834: `volar modes` for case 1 from bd-modes.json (the modes table without the eigenvectors).
const modes =
  n === 1 && fixture === "bd.json"
    ? JSON.parse(fs.readFileSync(path.join(dir, "bd-modes.json"), "utf8")).modes
    : undefined;
// T1835: `volar trim` answers as the solve does (the heading names the targets).
const out = { solve: answer.result, trim: answer.result, derivs: answer.derivatives, modes }[command];
if (out === undefined || out === null) {
  process.stderr.write(`stand-in volar: no ${command} answer\n`);
  process.exit(1);
}
process.stdout.write(`${JSON.stringify(out)}\n`);
