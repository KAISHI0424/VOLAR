import * as assert from "node:assert";
import { test } from "node:test";
import * as path from "node:path";

import { keptLine, keptText, mayName } from "../commands/renamed-names";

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
