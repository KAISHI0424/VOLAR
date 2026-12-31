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
  const readme = unix(path.join(ROOT, "README.md"));
  assert.match(readme, /a Mach\n {2}value outside 0 <= Mach < 1 with the points that take it/);
});

// T2221: the README names the Mach warning's quick fix.
test("T2221: README names the Mach quick fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  assert.match(readme, /and the Mach\n {2}warning's removes those values from a `values` list\./);
});

// T2268: the README names the Mach values hover (T2235).
test("T2268: README names the Mach values hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  assert.match(
    readme,
    /Hovering a Mach\n {2}parameter's `values` line names the subsonic range and the values\n {2}outside it;/,
  );
});

// T2272: the README names the angle and rate hovers (T2270, T2271).
test("T2272: README names the angle and rate hovers", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "hovering an alpha, beta, pb2V, qc2V or rb2V parameter's `values` (or `start`) line gives its meaning, unit and smallest and largest value",
    ),
  );
});

// T2276: the README names the CDo, control and design-variable hovers.
test("T2276: README names the CDo, control and design hovers", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "and so does hovering a CDo parameter's (naming a negative CDo) or a control's or design variable's of the model.",
    ),
  );
});

// T2281: the README names the sweep path completion (T2280).
test("T2281: README names the sweep path completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes('Inside a parameter\'s `path = "..."`, completion offers every name it may take'));
});

// T2286: the README names the derived, sensitivity and column completions
// and the column hover (T2282-T2285).
test("T2286: README names the other sweep completions", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "a `[[derived]]` path and an `[output]` sensitivities item offer the model paths, and a columns item the known columns, whose meaning hovering an item also shows.",
    ),
  );
});

// T2290: the README names the key, sampling and category/class completions.
test("T2290: README names the key and value completions", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      'At the start of a line, completion offers the table\'s keys it doesn\'t hold yet, and inside `sampling = "`, `hq_category = "` and `hq_class = "` the names they take, each with its meaning.',
    ),
  );
});

// T2293: the README names the key and table-header hovers (T2291, T2292).
test("T2293: README names the key and header hovers", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("Hovering a key or a table header says what it sets or holds,"));
});

// T2296: the README names the misspelt key and table quick fixes.
test("T2296: README names the key and table quick fixes", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("a misspelt key or table name gets a quick fix to the nearest one the file accepts."));
});

// T2298: the README names the sweep file outline (T2297).
test("T2298: README names the sweep outline", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("The Outline view lists the file's tables, each parameter and derived value by its path;"));
});

// T2301: the README names the sweep file folding and file links.
test("T2301: README names the sweep folding and links", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("each table folds, and the model, mass, run and CSV names open their files with Ctrl+click"));
});

// T2304: the README names the file-name completion (T2302, T2303).
test("T2304: README names the file-name completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      'Inside `model = "`, `mass = "` and `run = "`, completion offers the files of that kind in the sweep file\'s folder and the folders just below it',
    ),
  );
});

// T2307: the README names the hovers on the model, mass and run names (T2305, T2306).
test("T2307: README names the file-name hovers", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Hovering a model name shows the model's title and its surfaces and bodies, a mass name its units and items, and a run name its run cases.",
    ),
  );
});

// T2310: the README names the hover on the CSV name (T2309).
test("T2310: README names the CSV hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Hovering the `[output]` CSV name shows how many rows it holds, or that the sweep has not written it yet.",
    ),
  );
});

// T2312: the README names the CSV name completion (T2311).
test("T2312: README names the CSV completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Inside `csv = \"`, completion offers the sweep file's own name with `.csv`, then the CSV files beside it.",
    ),
  );
});

// T2314: the README names the quick fix for misspelt file names (T2313).
test("T2314: README names the file-name quick fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "A model, mass or run name whose file doesn't read gets a quick fix to the nearest names of that kind of file.",
    ),
  );
});

// T2319: the README says the model's companions come first (T2318).
test("T2319: README names the companion order", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "the sweep file's folder and the folders just below it, with the model's own mass and run files first.",
    ),
  );
});

// T2321: the README names the hover on the hq values (T2267).
test("T2321: README names the hq value hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("Hovering an `hq_category` or `hq_class` value shows what that MIL-F-8785C category or class covers"),
  );
});

// T2323: the README names the hover on the sampling value (T2322).
test("T2323: README names the sampling hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("category or class covers, and hovering a `sampling` value what that sampling does."));
});

// T2325: the README names the count hints (T2324).
test("T2325: README names the count hints", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Hints after the `[sweep]` header and each `[[parameter]]` header count the sweep's points and the parameter's values",
    ),
  );
});

// T2329: the README names the count hints' tooltips (T2327, T2328).
test("T2329: README names the count hint tooltips", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("their tooltips show how the points come about and the first values."));
});

// T2331: the README names the derived value hint (T2330).
test("T2331: README names the derived value hint", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("A `[[derived]]` header shows its value at the sweep's first point"));
});

// T2333: the README names the derived range tooltip (T2332).
test("T2333: README names the derived range tooltip", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("its value at the sweep's first point, and its tooltip the range over all points."));
});

// T2336: the README names the hovers on the number and switch values (T2335).
test("T2336: README names the number value hovers", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("Hovering a `samples`, `seed`, `max_points` or `fast` value says what it does in this sweep"),
  );
});

// T2339: the README names the run case hover and completion (T2337, T2338).
test("T2339: README names the run case hover and completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "hovering the `case` number names that run case's title; completion after `case =` lists the run cases",
    ),
  );
});

// T2344: the README says the Case note uses the CLI's words (T2342, T2343).
test("T2344: README names the run case note's words", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      'A run case the run file does not have gets a note under **Run case** in the words of `volar sweep` and of the text editor\'s error on the `case` line, such as "run case 9: does not exist (7 read)".',
    ),
  );
});

// T2349: the README says the run case words name the trim (T2347, T2348).
test("T2349: README names the trim in run case words", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("Each names the variables the case trims, as the form's title line does for the base case"));
});

// T2351: the README names the trimmed path hover (T2350).
test("T2351: README names the trimmed path hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "hovering a parameter path the base case trims says the sweep sets it directly at each point, dropping that trim",
    ),
  );
});

// T2353: the README names the trim note in the Problems view (T2352).
test("T2353: README names the trim note", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("dropping that trim, and the Problems view lists it as information."));
});

// T2375: the README names the run case title hint (T2374).
test("T2375: README names the case title hint", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("The `case = N` line shows that run case's title when the run file has it"));
});

// T2377: the README names the model title hint (T2376).
test("T2377: README names the model title hint", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("and the `model` line the model's title when it reads."));
});

// T2379: the README names the mass and run count hints (T2378).
test("T2379: README names the mass and run count hints", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("The `mass` and `run` lines count the mass items and run cases of the file they name"));
});

// T2386: the README says the hints follow the files on disk (T2383-T2385).
test("T2386: README says sweep hints follow the files on disk", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Hints and error marks follow changes to the model, mass and run files on disk, also for a sweep file outside the workspace",
    ),
  );
});

// T2389: the README says the form and the tree follow the files too (T2387, T2388).
test("T2389: README says the form and the tree follow the files on disk", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("; so do the sweep editor form and the VOLAR Model tree's Sweeps node."));
});

// T2392: the README names the watched airfoil and body files (T2391).
test("T2392: README names the watched .dat files", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("Error marks in `.avl` files follow their airfoil and body files (`.dat`) on disk the same way."),
  );
});

// T2394: the README says the 3D view follows the .dat files (T2393).
test("T2394: README says the 3D view follows airfoil and body files", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("The view redraws as you edit, and when the model's airfoil or body files (`.dat`) change on disk."),
  );
});

// T2396: the README names the AFILE/BFILE name hover (T2395).
test("T2396: README names the airfoil file hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "hovering the file name under `AFILE` or `BFILE` in an `.avl` file shows the shape's name (the file's first line) and how many points it holds, or why the file can't be read.",
    ),
  );
});

// T2398: the README names the .dat completion (T2397).
test("T2398: README names the .dat file completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "On the line under `AFILE` or `BFILE`, completion lists the `.dat` files beside the `.avl` file and one folder down",
    ),
  );
});

// T2400: the README names the AFILE/BFILE quick fix (T2399).
test("T2400: README names the airfoil file quick fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("and a name whose file is missing gets a quick fix to the nearest one."));
});

// T2549: the README names unprintable unit bytes (T2548).
test("T2549: README names unprintable unit bytes", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("as does a value followed by unprintable bytes where the unit goes."));
});

// T2545: the README names the .run differing-unit marks (T2544).
test("T2545: README names the run differing-unit marks", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("With a `.mass` file beside it, the Problems view lists each differing unit as information."),
  );
});

// T2543: the README names "Write AVL 3.52's units everywhere" (T2542).
test("T2543: README names writing AVL's units everywhere", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes(`the source action "Write AVL 3.52's units everywhere" fixes both kinds at once.`));
});

// T2540: the README names the .run unit rewrite quick fix (T2539).
test("T2540: README names the run unit rewrite fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("A line naming a different unit than AVL writes gets a quick fix that rewrites the unit"));
});

// T2537: the README names the mass unit mix-up note (T2536).
test("T2537: README names the mass unit mix-up note", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("(`Lunit = 0.3048 ft`) gets a note, with quick fixes that write `1 ft` or `0.3048 m`."));
});

// T2535: the README names the mass unit-name completion (T2534).
test("T2535: README names the mass unit-name completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "After a unit line's number it offers unit names (`m`, `ft`, `slug`, ...), each with its size in SI units.",
    ),
  );
});

// T2532: the README names the mass g and rho SI hints (T2531).
test("T2532: README names the mass g and rho SI hints", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("The `g` and `rho` lines end with their values in SI units."));
});

// T2529: the README names the .run SI-value hints (T2528).
test("T2529: README names the run SI hints", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("and so does a hint at the end of the line (`= 19.6717 m/s`)."));
});

// T2526: the README names the SI values on the .run parameter hover (T2525).
test("T2526: README names the run parameter SI values", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("When the `.mass` file names `ft`, `slug`, ..., it gives the value in SI units"));
});

// T2524: the README names the SI values on the mass total tooltip (T2523).
test("T2524: README names the mass total SI tooltip", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("the total's tooltip gives the total, CG and inertia in SI units too."));
});

// T2521: the README names the mass Outline units (T2519) and the first row's value (T2520).
test("T2521: README names the mass Outline units and kept values", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("label, with its mass and location in the file's units, and hovering"));
  assert.ok(text.includes("The hover also gives what the first of those rows keeps in that column."));
});

// T2518: the README names the mass row SI hover (T2516) and the scaled label hover (T2517).
test("T2518: README names the mass SI hover and scaled labels", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("In such a file, hovering a table number also gives it in SI units"));
  assert.ok(text.includes("after the `*` and `+` lines, scaled by `Munit` and `Lunit`."));
});

// T2514: the README names the .mass SI hints (T2513).
test("T2514: README names the mass SI hints", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("shows its value in SI units as a hint, such as `= 0.3048 m`."));
});

// T2512: the README names the "Write all missing units" source action (T2511).
test("T2512: README names writing all missing units", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes('the source action "Write all missing units" writes every one in the file.'));
});

// T2510: the README names the .run missing-unit quick fix (T2509).
test("T2510: README names the run unit quick fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("A quick fix writes it in AVL's unit column"));
});

// T2508: the README names the .run unit hints (T2432).
test("T2508: README names the run unit hints", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("shows that unit as a hint (`Lunit` after `X_cg`, `Y_cg` and `Z_cg`)"));
});

// T2505: the README names the .run parameter reset action (T2504).
test("T2505: README names the run parameter reset", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("starts a new run case with, and a code action sets the value back to it."));
});

// T2503: the README names the .run starting-value note (T2502).
test("T2503: README names the run starting-value note", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("It also says when the value is the one AVL starts a new run case with"));
});

// T2500: the README names the .run reset-constraint action (T2499).
test("T2500: README names the run reset-constraint action", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "- A code action on a constraint line resets it to AVL's default for a new run case, the variable constrained to itself at 0.",
    ),
  );
});

// T2498: the README names the .run move-case actions (T2497).
test("T2498: README names the run move-case actions", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("Two more move the case up or down one place, keeping the numbers in order."));
});

// T2495: the README names the .run remove-case action (T2494).
test("T2495: README names the run remove-case action", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("and another removes the case, numbering the later cases down by one."));
});

// T2492: the README names the .run copy-case action (T2491).
test("T2492: README names the run copy-case action", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "- A code action on a `Run case N:` line copies that case to a new case, numbered after the last one, at the end of the file",
    ),
  );
});

// T2490: the README names the .run title rename (T2489).
test("T2490: README names the run title rename", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("On a `Run case N:` title it renames that title, refusing one longer than the 40 bytes AVL reads."),
  );
});

// T2488: the README names the .mass label rename (T2487).
test("T2488: README names the mass label rename", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("Rename Symbol on a label renames it on every row with that label."));
});

// T2486: the README names the .mass highlights (T2485).
test("T2486: README names the mass highlights", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "- The cursor on a row's `!` label highlights the rows with the same label, and on a `*` or `+` line it highlights the rows that line applies to.",
    ),
  );
});

// T2484: the README names the .avl CONTROL/DESIGN highlights (T2483).
test("T2484: README names the avl variable highlights", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "In the `.avl` file the cursor on a `CONTROL` or `DESIGN` name highlights that variable's other lines.",
    ),
  );
});

// T2482: the README names the .run control-name highlights (T2481).
test("T2482: README names the run control highlights", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("lists both, and the cursor on it highlights the file's other lines naming it."));
});

// T2480: the README names Find All References from a .run control name (T2479).
test("T2480: README names the run control references", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("Find All References on the control name in a constraint line lists both"));
});

// T2477: the README names Rename Symbol from a sweep path (T2476).
test("T2477: README names the sweep path rename", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "On a sweep file's `path` value it renames the control or design in the model and in every `path` of the sweep file.",
    ),
  );
});

// T2475: the README names Rename Symbol on DESIGN names (T2474).
test("T2475: README names the design rename", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "On a `DESIGN` name it renames that design's lines, unless the new name would change how AVL groups them.",
    ),
  );
});

// T2472: the README names renaming a control across both files (T2471).
test("T2472: README names the control rename", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "- Rename Symbol on a control name, in either file, renames it in the `.avl` file's `CONTROL` lines and the `.run` file's constraint lines, keeping the `.run` columns.",
    ),
  );
});

// T3303: the README says what the dashed ring in a sweep's plot is.
test("T3303: README names the ring between the rows", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8");
  assert.match(
    readme.replace(/\s+/g, " "),
    /a dashed one where the parabola through that row and the two beside it turns/,
  );
});

// T3298: the README names the buttons for cases that another one spoils.
test("T3298: README names the buttons for a case by itself", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8");
  assert.ok(readme.includes("**Take each case by itself**") && readme.includes("**Take this case by itself**"));
});

// T3074: the README names the side file's flap lines, which follow a rename.
test("T3074: README names the flap lines of a control rename", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  assert.match(readme.replace(/\s+/g, " "), /flap lines of the `\.polars` file beside them follow/);
});

// T2470: the README names the .avl CONTROL references into the .run file (T2469).
test("T2470: README names the control references into the run file", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("and Find All References on a `CONTROL` name in the `.avl` file lists those constraint lines too."),
  );
});

// T2467: the README names Go to Definition from a .run control name (T2466).
test("T2467: README names the run control definition", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "- Go to Definition on a control name in a constraint line jumps to its `CONTROL` lines in the `.avl` file",
    ),
  );
});

// T2465: the README names Find All References from a * or + line (T2464).
test("T2465: README names the mass factor-line references", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("apply to it, and Find All References on a `*` or `+` line lists its rows."));
});

// T2463: the README names Go to Definition from a .mass row (T2462).
test("T2463: README names the mass row definition", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("- Go to Definition on a row jumps to the `*` and `+` lines that apply to it"));
});

// T2460: the README names the .mass folding (T2459).
test("T2460: README names the mass folding", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("- Each `*` line folds with the rows it applies to, and runs of comment lines fold too."));
});

// T2458: the README names the * and + row-count hint (T2457).
test("T2458: README names the mass factor-line row count", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("rows it applies to, and each such line ends with how many rows that is."));
});

// T2456: the README names the rows a * or + line's hover lists (T2455).
test("T2456: README names the mass factor-line rows", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("- Hovering a number on a `*` or `+` line names the rows it applies to"));
});

// T2453: the README names the .mass repeated-parameter link and fix (T2451, T2452).
test("T2453: README names the mass repeated-parameter fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "A parameter set twice is marked on the later line, with a link to the earlier one and a quick fix that removes the line AVL drops.",
    ),
  );
});

// T2450: the README names the .mass parameter-value hover (T2449).
test("T2450: README names the mass parameter-value hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("Hovering a parameter line's value says it as AVL reads it, such as `1 Lunit = 0.3048 m`."));
});

// T2447: the README names the .mass short-row quick fix (T2446).
test("T2447: README names the mass short-row quick fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "A row that gives only some of mass, x, y and z gets a quick fix that writes the zeros AVL reads for the rest, before the `!` label.",
    ),
  );
});

// T2445: the README names the .mass parameter-line completion (T2444).
test("T2445: README names the mass parameter completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Completion at the start of a line offers the unit and parameter lines (`Lunit`, `Munit`, `Tunit`, `g`, `rho`) the file does not set yet.",
    ),
  );
});

// T2442: the README names the .mass row-label hover (T2441).
test("T2442: README names the mass row-label hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("and hovering that label gives the item's mass, location and inertia after the `*` and `+` lines"),
  );
});

// T2440: the README names the .mass Outline (T2439).
test("T2440: README names the mass file Outline", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("The Outline view lists the unit lines and each mass item by its `!` label"));
});

// T2433: the README names the note on a mass or run file that is not the model's own (T2320).
test("T2433: README names the sweep companion note", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "A `mass` or `run` name that is not the model's own file, while that one exists beside it, gets a note saying which one `volar sweep` reads.",
    ),
  );
});

// T2431: the README names the .run Outline and folding (T2429, T2430).
test("T2431: README names the run file Outline and folding", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "- The Outline view lists each run case with its constraint and parameter lines, and each run case folds.",
    ),
  );
});

// T2427: the README names the .run marks and their quick fix (T2424-T2426).
test("T2427: README names the run file marks and quick fix", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Lines AVL would skip or stop on are marked in `volar check`'s words, and an unknown variable or constraint name gets a quick fix to the nearest one; the marks follow changes to the `.avl` file on disk.",
    ),
  );
});

// T2423: the README names the .run constraint completion (T2422).
test("T2423: README names the run constraint completion", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Between a constraint line's `->` and `=`, completion offers AVL's constraint names and the model's controls",
    ),
  );
});

// T2420: the README names the .run parameter-line hover (T2419).
test("T2420: README names the run parameter-line hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Hovering a parameter's name (`velocity`, `CDo`, `X_cg`, ...) says what it is and its unit with the `.mass` file beside it, and when the line says another unit",
    ),
  );
});

// T2418: the README names the .run constraint-line hover (T2417).
test("T2418: README names the run constraint-line hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Hovering a constraint line (`alpha -> CL = 0.5`) says what the variable is and whether the case sets it directly or drives it until the constraint reaches the value.",
    ),
  );
});

// T2416: the README names the .run trim-count hints (T2415).
test("T2416: README names the run case trim counts", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("and each such line ends with how many variables the case trims."));
});

// T2414: the README names the .run header hover (T2413).
test("T2414: README names the run case header hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "**Run files:** - Hovering a `Run case N:` line of a `.run` file lists the variables that case trims, each with its constraint and target, read with the `.avl` file of the same name beside it",
    ),
  );
});

// T2412: the README names the derived units on the unit-line hover (T2411).
test("T2412: README names the mass unit-line hover", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "Hovering a `Lunit`, `Munit` or `Tunit` line lists the units AVL derives from them (force, area, velocity, acceleration, inertia and density)",
    ),
  );
});

// T2410: the README names the mass total hint (T2409).
test("T2410: README names the mass total hint", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "**Mass files:** - The last row of a `.mass` file's table shows the total mass and the CG in the file's units, as AVL sums them, with the inertia about the CG on its tooltip",
    ),
  );
});

// T2406: the README names the AFILE/BFILE link tooltips (T2405).
test("T2406: README names the shape link tooltips", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("shows the shape's name and point count after it, and on its link's tooltip."));
});

// T2404: the README names the link tooltips (T2403).
test("T2404: README names the sweep link tooltips", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes("open their files with Ctrl+click; the link's tooltip says what the file holds, as the hover does."),
  );
});

// T2402: the README names the shape hint (T2401).
test("T2402: README names the airfoil shape hint", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(text.includes("A file name that reads shows the shape's name and point count after it"));
});

// T2366: the README names the other dropped-trim notes (T2354, T2363, T2365).
test("T2366: README names the dropped-trim notes", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\r\n/g, "\n");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "The form notes the same under that parameter's path, the Sweeps view's tooltip lists it, and `volar sweep --dry-run` prints it as a note.",
    ),
  );
});

// T2589: the README names the trim targets a sweep's path may take.
test("T2589: README names the trim targets", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8");
  const text = readme.replace(/\s+/g, " ");
  assert.ok(
    text.includes(
      "A parameter's `path` also offers the trim targets the base run case uses (`CL`, `CY`, `Cl`, `Cm`, `Cn`): sweeping one trims each point to that value.",
    ),
  );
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
