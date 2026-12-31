// T2737: scripts/geometry-page.mjs, the 3D panel as a page for a plain
// browser: the panel's own elements and styles, every file its scripts load,
// and a colour for each of the theme's that the page reads.

import * as assert from "assert";
import { execFileSync, spawnSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { test } from "node:test";
import { geometryPage } from "../panels/geometry-page";

const ROOT = path.resolve(__dirname, "..", "..");
const SCRIPT = path.join(ROOT, "scripts", "geometry-page.mjs");
const PLOTS = path.resolve(ROOT, "..", "..", "tests", "data", "plots");

const found = (text: string, re: RegExp): string[] => [...text.matchAll(re)].map((m) => m[1]);
const ids = (html: string): string[] => found(html, /\sid="([^"]+)"/g);

function built(...args: string[]): { dir: string; html: string } {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-page-"));
  execFileSync(process.execPath, [SCRIPT, dir, ...args]);
  return { dir, html: fs.readFileSync(path.join(dir, "index.html"), "utf8") };
}

const remove = (dir: string): void => fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });

/** The message the page is sent once it is ready. */
function message(html: string): { type: string; geometry: unknown; items: unknown } {
  const line = html.split("\n").find((l) => l.trim().startsWith("window.postMessage("));
  assert.ok(line !== undefined);
  return JSON.parse(line.trim().slice("window.postMessage(".length, -");".length)) as ReturnType<typeof message>;
}

test("T2737: the page has the panel's elements, styles and scripts", () => {
  const { dir, html } = built();
  const panel = geometryPage({ nonce: "n", source: "s", three: "t", main: "m" });
  assert.deepStrictEqual(ids(html), ids(panel));
  assert.ok(
    ["head", "status", "toolbar", "show-menu", "labels", "legend", "tip"].every((id) => ids(html).includes(id)),
  );
  const style = (h: string) => found(h, /<style>\n([\s\S]*?)<\/style>/g).at(0);
  assert.ok((style(panel) ?? "").length > 1000);
  assert.strictEqual(style(html), style(panel));
  // Every module the page's script loads, and theirs, is beside it.
  const three = path.join(dir, found(html, /"three": "([^"]+)"/g)[0]);
  const queue = [path.join(dir, found(html, /src="([^"]+)"/g)[0]), three];
  const seen = new Set<string>();
  for (let file = queue.pop(); file !== undefined; file = queue.pop()) {
    if (seen.has(file)) {
      continue;
    }
    seen.add(file);
    const text = fs.readFileSync(file, "utf8");
    const from = path.dirname(file);
    queue.push(...found(text, /(?:from|import)\s*["'](\.[^"']+)["']/g).map((f) => path.join(from, f)));
  }
  assert.ok(seen.size >= 8, String(seen.size));
  // The sample: AVL's bd with the Show menu's items.
  const sent = message(html);
  const bd = JSON.parse(fs.readFileSync(path.join(PLOTS, "bd", "case-1.json"), "utf8")) as typeof sent;
  assert.deepStrictEqual([sent.type, sent.geometry, sent.items], ["geometry", bd.geometry, bd.items]);
  assert.ok(sent.items !== undefined);
  // Both themes give each colour the page and its scripts read.
  const light = built("--light");
  for (const h of [html, light.html]) {
    const given = found(h.split("\n").find((l) => l.startsWith("<style>:root")) ?? "", /--vscode-([\w-]+): [^;]+;/g);
    const read = found(h.replace(/<style>:root[^\n]*/, ""), /var\(--vscode-([\w-]+)\)/g);
    const scripts = [...seen].filter((f) => !f.includes("three.")).map((f) => fs.readFileSync(f, "utf8"));
    read.push(...found(scripts.join("\n"), /var\(--vscode-([\w-]+)\)/g));
    const names = new Set(read);
    assert.ok(names.size > 10, String(names.size));
    assert.deepStrictEqual(
      [...names].filter((n) => !given.includes(n)),
      [],
    );
  }
  assert.notStrictEqual(light.html, html);
  remove(dir);
  remove(light.dir);
});

test("T2737: another model, alone or with its items; without a folder the script says how to call it", () => {
  const file = path.join(PLOTS, "vanilla", "case-1.json");
  const { geometry, items } = JSON.parse(fs.readFileSync(file, "utf8")) as { geometry: unknown; items: unknown };
  const both = built(file);
  assert.deepStrictEqual(message(both.html).geometry, geometry);
  assert.deepStrictEqual(message(both.html).items, items);
  // A name that would end the script is kept in it.
  const odd = { ...(geometry as object), title: "</script><b>" };
  const alone = path.join(both.dir, "alone.json");
  fs.writeFileSync(alone, JSON.stringify(odd));
  const bare = built(alone);
  assert.ok(!bare.html.includes("</script><b>"));
  assert.deepStrictEqual(message(bare.html).geometry, odd);
  assert.strictEqual(message(bare.html).items, null);
  // T2890: with its run, after the model.
  const run = built(file, "--run");
  const lines = run.html.split("\n").filter((l) => l.trim().startsWith("window.postMessage("));
  assert.strictEqual(lines.length, 2);
  const second = JSON.parse(lines[1].trim().slice("window.postMessage(".length, -");".length)) as {
    type: string;
    result: unknown;
  };
  const answers = JSON.parse(fs.readFileSync(file, "utf8")) as { case: unknown };
  assert.deepStrictEqual([second.type, second.result], ["run", { cases: [answers.case] }]);
  remove(run.dir);
  remove(both.dir);
  remove(bare.dir);
  const none = spawnSync(process.execPath, [SCRIPT, "--light"], { encoding: "utf8" });
  assert.strictEqual(none.status, 2);
  assert.strictEqual(none.stderr, "usage: node scripts/geometry-page.mjs DIR [ANSWERS.json] [--light] [--run]\n");
});
