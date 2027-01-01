// T3929: a page holds its scripts: every module they import, by the names of
// the import map that its tags write.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { test } from "node:test";
import * as vm from "vm";
import { SCRIPT_FAILED } from "../panels/page-load";
import { pageModules, pageScripts, scriptSources } from "../panels/page-modules";

const ROOT = path.resolve(__dirname, "..", "..");
const MEDIA = path.join(ROOT, "media");
const PANELS = path.join(ROOT, "src", "panels");
const read = (...at: string[]): string => fs.readFileSync(path.join(...at), "utf8");

/** What a module imports, by the names in its text. */
const imported = (text: string): string[] =>
  [...text.matchAll(/^(?:import|export|\})[^"';]*?\bfrom\s*["']([^"']+)["']|^import\s*["']([^"']+)["']/gm)].map(
    (m) => m[1] ?? m[2],
  );

test("T3929: a page holds the modules of its script, and nothing else", () => {
  const sources = fs.readdirSync(PANELS).filter((f) => f.endsWith(".ts"));
  const scripts = sources.flatMap((f) =>
    [...read(PANELS, f).matchAll(/\b(?:script:|script =|main =) "([\w-]+\.js)"/g)].map((m) => m[1]),
  );
  assert.deepStrictEqual(scripts.sort(), [
    "bode-panel.js",
    "geometry.js",
    "response-panel.js",
    "results.js",
    "roots-panel.js",
    "stall-panel.js",
    "sweep.js",
    "trefftz-panel.js",
  ]);
  const three = path.join(ROOT, "out", "vendor", "three", "three.js");
  const all = new Set<string>();
  for (const script of scripts) {
    const others: Record<string, string> = script === "geometry.js" ? { three } : {};
    const modules = pageModules(MEDIA, script, others);
    const names = Object.keys(modules);
    assert.strictEqual(names[0], `volar/${script}`);
    assert.ok(names.length > 3, script);
    const wanted = new Set([names[0]]);
    for (const [name, text] of Object.entries(modules)) {
      imported(text).forEach((n) => wanted.add(n));
      // The file's own text but for those names.
      const file = name === "three" ? three : path.join(MEDIA, name.slice("volar/".length));
      assert.ok(name === "three" || text.replace(/(["'])volar\//g, "$1./") === read(file), name);
      assert.doesNotMatch(text, /\b(?:from|import)\s*["']\.|\bimport\(/, name);
      all.add(path.basename(file));
    }
    assert.deepStrictEqual([...wanted].sort(), names.sort(), script);
  }
  // Every file of media/ is in a page.
  const files = fs.readdirSync(MEDIA).filter((f) => f.endsWith(".js"));
  assert.deepStrictEqual([...all].sort(), [...files, "three.js"].sort());
});

test("T3929: no panel has VS Code hand its page a file", () => {
  for (const f of fs.readdirSync(PANELS).filter((n) => n.endsWith(".ts"))) {
    assert.doesNotMatch(read(PANELS, f), /asWebviewUri|localResourceRoots: (?!\[\])/, f);
  }
});

test("T3929: the page's tags run its script from the texts they hold", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-modules-"));
  try {
    const odd = `import { two } from './two.js';\nimport "./one.js";\nexport const end = "</script><!--$&" + two;\n`;
    fs.writeFileSync(path.join(dir, "one.js"), odd);
    fs.writeFileSync(path.join(dir, "two.js"), 'import "./one.js";export{a as b}from"./three.js";let two;export{two};');
    fs.writeFileSync(path.join(dir, "three.js"), "// from elsewhere\n");
    const modules = pageModules(dir, "one.js", { bare: path.join(dir, "three.js") });
    assert.deepStrictEqual(modules, {
      "volar/one.js": odd.replace("./two", "volar/two").replace("./one", "volar/one"),
      "volar/two.js": 'import "volar/one.js";export{a as b}from"volar/three.js";let two;export{two};',
      "volar/three.js": "// from elsewhere\n",
      bare: "// from elsewhere\n",
    });
    assert.throws(() => pageModules(dir, "gone.js"), /ENOENT/);

    const tags = pageScripts("n0", modules, "one.js");
    const scripts = [...tags.matchAll(/<script ([^>]*)>([^]*?)<\/script>/g)].map((m) => [m[1], m[2]]);
    assert.deepStrictEqual(
      scripts.map(([attributes]) => attributes),
      ['nonce="n0"', 'type="application/json" id="page-modules"', 'nonce="n0"'],
    );
    assert.ok(scripts[0][1].includes(SCRIPT_FAILED));
    // A module's own text ends no element and begins no comment.
    assert.ok(!scripts[1][1].includes("<"));
    const blobs: { texts: string[]; type: string }[] = [];
    const added: object[] = [];
    const body = { append: (e: object) => added.push(e) };
    vm.runInNewContext(scripts[2][1], {
      Blob: function (texts: string[], { type }: { type: string }) {
        blobs.push({ texts, type });
      },
      URL: { createObjectURL: () => `blob:${blobs.length}` },
      document: {
        currentScript: { nonce: "n0" },
        getElementById: (id: string) => ({ textContent: id === "page-modules" ? scripts[1][1] : "" }),
        createElement: (tag: string) => ({ tag }),
        body,
      },
    });
    assert.deepStrictEqual(
      blobs.map(({ texts, type }) => [...texts, type]),
      Object.values(modules).map((text) => [text, "text/javascript"]),
    );
    const imports = { "volar/one.js": "blob:1", "volar/two.js": "blob:2", "volar/three.js": "blob:3", bare: "blob:4" };
    assert.deepStrictEqual(JSON.parse(JSON.stringify(added)), [
      { tag: "script", nonce: "n0", type: "importmap", textContent: JSON.stringify({ imports }) },
      { tag: "script", nonce: "n0", type: "module", src: "blob:1" },
    ]);
    assert.strictEqual(scriptSources("n0"), "script-src 'nonce-n0' blob:");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
