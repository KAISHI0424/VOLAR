// T3871: the length units that "New Mass File" offers are those of the
// language server, and its message says where the numbers are from.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { LENGTH_UNITS, massWritten } from "../commands/mass-units";

test("the length units are the server's", () => {
  const file = path.join(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "src", "new_mass.rs");
  const list = /pub const LENGTHS[^=]*= \[([^;]*)\];/.exec(fs.readFileSync(file, "utf8"))?.[1] ?? "";
  const names = [...list.matchAll(/\("(\w+)", [\d.]+\)/g)].map((m) => m[1]);
  assert.deepStrictEqual(names, ["m", "ft", "in", "cm", "mm"]);
  assert.deepStrictEqual(
    LENGTH_UNITS.map((u) => u.id),
    names,
  );
});

test("the message says where the numbers are from", () => {
  const got = { file: "w.mass", path: "/w/w.mass" };
  assert.strictEqual(massWritten({ ...got, text: null, run: null }), "VOLAR: w.mass is there already");
  assert.strictEqual(
    massWritten({ ...got, text: "x", run: null }),
    "VOLAR: w.mass is written with a made-up mass and inertias: put in your own",
  );
  assert.strictEqual(
    massWritten({ ...got, text: "x", run: "w.run" }),
    "VOLAR: w.mass is written with the mass and inertias of w.run's first run case",
  );
});
