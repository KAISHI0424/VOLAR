// T135: the VOLAR commands in the manifest (palette, editor title bar, tree
// context menus, codicons) and their fixed texts.

import * as assert from "assert";
import { spawnSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { test } from "node:test";
import {
  COMMANDS,
  MESSAGES,
  OVERLAPS_HELP,
  OVERLAPS_PAGE,
  QUANTITY_NOTES,
  SETTINGS_QUERY,
  SHOW_FILE,
  columnItems,
  levelItems,
  modesOptionItems,
  pickedColumns,
  isLineOf,
  mayBeLineOf,
  shellTells,
  quoted,
  shellOf,
  rerunNote,
  stopNote,
  replaceQuestion,
  runAllSummary,
  stlCommand,
  stlButtons,
  stlDone,
  stlFile,
  sweepCommand,
  sweepDone,
  checkSweepCommand,
  checkSweepDone,
  CHECKED_FILES,
  checkedModels,
  filesToCheck,
  holdsModels,
  modelsCommand,
  modelsDone,
  replaceModelsQuestion,
  type Shell,
} from "../commands/messages";
import { ALL_CASES_QUANTITIES, readSettings } from "../settings";

const PKG = JSON.parse(fs.readFileSync(path.resolve(__dirname, "..", "..", "package.json"), "utf8"));

test("the commands, their titles and codicons, exact", () => {
  assert.deepStrictEqual(PKG.contributes.commands, [
    { command: "volar.showVersion", title: "VOLAR: Show Version" },
    { command: "volar.showGeometry", title: "VOLAR: Show 3D Geometry", icon: "$(globe)" },
    // T2853: AVL's S for one surface or body.
    { command: "volar.toggleInGeometry", title: "VOLAR: Hide or Show in 3D View", icon: "$(eye)" },
    { command: "volar.openSweepEditor", title: "VOLAR: Open Sweep Editor", icon: "$(list-tree)" },
    // T3510: the model with its run, mass and polars files under another name.
    { command: "volar.duplicateModel", title: "VOLAR: Duplicate Model...", icon: "$(files)" },
    { command: "volar.compareSaved", title: "VOLAR: Compare Saved Results", icon: "$(diff)" },
    // T1762: a starter sweep file beside the .avl file.
    { command: "volar.newSweepFile", title: "VOLAR: New Sweep File", icon: "$(new-file)" },
    // T3059: the model's NAME.polars with a line per section to fill in.
    { command: "volar.newPolarsFile", title: "VOLAR: New Section Polars File", icon: "$(new-file)" },
    // T3871: a mass file for a model without one.
    { command: "volar.newMassFile", title: "VOLAR: New Mass File", icon: "$(new-file)" },
    // T3240: a mass file's summary with the air's apparent mass.
    { command: "volar.showApparentMass", title: "VOLAR: Show Apparent Mass", icon: "$(table)" },
    // T2581: a NACA section's coordinates beside the .avl file.
    { command: "volar.newAirfoilFile", title: "VOLAR: New Airfoil File...", icon: "$(new-file)" },
    { command: "volar.runCase", title: "VOLAR: Run Case", icon: "$(play)" },
    { command: "volar.trim", title: "VOLAR: Trim", icon: "$(target)" },
    { command: "volar.trimToCl", title: "VOLAR: Trim to This CL...", icon: "$(target)" },
    { command: "volar.showModes", title: "VOLAR: Show Modes", icon: "$(pulse)" },
    // T1912: the condition numbers and levels of its table.
    { command: "volar.modesOptions", title: "VOLAR: Modes Options...", icon: "$(settings-gear)" },
    // T2842: AVL's Trefftz plane plot of the last run.
    { command: "volar.showTrefftz", title: "VOLAR: Show Trefftz Plane", icon: "$(graph-line)" },
    // T2845: AVL's root map of every run case.
    { command: "volar.showRootLocus", title: "VOLAR: Show Root Locus", icon: "$(graph-scatter)" },
    // T3009: volar stall.
    { command: "volar.showStallCurve", title: "VOLAR: Show Stall Curve", icon: "$(graph-line)" },
    // T3350: volar bode.
    { command: "volar.showFrequencyResponse", title: "VOLAR: Show Frequency Response", icon: "$(graph-line)" },
    // T3354: volar response.
    { command: "volar.showTimeResponse", title: "VOLAR: Show Time Response", icon: "$(pulse)" },
    // T2671: volar shear --torsion.
    { command: "volar.showShear", title: "VOLAR: Show Shear and Bending", icon: "$(graph)" },
    // T2827: volar solve --convergence.
    { command: "volar.checkConvergence", title: "VOLAR: Check Mesh Convergence", icon: "$(symbol-numeric)" },
    // T3245: volar trim --whole-angles.
    { command: "volar.checkDeflections", title: "VOLAR: Check Large Deflections", icon: "$(symbol-ruler)" },
    // T3250: volar solve --elements=normalwash.
    { command: "volar.showDownwash", title: "VOLAR: Show Downwash by Source", icon: "$(arrow-down)" },
    { command: "volar.runAllCases", title: "VOLAR: Run All Cases", icon: "$(run-all)" },
    { command: "volar.runFailedCases", title: "VOLAR: Run Failed Cases", icon: "$(debug-rerun)" },
    // T1814: stops a running Run All Cases (the status bar item while cases run).
    { command: "volar.cancelRuns", title: "VOLAR: Stop Running Cases", icon: "$(debug-stop)" },
    { command: "volar.compareCase", title: "VOLAR: Compare with Case...", icon: "$(diff)" },
    { command: "volar.allCasesColumns", title: "VOLAR: All Cases Columns...", icon: "$(list-selection)" },
    { command: "volar.runSweep", title: "VOLAR: Run Sweep", icon: "$(run-all)" },
    // T2226: `volar check FILE.toml` in a terminal.
    { command: "volar.checkSweep", title: "VOLAR: Check Sweep File", icon: "$(checklist)" },
    // T3218: the marks of every .avl file of the workspace.
    { command: "volar.checkModels", title: "VOLAR: Check All Models", icon: "$(checklist)" },
    { command: "volar.writeModels", title: "VOLAR: Write Sweep Models...", icon: "$(file-directory)" },
    // T1805: the failed points of a sweep's CSV as [[parameter]] tables.
    { command: "volar.copyFailedParameters", title: "VOLAR: Copy Failed Points as Parameters", icon: "$(clippy)" },
    // T1808: the sweep editor's Rerun failed, from the tree or the palette.
    { command: "volar.rerunFailedSweep", title: "VOLAR: Rerun Failed Sweep Points", icon: "$(debug-rerun)" },
    { command: "volar.exportStl", title: "VOLAR: Export STL", icon: "$(export)" },
    { command: "volar.openSettings", title: "VOLAR: Open Settings", icon: "$(gear)" },
  ]);
  assert.deepStrictEqual(Object.values(COMMANDS), [
    "volar.runCase",
    "volar.trim",
    "volar.trimToCl",
    "volar.showModes",
    "volar.modesOptions",
    "volar.showShear",
    "volar.showStallCurve",
    "volar.showFrequencyResponse",
    "volar.showTimeResponse",
    "volar.checkConvergence",
    "volar.checkDeflections",
    "volar.showDownwash",
    "volar.runAllCases",
    "volar.runFailedCases",
    "volar.cancelRuns",
    "volar.compareCase",
    "volar.allCasesColumns",
    "volar.runSweep",
    "volar.checkSweep",
    "volar.checkModels",
    "volar.writeModels",
    "volar.exportStl",
    "volar.openSettings",
  ]);
  // T1625: the Settings editor's search for VOLAR's own settings.
  assert.strictEqual(SETTINGS_QUERY, "@ext:volar.volar");
  assert.strictEqual(`@ext:${PKG.publisher}.${PKG.name}`, SETTINGS_QUERY);
});

test("menus and when clauses, exact", () => {
  const m = PKG.contributes.menus;
  assert.deepStrictEqual(m["editor/title"], [
    { command: "volar.runCase", when: "resourceLangId == avl || resourceLangId == avl-run", group: "navigation" },
    { command: "volar.showGeometry", when: "resourceLangId == avl", group: "navigation" },
    { command: "volar.openSweepEditor", when: "resourceLangId == volar-sweep", group: "navigation" },
    { command: "volar.runSweep", when: "resourceLangId == volar-sweep", group: "navigation" },
    { command: "volar.exportStl", when: "resourceLangId == avl", group: "1_volar" },
    { command: "volar.trim", when: "resourceLangId == avl || resourceLangId == avl-run", group: "1_volar" },
    { command: "volar.showModes", when: "resourceLangId == avl || resourceLangId == avl-run", group: "1_volar" },
    { command: "volar.showTrefftz", when: "resourceLangId == avl || resourceLangId == avl-run", group: "1_volar" },
    { command: "volar.showRootLocus", when: "resourceLangId == avl || resourceLangId == avl-run", group: "1_volar" },
    {
      command: "volar.showStallCurve",
      when: "resourceLangId == avl || resourceLangId == avl-run",
      group: "1_volar",
    },
    {
      command: "volar.showFrequencyResponse",
      when: "resourceLangId == avl || resourceLangId == avl-run",
      group: "1_volar",
    },
    {
      command: "volar.showTimeResponse",
      when: "resourceLangId == avl || resourceLangId == avl-run",
      group: "1_volar",
    },
    { command: "volar.duplicateModel", when: "resourceLangId == avl", group: "1_volar" },
    { command: "volar.newSweepFile", when: "resourceLangId == avl", group: "1_volar" },
    { command: "volar.newAirfoilFile", when: "resourceLangId == avl", group: "1_volar" },
    { command: "volar.newPolarsFile", when: "resourceLangId == avl", group: "1_volar" },
    { command: "volar.newMassFile", when: "resourceLangId == avl", group: "1_volar" },
    { command: "volar.showApparentMass", when: "resourceLangId == avl-mass", group: "1_volar" },
    { command: "volar.checkSweep", when: "resourceLangId == volar-sweep", group: "1_volar" },
    { command: "volar.writeModels", when: "resourceLangId == volar-sweep", group: "1_volar" },
  ]);
  const runCase = "view == volar.model && viewItem == runCase";
  const config = "view == volar.model && viewItem == configuration";
  assert.deepStrictEqual(m["view/item/context"], [
    // T1912: the gear on a run's Modes node.
    { command: "volar.modesOptions", when: "view == volar.model && viewItem == modes", group: "inline" },
    { command: "volar.runCase", when: runCase, group: "inline" },
    { command: "volar.runCase", when: runCase, group: "1_run@1" },
    { command: "volar.trim", when: runCase, group: "1_run@2" },
    { command: "volar.trimToCl", when: runCase, group: "1_run@3" },
    { command: "volar.showModes", when: runCase, group: "1_run@4" },
    { command: "volar.showTrefftz", when: runCase, group: "1_run@5" },
    { command: "volar.showShear", when: runCase, group: "1_run@6" },
    { command: "volar.checkConvergence", when: runCase, group: "1_run@7" },
    { command: "volar.checkDeflections", when: runCase, group: "1_run@8" },
    { command: "volar.showDownwash", when: runCase, group: "1_run@9" },
    { command: "volar.showStallCurve", when: runCase, group: "1_run@10" },
    { command: "volar.showFrequencyResponse", when: runCase, group: "1_run@11" },
    { command: "volar.showTimeResponse", when: runCase, group: "1_run@12" },
    // T1721: the Run cases node runs them all.
    { command: "volar.runAllCases", when: "view == volar.model && viewItem == runCases", group: "inline" },
    { command: "volar.runAllCases", when: "view == volar.model && viewItem == runCases", group: "1_run@1" },
    { command: "volar.runFailedCases", when: "view == volar.model && viewItem == runCases", group: "1_run@2" },
    { command: "volar.showRootLocus", when: "view == volar.model && viewItem == runCases", group: "1_run@3" },
    // T1764: a Sweeps item runs its sweep file.
    { command: "volar.runSweep", when: "view == volar.model && viewItem =~ /^sweepFile/", group: "inline" },
    { command: "volar.runSweep", when: "view == volar.model && viewItem =~ /^sweepFile/", group: "1_run@1" },
    {
      command: "volar.copyFailedParameters",
      when: "view == volar.model && viewItem =~ /^sweepFile/",
      group: "1_run@2",
    },
    // T1807: inline beside Run when the sweep's CSV has failed rows.
    {
      command: "volar.copyFailedParameters",
      when: "view == volar.model && viewItem == sweepFileFailed",
      group: "inline",
    },
    { command: "volar.rerunFailedSweep", when: "view == volar.model && viewItem == sweepFileFailed", group: "1_run@3" },
    { command: "volar.checkSweep", when: "view == volar.model && viewItem =~ /^sweepFile/", group: "1_run@4" },
    { command: "volar.writeModels", when: "view == volar.model && viewItem =~ /^sweepFile/", group: "1_run@5" },
    { command: "volar.exportStl", when: config, group: "1_export" },
    { command: "volar.duplicateModel", when: config, group: "2_copy" },
    { command: "volar.showGeometry", when: config, group: "1_export" },
    { command: "volar.toggleInGeometry", when: "view == volar.model && viewItem == geometryPart", group: "inline" },
    { command: "volar.toggleInGeometry", when: "view == volar.model && viewItem == geometryPart", group: "1_show" },
  ]);
  const avl = "editorLangId == avl || view == volar.model";
  // T2554: the run-case commands also from the .run file itself.
  const run = "editorLangId == avl || editorLangId == avl-run || view == volar.model";
  assert.deepStrictEqual(m["explorer/context"], [
    { command: "volar.duplicateModel", when: "resourceLangId == avl", group: "5_cutcopypaste@9" },
    // T3156: one saved result, or two selected ones.
    { command: "volar.compareSaved", when: "resourceFilename =~ /\\.volar-solve\\.json$/", group: "3_compare@90" },
  ]);
  assert.deepStrictEqual(m.commandPalette, [
    { command: "volar.duplicateModel", when: avl },
    { command: "volar.newSweepFile", when: "editorLangId == avl" },
    { command: "volar.newAirfoilFile", when: "editorLangId == avl" },
    { command: "volar.newPolarsFile", when: "editorLangId == avl" },
    { command: "volar.newMassFile", when: "editorLangId == avl" },
    { command: "volar.showApparentMass", when: "editorLangId == avl-mass" },
    {
      command: "volar.showGeometry",
      when: "editorLangId == avl || view == volar.model || activeWebviewPanelId == volar.geometry",
    },
    // It needs the surface or body: the tree's menu only.
    { command: "volar.toggleInGeometry", when: "false" },
    { command: "volar.openSweepEditor", when: "editorLangId == volar-sweep" },
    { command: "volar.runCase", when: run },
    { command: "volar.trim", when: run },
    // T1679: a run case's own CL needs the case: the tree's menu only.
    { command: "volar.trimToCl", when: "false" },
    { command: "volar.showModes", when: run },
    { command: "volar.modesOptions", when: `${run} || activeWebviewPanelId == volar.results` },
    { command: "volar.showTrefftz", when: `${run} || activeWebviewPanelId == volar.results` },
    { command: "volar.showRootLocus", when: `${run} || activeWebviewPanelId == volar.results` },
    { command: "volar.showStallCurve", when: run },
    { command: "volar.showFrequencyResponse", when: run },
    { command: "volar.showTimeResponse", when: run },
    { command: "volar.showShear", when: run },
    { command: "volar.checkConvergence", when: run },
    { command: "volar.checkDeflections", when: run },
    { command: "volar.showDownwash", when: run },
    { command: "volar.runAllCases", when: run },
    { command: "volar.runFailedCases", when: run },
    { command: "volar.cancelRuns", when: "volar.runningCases" },
    // T2906: wherever a comparison shows; it says so when there is no run yet.
    {
      command: "volar.compareCase",
      when: "editorLangId == avl || editorLangId == avl-run || view == volar.model || activeWebviewPanelId == volar.results || activeWebviewPanelId == volar.trefftz || activeWebviewPanelId == volar.geometry",
    },
    { command: "volar.allCasesColumns", when: "activeWebviewPanelId == volar.results" },
    { command: "volar.runSweep", when: "editorLangId == volar-sweep" },
    { command: "volar.checkSweep", when: "editorLangId == volar-sweep" },
    { command: "volar.checkModels", when: "workspaceFolderCount != 0" },
    { command: "volar.writeModels", when: "editorLangId == volar-sweep" },
    { command: "volar.copyFailedParameters", when: "editorLangId == volar-sweep" },
    { command: "volar.rerunFailedSweep", when: "editorLangId == volar-sweep" },
    { command: "volar.exportStl", when: avl },
  ]);
});

test("T3218: what Check All Models says", () => {
  const file = (name: string, errors: number | null, warnings: number | null) => ({
    uri: `file:///c%3A/My%20Planes/${name}`,
    errors,
    warnings,
  });
  const said = (...files: ReturnType<typeof file>[]) => {
    const { text, marked } = checkedModels(files);
    return [text, marked];
  };
  assert.deepStrictEqual(said(), ["VOLAR: the workspace has no .avl or sweep file.", false]);
  assert.deepStrictEqual(said(file("a.avl", 0, 0)), ["VOLAR: checked 1 model: no errors or warnings.", false]);
  assert.deepStrictEqual(said(file("a.avl", 0, 0), file("b.avl", 0, 0)), [
    "VOLAR: checked 2 models: no errors or warnings.",
    false,
  ]);
  assert.deepStrictEqual(said(file("a%20b.avl", 1, 3), file("b.avl", 0, 2), file("c.avl", 0, 0)), [
    "VOLAR: checked 3 models: 1 with errors (a b.avl), 1 with warnings (b.avl).",
    true,
  ]);
  assert.deepStrictEqual(said(file("a.avl", null, null)), [
    "VOLAR: checked 1 model: 1 that can't be read (a.avl).",
    false,
  ]);
  // T3233: the files of each kind counted, in one order.
  assert.deepStrictEqual(said(file("a.mass", 0, 1), file("a.avl", 0, 0)), [
    "VOLAR: checked 1 model and 1 mass file: 1 with warnings (a.mass).",
    true,
  ]);
  assert.deepStrictEqual(
    said(
      ...["b.sweep.toml", "a.sweep.toml", "a.polars", "A.RUN", "b.run", "a.mass", "b.avl", "a.avl"].map((n) =>
        file(n, 0, 0),
      ),
    ),
    [
      "VOLAR: checked 2 models, 1 mass file, 2 run files, 1 section polars file and 2 sweep files: no errors or warnings.",
      false,
    ],
  );
  assert.strictEqual(
    CHECKED_FILES,
    "**/*{.[aA][vV][lL],.[mM][aA][sS][sS],.[rR][uU][nN],.[pP][oO][lL][aA][rR][sS],.[sS][wW][eE][eE][pP].[tT][oO][mM][lL]}",
  );
  // A mass, run or polars file without a model in its folder is left out.
  assert.deepStrictEqual(
    filesToCheck([
      "file:///w/b.run",
      "file:///w/B.AVL",
      "file:///w/x.polars",
      "file:///tools/driver.run",
      "file:///w/sub/a.mass",
      "file:///sweeps/a.sweep.toml",
    ]),
    ["file:///sweeps/a.sweep.toml", "file:///w/B.AVL", "file:///w/b.run", "file:///w/x.polars"],
  );
  assert.deepStrictEqual(filesToCheck(["file:///w/b.run"]), []);
  // At most four names of each kind.
  assert.deepStrictEqual(said(...[..."abcdef"].map((n) => file(`${n}.avl`, 2, 0)), file("g.avl", 0, 1)), [
    "VOLAR: checked 7 models: 6 with errors (a.avl, b.avl, c.avl, d.avl and 2 more), 1 with warnings (g.avl).",
    true,
  ]);
});

test("terminal command lines and messages, exact", () => {
  assert.strictEqual(stlCommand("/r/b737.avl", "posix"), "volar stl '/r/b737.avl' -o '/r/b737.stl'");
  assert.strictEqual(
    stlCommand("C:\\dev\\My Planes\\w.AVL", "powershell"),
    "volar stl 'C:\\dev\\My Planes\\w.AVL' -o 'C:\\dev\\My Planes\\w.stl'",
  );
  // T2565: volar.stlFlatThickness.
  assert.strictEqual(stlCommand("/r/bd.avl", "posix", 0), "volar stl '/r/bd.avl' -o '/r/bd.stl'");
  assert.strictEqual(
    stlCommand("/r/bd.avl", "cmd", 0.12),
    'volar stl "/r/bd.avl" -o "/r/bd.stl" --flat-thickness 0.12',
  );
  // T2567: the message once the export ended.
  assert.strictEqual(stlFile("/r/My.avl/b737.AVL"), "/r/My.avl/b737.stl");
  assert.strictEqual(stlDone("/r/bd.stl", 0, false), "VOLAR: wrote bd.stl.");
  assert.strictEqual(stlDone("C:\\My Planes\\bd.stl", 0, false), "VOLAR: wrote bd.stl.");
  // T2574: a file that was there before.
  assert.strictEqual(stlDone("/r/bd.stl", 0, true), "VOLAR: replaced bd.stl.");
  // T2970: what the server says about the mesh.
  const flat = (name: string) => ({ kind: "surface", name, reason: "section at line 72: section has no thickness" });
  const advice =
    " OpenFOAM's snappyHexMesh joins them; for a mesher that wants one closed surface join them in CAD first.";
  const done = (facts: unknown) => stlDone("/r/bd.stl", 0, false, facts).replace("VOLAR: wrote bd.stl.", "");
  assert.strictEqual(done({ skipped: [], overlaps: [] }), "");
  assert.strictEqual(done(null), "", "no volar program");
  assert.strictEqual(
    done({ skipped: [flat("Fin")], overlaps: [["STAB", "FIN"]] }),
    " Left out, with no thickness: Fin (see the setting volar.stlFlatThickness). Solids that overlap: STAB with FIN." +
      advice,
  );
  // T3732: with a button for the page that says more, where solids overlap.
  assert.deepStrictEqual(stlButtons({ skipped: [], overlaps: [["STAB", "FIN"]] }), [SHOW_FILE, OVERLAPS_HELP]);
  for (const facts of [undefined, null, {}, { skipped: [flat("Fin")], overlaps: [] }]) {
    assert.deepStrictEqual(stlButtons(facts), [SHOW_FILE]);
  }
  const [, page, anchor] = /\/blob\/main\/([^#]+)#(.+)$/.exec(OVERLAPS_PAGE) ?? [];
  const headings = fs.readFileSync(path.resolve(__dirname, "../../../..", page), "utf8").match(/^#+ .*$/gm) ?? [];
  assert.ok(
    headings.some((h) => h.replace(/^#+ /, "").toLowerCase().replaceAll(" ", "-") === anchor),
    anchor,
  );
  // T3333: a surface of which only some sections are flat, in the program's words.
  const some = (name: string, which: string) => ({
    kind: "surface",
    name,
    reason: `${which}, unlike the surface's other section (is an AFILE or NACA line missing?)`,
  });
  assert.strictEqual(
    done({
      skipped: [
        flat("Fin"),
        some("Wing", "section at line 17 has no thickness"),
        some("Tail", "sections at lines 9, 11 and 15 have no thickness"),
      ],
    }),
    " Left out, with no thickness: Fin, Wing (only the section at line 17), Tail (only the sections at lines 9, 11 and 15)" +
      " (see the setting volar.stlFlatThickness).",
  );
  // T2982: the thinnest wing section; a model of bodies only has none.
  const thin = (thickness: number) => done({ thinnest: { name: "Outer_Wing", section: 5, thickness } });
  assert.strictEqual(thin(0.1505), " Thinnest wing section: 0.15 in the model's units (Outer_Wing, section 5).");
  assert.strictEqual(thin(1234), " Thinnest wing section: 1230 in the model's units (Outer_Wing, section 5).");
  assert.strictEqual(thin(0), " Thinnest wing section: 0 in the model's units (Outer_Wing, section 5).");
  assert.strictEqual(done({ skipped: [], overlaps: [], thinnest: null }), "");
  const pod = { kind: "body", name: "Pod", reason: "a radius of 0" };
  assert.strictEqual(
    done({ skipped: [..."abcdef"].map(flat).concat([pod]), overlaps: [..."abcde"].map((c) => [c, "Fin"]) }),
    " Left out, with no thickness: a, b, c, d and 2 more (see the setting volar.stlFlatThickness)." +
      " Left out: Pod (a radius of 0)." +
      " Solids that overlap: a with Fin, b with Fin, c with Fin and 2 more." +
      advice,
  );
  assert.strictEqual(
    stlDone("/r/bd.stl", 1, true, { skipped: [flat("Fin")] }),
    "VOLAR: Export STL failed (exit code 1); its terminal says why.",
  );
  assert.strictEqual(stlDone("/r/bd.stl", 1, true), "VOLAR: Export STL failed (exit code 1); its terminal says why.");
  assert.strictEqual(
    stlDone("/r/bd.stl", 127, false),
    "VOLAR: Export STL failed (exit code 127); its terminal says why.",
  );
  assert.strictEqual(sweepCommand("/r/fin.sweep.toml", "posix"), "volar sweep '/r/fin.sweep.toml'");
  // T2573: replacing the CSV, once asked.
  assert.strictEqual(sweepCommand("/r/fin.sweep.toml", "fish", true), "volar sweep '/r/fin.sweep.toml' --force");
  assert.strictEqual(replaceQuestion("out/a.csv"), "VOLAR: out/a.csv exists already. Replace it?");
  // T2226: the check's line, quoted the same way.
  assert.strictEqual(checkSweepCommand("/r/fin.sweep.toml", "posix"), "volar check '/r/fin.sweep.toml'");
  assert.strictEqual(checkSweepCommand("C:\\My Planes\\f.toml", "cmd"), 'volar check "C:\\My Planes\\f.toml"');
  // T2809: the models' line, both paths quoted.
  const line = modelsCommand("/r/fin.sweep.toml", "/r/my models", "posix");
  assert.strictEqual(line, "volar sweep '/r/fin.sweep.toml' --models '/r/my models'");
  assert.strictEqual(
    modelsCommand("C:\\f.toml", "D:\\out", "cmd", true),
    'volar sweep "C:\\f.toml" --models "D:\\out" --force',
  );
  assert.strictEqual(MESSAGES.noCases, "VOLAR: this file has no run cases.");
  assert.strictEqual(MESSAGES.busy, "VOLAR: cases are running already; stop them first (VOLAR: Stop Running Cases).");
});

test("T2588: the terminal's kind of shell, by its program", () => {
  const kinds: [string, boolean, string][] = [
    ["/bin/bash", false, "posix"],
    ["/bin/zsh", false, "posix"],
    ["/usr/bin/fish", false, "fish"],
    ["/opt/homebrew/bin/pwsh", false, "powershell"],
    ["/snap/bin/pwsh-preview", false, "powershell"],
    ["", false, "posix"],
    ["", true, "powershell"],
    ["C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", true, "powershell"],
    ["C:\\Program Files\\PowerShell\\7\\pwsh.exe", true, "powershell"],
    ["C:\\WINDOWS\\system32\\CMD.EXE", true, "cmd"],
    ["C:\\Program Files\\Git\\bin\\bash.exe", true, "posix"],
  ];
  for (const [shell, windows, kind] of kinds) {
    assert.strictEqual(shellOf(shell, windows), kind, shell);
  }
});

test("T2588: a quoted path, exact for each shell", () => {
  const p = "/it's $HOME/`x`/50%/a!\\b \u2019.avl";
  assert.strictEqual(quoted(p, "posix"), "'/it'\\''s $HOME/`x`/50%/a!\\b \u2019.avl'");
  assert.strictEqual(quoted(p, "fish"), "'/it\\'s $HOME/`x`/50%/a!\\\\b \u2019.avl'");
  assert.strictEqual(quoted(p, "powershell"), "'/it''s $HOME/`x`/50%/a!\\b \u2019\u2019.avl'");
  assert.strictEqual(quoted("C:\\it's %PATH%\\a.avl", "cmd"), '"C:\\it\'s "^%"PATH"^%"\\a.avl"');
});

// T2588: each shell of this system reads the quoted path back as one word,
// unchanged, whatever stands in it.
test("T2588: real shells read a quoted path back unchanged", () => {
  const windows = process.platform === "win32";
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-quote-"));
  const echo = path.join(dir, "echo.js");
  // In ASCII, so no console encoding gets in the way.
  fs.writeFileSync(
    echo,
    "process.stdout.write(JSON.stringify(process.argv.slice(2).map((a) => Array.from(a, (c) => c.codePointAt(0)))));",
  );
  const names = [
    "plain",
    "two  spaces",
    "b\u00fcndled \u7ffc \u{1f6e9}",
    "it's",
    "''",
    "\u2018curly\u2019 \u201a\u201b",
    "$HOME ${PATH} $(echo x) `echo y`",
    "a!b !! !e",
    "50% %PATH% %%PATH%%",
    "a&b;c,d^e (f) [g] {h,i} #j ~k =l @m +n",
    "-x",
    ...(windows ? [] : ["a\\b\\\\c\\", 'say "hi"', "new\nline", "*?<>|"]),
  ];
  const run = (program: string, args: string[], verbatim = false) =>
    spawnSync(program, args, { encoding: "utf8", windowsVerbatimArguments: verbatim });
  const shells: [string, Shell, (line: string) => ReturnType<typeof run>][] = windows
    ? [
        ["cmd", "cmd", (l) => run("cmd.exe", ["/d", "/s", "/c", `"${l}"`], true)],
        [
          "powershell",
          "powershell",
          (l) =>
            run("powershell.exe", [
              "-NoProfile",
              "-EncodedCommand",
              Buffer.from(`& ${l}`, "utf16le").toString("base64"),
            ]),
        ],
      ]
    : [
        ["sh", "posix", (l) => run("sh", ["-c", l])],
        // With the history expansion of a terminal's bash.
        ["bash", "posix", (l) => run("bash", ["--norc", "-c", `set -o history -o histexpand\n${l}`])],
        ["zsh", "posix", (l) => run("zsh", ["-f", "-c", l])],
        ["fish", "fish", (l) => run("fish", ["--no-config", "-c", l])],
        ["pwsh", "powershell", (l) => run("pwsh", ["-NoProfile", "-Command", `& ${l}`])],
      ];
  let tried = 0;
  for (const [program, shell, ask] of shells) {
    const line = [process.execPath, echo, ...names].map((w) => quoted(w, shell)).join(" ");
    const r = ask(line);
    if ((r.error as NodeJS.ErrnoException | undefined)?.code === "ENOENT") {
      continue;
    }
    tried += 1;
    assert.strictEqual(r.status, 0, `${program}: ${r.stderr}`);
    const words = (JSON.parse(r.stdout) as number[][]).map((w) => String.fromCodePoint(...w));
    assert.deepStrictEqual(words, names, program);
  }
  assert.ok(tried >= 2, `only ${tried} shells here`);
  fs.rmSync(dir, { recursive: true, force: true });
});

test("T2588: a terminal's report of a command longer than its width", () => {
  const command = stlCommand("/tmp/volar-odd-42F9Fv/it's $HOME `x` & 50%/vanilla.avl", "posix");
  assert.ok(isLineOf(command, command));
  assert.ok(isLineOf(` ${command}\n`, command));
  // As VS Code reported it: the end of the line over its start.
  assert.ok(isLineOf("& 50%/vanilla.stl'tmp/volar-odd-42F9Fv/it'\\''s $HOME", command));
  // For every width: the last row over the first, cut where the first ends.
  for (let width = 20; width < command.length; width++) {
    const last = command.slice(command.length - (command.length % width));
    assert.ok(isLineOf(last + command.slice(last.length, width), command), String(width));
    // T2738: the last row over the first's middle, both ends of it left.
    for (const start of [1, 6, 11]) {
      const end = start + last.length;
      const row = command.slice(0, start) + last + command.slice(end, Math.max(end, width));
      assert.ok(isLineOf(row, command), `${start}, ${width}`);
    }
  }
  // T2738: as VS Code reported it.
  const other = stlCommand("/tmp/volar-odd-psI7XA/it's b\u00fcndled \u7ffc $HOME `x` & 50%/vanilla.avl", "posix");
  const seen = "volar /tmp/volar-odd-psI7XA/it'\\''s b\u00fcndled \u7ffc $HOME `x` & 50%/vanilla.stl'.avl' -o '/";
  assert.ok(isLineOf(seen, other));
  assert.ok(!isLineOf(seen, command));
  // T2759: as zsh on a Mac reported it: each byte outside ASCII as "ÿ",
  // twelve f and its two digits.
  const zsh = (line: string) =>
    [...Buffer.from(line)]
      .map((b) => (b < 128 ? String.fromCharCode(b) : `\u00ff${"f".repeat(12)}${b.toString(16)}`))
      .join("");
  const mac = "volar check '/var/T/volar-odd-Se7Kna/it'\\''s b\u00fcndled \u7ffc $HOME `x` & 50%/good.sweep.toml'";
  assert.ok(
    zsh(mac).includes(
      "b\u00ffffffffffffffc3\u00ffffffffffffffbcndled \u00ffffffffffffffe7\u00ffffffffffffffbf\u00ffffffffffffffbc $HOME",
    ),
  );
  assert.ok(isLineOf(zsh(mac), mac) && mayBeLineOf(zsh(mac), mac));
  assert.ok(isLineOf(` ${zsh("\u00ff\u{1f6e9}")}\n`, "\u00ff\u{1f6e9}"));
  assert.ok(!isLineOf(zsh(mac.replace("good", "poor")), mac));
  assert.ok(!mayBeLineOf(zsh("source /tmp/b\u00fcndled/.venv/bin/activate"), mac));
  // Not another program's line, nor a short one.
  for (const other of [
    "source /tmp/volar-odd-42F9Fv/.venv/bin/activate",
    "volar stl '/tmp/other.avl' -o '/tmp/other.stl'",
    command.replace("volar stl", "volar sweep"),
    "volar",
    "volar stl",
    "",
  ]) {
    assert.ok(!isLineOf(other, command), other);
  }
});

test("T2752: the first line after a command was sent, drawn over many rows", () => {
  const dir = "C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\volar-odd-psI7XA\\it's b\u00fcndled \u7ffc $HOME `x` & 50%\\";
  for (const command of [
    stlCommand(`${dir}vanilla.avl`, "powershell"),
    stlCommand("/tmp/volar-odd-42F9Fv/it's $HOME `x` & 50%/vanilla.avl", "posix"),
  ]) {
    assert.ok(mayBeLineOf(command, command) && mayBeLineOf("", command) && mayBeLineOf(" \n", command));
    // Every row drawn over the first from column `start`, for terminals of 30 columns and more.
    for (let width = 30; width < command.length; width++) {
      for (const start of [0, 6, 25]) {
        let screen = command.slice(0, width);
        for (let at = width; at < command.length; at += width) {
          const row = command.slice(at, at + width);
          screen = screen.slice(0, start) + row + screen.slice(start + row.length);
        }
        assert.ok(mayBeLineOf(screen, command), `${width}, ${start}: ${screen}`);
      }
    }
    for (const other of [
      "source /tmp/volar-odd-42F9Fv/.venv/bin/activate",
      "& c:/Users/me/project/.venv/Scripts/Activate.ps1",
      "conda activate base",
      "ls",
    ]) {
      assert.ok(!mayBeLineOf(other, command), other);
    }
  }
});

test("T2752: the shells VS Code sets its integration up for", () => {
  for (const shell of [
    "/bin/bash",
    "bash",
    "/usr/bin/zsh",
    "/opt/homebrew/bin/fish",
    "/usr/bin/pwsh",
    "/usr/bin/pwsh-preview",
    "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
    "C:\\Program Files\\PowerShell\\7\\PWSH.EXE",
    "C:\\Program Files\\Git\\bin\\bash.exe",
  ]) {
    assert.ok(shellTells(shell, false) && shellTells(shell, true), shell);
  }
  for (const shell of ["/bin/sh", "/bin/dash", "/usr/bin/nu", "/bin/ksh", "C:\\Windows\\System32\\cmd.exe"]) {
    assert.ok(!shellTells(shell, false) && !shellTells(shell, true), shell);
  }
  // No name: the system's usual shell, PowerShell on Windows, unknown elsewhere.
  assert.ok(shellTells("", true) && !shellTells("", false));
});

// T2570: what Run Sweep says once its terminal's command ended.
test("Run Sweep's last message, exact", () => {
  const counts = (solved: number, failed: number, csv = "/r/out.csv") => ({
    csv,
    summary: { solved, failed },
    error: null,
  });
  const csv = "/r/out.csv";
  assert.deepStrictEqual(sweepDone(0, counts(6, 0)), {
    text: "VOLAR: 6 points: 6 solved, 0 failed; wrote out.csv.",
    csv,
    failed: false,
  });
  assert.deepStrictEqual(sweepDone(0, counts(4, 2, "C:\\My Planes\\out.csv")), {
    text: "VOLAR: 6 points: 4 solved, 2 failed; wrote out.csv.",
    csv: "C:\\My Planes\\out.csv",
    failed: true,
  });
  assert.strictEqual(sweepDone(0, counts(1, 0)).text, "VOLAR: 1 point: 1 solved, 0 failed; wrote out.csv.");
  // No volar program for the summary: the file, without counts.
  assert.deepStrictEqual(sweepDone(0, { csv, summary: null, error: "no program" }), {
    text: "VOLAR: the sweep is done; wrote out.csv.",
    csv,
    failed: false,
  });
  // No csv key, or no answer.
  for (const none of [
    { csv: null, summary: null, error: "the sweep file has no csv key: name a CSV file under Output" },
    null,
    undefined,
  ]) {
    assert.deepStrictEqual(sweepDone(0, none), {
      text: "VOLAR: the sweep is done; its CSV is in the terminal.",
      failed: false,
    });
  }
  // A failed run never speaks of an older CSV.
  assert.deepStrictEqual(sweepDone(1, counts(6, 0)), {
    text: "VOLAR: Run Sweep failed (exit code 1); its terminal says why.",
    failed: true,
  });
});

// T2700: what Check Sweep File says when done, by `volar check`'s exit code.
test("Check Sweep File's message, exact", () => {
  assert.deepStrictEqual(checkSweepDone("/r/fin.sweep.toml", 0), {
    text: "VOLAR: fin.sweep.toml has no errors; its terminal shows any warnings.",
    failed: false,
  });
  assert.deepStrictEqual(checkSweepDone("C:\\My Planes\\it's 50%.toml", 1), {
    text: "VOLAR: it's 50%.toml can't run as it is (exit code 1); its terminal says why.",
    failed: true,
  });
  // A usage error, and a shell that finds no volar program.
  for (const code of [2, 127, -1073741510]) {
    assert.deepStrictEqual(checkSweepDone("/r/fin.sweep.toml", code), {
      text: `VOLAR: Check Sweep File failed (exit code ${code}); its terminal says why.`,
      failed: true,
    });
  }
});

// T2809: when Write Sweep Models asks before it writes, and what it says.
test("Write Sweep Models' question and messages, exact", () => {
  for (const names of [["models.csv"], ["a.txt", "model-1.avl"], ["model-12.mass"], ["model-3.run"]]) {
    assert.ok(holdsModels(names), names.join());
  }
  assert.ok(!holdsModels([]));
  assert.ok(
    !holdsModels(["model.avl", "model-1.avl.bak", "my-model-1.avl", "model-x.run", "models.csv.txt", "sd7037.dat"]),
  );
  assert.strictEqual(
    replaceModelsQuestion("/r/out"),
    "VOLAR: /r/out has a sweep's models already. Replace those of the same names?",
  );
  assert.deepStrictEqual(modelsDone("C:\\p\\fin.sweep.toml", "D:\\out", 0), {
    text: "VOLAR: the models of fin.sweep.toml are in D:\\out, and models.csv says which point has which.",
    failed: false,
  });
  for (const code of [1, 2, 127]) {
    assert.deepStrictEqual(modelsDone("/r/fin.sweep.toml", "/r/out", code), {
      text: `VOLAR: Write Sweep Models failed (exit code ${code}); its terminal says why.`,
      failed: true,
    });
  }
});

// T1721: what Run All Cases says when done.
test("Run All Cases' summary, exact", () => {
  assert.strictEqual(runAllSummary([true, true, true, true, true], [1, 2, 3, 4, 5]), "VOLAR: 5 cases run.");
  assert.strictEqual(
    runAllSummary([true, true, false, true, true], [1, 2, 3, 4, 5]),
    "VOLAR: 5 cases run, 1 failed (case 3).",
  );
  assert.strictEqual(runAllSummary([false, true, false], [2, 4, 7]), "VOLAR: 3 cases run, 2 failed (cases 2, 7).");
  assert.strictEqual(runAllSummary([true], [1]), "VOLAR: 1 case run.");
  assert.strictEqual(runAllSummary([true, true], [1, 2, 3], true), "VOLAR: 2 cases run, then cancelled.");
  assert.strictEqual(runAllSummary([], [1, 2], true), "VOLAR: 0 cases run, then cancelled.");
});

test("T1912: Modes Options' questions, exact", () => {
  const picked = (now: { conditionNumbers: boolean; levels: string }) => modesOptionItems(now).map((x) => x.picked);
  assert.deepStrictEqual(modesOptionItems({ conditionNumbers: false, levels: "" }), [
    {
      label: "Condition numbers",
      description: "how much a small change of the model can move each eigenvalue",
      picked: false,
      key: "conditionNumbers",
    },
    {
      label: "Flying-quality levels",
      description: "MIL-F-8785C, Level 1 to 3 or worse",
      picked: false,
      key: "levels",
    },
  ]);
  assert.deepStrictEqual(picked({ conditionNumbers: true, levels: "" }), [true, false]);
  assert.deepStrictEqual(picked({ conditionNumbers: false, levels: "A,IIL" }), [false, true]);
  assert.strictEqual(
    modesOptionItems({ conditionNumbers: false, levels: "A,IIL" })[1].description,
    "MIL-F-8785C, Level 1 to 3 or worse (now for A,IIL)",
  );
  // The one of now comes first, the others in the standard's order.
  assert.deepStrictEqual(levelItems(0, "B,IV"), [
    { label: "Category B", description: "gradual manoeuvres: climb, cruise, descent (now)", value: "B" },
    { label: "Category A", description: "rapid manoeuvring or precise tracking", value: "A" },
    { label: "Category C", description: "take-off and landing", value: "C" },
  ]);
  const classes = (levels: string) => levelItems(1, levels).map((x) => x.value);
  assert.deepStrictEqual(classes(""), ["I", "IIL", "IIC", "III", "IV"]);
  assert.deepStrictEqual(classes("A,III"), ["III", "I", "IIL", "IIC", "IV"]);
  assert.strictEqual(levelItems(1, "A,III")[0].label, "Class III");
  assert.ok(!levelItems(1, "").some((x) => x.description.includes("(now)")));
  // Every pair of answers is a value the setting takes.
  for (const c of levelItems(0, "")) {
    for (const k of levelItems(1, "")) {
      const levels = `${c.value},${k.value}`;
      assert.strictEqual(readSettings((key) => (key === "levels" ? levels : undefined)).levels, levels);
    }
  }
});

test("T1733: the All cases Columns... items and the columns picked, exact", () => {
  const all = ["alpha", "CL", "CD", "Xnp", "spiral"];
  assert.deepStrictEqual(columnItems(all, ["CL", "alpha"]), [
    { label: "alpha", description: "angle of attack (deg)", picked: true },
    { label: "CL", description: "lift coefficient", picked: true },
    { label: "CD", description: "drag coefficient", picked: false },
    { label: "Xnp", description: "neutral point x", picked: false },
    { label: "spiral", description: "spiral stability, Clb Cnr / Clr Cnb", picked: false },
  ]);
  // Kept columns keep the setting's order; new ones follow in the list's order.
  assert.deepStrictEqual(pickedColumns(all, ["CL", "alpha"], ["spiral", "alpha", "Xnp", "CL"]), [
    "CL",
    "alpha",
    "Xnp",
    "spiral",
  ]);
  assert.deepStrictEqual(pickedColumns(all, ["CL", "alpha"], ["alpha"]), ["alpha"]);
  assert.deepStrictEqual(pickedColumns(all, [], ["CD", "alpha"]), ["alpha", "CD"]);
  assert.deepStrictEqual(pickedColumns(all, ["CL"], []), []);
  // Every quantity the setting offers has a note.
  assert.deepStrictEqual(
    ALL_CASES_QUANTITIES.filter((q) => !(q in QUANTITY_NOTES)),
    [],
  );
  assert.deepStrictEqual(Object.keys(QUANTITY_NOTES), [...ALL_CASES_QUANTITIES]);
});

test("T1812: how many rerun failed cases solved", () => {
  assert.strictEqual(rerunNote([true, false, true]), "2 of 3 failed cases solved");
  assert.strictEqual(rerunNote([false]), "0 of 1 failed case solved");
  assert.strictEqual(rerunNote([]), "");
});

test("T1823: Stop Running Cases counts the queued runs that still follow", () => {
  assert.strictEqual(stopNote(0), undefined);
  assert.strictEqual(stopNote(1), "VOLAR: Run All Cases stops after the case that runs; 1 queued run still follows.");
  assert.strictEqual(stopNote(3), "VOLAR: Run All Cases stops after the case that runs; 3 queued runs still follow.");
});
