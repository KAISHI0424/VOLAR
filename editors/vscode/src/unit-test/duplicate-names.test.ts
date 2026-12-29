import * as assert from "node:assert";
import { test } from "node:test";

import { duplicates, proposedName, sweepCopy, type Copy } from "../commands/duplicate-names";

const files = ["bd.avl", "bd.run", "bd.mass", "bd.polars", "bd.txt", "fuseBD.dat", "b737.avl", "b737.old.avl", "x.run"];

const copies = (avl: string, typed: string, names = files, windows = false) => {
  const got = duplicates(avl, typed, names, windows);
  return "error" in got ? got.error : got.map(({ from, to }: Copy) => [from, to]);
};

test("T3510: a model's copy has its run, mass and polars files", () => {
  const all = [
    ["/w/bd.avl", "/w/new.avl"],
    ["/w/bd.run", "/w/new.run"],
    ["/w/bd.mass", "/w/new.mass"],
    ["/w/bd.polars", "/w/new.polars"],
  ];
  assert.deepStrictEqual(copies("/w/bd.avl", "new.avl"), all);
  assert.deepStrictEqual(copies("/w/bd.avl", " new "), all);
  assert.deepStrictEqual(copies("/w/b737.avl", "new"), [["/w/b737.avl", "/w/new.avl"]]);
  // AVL reads the files of a name up to its first dot.
  assert.deepStrictEqual(copies("/w/bd.avl", "new.wing.AVL").slice(0, 2), [
    ["/w/bd.avl", "/w/new.wing.AVL"],
    ["/w/bd.run", "/w/new.run"],
  ]);
  // Windows' names: in either case, as they are written on the disk.
  assert.deepStrictEqual(copies("C:\\w\\bd.avl", "new", ["BD.avl", "BD.Run"], true), [
    ["C:\\w\\bd.avl", "C:\\w\\new.avl"],
    ["C:\\w\\BD.Run", "C:\\w\\new.run"],
  ]);
});

test("T3510: a name that is taken, or none, is refused", () => {
  const said = (typed: string, windows = false) => copies("/w/bd.avl", typed, files, windows);
  assert.strictEqual(said(""), "Type a name for the copy.");
  assert.strictEqual(said(" .avl"), "Type a name for the copy.");
  assert.strictEqual(said("sub/new"), "A file name can't have a /: the copy goes beside the model.");
  assert.strictEqual(said("a?b"), "A file name can't have a ?: the copy goes beside the model.");
  assert.strictEqual(said("bd"), "There is a bd.avl already.");
  assert.strictEqual(said("B737", true), "There is a b737.avl already.");
  assert.strictEqual(said("bd.new"), "bd.new.avl would read bd.run as well: take another name before the first dot.");
  assert.strictEqual(said("x"), "There is a x.run already, which x.avl would read.");
  assert.strictEqual(said("x.y"), "There is a x.run already, which x.y.avl would read.");
});

test("T3510: the box starts with the next free number", () => {
  assert.strictEqual(proposedName("/w/bd.avl", files, false), "bd-2.avl");
  assert.strictEqual(proposedName("/w/bd.avl", [...files, "bd-2.avl", "bd-3.mass"], false), "bd-4.avl");
  assert.strictEqual(proposedName("/w/bd-2.avl", [...files, "bd-2.avl"], false), "bd-3.avl");
  assert.strictEqual(proposedName("/w/b737.old.avl", files, false), "b737-2.avl");
});

test("T3517: a sweep file's copy runs the copied model and writes a CSV of its own", () => {
  const sweep = (model: string, csv: string, run = "bd.run") =>
    `# bd.avl\r\n[sweep]\r\nmodel = "${model}" # bd.avl\r\nrun = '${run}'\r\nmass = "other.mass"\r\n[output]\r\ncsv = "${csv}"\r\n`;
  const pairs = [
    { from: "/w/bd.avl", to: "/w/bd-2.avl" },
    { from: "/w/bd.run", to: "/w/bd-2.run" },
  ];
  const copy = (name: string, csv: string, there: string[] = []) => {
    const { from, to, text } = sweepCopy(`/w/${name}`, sweep("bd.avl", csv), pairs, (f) => there.includes(f), false);
    assert.strictEqual(from, `/w/${name}`);
    const written = /csv = "(.*)"/.exec(text)?.[1] ?? "";
    assert.strictEqual(text, sweep("bd-2.avl", written, "bd-2.run"));
    return [to, written];
  };
  assert.deepStrictEqual(copy("bd-span.sweep.toml", "bd.csv"), ["/w/bd-2-span.sweep.toml", "bd-2.csv"]);
  assert.deepStrictEqual(copy("span.sweep.toml", "out/a.b.csv"), ["/w/span-bd-2.sweep.toml", "out/a-bd-2.b.csv"]);
  // "bdx" is another word than "bd".
  assert.deepStrictEqual(copy("bdx.sweep.toml", "BD.csv"), ["/w/bdx-bd-2.sweep.toml", "BD-bd-2.csv"]);
  assert.deepStrictEqual(
    copy("bd.sweep.toml", "../bd.csv", ["/w/bd-2.sweep.toml", "/bd-2.csv", "/bd-2-2.csv", "/w/bd-2-3.csv"]),
    ["/w/bd-2-2.sweep.toml", "../bd-2-3.csv"],
  );
  // Without the key it writes no file, and none is added.
  const none = '[sweep]\nmodel = "BD.avl"\n';
  const windows = [{ from: "C:\\w\\bd.avl", to: "C:\\w\\n$&.avl" }];
  assert.deepStrictEqual(
    sweepCopy("C:\\w\\Bd s.sweep.toml", none, windows, () => false, true),
    {
      from: "C:\\w\\Bd s.sweep.toml",
      to: "C:\\w\\n$& s.sweep.toml",
      text: '[sweep]\nmodel = "n$&.avl"\n',
    },
  );
});
