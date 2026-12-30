// T3669: scripts/clean-out.mjs removes what tsc made of files that src/ no longer has, and nothing else.
import * as assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { test } from "node:test";

const EXTENSION = path.join(__dirname, "..", "..");
const SCRIPT = path.join(EXTENSION, "scripts", "clean-out.mjs");

test("T3669: compiled files without their source go", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "volar-clean-out-"));
  const write = (file: string) => {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), "x");
  };
  const kept = [
    ...["src/a.ts", "src/test/b.test.ts", "out/a.js", "out/a.js.map", "out/test/b.test.js", "out/test/b.test.js.map"],
    ...["out/vendor/three/three.js", "out/schemas/c.json", "out/test/LICENSE", "out/vendored.txt"],
  ];
  const gone = ["out/c.js", "out/c.js.map", "out/test/a.js", "out/test/deep/b.test.js", "out/vendored.js"];
  const files = () =>
    fs
      .readdirSync(root, { recursive: true, withFileTypes: true })
      .filter((f) => f.isFile())
      .map((f) => path.relative(root, path.join(f.parentPath, f.name)).split(path.sep).join("/"))
      .sort();
  const clean = () => execFileSync(process.execPath, [SCRIPT, root], { encoding: "utf8" });
  try {
    // Nothing compiled yet.
    assert.equal(clean(), "");
    [...kept, ...gone].forEach(write);
    assert.equal(clean(), "");
    assert.deepEqual(files(), [...kept].sort());
    assert.equal(clean(), "");
    assert.deepEqual(files(), [...kept].sort());
  } finally {
    fs.rmSync(root, { recursive: true });
  }
});

test("T3669: every compile cleans first, and this folder holds no such file", () => {
  const { scripts } = JSON.parse(fs.readFileSync(path.join(EXTENSION, "package.json"), "utf8")) as {
    scripts: Record<string, string>;
  };
  assert.match(scripts.compile, /^node scripts\/clean-out\.mjs && tsc /);
  for (const file of fs.readdirSync(__dirname).filter((f) => f.endsWith(".js"))) {
    const source = path.join(EXTENSION, "src", "unit-test", file.replace(/\.js$/, ".ts"));
    assert.ok(fs.existsSync(source), file);
  }
});
