// T1409: package.json's jsonValidation names every JSON schema of the volar
// program's --json outputs (docs/schema), each for files named
// *.volar-COMMAND.json, and the compile step copies each schema to the
// out/schemas path it gives, its text on one line without indents (T3840).

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";

const ROOT = path.resolve(__dirname, "..", "..");
const PKG = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
const DOCS = path.resolve(ROOT, "..", "..", "docs", "schema");

test("T1409: every docs/schema file is registered for *.volar-COMMAND.json", () => {
  const names = fs
    .readdirSync(DOCS)
    .filter((f) => f.endsWith(".schema.json"))
    .map((f) => f.slice(0, -".schema.json".length))
    .sort();
  assert.ok(names.includes("solve") && names.includes("sweep-summary"), names.join(", "));
  assert.deepStrictEqual(
    PKG.contributes.jsonValidation,
    names.map((n) => ({ fileMatch: `*.volar-${n}.json`, url: `./out/schemas/${n}.schema.json` })),
  );
  for (const n of names) {
    const copied = path.join(ROOT, "out", "schemas", `${n}.schema.json`);
    const own = JSON.parse(fs.readFileSync(path.join(DOCS, `${n}.schema.json`), "utf8"));
    assert.strictEqual(fs.readFileSync(copied, "utf8"), JSON.stringify(own), copied);
  }
});
