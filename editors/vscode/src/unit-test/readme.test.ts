// T1825, T1826: the README sections that explain running cases and the
// results panel, by the titles and labels the user sees.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";
import type { RunAnswer } from "../commands/report";
import { MODES_TABLE, resultTables } from "../panels/results-tables";

const ROOT = path.resolve(__dirname, "..", "..");

test("T1825: README's Running cases section names every run command", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const start = readme.indexOf("\n## Running cases\n");
  assert.ok(start >= 0, "no Running cases section");
  const next = readme.indexOf("\n## ", start + 1);
  const section = readme.slice(start, next < 0 ? undefined : next).replace(/\s+/g, " ");
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  const titles = new Map<string, string>(
    (pkg.contributes.commands as { command: string; title: string }[]).map((c) => [c.command, c.title]),
  );
  const run = [
    "runCase",
    "runAllCases",
    "runFailedCases",
    "cancelRuns",
    "trim",
    "trimToCl",
    "showModes",
    "modesOptions",
    "showShear",
    "checkConvergence",
    "checkDeflections",
    "showDownwash",
  ];
  for (const id of run) {
    const title = titles.get(`volar.${id}`);
    assert.ok(title !== undefined, `volar.${id} has no title`);
    assert.ok(section.includes(`**${title}**`), `the section does not name **${title}**`);
  }
  // The queue, the stop and the status bar are explained.
  for (const words of ["run queue", "status bar", "Back to all cases", "still follow", "Run N failed"]) {
    assert.ok(section.includes(words), words);
  }
});

test("T1826: README's Results panel section names every toolbar button", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const start = readme.indexOf("\n## Results panel\n");
  assert.ok(start >= 0, "no Results panel section");
  const section = readme.slice(start, readme.indexOf("\n## ", start + 1)).replace(/\s+/g, " ");
  const html = fs.readFileSync(path.join(ROOT, "src", "panels", "results.ts"), "utf8");
  const toolbar = html.slice(
    html.indexOf('<div id="actions"'),
    html.indexOf("</div>", html.indexOf('<div id="actions"')),
  );
  const labels = [...toolbar.matchAll(/<button id="([^"]+)"[^>]*>([^<]+)<\/button>/g)].map((m) => m[2]);
  assert.ok(labels.length >= 10, labels.join(", "));
  for (const label of labels) {
    assert.ok(section.includes(`**${label}**`), `the section does not name **${label}**`);
  }
  // The filter box too.
  assert.ok(/<input id="filter"/.test(toolbar));
  assert.ok(section.includes("**Filter rows**"));
});

test("T1827: README's Sweep editor section names every sweep editor button", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const start = readme.indexOf("\n## Sweep editor\n");
  assert.ok(start >= 0, "no Sweep editor section");
  const section = readme.slice(start, readme.indexOf("\n## ", start + 1)).replace(/\s+/g, " ");
  const js = fs.readFileSync(path.join(ROOT, "media", "sweep.js"), "utf8");
  // Each el("button", {...}, "LABEL") of the form.
  // Each el("button", {...}, "LABEL") of the form: the label after the
  // attributes' closing brace (braces counted, as onclick bodies nest).
  const labels: string[] = [];
  for (let i = js.indexOf('el("button", {'); i >= 0; i = js.indexOf('el("button", {', i + 1)) {
    let depth = 0;
    let j = js.indexOf("{", i);
    for (; j < js.length; j++) {
      depth += js[j] === "{" ? 1 : js[j] === "}" ? -1 : 0;
      if (depth === 0) {
        break;
      }
    }
    const label = /^\}, "([^"]+)"\)/.exec(js.slice(j, j + 80))?.[1];
    if (label !== undefined && !labels.includes(label)) {
      labels.push(label);
    }
  }
  for (const want of ["Run sweep", "Preview points", "Show summary", "Rerun failed", "Paste parameters", "Open"]) {
    assert.ok(labels.includes(want), `${want} not found among ${labels.join(", ")}`);
  }
  for (const label of labels) {
    assert.ok(section.includes(`**${label}**`), `the section does not name **${label}**`);
  }
  // The notice's button (src/panels/sweep.ts SHOW_ROWS).
  const ts = fs.readFileSync(path.join(ROOT, "src", "panels", "sweep.ts"), "utf8");
  const showRows = /export const SHOW_ROWS = "([^"]+)"/.exec(ts)?.[1];
  assert.ok(showRows !== undefined && section.includes(`**${showRows}**`), String(showRows));
});

test("T1828: README's Keyboard shortcuts section quotes both key lists", async () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const start = readme.indexOf("\n## Keyboard shortcuts\n");
  assert.ok(start >= 0, "no Keyboard shortcuts section");
  const section = readme
    .slice(start, readme.indexOf("\n## ", start + 1))
    .replace(/^> ?/gm, "")
    .replace(/\s+/g, " ");
  const ts = fs.readFileSync(path.join(ROOT, "src", "panels", "results.ts"), "utf8");
  const help = /<div id="keys-help" hidden>([^<]*)<\/div>/.exec(ts)?.[1];
  assert.ok(help !== undefined);
  const results = help.replace(/&gt;/g, ">").replace(/&lt;/g, "<").replace(/&amp;/g, "&");
  assert.ok(section.includes(results), results);
  const scene = (await import(pathToFileURL(path.join(ROOT, "media", "geometry-scene.js")).href)) as {
    KEYS_HELP: string;
    viewForKey: (k: string) => string | null;
  };
  assert.ok(section.includes(scene.KEYS_HELP), scene.KEYS_HELP);
  const player = (await import(pathToFileURL(path.join(ROOT, "media", "player.js")).href)) as { PLAYER_KEYS: string };
  assert.ok(section.includes(player.PLAYER_KEYS), player.PLAYER_KEYS);
  // Every view key the 3D view handles is in its list.
  for (const k of ["0", "1", "2", "3", "4"]) {
    assert.notStrictEqual(scene.viewForKey(k), null, k);
    assert.ok(scene.KEYS_HELP.includes(k), k);
  }
});

test("T1829: README's Settings table lists every setting with its default", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  const configs = Array.isArray(pkg.contributes.configuration)
    ? pkg.contributes.configuration
    : [pkg.contributes.configuration];
  const properties: Record<string, { default?: unknown }> = Object.assign(
    {},
    ...configs.map((c: { properties: object }) => c.properties),
  );
  const rows = new Map(
    [...readme.matchAll(/^\| `(volar\.[A-Za-z]+)` \| `([^`]*)` \| [^|]+ \|$/gm)].map((m) => [m[1], m[2]]),
  );
  assert.deepStrictEqual([...rows.keys()].sort(), Object.keys(properties).sort());
  for (const [key, p] of Object.entries(properties)) {
    assert.deepStrictEqual(JSON.parse(rows.get(key) ?? "null"), p.default ?? null, key);
  }
});

test("T1830: README's Commands table says where each command is, as package.json does", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  type Item = { command: string; when?: string };
  const menus = pkg.contributes.menus as Record<string, Item[]>;
  const has = (menu: string, id: string) => ((menus[menu] ?? []).some((i) => i.command === id) ? "yes" : "");
  const want = (pkg.contributes.commands as { command: string; title: string }[]).map((c) =>
    [
      `**${c.title}**`,
      menus.commandPalette.some((i) => i.command === c.command && i.when === "false") ? "" : "yes",
      has("editor/title", c.command),
      has("view/title", c.command),
      has("view/item/context", c.command),
    ].join(" | "),
  );
  const got = [...readme.matchAll(/^\| (\*\*VOLAR: [^|]+\*\* \|[^\n]*) \|$/gm)].map((m) =>
    m[1]
      .split("|")
      .map((c) => c.trim())
      .join(" | "),
  );
  assert.deepStrictEqual(got, want);
});

test("T1831: no long bold-lead paragraph (long ones are bullet lists)", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  for (const block of readme.split(/\n\s*\n/)) {
    if (block.startsWith("**")) {
      const lines = block.split("\n").length;
      assert.ok(lines <= 12, `${lines} lines: ${block.slice(0, 60)}`);
    }
  }
});

// T1981: README's field hints table equals the hints the sweep editor's
// form shows (media/sweep-form.js), row for row.
test("T1981: README's field hints table equals the form's hints", async () => {
  const f = await import(pathToFileURL(path.join(ROOT, "media", "sweep-form.js")).href);
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const start = readme.indexOf("\n### Field hints\n");
  assert.ok(start >= 0, "README has a Field hints section");
  const rows = readme
    .slice(start, readme.indexOf("\n## ", start))
    .split("\n")
    .filter((l) => l.startsWith("| ") && !l.startsWith("| Field |"))
    .map((l) => l.slice(2, -2).split(" | "));
  const answer = JSON.parse(
    fs.readFileSync(path.join(ROOT, "..", "..", "crates", "volar-lsp", "tests", "sweep", "full.json"), "utf8"),
  );
  // T2764: without its lag axis, which the lag pairs can't go with.
  answer.sweep.mode_system.lag = null;
  // T2994: and with section polars, whose options have rows too.
  answer.sweep.polars = { file: "w.polars", karman_tsien: false, wave_drag: null };
  // T3682: "Carry polars on past stall" stands with a stall column alone.
  answer.sweep.columns.push({ ...answer.sweep.columns[0], name: "stall_margin" });
  const seen = new Map<string, string>();
  for (const g of f.fieldsOf(answer).fields as { id: string; label: string; caption?: string; hint?: string }[]) {
    if (g.hint === undefined) {
      continue;
    }
    const name = (g.caption ?? g.label).replace(/ \d+$/, " N");
    // The point count the max_points hint adds is the answer's, not the table's.
    const hint = g.id === "sweep.max_points" ? f.FIELD_HINTS.max_points : g.hint;
    if (!seen.has(name)) {
      seen.set(name, hint);
    }
  }
  // full.json (an lhs sweep with a derived value) shows every hinted field:
  // no README row is left over, and no row is missing or differs.
  assert.deepStrictEqual(
    rows.filter(([name]) => !seen.has(name)).map(([name]) => name),
    [],
  );
  assert.deepStrictEqual(new Map(rows.map(([a, b]) => [a, b])), seen);
});

// T1997: the Results panel section names the modes table's levels.
test("T1997: README's Results panel section names the levels", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const start = readme.indexOf("\n## Results panel\n");
  const section = readme.slice(start, readme.indexOf("\n## ", start + 1)).replace(/\s+/g, " ");
  for (const words of ["`volar.levels`", "**level** column", "A hover on a mode's row names the requirement"]) {
    assert.ok(section.includes(words), words);
  }
  // The list's name is the modes table's notesHeading.
  const plain = JSON.parse(
    fs.readFileSync(path.join(ROOT, "..", "..", "crates", "volar-lsp", "tests", "run", "bd-modes.json"), "utf8"),
  );
  const bd = JSON.parse(
    fs.readFileSync(path.join(ROOT, "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json"), "utf8"),
  );
  const modes = plain.modes.cases[0].modes.map((m: object) => ({ ...m, level: "one" }));
  const a = { ...bd, modes: { cases: [{ ...plain.modes.cases[0], modes }] } };
  const t = resultTables(a as RunAnswer, 1).tables.find((x) => x.title === MODES_TABLE);
  assert.ok(t?.notesHeading !== undefined);
  assert.ok(section.includes(`**${t.notesHeading}**`), t.notesHeading);
});

// T1998: docs/vscode-model.md's volar/run section names each mode's requirement.
test("T1998: the volar/run docs name the modes' requirement", () => {
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "vscode-model.md"), "utf8").replace(/\r\n/g, "\n");
  const start = docs.indexOf("# `volar/run`");
  assert.ok(start >= 0);
  const section = docs.slice(start, docs.indexOf("\n# ", start + 1)).replace(/\s+/g, " ");
  assert.ok(section.includes("each mode has its `level` and `requirement`"), section.slice(0, 200));
  assert.ok(section.includes('"Levels judged by" list'));
});

// T2210: the volar/sweep docs and the README's pre-run checks name the Mach warning.
test("T2210: the docs name the sweep's Mach warnings", () => {
  const unix = (p: string) => fs.readFileSync(p, "utf8").replace(/\r\n/g, "\n");
  const docs = unix(path.join(ROOT, "..", "..", "docs", "vscode-model.md"));
  const sweep = docs.slice(docs.indexOf("`volar/sweep`"));
  assert.match(
    sweep,
    /`"mach_warnings"` \(T2209:\n`\{"line", "message"\}` for each `Mach` parameter value outside\n0 <= Mach < 1/,
  );
  const full = JSON.parse(
    unix(path.join(ROOT, "..", "..", "crates", "volar-lsp", "tests", "sweep", "full.json")),
  ) as Record<string, unknown>;
  assert.ok("mach_warnings" in full, "the documented key is in the answer");
});

test("T3366: README's walk to a yaw damper's gain names the panel's own boxes and the recipe's numbers", async () => {
  const unix = (file: string) => fs.readFileSync(file, "utf8").replace(/\r\n/g, "\n");
  const repo = path.join(ROOT, "..", "..");
  const walk = unix(path.join(ROOT, "README.md")).split("**The gain a yaw damper needs:**")[1]?.split("\n**")[0] ?? "";
  const steps = walk.match(/^\d\. [^]*?(?=\n\d\. |\n\n)/gm) ?? [];
  assert.equal(steps.length, 5);
  const panel = unix(path.join(ROOT, "src", "panels", "roots.ts"));
  const labels = [...panel.matchAll(/<label[^>]*>([^<]+) <(?:select|input)/g)].map((m) => m[1].trim());
  const { LOWER, STATES, SWEEPS } = (await import(pathToFileURL(path.join(ROOT, "media", "roots.js")).href)) as Record<
    "LOWER" | "STATES" | "SWEEPS",
    [string, string][]
  >;
  // Every bold name in the steps is a box of the panel, but for the command.
  const bold = [...steps.join("\n").matchAll(/\*\*([^*]+)\*\*/g)].map((m) => m[1]);
  assert.deepEqual(bold.slice(0, 1), ["VOLAR: Show Root Locus"]);
  const boxes = ["sweep", "with", "on", "washout (s)", "servo (s)", "range", "servo (s)", "plot under it"];
  assert.deepEqual(bold.slice(1), boxes);
  for (const box of boxes) {
    assert.ok(labels.includes(box), `${box} is no box of the panel: ${labels.join(", ")}`);
  }
  // Every quoted choice is one that its box offers.
  const quoted = [...steps.join("\n").matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(quoted, ["damper's gain", "r (yaw rate)", "damping ratio"]);
  for (const [i, list] of [SWEEPS, STATES, LOWER].entries()) {
    assert.ok(
      list.some(([, title]) => title === quoted[i]),
      `${quoted[i]} is no choice`,
    );
  }
  // The gains are those of the recipe, which the program's tests check.
  const recipes = unix(path.join(repo, "docs", "cli-recipes.md"));
  const gains = steps.join("\n").match(/-0\.\d{4}/g) ?? [];
  assert.deepEqual(gains, ["-0.0444", "-0.0934"]);
  for (const gain of gains) {
    assert.ok(recipes.includes(gain), `the recipe has no ${gain}`);
  }
  // The picture is in the repository, at the path its address names.
  const picture = walk.match(/!\[[^\]]+\]\(https:\/\/raw\.githubusercontent\.com\/KAISHI0424\/VOLAR\/main\/([^)]+)\)/);
  assert.ok(picture, "the walk has no picture");
  const png = fs.readFileSync(path.join(repo, ...picture[1].split("/")));
  assert.equal(png.subarray(1, 4).toString("latin1"), "PNG");
});

test("T3525: README's contents list its sections, each with its link", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const heads = [...readme.matchAll(/^## (.*)$/gm)].map((m) => m[1]);
  // The page's anchors: small letters, spaces as dashes, no other signs.
  const anchor = (head: string) =>
    head
      .toLowerCase()
      .replace(/[^\p{L}\p{N}_ -]/gu, "")
      .replaceAll(" ", "-");
  const listed = readme.slice(0, readme.indexOf("\n## ")).match(/^- \[.*$/gm);
  assert.deepStrictEqual(
    listed,
    heads.map((head) => `- [${head}](#${anchor(head)})`),
  );
  assert.strictEqual(new Set(heads.map(anchor)).size, heads.length);
  // Every other link into the page leads to a heading.
  const all = [...readme.matchAll(/^#{1,3} (.*)$/gm)].map((m) => anchor(m[1]));
  for (const [, to] of readme.matchAll(/\]\(#([^)]*)\)/g)) {
    assert.ok(all.includes(to), to);
  }
});

/** The words a reader looks a feature up by: its task, what it is, and what
 * one point, paragraph or table row of the README has to hold all of. A word
 * may also start with a capital. */
const FEATURES: [task: string, what: string, ...words: string[]][] = [
  ["T2210", "the sweep's Mach warnings", "Mach", "outside 0 <= Mach < 1", "points"],
  ["T2221", "the Mach quick fix", "Mach warning", "quick fix", "removes", "`values`"],
  ["T2268", "the Mach values hover", "Mach parameter", "hover", "subsonic range"],
  [
    "T2272",
    "the angle and rate hovers",
    "hover",
    "alpha",
    "beta",
    "pb2V",
    "qc2V",
    "rb2V",
    "unit",
    "smallest",
    "largest",
  ],
  ["T2276", "the CDo, control and design hovers", "hover", "CDo", "negative CDo", "control's", "design variable's"],
  ["T2281", "the sweep path completion", '`path = "..."`', "completion", "parameter"],
  [
    "T2286",
    "the derived, sensitivity and column completions",
    "`[[derived]]` path",
    "sensitivities",
    "columns item",
    "model paths",
    "hover",
  ],
  [
    "T2290",
    "the key and value completions",
    "completion",
    "start of a line",
    "keys",
    '`sampling = "`',
    '`hq_category = "`',
    '`hq_class = "`',
  ],
  ["T2293", "the key and header hovers", "hover", "key", "table header", "sets or holds"],
  ["T2296", "the key and table quick fixes", "misspelt key", "table name", "quick fix"],
  ["T2298", "the sweep outline", "Outline", "tables", "parameter", "derived value"],
  ["T2301", "the sweep folding and links", "folds", "CSV", "Ctrl+click", "open"],
  ["T2304", "the file-name completion", '`model = "`', '`mass = "`', '`run = "`', "completion", "folder"],
  [
    "T2307",
    "the file-name hovers",
    "hover",
    "model name",
    "surfaces and bodies",
    "mass name",
    "units and items",
    "run name",
    "run cases",
  ],
  ["T2310", "the CSV hover", "hover", "`[output]`", "CSV", "rows", "not written"],
  ["T2312", "the CSV completion", '`csv = "`', "completion", "`.csv`"],
  ["T2314", "the file-name quick fix", "model, mass or run name", "read", "quick fix", "nearest"],
  ["T2319", "the companion order", "model's own mass and run files", "first"],
  ["T2321", "the hq value hover", "hover", "`hq_category`", "`hq_class`", "MIL-F-8785C"],
  ["T2323", "the sampling hover", "hover", "`sampling`"],
  ["T2325", "the count hints", "Hints", "`[sweep]`", "`[[parameter]]`", "count", "points"],
  ["T2329", "the count hint tooltips", "tooltips", "points come about", "first values"],
  ["T2331", "the derived value hint", "`[[derived]]` header", "value", "first point"],
  ["T2333", "the derived range tooltip", "`[[derived]]`", "tooltip", "range over all points"],
  ["T2336", "the number value hovers", "hover", "`samples`", "`seed`", "`max_points`", "`fast`"],
  ["T2339", "the run case hover and completion", "hover", "`case`", "title", "completion", "`case =`", "run cases"],
  [
    "T2344",
    "the run case note's words",
    "run file does not have",
    "**Run case**",
    "run case 9: does not exist (7 read)",
  ],
  ["T2349", "the trim in run case words", "variables the case trims", "title line"],
  ["T2351", "the trimmed path hover", "hover", "parameter path", "trims", "directly"],
  ["T2353", "the trim note", "dropping that trim", "Problems", "information"],
  ["T2366", "the dropped-trim notes", "path", "Sweeps view", "tooltip", "`volar sweep --dry-run`", "note"],
  ["T2375", "the case title hint", "`case = N`", "title"],
  ["T2377", "the model title hint", "`model` line", "model's title"],
  ["T2379", "the mass and run count hints", "`mass` and `run` lines", "count", "items", "run cases"],
  ["T2386", "hints that follow the files on disk", "Hints", "error marks", "on disk", "outside the workspace"],
  ["T2389", "the form and the tree that follow the files on disk", "on disk", "form", "Sweeps node"],
  ["T2392", "the watched .dat files", "marks", "`.avl`", "`.dat`", "on disk"],
  ["T2394", "the 3D view that follows airfoil and body files", "view redraws", "`.dat`", "on disk"],
  ["T2396", "the airfoil file hover", "hover", "`AFILE`", "`BFILE`", "name", "points", "can't be read"],
  ["T2398", "the .dat file completion", "`AFILE`", "`BFILE`", "completion", "`.dat`"],
  ["T2400", "the airfoil file quick fix", "`AFILE`", "missing", "quick fix", "nearest"],
  ["T2402", "the airfoil shape hint", "file name", "shape's name", "point count"],
  ["T2404", "the sweep link tooltips", "Ctrl+click", "link's tooltip", "file holds"],
  ["T2406", "the shape link tooltips", "shape's name", "link's tooltip"],
  ["T2410", "the mass total hint", "`.mass`", "last row", "total mass", "CG", "inertia", "tooltip"],
  ["T2412", "the mass unit-line hover", "hover", "`Lunit`", "`Munit`", "`Tunit`", "derives", "density"],
  ["T2414", "the run case header hover", "hover", "`Run case N:`", "variables", "trims", "constraint", "target"],
  ["T2416", "the run case trim counts", "`Run case N:`", "ends with how many", "trims"],
  ["T2418", "the run constraint-line hover", "hover", "constraint line", "`alpha -> CL = 0.5`"],
  ["T2420", "the run parameter-line hover", "hover", "parameter's name", "`velocity`", "unit", "`.mass`"],
  ["T2423", "the run constraint completion", "constraint line", "`->`", "completion", "controls"],
  [
    "T2427",
    "the run file marks and quick fix",
    "skip or stop on",
    "marked",
    "unknown variable or constraint",
    "quick fix",
  ],
  ["T2431", "the run file Outline and folding", "Outline", "run case", "constraint and parameter", "folds"],
  ["T2433", "the sweep companion note", "`mass` or `run` name", "model's own", "note", "`volar sweep` reads"],
  ["T2440", "the mass file Outline", "Outline", "unit lines", "mass item", "label"],
  ["T2442", "the mass row-label hover", "hover", "label", "mass, location and inertia"],
  ["T2445", "the mass parameter completion", "completion", "start of a line", "`Lunit`", "`g`", "`rho`", "not set"],
  ["T2447", "the mass short-row quick fix", "row", "mass, x, y and z", "quick fix", "zeros"],
  ["T2450", "the mass parameter-value hover", "hover", "parameter line's value", "`1 Lunit = 0.3048 m`"],
  ["T2453", "the mass repeated-parameter fix", "parameter set twice", "marked", "quick fix", "removes"],
  ["T2456", "the mass factor-line rows", "hover", "`*` or `+` line", "rows it applies to"],
  ["T2458", "the mass factor-line row count", "line ends with how many rows"],
  ["T2460", "the mass folding", "`*` line", "folds", "comment lines"],
  ["T2463", "the mass row definition", "Go to Definition", "row", "`*` and `+` lines"],
  ["T2465", "the mass factor-line references", "Find All References", "`*` or `+` line", "rows"],
  ["T2467", "the run control definition", "Go to Definition", "control name", "constraint line", "`CONTROL`"],
  [
    "T2470",
    "the control references into the run file",
    "Find All References",
    "`CONTROL` name",
    "`.avl`",
    "constraint lines",
  ],
  ["T2472", "the control rename", "Rename Symbol", "control name", "`CONTROL`", "`.run`", "columns"],
  ["T2475", "the design rename", "`DESIGN` name", "renames", "groups"],
  ["T2477", "the sweep path rename", "`path`", "renames", "control or design", "sweep file"],
  ["T2480", "the run control references", "Find All References", "control name in a constraint line", "both"],
  ["T2482", "the run control highlights", "cursor", "highlights", "file's other lines"],
  ["T2484", "the avl variable highlights", "`.avl`", "cursor", "`CONTROL` or `DESIGN` name", "highlights"],
  ["T2486", "the mass highlights", "cursor", "label", "highlights", "rows", "`*` or `+` line"],
  ["T2488", "the mass label rename", "Rename Symbol on a label", "every row"],
  ["T2490", "the run title rename", "`Run case N:` title", "renames", "40 bytes"],
  ["T2492", "the run copy-case action", "code action", "`Run case N:`", "copies", "new case"],
  ["T2495", "the run remove-case action", "removes the case", "later cases down"],
  ["T2498", "the run move-case actions", "move the case up or down"],
  ["T2500", "the run reset-constraint action", "code action", "constraint line", "resets", "default"],
  ["T2503", "the run starting-value note", "value", "AVL starts a new run case with", "says"],
  ["T2505", "the run parameter reset", "new run case", "code action", "sets the value back"],
  ["T2508", "the run unit hints", "unit", "hint", "`Lunit` after `X_cg`"],
  ["T2510", "the run unit quick fix", "quick fix", "unit column"],
  ["T2512", "writing all missing units", '"Write all missing units"', "source action"],
  ["T2514", "the mass SI hints", "SI units", "hint", "`= 0.3048 m`"],
  ["T2518", "the mass SI hover and scaled labels", "hovering a table number", "SI units"],
  ["T2518", "the scaled labels", "`Munit` and `Lunit`", "scaled", "`*` and `+` lines"],
  ["T2521", "the mass Outline's units", "label", "mass and location", "file's units"],
  ["T2521", "the kept values", "hover", "keeps", "column"],
  ["T2524", "the mass total SI tooltip", "total's tooltip", "CG", "inertia", "SI units"],
  ["T2526", "the run parameter SI values", "`.mass`", "`ft`", "`slug`", "SI units", "value"],
  ["T2529", "the run SI hints", "hint", "end of the line", "`= 19.6717 m/s`"],
  ["T2532", "the mass g and rho SI hints", "`g` and `rho` lines", "SI units"],
  ["T2535", "the mass unit-name completion", "unit names", "`slug`", "size in SI units"],
  ["T2537", "the mass unit mix-up note", "`Lunit = 0.3048 ft`", "note", "quick fixes", "`1 ft`", "`0.3048 m`"],
  ["T2540", "the run unit rewrite fix", "different unit", "quick fix", "rewrites"],
  ["T2543", "writing AVL's units everywhere", '"Write AVL 3.52\'s units everywhere"', "source action"],
  ["T2545", "the run differing-unit marks", "`.mass`", "Problems", "differing unit", "information"],
  ["T2549", "unprintable unit bytes", "unprintable bytes", "unit"],
  ["T2589", "the trim targets", "`path`", "trim targets", "`CL`", "`CY`", "`Cn`"],
  ["T3074", "the flap lines of a control rename", "renames", "flap lines", "`.polars`"],
  ["T3298", "the button for a case by itself", "**Take this case by itself**"],
  ["T3298", "the button for each case by itself", "**Take each case by itself**"],
  ["T3303", "the ring between the rows", "dashed", "parabola", "row"],
  [
    "T3240",
    "the table of the air's apparent mass",
    "Show Apparent Mass",
    "each surface's share",
    "volar mass --apparent --by-surface",
  ],
  ["T3960", "the sweep form's load factor", "load factor", "pull-up", "what the run case lacks", "no longer offer"],
];

/** The README's paragraphs, points and table rows, each on one line. */
function points(readme: string): string[] {
  return readme
    .split(/\n\s*\n/)
    .flatMap((block) => block.split(/\n(?=\s*(?:[-*]|\d+\.) |\|)/))
    .map((point) => point.replace(/\s+/g, " "));
}

/** The points that hold every one of `words`. */
function pointsWith(all: string[], words: string[]): string[] {
  const holds = (point: string, word: string) =>
    point.includes(word) || point.includes(word[0].toUpperCase() + word.slice(1));
  return all.filter((point) => words.every((word) => holds(point, word)));
}

// T3535 (Kaishi's yes, 2026-12-31): the page may word a feature as it likes,
// in one place. Until then 98 tests held its sentences word for word.
test("T3535: README describes every feature by its own words", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const all = points(readme);
  const missing: string[] = [];
  for (const [task, what, ...words] of FEATURES) {
    const at = pointsWith(all, words);
    if (at.length === 0) {
      const none = words.filter((word) => pointsWith(all, [word]).length === 0);
      const why = none.length > 0 ? `nowhere: ${none.join(", ")}` : "not in one point";
      missing.push(`${task}, ${what}: ${words.join(", ")} (${why})`);
    }
    // Words that stand together all over the page would find any sentence.
    assert.ok(at.length <= 2, `${task}, ${what}: its words are in ${at.length} points`);
  }
  assert.deepStrictEqual(missing, []);
  assert.strictEqual(FEATURES.length, 107);
});

test("T3535: a feature's words count in one point only, a capital aside", () => {
  const page =
    "Hovering a `case`\nnumber names it.\n\n- A quick fix\n  writes it.\n- Hover twice.\n\n| hover | fix |\n| a | b |\n";
  const all = points(page);
  assert.deepStrictEqual(all, [
    "Hovering a `case` number names it.",
    "- A quick fix writes it.",
    "- Hover twice.",
    "| hover | fix |",
    "| a | b | ",
  ]);
  const count = (...words: string[]) => pointsWith(all, words).length;
  assert.deepStrictEqual(
    [
      count("hover"),
      count("hover", "`case` number"),
      count("hover", "quick fix"),
      count("Quick fix"),
      count("case", "names"),
    ],
    [3, 1, 0, 0, 1],
  );
});
