import * as assert from "node:assert";
import { test } from "node:test";

import { duplicates, proposedName, type Copy } from "../commands/duplicate-names";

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
