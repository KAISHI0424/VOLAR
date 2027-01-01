// T2933: the pages' scripts (media/), which nothing type-checks: each one
// parses as the module it is loaded as, and uses no name that neither it nor
// the browser has. A page that breaks either rule doesn't load at all.

import * as assert from "assert";
import { spawnSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { test } from "node:test";
import { ESLint } from "eslint";

const ROOT = path.resolve(__dirname, "..", "..");
const MEDIA = path.join(ROOT, "media");
const SCRIPTS = fs.readdirSync(MEDIA).filter((f) => f.endsWith(".js"));

/** What `node --check` says of `file`: "" when it parses. */
function syntaxError(file: string): string {
  const r = spawnSync(process.execPath, ["--check", file], { encoding: "utf8" });
  return r.status === 0 ? "" : (/^SyntaxError: .*$/m.exec(r.stderr)?.[0] ?? r.stderr);
}

test("every page script parses as a module", () => {
  assert.ok(SCRIPTS.includes("geometry.js") && SCRIPTS.length >= 20, String(SCRIPTS.length));
  assert.deepStrictEqual(
    SCRIPTS.map((f) => [f, syntaxError(path.join(MEDIA, f))]).filter(([, e]) => e !== ""),
    [],
  );
});

test("a function declared twice is found by the parser", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-media-"));
  try {
    fs.copyFileSync(path.join(MEDIA, "package.json"), path.join(dir, "package.json"));
    const file = path.join(dir, "geometry.js");
    const text = fs.readFileSync(path.join(MEDIA, "geometry.js"), "utf8");
    fs.writeFileSync(file, text + "\nfunction drawTriad() {}\n");
    assert.strictEqual(syntaxError(file), "SyntaxError: Identifier 'drawTriad' has already been declared");
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
});

/** The lines (from 1) of `text` that start a timer without the words above them that say why a late one does no harm. */
function bareTimers(text: string): number[] {
  const lines = text.split(/\r?\n/);
  return lines.flatMap((l, k) =>
    /\bset(Timeout|Interval)\(/.test(l) && !/^\s*\/\/ T\d+, a second late: \S/.test(lines[k - 1] ?? "") ? [k + 1] : [],
  );
}

test("T3686: each timer of a page says what a second late does, which Chromium may make it", () => {
  const timers = SCRIPTS.map((f) => fs.readFileSync(path.join(MEDIA, f), "utf8"));
  assert.deepStrictEqual(
    SCRIPTS.map((f, k) => [f, bareTimers(timers[k])]).filter(([, lines]) => lines.length > 0),
    [],
  );
  // The rule sees the timers that there are, and one without its words.
  assert.strictEqual(timers.join("\n").match(/\bsetTimeout\(/g)?.length, 6);
  const words = "// T1, a second late: it blinks later.\n";
  assert.deepStrictEqual(
    bareTimers(`${words}setTimeout(a, 1);\nsetInterval(b, 1);\n// Soon.\nwindow.setTimeout(c);`),
    [3, 5],
  );
});

/** The waits, in ms, of `text`'s loops that ask again and again: `await new Promise((r) => setTimeout(r, MS))`. */
function polls(text: string): number[] {
  return [...text.matchAll(/new Promise(?:<\w+>)?\(\((\w+)\) => setTimeout\(\1, ([\w.]+)\)\)/g)].map((m) =>
    Number(m[2]),
  );
}

test("T3687: each timer of the extension itself says what a second late does, and its polls are short", () => {
  const src = path.join(ROOT, "src");
  const files = (fs.readdirSync(src, { recursive: true }) as string[])
    .map((f) => f.replace(/\\/g, "/"))
    .filter((f) => f.endsWith(".ts") && !/^[^/]*\btest\b/.test(f))
    .sort();
  const texts = files.map((f) => fs.readFileSync(path.join(src, f), "utf8"));
  assert.deepStrictEqual(
    files.map((f, k) => [f, bareTimers(texts[k])]).filter(([, lines]) => lines.length > 0),
    [],
  );
  assert.deepStrictEqual(
    files.filter((_, k) => /\bset(Timeout|Interval)\(/.test(texts[k])),
    [
      "commands/autorun.ts",
      "commands/palette.ts",
      "commands/run.ts",
      "panels/kept-tab.ts",
      "panels/page-load.ts",
      "panels/sweep.ts",
      "tree/provider.ts",
    ],
  );
  // What a user waits for is asked at least ten times a second (a named wait reads as NaN: refused).
  assert.deepStrictEqual(texts.flatMap(polls), [25]);
  assert.ok(texts.flatMap(polls).every((ms) => ms <= 100));
  assert.deepStrictEqual(
    polls("new Promise((r) => setTimeout(r, 500)); new Promise<void>((ok) => setTimeout(ok, LONG))"),
    [500, NaN],
  );
});

test("the page scripts pass ESLint, which finds a name nobody has", async () => {
  const eslint = new ESLint({ cwd: ROOT });
  const found = (await eslint.lintFiles(["media"])).flatMap((r) =>
    r.messages.map((m) => `${path.basename(r.filePath)}:${m.line}: ${m.message}`),
  );
  assert.deepStrictEqual(found, []);
  const of = async (text: string) =>
    (await eslint.lintText(text, { filePath: path.join(MEDIA, "geometry.js") }))[0].messages.map((m) => m.ruleId);
  assert.deepStrictEqual(await of('document.getElementById("legend").hidden = true;\n'), []);
  // An element's id is a name in the browser, until something else takes it.
  assert.deepStrictEqual(await of("legend.hidden = true;\n"), ["no-undef"]);
  assert.deepStrictEqual(await of("export function a() {}\nvar b = 1;\nvar b = a;\nb();\n"), ["no-redeclare"]);
});

/**
 * T2955: every table of the webviews, by the file and the start of its line, and what keeps a wide one readable:
 * "box" scrolls it in a box of its own (`.sideways`, its hidden sides shaded), "first column" keeps that at the left
 * edge meanwhile. Each can grow wider than its panel. The Trefftz plane's two are pairs of a name and its number,
 * six columns at most: no column of theirs names a row.
 */
const TABLES: readonly (readonly [string, string, string])[] = [
  ["media/results.js", 'const table = el("table");', "first column"],
  ["media/sweep.js", 'const table = el("table", { class: "preview" });', "box, first column"],
  ["media/sweep.js", 'const table = el("table", { class: "preview strongest" });', "box, first column"],
  ["media/sweep.js", 'const table = el("table", { class: "preview summary" });', "box, first column"],
  ["media/sweep.js", 'const most = el("table", { class: "preview changes" });', "box, first column"],
  ["media/sweep.js", 'const t = el("table", { class: "preview results" });', "box, first column"],
  ["src/panels/roots.ts", '<table id="parameters">', "box, first column"],
  ["src/panels/trefftz.ts", '<table id="controls">', "box"],
  ["src/panels/trefftz.ts", '<table id="numbers">', "box"],
];

test("T2955: each table of the pages has a box to scroll in or a first column that stays", () => {
  const read = (file: string) => fs.readFileSync(path.join(ROOT, file), "utf8").replaceAll("\r\n", "\n");
  const files = [
    ...SCRIPTS.map((f) => `media/${f}`),
    ...fs
      .readdirSync(path.join(ROOT, "src", "panels"))
      .filter((f) => f.endsWith(".ts"))
      .map((f) => `src/panels/${f}`),
  ];
  const made = /<table\b[^>]*>|^.*(?:\bel|createElement)\((["'`])table\1.*$/gm;
  const found = files.flatMap((f) => [...read(f).matchAll(made)].map((m) => [f, m[0].trim()] as const));
  const key = (t: readonly string[]) => `${t[0]}: ${t[1]}`;
  assert.deepStrictEqual(found.map(key).sort(), TABLES.map(key).sort(), "a new table needs its line in TABLES");

  const stays = (style: string) => /:first-child \{ position: sticky; left: (0|-1px);/.test(style);
  for (const [file, start, kept] of TABLES) {
    const text = read(file);
    const ways: string[] = [];
    if (file === "media/sweep.js") {
      // `wide` puts a table into its box: each of them goes through it, and the page's style keeps the first column.
      const name = /^const (\w+) /.exec(start)?.[1];
      const after = text.slice(text.indexOf(start));
      assert.ok(new RegExp(`\\bwide\\(${name}\\)`).test(after.slice(0, after.search(/\n\}\n/))), `${file}: ${start}`);
      assert.match(text, /function wide\(table\) \{\n {2}const box = el\("div", \{ class: "sideways" \}, table\);/);
      ways.push("box");
    } else if (new RegExp(`class="sideways">(<table[^>]*></table>)*${start}`).test(text)) {
      ways.push("box");
    }
    const style =
      { "media/results.js": "src/panels/results.ts", "media/sweep.js": "src/panels/sweep.ts" }[file] ?? file;
    if (stays(read(style))) {
      ways.push("first column");
    }
    assert.strictEqual(ways.join(", "), kept, `${file}: ${start}`);
  }
});
