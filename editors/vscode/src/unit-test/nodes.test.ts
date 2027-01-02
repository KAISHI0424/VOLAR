// T506: the model tree's nodes for the server's answers on AVL samples
// (the `volar/model` snapshots of crates/volar-lsp/tests/model/).

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import type { Model, RunCases } from "../tree/model";
import { clTarget, constraintSummary } from "../commands/report";
import {
  badgeCount,
  buildNodes,
  flatTooltip,
  caseApart,
  cantTrim,
  caseDescription,
  caseTooltip,
  titleApart,
  resultNodes,
  runCasesNode,
  runFileOf,
  imageOf,
  runSummary,
  failedRun,
  sameFile,
  type Node,
} from "../tree/nodes";

const SNAPS = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "model");

const RUN_SNAPS = path.resolve(SNAPS, "..", "runcases");

function loadRunCases(name: string): RunCases {
  return JSON.parse(fs.readFileSync(path.join(RUN_SNAPS, `${name}.json`), "utf8")) as RunCases;
}

function load(name: string): Model {
  return JSON.parse(fs.readFileSync(path.join(SNAPS, `${name}.json`), "utf8")) as Model;
}

/** One line per node: indent, label, description, icon, line. */
function dump(nodes: readonly Node[], depth = 0): string {
  return nodes
    .map(
      (n) =>
        `${"  ".repeat(depth)}${n.label}` +
        (n.description === undefined ? "" : ` [${n.description}]`) +
        ` <${n.icon}${n.error === true ? "!" : ""}>` +
        (n.line === undefined ? "" : ` @${n.line}`) +
        "\n" +
        dump(n.children, depth + 1),
    )
    .join("");
}

test("vanilla tree, exact", () => {
  const m = load("vanilla.avl");
  assert.strictEqual(
    dump(buildNodes(m)),
    `Plane Vanilla [Mach 0, Sref 9] <settings-gear> @0
Surfaces (3) <symbol-class>
  Wing [Nchord 8, Nspan 12] <symbol-class> @12
    Section 1 [y 0., chord 1.0] <symbol-property> @23
      flap [control] <symbol-event> @31
      aileron [control] <symbol-event> @34
    Section 2 [y 5.0, chord 0.6] <symbol-property> @40
      flap [control] <symbol-event> @48
      aileron [control] <symbol-event> @51
  H-stab [Nchord 6, Nspan 6] <symbol-class> @57
    Section 1 [y 0.0, chord 0.7] <symbol-property> @69
      elevator [control] <symbol-event> @74
    Section 2 [y 1.25, chord 0.42] <symbol-property> @77
      elevator [control] <symbol-event> @82
  V-stab [Nchord 6, Nspan 5] <symbol-class> @86
    Section 1 [y 0., chord 0.7] <symbol-property> @93
      rudder [control] <symbol-event> @98
    Section 2 [y 0., chord 0.42] <symbol-property> @101
      rudder [control] <symbol-event> @106
Bodies (0) <symbol-struct>
Controls (4) <symbol-event>
  flap [2 sections] <symbol-event> @31
    Wing, section 1 <symbol-property> @31
    Wing, section 2 <symbol-property> @48
  aileron [2 sections] <symbol-event> @34
    Wing, section 1 <symbol-property> @34
    Wing, section 2 <symbol-property> @51
  elevator [2 sections] <symbol-event> @74
    H-stab, section 1 <symbol-property> @74
    H-stab, section 2 <symbol-property> @82
  rudder [2 sections] <symbol-event> @98
    V-stab, section 1 <symbol-property> @98
    V-stab, section 2 <symbol-property> @106
Design variables (0) <symbol-constant>
`,
  );
  assert.strictEqual(badgeCount(m), 0);
});

test("bodies and design variables appear", () => {
  const bd = dump(buildNodes(load("bd.avl")));
  assert.match(bd, /^Bodies \(1\) <symbol-struct>\n {2}Fuse pod \[Nbody 12\] <symbol-struct> @10$/m);
  const des = buildNodes(load("testdes.avl"));
  const designs = des.find((n) => n.id === "designs");
  assert.ok(designs);
  assert.deepStrictEqual(
    designs.children.map((d) => d.label),
    ["Des1", "Des2", "Des3", "Des4", "Des5"],
  );
});

test("node ids are unique", () => {
  for (const name of ["vanilla.avl", "bd.avl", "testdes.avl"]) {
    const ids: string[] = [];
    const walk = (ns: readonly Node[]) => ns.forEach((n) => (ids.push(n.id), walk(n.children)));
    walk(buildNodes(load(name)));
    assert.strictEqual(new Set(ids).size, ids.length, name);
  }
});

test("an error shows on the configuration node and the badge", () => {
  const m: Model = {
    ...load("vanilla.avl"),
    status: "error",
    error: { line: 7, column: 3, message: "expected a number, found 'x'" },
    warnings: 0,
    header: null,
    summary: null,
  };
  const [config] = buildNodes(m);
  assert.strictEqual(config.label, "Plane Vanilla");
  assert.strictEqual(config.description, "error, line 8");
  assert.strictEqual(config.tooltip, "expected a number, found 'x'");
  assert.strictEqual(config.icon, "error");
  assert.strictEqual(config.error, true);
  assert.strictEqual(config.line, 7);
  assert.strictEqual(badgeCount(m), 1);
});

test("warnings show on the configuration node and the badge", () => {
  const m: Model = { ...load("vanilla.avl"), warnings: 2 };
  const [config] = buildNodes(m);
  assert.strictEqual(config.description, "Mach 0, Sref 9, 2 warnings");
  assert.strictEqual(config.icon, "warning");
  assert.strictEqual(badgeCount(m), 2);
  assert.strictEqual(buildNodes({ ...m, warnings: 1 })[0].description, "Mach 0, Sref 9, 1 warning");
});

// T119: the run-case nodes for the `volar/runCases` snapshots of
// crates/volar-lsp/tests/runcases/.
const runDump = (n: Node) => dump([n]) + n.children.map((c) => `${c.id} runs ${c.runCase}`).join("\n");

test("vanilla run cases, exact", () => {
  assert.strictEqual(
    runDump(runCasesNode(loadRunCases("vanilla"))),
    `Run cases (5) [vanilla.run] <run-all>
  Case 1 [beta 0, trims alpha (CL 1.16647), aileron, elevator, rudder] <debug-alt>
  Case 2 [beta 5, trims alpha (CL 1.16647), aileron, elevator, rudder] <debug-alt>
  Case 3 [beta 10, trims alpha (CL 1.16647), aileron, elevator, rudder] <debug-alt>
  Case 4 [beta 15, trims alpha (CL 1.16647), aileron, elevator, rudder] <debug-alt>
  Case 5 [beta 20, trims alpha (CL 1.16647), aileron, elevator, rudder] <debug-alt>
runcase/1 runs 1
runcase/2 runs 2
runcase/3 runs 3
runcase/4 runs 4
runcase/5 runs 5`,
  );
});

test("bd, b737 and testdes run cases, exact", () => {
  const bd = runCasesNode(loadRunCases("bd"));
  assert.deepStrictEqual(
    bd.children.map((c) => `${c.label} | ${c.description}`),
    [0, 10, 20, 30, 40, 50, 60].map(
      (deg, i) => `Case ${i + 1}: ${deg} deg. bank | trims alpha (CL 0.7), beta, elevator, rudder`,
    ),
  );
  assert.strictEqual(
    runDump(runCasesNode(loadRunCases("b737"))),
    `Run cases (1) [b737.run] <run-all>
  Case 1 [trims alpha (CL 0.544438), elevator] <debug-alt>
runcase/1 runs 1`,
  );
  // No .run file: AVL's one default case, untrimmed.
  const t = runCasesNode(loadRunCases("testdes"));
  assert.strictEqual(
    runDump(t),
    `Run cases (1) [AVL's default case] <run-all>
  Case 1 [untrimmed] <play>
runcase/1 runs 1`,
  );
  assert.strictEqual(t.tooltip, "No .run file beside the .avl file: AVL's one default case.");
});

test("run cases come last in the tree, only when given", () => {
  const m = load("vanilla.avl");
  assert.strictEqual(buildNodes(m).length, 5);
  const nodes = buildNodes(m, loadRunCases("vanilla"));
  assert.deepStrictEqual(
    nodes.map((n) => n.id),
    ["config", "surfaces", "bodies", "controls", "designs", "runcases"],
  );
  // Only run-case nodes run a case; the others jump to a line.
  const all = (ns: readonly Node[]): Node[] => ns.flatMap((n) => [n, ...all(n.children)]);
  const runs = all(nodes).filter((n) => n.runCase !== undefined);
  assert.deepStrictEqual(
    runs.map((n) => n.id),
    ["runcase/1", "runcase/2", "runcase/3", "runcase/4", "runcase/5"],
  );
  assert.ok(runs.every((n) => n.line === undefined));
});

test("a run-case error shows on the node, with no children", () => {
  const n = runCasesNode({
    schema: 1,
    run: "/x/v.run",
    cases: [],
    error: "/x/v.run:5: a blank value or run-case index",
  });
  assert.strictEqual(runDump(n), "Run cases [error] <error!>\n");
  assert.strictEqual(n.tooltip, "/x/v.run:5: a blank value or run-case index");
  // A titled case, and a Windows path for the file name.
  const w = runCasesNode({
    schema: 1,
    run: "C:\\dev\\VOLAR\\a.run",
    cases: [{ number: 2, title: "Cruise", trim: [] }],
    error: null,
  });
  assert.strictEqual(w.description, "a.run");
  assert.strictEqual(w.children[0].label, "Case 2: Cruise");
  assert.strictEqual(w.children[0].description, "untrimmed");
});

// T136: the results nodes under a case that has run (vanilla case 1's
// strips: crates/volar-lsp/tests/run/vanilla-strips.json).
test("results nodes after a run of vanilla, exact", () => {
  const strips = JSON.parse(fs.readFileSync(path.resolve(SNAPS, "..", "run", "vanilla-strips.json"), "utf8"));
  const run = runSummary(strips);
  assert.ok(run);
  const nodes = resultNodes(1, run);
  assert.deepStrictEqual(
    nodes.map((n) => [n.id, n.label, n.description ?? "", n.results ?? n.command ?? ""]),
    [
      ["runcase/1/forces", "Forces", "", "Forces and moments (FT)"],
      ["runcase/1/derivatives", "Derivatives", "", "Stability derivatives (ST)"],
      ["runcase/1/strips", "Strips", "41 strips (18 in images)", "Strips"],
      ["runcase/1/modes", "Modes", "eigenvalues", "volar.showModes"],
    ],
  );
  assert.strictEqual(nodes[3].commandCase, 1);
  assert.strictEqual(resultNodes(4, run)[3].commandCase, 4);
  assert.deepStrictEqual(
    nodes[2].children.map((n) => `${n.id} ${n.label} [${n.description}]`),
    [
      "runcase/1/strips/0 Wing [12 strips]",
      "runcase/1/strips/1 Wing (YDUP) [12 strips]",
      "runcase/1/strips/2 H-stab [6 strips]",
      "runcase/1/strips/3 H-stab (YDUP) [6 strips]",
      "runcase/1/strips/4 V-stab [5 strips]",
    ],
  );
  assert.deepStrictEqual(
    nodes[2].children[0].children.slice(0, 3).map((n) => `${n.id} ${n.label} [${n.description}]`),
    [
      "runcase/1/strips/0/0 Strip 1 [cl 1.3234]",
      "runcase/1/strips/0/1 Strip 2 [cl 1.2719]",
      "runcase/1/strips/0/2 Strip 3 [cl 1.2763]",
    ],
  );
  // T2877: the names and counts of AVL's FS listing of the same run, whose images carry a tooltip.
  const listing = fs.readFileSync(path.resolve(SNAPS, "../../../../reference/outputs/vanilla/probe/fsb-1.txt"), "utf8");
  const listed = [...listing.matchAll(/Surface # *\d+ +(.*\S) *\r?\n.*# Spanwise = *(\d+)/g)].map((m) => [
    m[1],
    `${m[2]} strips`,
  ]);
  assert.strictEqual(listed.length, 5);
  assert.deepStrictEqual(
    nodes[2].children.map((n) => [n.label, n.description]),
    listed,
  );
  assert.deepStrictEqual(
    nodes[2].children.map((n) => n.tooltip),
    [undefined, "YDUPLICATE image of Wing", undefined, "YDUPLICATE image of H-stab", undefined],
  );
  // An image follows its surface, cut at AVL's 40 characters; a surface that only has such a name is none.
  const long = "A wing whose title is as long as it gets";
  for (const [names, of] of [
    [
      ["W", "W (YDUP)", "W (YDUP)"],
      [undefined, "W", undefined],
    ],
    [
      ["W (YDUP)", "W", "T (YDUP)"],
      [undefined, undefined, undefined],
    ],
    [
      [long.slice(0, 37), `${long.slice(0, 37)} (Y`],
      [undefined, long.slice(0, 37)],
    ],
    [
      [long, long],
      [undefined, undefined],
    ],
  ] as const) {
    assert.deepStrictEqual(
      names.map((_, i) =>
        imageOf(
          names.map((name) => ({ name })),
          i,
        ),
      ),
      of,
    );
  }
  // T3113: a run that says which is an image is taken at its word.
  const told = [
    { name: "W", image_of: null },
    { name: "W (YDUP)", image_of: null },
    { name: "Port", image_of: 1 },
  ];
  assert.deepStrictEqual(
    told.map((_, i) => imageOf(told, i)),
    [undefined, undefined, "W (YDUP)"],
  );
  const cases = [{ surfaces: told.map((f) => ({ ...f, strips: [{ cl: 0 }] })) }];
  const summary = runSummary({ cases });
  assert.ok(summary);
  const node = resultNodes(1, summary)[2];
  assert.deepStrictEqual(
    [node.description, node.children[2].tooltip],
    ["3 strips (1 in images)", "YDUPLICATE image of W (YDUP)"],
  );
  // Only cases that ran have them; ids stay unique.
  const tree = runCasesNode(loadRunCases("vanilla"), new Map([[2, run]]));
  assert.deepStrictEqual(
    tree.children.map((c) => c.children.length),
    [0, 4, 0, 0, 0],
  );
  const all = (ns: readonly Node[]): Node[] => ns.flatMap((n) => [n, ...all(n.children)]);
  const ids = all([tree]).map((n) => n.id);
  assert.strictEqual(new Set(ids).size, ids.length);
  assert.strictEqual(runSummary(null), undefined);
  assert.strictEqual(runSummary({ cases: [{}] }), undefined);
  // T1843: a run without strips keeps its other results; bad strips are no run.
  const bare = runSummary({ cases: [{ totals: { CL: 0.5 } }] });
  assert.deepStrictEqual(bare, { CL: 0.5 });
  assert.deepStrictEqual(
    resultNodes(3, bare).map((n) => n.id),
    ["runcase/3/forces", "runcase/3/derivatives", "runcase/3/modes"],
  );
  assert.strictEqual(runSummary({ cases: [{ totals: {}, surfaces: 7 }] }), undefined);
});

// T1619: the .run file whose editor changes the tree's run cases.
test("the .run file beside an .avl file, and same-file checks", () => {
  assert.strictEqual(runFileOf("/a/b/vanilla.avl"), "/a/b/vanilla.run");
  assert.strictEqual(runFileOf("C:\\x\\b737.avl"), "C:\\x\\b737.run");
  // AVL's name: up to the first dot of the file name (not of the folder).
  assert.strictEqual(runFileOf("/a.b/plane.v2.avl"), "/a.b/plane.run");
  assert.strictEqual(runFileOf("/a/noext"), "/a/noext.run");
  assert.strictEqual(runFileOf("plane.avl"), "plane.run");
  assert.strictEqual(sameFile("d:\\x\\v.run", "D:\\x\\v.run", "win32"), true);
  assert.strictEqual(sameFile("/x/V.run", "/x/v.run", "linux"), false);
  assert.strictEqual(sameFile("/x/v.run", "/x/v.run", "darwin"), true);
});

// T1676: Compare with Case lists each case with what it trims, from the
// volar/runCases snapshots.
test("each run case's constraint summary", () => {
  const bd = loadRunCases("bd");
  assert.strictEqual(bd.cases.length, 7);
  for (const c of bd.cases) {
    assert.strictEqual(
      constraintSummary(c),
      "alpha → CL 0.7, beta → Cl roll mom 0, elevator → Cm pitchmom 0, rudder → Cn yaw mom 0",
    );
  }
  const vanilla = loadRunCases("vanilla");
  assert.strictEqual(
    constraintSummary(vanilla.cases[0]),
    "alpha → CL 1.16647, aileron → Cl roll mom 0, elevator → Cm pitchmom 0, rudder → Cn yaw mom 0",
  );
  const testdes = loadRunCases("testdes");
  assert.strictEqual(constraintSummary(testdes.cases[0]), "untrimmed");
  // An older server's answer without constraints.
  assert.strictEqual(constraintSummary({ trim: ["alpha", "elevator"] }), "trims alpha, elevator");
  assert.strictEqual(constraintSummary({ trim: [], constraints: [] }), "untrimmed");
  assert.strictEqual(
    constraintSummary({ trim: ["alpha"], constraints: [{ variable: "alpha", constraint: "CL", value: -0.25 }] }),
    "alpha → CL -0.25",
  );
});

// T1677: a run case node's tooltip lists its constraints, one per line.
test("run case tooltips", () => {
  const bd = runCasesNode(loadRunCases("bd"));
  assert.strictEqual(
    bd.children[0].tooltip,
    "Run case 1\nalpha → CL 0.7\nbeta → Cl roll mom 0\nelevator → Cm pitchmom 0\nrudder → Cn yaw mom 0\n" +
      "center of gravity: x 3.4\nlevel flight: CL 0.7 at velocity 5.64806 m/s",
  );
  // T1718: the level-flight line, last, for every bd case; vanilla (no .mass file) names AVL's units.
  assert.ok(bd.children.every((n) => /\nlevel flight: CL 0\.7 at velocity [0-9.]+ m\/s$/.test(n.tooltip ?? "")));
  assert.ok(
    runCasesNode(loadRunCases("vanilla")).children[0].tooltip?.endsWith(
      "\nlevel flight: CL 1.16647 at velocity 30.8633 Lunit/Tunit",
    ),
  );
  assert.strictEqual(bd.children.length, 7);
  assert.ok(bd.children.every((n, i) => n.tooltip?.startsWith(`Run case ${i + 1}\nalpha → CL 0.7\n`)));
  const testdes = runCasesNode(loadRunCases("testdes"));
  assert.strictEqual(testdes.children[0].tooltip, "Run case 1\nuntrimmed");
  assert.strictEqual(caseTooltip({ number: 2, title: "", trim: ["alpha"] }), "Run case 2\ntrims alpha");
  // No velocity (AVL's default case has no pair; a zero velocity says nothing): no level line.
  assert.strictEqual(
    caseTooltip({ number: 1, title: "", trim: [], level: { CL: 0, velocity: 0, velocityUnit: "m/s" } }),
    "Run case 1\nuntrimmed",
  );
  assert.strictEqual(
    caseTooltip({ number: 1, title: "", trim: [], level: { CL: 0.5, velocity: 20 } }),
    "Run case 1\nuntrimmed\nlevel flight: CL 0.5 at velocity 20",
  );
  // T3317: a center of gravity at 0 is one too.
  assert.strictEqual(
    caseTooltip({ number: 1, title: "", trim: [], xCg: 0 }),
    "Run case 1\nuntrimmed\ncenter of gravity: x 0",
  );
});

// T1678: a run case node's description names its CL target.
test("run case descriptions", () => {
  const bd = runCasesNode(loadRunCases("bd"));
  assert.ok(bd.children.every((n) => n.description === "trims alpha (CL 0.7), beta, elevator, rudder"));
  const vanilla = runCasesNode(loadRunCases("vanilla"));
  assert.strictEqual(vanilla.children[1].description, "beta 5, trims alpha (CL 1.16647), aileron, elevator, rudder");
  assert.strictEqual(runCasesNode(loadRunCases("testdes")).children[0].description, "untrimmed");
  // T2835: cases of one title and trims say what tells them apart, but not a CL target twice; equal cases say nothing.
  const apart = [
    { variable: "alpha", constraint: "CL", value: 0.5 },
    { variable: "elevator", constraint: "Cm  pitchmom", value: 0.1 },
    { variable: "flap", constraint: "flap", value: -12 },
  ];
  const c = { number: 1, title: "", trim: ["alpha", "elevator"], constraints: apart.slice(0, 2), apart };
  assert.strictEqual(caseDescription(c), "Cm pitchmom 0.1, flap -12, trims alpha (CL 0.5), elevator");
  assert.strictEqual(caseApart(c), "CL 0.5, Cm pitchmom 0.1, flap -12");
  assert.strictEqual(caseDescription({ number: 1, title: "", trim: [], apart: apart.slice(2) }), "flap -12, untrimmed");
  assert.strictEqual(caseApart({ apart: [] }), "");
  assert.strictEqual(caseApart({}), "");
  assert.strictEqual(titleApart("-unnamed-", "beta 5"), "-unnamed- (beta 5)");
  assert.strictEqual(titleApart("", "beta 5"), "beta 5");
  assert.strictEqual(titleApart("Cruise", ""), "Cruise");
  // Without constraints (an older server): the variables alone.
  assert.strictEqual(caseDescription({ number: 1, title: "", trim: ["alpha", "elevator"] }), "trims alpha, elevator");
});

// T3571: a case that no command can trim says why, wherever the cases are listed.
test("a run case that can't be trimmed", () => {
  const rc = loadRunCases("bd");
  const why = "`elevator` and `rudder` both hold `Cm pitchmom`";
  const [first, ...others] = rc.cases;
  const node = runCasesNode({ ...rc, cases: [{ ...first, cantTrim: why }, ...others] });
  assert.deepStrictEqual(
    node.children.slice(0, 2).map((n) => [n.description, n.icon]),
    [
      [`can't be trimmed: ${why}`, "warning"],
      ["trims alpha (CL 0.7), beta, elevator, rudder", "debug-alt"],
    ],
  );
  const lines = (n: Node) => (n.tooltip ?? "").split("\n");
  assert.deepStrictEqual(lines(node.children[0]).slice(0, 3), [
    "Run case 1",
    `can't be trimmed: ${why}`,
    "alpha → CL 0.7",
  ]);
  assert.ok(!lines(node.children[1]).some((l) => l.includes("can't")));
  // What tells it from the others stays in front; a failed run's icon wins.
  const c = {
    number: 1,
    title: "",
    trim: [],
    apart: [{ variable: "beta", constraint: "beta", value: 5 }],
    cantTrim: why,
  };
  assert.strictEqual(caseDescription(c), `beta 5, can't be trimmed: ${why}`);
  const failed = new Map([[1, failedRun("run case 1: no")]]);
  assert.strictEqual(runCasesNode({ ...rc, cases: [c] }, failed).children[0].icon, "error");
  assert.strictEqual(cantTrim(c), `can't be trimmed: ${why}`);
  assert.strictEqual(cantTrim(first), undefined);
});

// T1679: Trim to This CL starts from the case's own CL target.
test("a run case's CL target", () => {
  const bd = loadRunCases("bd");
  assert.deepStrictEqual(
    bd.cases.map((c) => clTarget(bd, c.number)),
    ["0.7", "0.7", "0.7", "0.7", "0.7", "0.7", "0.7"],
  );
  assert.strictEqual(clTarget(loadRunCases("b737"), 1), "0.544438");
  assert.strictEqual(clTarget(loadRunCases("testdes"), 1), "");
  assert.strictEqual(clTarget(bd, 8), "", "no such case");
  assert.strictEqual(clTarget(undefined, 1), "");
  assert.strictEqual(clTarget({ cases: [{ number: 1 }] }, 1), "", "an older server");
});

// T1719: a case that has run shows its last solve's CL and alpha in its tooltip.
test("a run case's tooltip names its last run", () => {
  const bd = JSON.parse(fs.readFileSync(path.resolve(SNAPS, "..", "run", "bd.json"), "utf8")) as {
    result: { cases: Record<string, unknown>[] };
  };
  // The fixture keeps no strips: give the case an empty surface list, as a run without surfaces would.
  const run = runSummary({ cases: [{ ...bd.result.cases[0], surfaces: [] }] });
  assert.ok(run);
  assert.strictEqual(run.CL, 0.699999999999992);
  assert.strictEqual(run.alpha, 2.7759850159548973);
  const cases = loadRunCases("bd");
  const node = runCasesNode(cases, new Map([[1, run]]));
  assert.strictEqual(
    node.children[0].tooltip,
    "Run case 1\nalpha → CL 0.7\nbeta → Cl roll mom 0\nelevator → Cm pitchmom 0\nrudder → Cn yaw mom 0\n" +
      "center of gravity: x 3.4\nlevel flight: CL 0.7 at velocity 5.64806 m/s\nlast run: CL 0.700 at alpha 2.78 deg",
  );
  // Cases that haven't run, and a summary without the numbers, have no such line.
  assert.ok(!node.children[1].tooltip?.includes("last run"));
  assert.ok(!caseTooltip(cases.cases[0], { surfaces: [] }).includes("last run"));
  assert.deepStrictEqual(runSummary({ cases: [{ surfaces: [] }] }), { surfaces: [] });
});

// T1720: a case whose last run failed is marked until it runs again.
test("a failed run marks its case", () => {
  const cases = loadRunCases("bd");
  const failed = failedRun("\n  trim convergence failed for run case 1  \nsecond line");
  assert.deepStrictEqual(failed, { surfaces: [], failed: "trim convergence failed for run case 1" });
  assert.deepStrictEqual(failedRun(null), { surfaces: [], failed: "no message" });
  assert.deepStrictEqual(failedRun(" \n "), { surfaces: [], failed: "no message" });
  const node = runCasesNode(cases, new Map([[1, failed]]));
  const c = node.children[0];
  assert.strictEqual(c.icon, "error");
  assert.deepStrictEqual(c.children, [], "no results nodes");
  assert.ok(c.tooltip?.endsWith("\nlast run failed: trim convergence failed for run case 1"), c.tooltip);
  assert.ok(!c.tooltip?.includes("last run: CL"));
  // The other cases are as before; a good run clears the mark.
  assert.strictEqual(node.children[1].icon, "debug-alt");
  const bd = JSON.parse(fs.readFileSync(path.resolve(SNAPS, "..", "run", "bd.json"), "utf8")) as {
    result: { cases: Record<string, unknown>[] };
  };
  const good = runSummary({ cases: [{ ...bd.result.cases[0], surfaces: [] }] });
  assert.ok(good);
  const again = runCasesNode(cases, new Map([[1, good]])).children[0];
  assert.strictEqual(again.icon, "debug-alt");
  assert.ok(!again.tooltip?.includes("failed"));
  assert.strictEqual(again.children.length, 4);
});

// T2584: a section's tooltip is its airfoil; flat sections have none, and
// neither do sections of an older server's answer or a file with an error.
test("section tooltips name the airfoil", () => {
  const tips = (m: Model): (string | undefined)[] =>
    buildNodes(m)
      .filter((n) => n.label.startsWith("Surfaces"))
      .flatMap((n) => n.children.flatMap((s) => s.children.map((sec) => sec.tooltip)));
  const m = load("vanilla.avl");
  const sd = "AFILE sd7037.dat: thickness 9.24 % at 28 % of the chord, camber 3.03 % at 42 % of the chord";
  assert.deepStrictEqual(tips(m), [sd, sd, undefined, undefined, undefined, undefined]);
  const old: Model = {
    ...m,
    surfaces: m.surfaces.map((s) => ({
      ...s,
      sections: s.sections.map((sec) => ({ ...sec, airfoil: undefined })),
    })),
  };
  assert.ok(tips(old).every((t) => t === undefined));
});

// T2971: a flat surface's tooltip says what Export STL does with it.
test("surface tooltips tell of a missing thickness", () => {
  const tips = (m: Model, thickness?: number): (string | undefined)[] =>
    buildNodes(m, undefined, undefined, [], new Map(), thickness)
      .filter((n) => n.label.startsWith("Surfaces"))
      .flatMap((n) => n.children.map((s) => s.tooltip));
  const m = load("vanilla.avl");
  const out = "No thickness: Export STL leaves the surface out (setting volar.stlFlatThickness)";
  assert.deepStrictEqual(tips(m), [undefined, out, out]);
  const gets = "No thickness: Export STL gives it 12 % of the chord (setting volar.stlFlatThickness)";
  assert.deepStrictEqual(tips(m, 0.12), [undefined, gets, gets]);
  // Some sections only.
  assert.strictEqual(
    flatTooltip([2], 3, 0),
    "Section 2 has no thickness: Export STL leaves the surface out (setting volar.stlFlatThickness)",
  );
  assert.strictEqual(
    flatTooltip([1, 2, 4], 5, 0.07),
    "Sections 1, 2 and 4 have no thickness: Export STL gives those sections 7 % of the chord (setting volar.stlFlatThickness)",
  );
  assert.strictEqual(
    flatTooltip([1], 2, 0.005),
    "Section 1 has no thickness: Export STL gives that section 0.5 % of the chord (setting volar.stlFlatThickness)",
  );
  assert.strictEqual(flatTooltip([], 2, 0.1), undefined);
  // An older server's answer says nothing of it.
  const old: Model = { ...m, surfaces: m.surfaces.map((s) => ({ ...s, noThickness: undefined })) };
  assert.ok(tips(old).every((t) => t === undefined));
});

test("T3087: a surface without vortex elements is grey, its note before the one on Export STL", () => {
  const m = load("vanilla.avl");
  const with_ = (empty: readonly number[], note: string): Model => ({
    ...m,
    surfaces: m.surfaces.map((s, i) => (empty.includes(i) ? { ...s, noVortices: note } : s)),
  });
  const shown = (model: Model) =>
    buildNodes(model, undefined, undefined, [], new Map(), 0)
      .filter((n) => n.id === "surfaces")
      .flatMap((n) => n.children.map((s) => [s.grey, s.tooltip]));
  const stl = "No thickness: Export STL leaves the surface out (setting volar.stlFlatThickness)";
  assert.deepStrictEqual(shown(m), [
    [undefined, undefined],
    [undefined, stl],
    [undefined, stl],
  ]);
  const one = "surface `H-stab` has no vortex elements (Nchordwise is below 1): it carries no load, as in AVL";
  assert.deepStrictEqual(shown(with_([1], one)), [
    [undefined, undefined],
    [true, `${one}\n${stl}`],
    [undefined, stl],
  ]);
  const all = "no surface has vortex elements (Nchordwise is 0): the surfaces carry no load";
  assert.deepStrictEqual(shown(with_([0, 1, 2], all)), [
    [true, all],
    [true, `${all}\n${stl}`],
    [true, `${all}\n${stl}`],
  ]);
  // T4048: a surface that may not be as it was meant says so too, and is not grey.
  const half = "surface `H-stab` is on the right side only (y 0 to 2)";
  const fin = "surface `V-stab` lies in the plane of symmetry, but it is cambered";
  const doubted = (model: Model): Model => ({
    ...model,
    surfaces: model.surfaces.map((s, i) => (i === 0 ? s : { ...s, doubts: i === 1 ? [half] : [half, fin] })),
  });
  assert.deepStrictEqual(shown(doubted(m)), [
    [undefined, undefined],
    [undefined, `${half}\n${stl}`],
    [undefined, `${half}\n${fin}\n${stl}`],
  ]);
  assert.deepStrictEqual(shown(doubted(with_([1], one)))[1], [true, `${one}\n${half}\n${stl}`]);
  // Nothing else of the tree changes.
  const grey = JSON.stringify(buildNodes(with_([0, 1, 2], all))).match(/"grey":true/g);
  assert.strictEqual(grey?.length, 3);
});
