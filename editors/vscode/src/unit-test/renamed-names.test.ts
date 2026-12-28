import * as assert from "node:assert";
import { test } from "node:test";
import * as path from "node:path";

import { keptLine, keptText, mayName, namedLines, titled } from "../commands/renamed-names";

test("T3507: only a file that moves or has a renamed file's name is looked at", () => {
  const at = (...name: string[]) => path.join(path.sep, "w", ...name);
  const foil = { from: at("a.dat"), to: at("b.dat") };
  const model = at("m", "w.avl");
  assert.strictEqual(mayName(model, "AFILE\n../A.dat\n", [foil]), true);
  assert.strictEqual(mayName(model, "AFILE\nc.dat\n", [foil]), false);
  assert.strictEqual(mayName(model, "AFILE\nc.dat\n", []), false);
  // The document itself: another folder counts, another name does not; so does its folder's new name.
  assert.strictEqual(mayName(model, "", [{ from: model, to: at("w.avl") }]), true);
  assert.strictEqual(mayName(model, "", [{ from: model, to: at("m", "x.avl") }]), false);
  assert.strictEqual(mayName(model, "", [{ from: at("m"), to: at("n") }]), true);
  assert.strictEqual(mayName(at("mm", "w.avl"), "", [{ from: at("m"), to: at("n") }]), false);
  // One of several, and a folder of airfoils.
  assert.strictEqual(mayName(model, "foils/x.dat", [foil, { from: at("m", "foils"), to: at("m", "f") }]), true);
});

test("T3507: the message names the first three names that stay", () => {
  const line = keptLine("w.avl", { line: 11, name: "f.dat", now: "a!b.dat" });
  assert.strictEqual(line, 'w.avl, line 12, still names f.dat: "a!b.dat" would be read as another name there.');
  assert.strictEqual(keptText([line]), `VOLAR: ${line}`);
  assert.strictEqual(keptText(["a.", "b.", "c."]), "VOLAR: a. b. c.");
  assert.strictEqual(keptText(["a.", "b.", "c.", "d.", "e."]), "VOLAR: a. b. c. And 2 more.");
});

test("T3516: only the first line's names change in a copy", () => {
  const edits = [
    { line: 0, from: 5, to: 10, text: "new.avl" },
    { line: 1, from: 0, to: 1, text: "x" },
    { line: 0, from: 12, to: 13, text: "" },
  ];
  assert.strictEqual(titled("# of w.avl, a\nw.avl\n", edits), "# of new.avl, \nw.avl\n");
  assert.strictEqual(titled("# of w.avl", []), "# of w.avl");
});

test("T3515: the lines that name a deleted file, without the comments", () => {
  const text = "# Section polars of w.avl, a\r\nWing,1,a b.csv\r\n  # w.avl\r\nWing,2,c!.csv\r\n";
  const edits = [
    { line: 1, from: 7, to: 14, text: "a b.csv.deleted" },
    { line: 0, from: 20, to: 25, text: "w.avl.deleted" },
    { line: 2, from: 4, to: 9, text: "w.avl.deleted" },
  ];
  const kept = [{ line: 3, name: "c!.csv", now: "c!.csv.deleted" }];
  assert.deepStrictEqual(namedLines("w.polars", text, { edits, kept }), [
    { line: 1, said: "w.polars, line 2, still names a b.csv, which is deleted." },
    { line: 3, said: "w.polars, line 4, still names c!.csv, which is deleted." },
  ]);
  assert.deepStrictEqual(namedLines("w.polars", text, { edits: [], kept: [] }), []);
});
