// T121: which saves re-run the results panel's case, and the debounce.

import * as assert from "assert";
import { test } from "node:test";
import {
  AUTORUN_DELAY_MS,
  Debouncer,
  SavedFiles,
  affects,
  otherModels,
  polarFiles,
  avlOfRun,
  caseAtLine,
  companionPath,
  companionRenames,
  samePath,
  type Timers,
} from "../commands/autorun";

test("companion files as AVL names them", () => {
  assert.strictEqual(companionPath("/r/b737.avl", "run"), "/r/b737.run");
  assert.strictEqual(companionPath("/r/b737.avl", "mass"), "/r/b737.mass");
  assert.strictEqual(companionPath("/r/a.b.avl", "run"), "/r/a.run");
  assert.strictEqual(companionPath("/r.d/plane", "mass"), "/r.d/plane.mass");
  assert.strictEqual(companionPath("C:\\dev\\VOLAR\\bd.avl", "run"), "C:\\dev\\VOLAR\\bd.run");
});

test("saves that change the case", () => {
  const avl = "/r/vanilla.avl";
  const links = ["/r/sd7037.dat", "/r/fuse.bod"];
  for (const p of ["/r/vanilla.avl", "/r/vanilla.run", "/r/vanilla.mass", "/r/sd7037.dat", "/r/fuse.bod"]) {
    assert.ok(affects(p, avl, links, false), p);
  }
  for (const p of ["/r/b737.avl", "/r/vanilla.sweep.toml", "/x/vanilla.run", "/r/Vanilla.run"]) {
    assert.ok(!affects(p, avl, links, false), p);
  }
  // Windows: drive letters and slashes as VS Code gives them.
  assert.ok(affects("c:\\dev\\VOLAR\\Vanilla.RUN", "C:\\dev\\VOLAR\\vanilla.avl", [], true));
  assert.ok(samePath("d:/x/a.dat", "D:\\x\\A.dat", true));
  assert.ok(!samePath("d:/x/a.dat", "D:\\x\\A.dat", false));
});

test("T3004: the files of a run's section polars", () => {
  const read = (files: Record<string, string>) => (p: string) => files[p];
  const text =
    "# polars\r\nswept\r\nWing, 1, a.csv\r\n Wing , 2 , sub/b.csv ; ../c.txt;./a.csv\n\n#Fin, 1, no.csv\nFin, 1, /x/d.csv";
  assert.deepStrictEqual(polarFiles("/r/p/w.avl", read({ "/r/p/w.polars": text })), [
    "/r/p/w.polars",
    "/r/p/a.csv",
    "/r/p/sub/b.csv",
    "/r/c.txt",
    "/x/d.csv",
  ]);
  // On Windows, where the paths are compared without their slashes and cases.
  assert.deepStrictEqual(
    polarFiles("C:\\m\\w.avl", read({ "C:\\m\\w.polars": "Wing, 1, ..\\t\\a.csv; b.csv; D:\\p.csv" })),
    ["C:\\m\\w.polars", "C:\\t\\a.csv", "C:\\m\\b.csv", "D:\\p.csv"],
  );
  // No side file yet, or one with nothing in it: only itself.
  assert.deepStrictEqual(polarFiles("/r/w.avl", read({})), ["/r/w.polars"]);
  assert.deepStrictEqual(polarFiles("/r/w.avl", read({ "/r/w.polars": "swept\nWing, 1\nWing, 2,\n" })), [
    "/r/w.polars",
  ]);
});

test("T2554: the .avl file of a .run file", () => {
  const only =
    (...files: string[]) =>
    (p: string) =>
      files.includes(p);
  // The tree's file when the .run is its companion, though another .avl has its exact name.
  assert.strictEqual(avlOfRun("/r/w.run", "/r/w.two.avl", only("/r/w.avl"), false), "/r/w.two.avl");
  // Else the one beside it, if there is one.
  assert.strictEqual(avlOfRun("/r/bd.run", "/r/b737.avl", only("/r/bd.avl"), false), "/r/bd.avl");
  assert.strictEqual(avlOfRun("/r/bd.run", undefined, only("/r/bd.avl"), false), "/r/bd.avl");
  assert.strictEqual(avlOfRun("/r/bd.run", "/r/b737.avl", only("/r/b737.avl"), false), undefined);
  // AVL never reads a.b.run (a.b.avl's companion is a.run).
  assert.strictEqual(
    avlOfRun("/r/a.b.run", undefined, () => true, false),
    undefined,
  );
  // Windows ignores case.
  assert.strictEqual(avlOfRun("c:\\r\\BD.run", "C:\\r\\bd.avl", only(), true), "C:\\r\\bd.avl");
  assert.strictEqual(avlOfRun("/r/BD.run", "/r/bd.avl", only(), false), undefined);
});

test("T2554: the run case a line is in", () => {
  const lines = [
    "",
    " ------",
    " Run case  1:  a",
    " alpha -> CL = 1",
    " ------",
    " Run case 12:  Run case 5: b",
    " x",
  ];
  assert.deepStrictEqual(
    lines.map((_, i) => caseAtLine(lines, i)),
    [undefined, undefined, 1, 1, 1, 12, 12],
  );
  assert.strictEqual(caseAtLine(lines, 99), 12, "past the end");
  assert.strictEqual(caseAtLine([], 0), undefined);
});

/** Timers driven by hand: `advance(ms)` runs what is due. */
function fakeTimers() {
  let now = 0;
  let next = 0;
  const due = new Map<number, { at: number; fn: () => void }>();
  const timers: Timers = {
    set: (fn, ms) => {
      due.set(++next, { at: now + ms, fn });
      return next;
    },
    clear: (h) => void due.delete(h as number),
  };
  const advance = (ms: number) => {
    now += ms;
    for (const [h, t] of [...due]) {
      if (t.at <= now) {
        due.delete(h);
        t.fn();
      }
    }
  };
  return { timers, advance };
}

test("the debounce runs once, 300 ms after the last save", () => {
  assert.strictEqual(AUTORUN_DELAY_MS, 300);
  const { timers, advance } = fakeTimers();
  let runs = 0;
  const d = new Debouncer(() => runs++, AUTORUN_DELAY_MS, timers);
  d.trigger();
  advance(200);
  d.trigger();
  advance(299);
  assert.strictEqual(runs, 0);
  assert.ok(d.pending);
  advance(1);
  assert.strictEqual(runs, 1);
  assert.ok(!d.pending);
  advance(1000);
  assert.strictEqual(runs, 1);
  d.trigger();
  d.cancel();
  advance(1000);
  assert.strictEqual(runs, 1);
});

// The server's answer says which files count; on a slow machine it comes late.
test("a burst of saves runs once, however late its files are known", async () => {
  const { timers, advance } = fakeTimers();
  const asked: { files: readonly string[]; answer: (yes: boolean) => void }[] = [];
  let runs = 0;
  const saves = new SavedFiles(
    (files) => new Promise((answer) => asked.push({ files, answer })),
    () => runs++,
    timers,
  );
  const answer = async (k: number, yes: boolean) => {
    asked[k].answer(yes);
    await new Promise((r) => setImmediate(r));
  };
  saves.saved("a.avl");
  advance(200);
  saves.saved("b.dat");
  saves.saved("a.avl");
  advance(299);
  assert.strictEqual(asked.length, 0);
  advance(1);
  assert.deepStrictEqual(
    asked.map((a) => a.files),
    [["a.avl", "b.dat"]],
  );
  assert.strictEqual(runs, 0);
  await answer(0, true);
  assert.strictEqual(runs, 1);
  // Files that no case reads.
  saves.saved("notes.txt");
  advance(300);
  await answer(1, false);
  assert.strictEqual(runs, 1);
  // Saved again before the answer: one run, after the later save, for the files of both.
  saves.saved("a.avl");
  advance(300);
  saves.saved("notes.txt");
  await answer(2, true);
  assert.strictEqual(runs, 1);
  advance(300);
  assert.deepStrictEqual(asked[3].files, ["notes.txt", "a.avl"]);
  await answer(3, true);
  assert.strictEqual(runs, 2);
  // Nothing after the end, waiting or asked.
  saves.saved("a.avl");
  advance(300);
  saves.saved("b.dat");
  saves.dispose();
  await answer(4, true);
  advance(1000);
  assert.deepStrictEqual([runs, asked.length], [2, 5]);
});

// T2901: the files Compare... offers beside the shown one's own cases.
test("the other .avl files of a folder", () => {
  const names = ["b.avl", "a.run", "Z.AVL", "a.avl", "a.avl.bak", "avl", "c d.avl", "b.mass"];
  assert.deepStrictEqual(otherModels(names, "a.avl"), ["b.avl", "c d.avl", "Z.AVL"]);
  assert.deepStrictEqual(otherModels(["a.avl"], "a.avl"), []);
  assert.deepStrictEqual(otherModels([], "a.avl"), []);
});

test("T3505: the files that go with a renamed model", () => {
  const folders: Record<string, string[]> = {
    "/w/": ["bd.avl", "bd.run", "bd.mass", "bd.polars", "bd.eig", "h.avl", "h.run", "h.old.avl", "x.avl", "y.run"],
    "/v/": ["bd.mass"],
  };
  const moved = (files: [string, string][], windows = false) =>
    companionRenames(
      files.map(([from, to]) => ({ from, to })),
      (folder) => folders[folder.replace(/\\/g, "/")] ?? [],
      windows,
    ).map(({ from, to }) => [from, to]);
  const all = (to: string) => ["run", "mass", "polars"].map((ext) => [`/w/bd.${ext}`, `${to}.${ext}`]);
  assert.deepStrictEqual(moved([["/w/bd.avl", "/w/new.avl"]]), all("/w/new"));
  // AVL's names end at the first dot.
  assert.deepStrictEqual(moved([["/w/bd.avl", "/w/new.v2.avl"]]), all("/w/new"));
  assert.deepStrictEqual(moved([["/w/bd.avl", "/w/bd.v2.avl"]]), []);
  // Into another folder, where one is there already.
  assert.deepStrictEqual(moved([["/w/bd.avl", "/v/bd.avl"]]), [all("/v/bd")[0], all("/v/bd")[2]]);
  // Another model reads h.run too, unless it is renamed as well: then it goes once.
  assert.deepStrictEqual(moved([["/w/h.avl", "/w/k.avl"]]), []);
  const both: [string, string][] = [
    ["/w/h.avl", "/w/k.avl"],
    ["/w/h.old.avl", "/w/l.avl"],
  ];
  assert.deepStrictEqual(moved(both), [["/w/h.run", "/w/k.run"]]);
  // Renamed with the model already; its new name is taken; no files; not a model.
  assert.deepStrictEqual(
    moved([
      ["/w/bd.avl", "/w/new.avl"],
      ["/w/bd.run", "/w/mine.run"],
      ["/w/bd.mass", "/w/new.mass"],
    ]),
    [all("/w/new")[2]],
  );
  assert.deepStrictEqual(moved([["/w/bd.avl", "/w/y.avl"]]), all("/w/y").slice(1));
  assert.deepStrictEqual(moved([["/w/x.avl", "/w/new.avl"]]), []);
  assert.deepStrictEqual(moved([["/w/bd.avl", "/w/bd.txt"]]), []);
  assert.deepStrictEqual(moved([["/w/bd.run", "/w/new.run"]]), []);
  assert.deepStrictEqual(moved([["/w", "/u"]]), []);
  // Windows: its slashes, and letters of either case.
  assert.deepStrictEqual(moved([["\\w\\BD.avl", "\\w\\New.avl"]], true), [
    ["\\w\\BD.run", "\\w\\New.run"],
    ["\\w\\BD.mass", "\\w\\New.mass"],
    ["\\w\\BD.polars", "\\w\\New.polars"],
  ]);
  assert.deepStrictEqual(moved([["\\w\\bd.avl", "\\w\\BD.avl"]], true), []);
});
