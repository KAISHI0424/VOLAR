// T3253: what the .vsix holds. The extension's code is one file, with the
// packages it needs and their licences; the pages' scripts stay files of their
// own, since the pages load them.

import * as assert from "assert";
import { spawnSync } from "child_process";
import * as fs from "fs";
import { builtinModules } from "module";
import * as os from "os";
import * as path from "path";
import { test } from "node:test";
import { listFiles, PackageManager } from "@vscode/vsce";

const ROOT = path.resolve(__dirname, "..", "..");
const read = (...at: string[]) => fs.readFileSync(path.join(ROOT, ...at), "utf8");
const names = (...at: string[]) => fs.readdirSync(path.join(ROOT, ...at)).map((f) => [...at, f].join("/"));

test("the package has one file for the extension's code, exact", async () => {
  const listed = await listFiles({ cwd: ROOT, packageManager: PackageManager.None });
  const files = listed.map((f) => f.replace(/\\/g, "/")).filter((f) => !f.startsWith("server/"));
  assert.deepStrictEqual(
    [...files].sort(),
    [
      "LICENSE",
      "README.md",
      "dist/LICENSES.txt",
      "dist/extension.js",
      "language-configuration.json",
      "package.json",
      ...names("media"),
      ...names("syntaxes"),
      ...names("out", "schemas"),
      ...["LICENSE", "three.js"].map((f) => `out/vendor/three/${f}`),
    ].sort(),
  );
  assert.ok(files.length <= 100, String(files.length));
});

test("the bundle needs VS Code and Node.js alone, and has its packages' licences", () => {
  assert.strictEqual((JSON.parse(read("package.json")) as { main: string }).main, "./dist/extension.js");
  const code = read("dist", "extension.js");
  const needed = new Set([...code.matchAll(/\brequire\("([^"]+)"\)/g)].map((m) => m[1].replace(/^node:/, "")));
  assert.ok(needed.delete("vscode"));
  assert.deepStrictEqual(
    [...needed].filter((n) => !builtinModules.includes(n)),
    [],
  );
  // esbuild names each file it takes in a comment before it.
  const inside = [...code.matchAll(/^\/\/ node_modules\/((?:@[^/\n]+\/)?[^/\n]+)\//gm)].map((m) => m[1]);
  const packages = [...new Set(inside)].sort();
  assert.ok(packages.includes("vscode-languageclient") && packages.length >= 5, packages.join());
  const licences = read("dist", "LICENSES.txt")
    .split(`\n${"-".repeat(72)}\n\n`)
    .map((text) => ({ head: text.split("\n", 1)[0], text }));
  const version = (name: string) =>
    JSON.parse(read("node_modules", name, "package.json")) as { version: string; license: string };
  assert.deepStrictEqual(
    licences.map((l) => l.head),
    packages.map((n) => `${n} ${version(n).version} (${version(n).license})`),
  );
  for (const { head, text } of licences) {
    assert.match(text, /permission|Permission|license/, head);
    assert.ok(text.length > 500, head);
  }
});

test("T3741: docs/ci.md says what the package's files weigh, to a tenth", () => {
  const script = path.join(ROOT, "scripts", "bundle.mjs");
  const r = spawnSync(process.execPath, [script, "--sizes"], { encoding: "utf8" });
  assert.strictEqual(r.status, 0, r.stderr);
  const rows = (text: string) =>
    text
      .split(/\r?\n/)
      .filter((line) => line.startsWith("| "))
      .map((line) => line.split("|").slice(1, -1))
      .map((cells) => cells.map((cell) => cell.trim()));
  const page = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "ci.md"), "utf8");
  const section = page.split("## What the extension's package weighs")[1].split("\n## ")[0];
  const [now, said] = [rows(r.stdout), rows(section)];
  const parts = (table: string[][]) => table.map(([part]) => part).sort();
  assert.deepStrictEqual(parts(said), parts(now));
  assert.ok(now.length >= 12, String(now.length));
  for (const [part, ...sizes] of now.slice(2)) {
    const row = said.find(([name]) => name === part) ?? [];
    sizes.forEach((size, k) => {
      const [is, was] = [Number(size), Number(row[k + 1])];
      assert.ok(size === row[k + 1] || Math.abs(is - was) <= Math.max(3, 0.1 * is), `${part}: ${was}, now ${is}`);
    });
  }
  // The files' packed sizes add up to the limit's number, but for the zip's own two.
  const packed = now.slice(2).reduce((sum, [, , size]) => sum + Number(size), 0);
  assert.ok(Math.abs(packed - 751) <= 75, String(packed));
});

/** A zip file's list of `files` alone, all that check-vsix.mjs reads: each name with a size. */
function zipList(files: Readonly<Record<string, number>>): Buffer {
  const entries = Object.entries(files).map(([name, size]) => {
    const entry = Buffer.alloc(46 + Buffer.byteLength(name));
    entry.write("PK\x01\x02", "latin1");
    entry.writeUInt32LE(size, 20);
    entry.writeUInt32LE(size, 24);
    entry.writeUInt16LE(Buffer.byteLength(name), 28);
    entry.write(name, 46);
    return entry;
  });
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", "latin1");
  end.writeUInt16LE(entries.length, 10);
  return Buffer.concat([...entries, end]);
}

test("check-vsix.mjs refuses a package that lacks a file or has one too many", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-vsix-"));
  const file = path.join(dir, "a.vsix");
  const good: Record<string, number> = {
    "extension.vsixmanifest": 9,
    "[Content_Types].xml": 9,
    "extension/package.json": 9,
    "extension/dist/extension.js": 9,
    "extension/dist/LICENSES.txt": 9,
    "extension/media/geometry.js": 9,
    "extension/out/vendor/three/three.js": 9,
    "extension/out/vendor/three/LICENSE": 9,
    "extension/out/schemas/solve.schema.json": 9,
    "extension/server/volar": 7,
  };
  const check = (files: Readonly<Record<string, number>>, ...programs: string[]) => {
    fs.writeFileSync(file, zipList(files));
    const script = path.join(ROOT, "scripts", "check-vsix.mjs");
    const r = spawnSync(process.execPath, [script, file, ...programs], { encoding: "utf8" });
    return [r.status, r.stdout, r.stderr].map((x) => (typeof x === "string" ? x.replaceAll(file, "a.vsix") : x));
  };
  assert.deepStrictEqual(check({ ...good, "extension/README.md": 30 }, "volar"), [
    0,
    "a.vsix: 11 files, 111 bytes without the programs, the largest README.md 30, extension.vsixmanifest 9, " +
      "[Content_Types].xml 9, package.json 9, dist/extension.js 9\na.vsix: extension/server/volar, 7 bytes\n",
    "",
  ]);
  // T3149: the programs may grow; the rest by a tenth.
  const most = Math.floor(1.1 * 751_437) - 81;
  const grown = (n: number) => ({ ...good, "extension/server/volar": 9e7, "extension/media/a.png": n });
  assert.strictEqual(check(grown(most), "volar")[0], 0);
  for (const n of [most + 1, 1.9e6]) {
    assert.deepStrictEqual(check(grown(n), "volar"), [
      1,
      "",
      `a.vsix: ${n + 81} bytes without the programs, the largest media/a.png ${n}, extension.vsixmanifest 9, ` +
        "[Content_Types].xml 9, package.json 9, dist/extension.js 9; that is over a tenth more than the 751437 " +
        "in check-vsix.mjs\n",
    ]);
  }
  assert.deepStrictEqual(check(good, "volar", "volar-lsp"), [1, "", "a.vsix: no volar-lsp in extension/server/\n"]);
  assert.deepStrictEqual(check({ ...good, "extension/out/vendor/three/LICENSE": 0 }, "volar"), [
    1,
    "",
    "a.vsix: no out/vendor/three/LICENSE\n",
  ]);
  for (const odd of [
    "extension/out/extension.js",
    "extension/node_modules/semver/index.js",
    "extension/dist/extension.js.map",
    "extension/media/chart.js.map",
    "extension/src/extension.ts",
    "extension/out/unit-test/chart.test.js",
  ]) {
    assert.deepStrictEqual(check({ ...good, [odd]: 9 }, "volar"), [1, "", `a.vsix: ${odd} belongs in no package\n`]);
  }
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
});
