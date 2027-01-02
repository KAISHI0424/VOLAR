// T135: every VOLAR command is registered and runs, or answers with its
// exact "not yet" message. T1629: Show Modes runs the case with its modes;
// T1630: Trim trims it to a CL target.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { COMMANDS, type CheckedModel } from "../commands/messages";
import type { RunAnswer, RunEvent } from "../commands/report";
import type { VolarApi } from "../extension";
import {
  CONVERGENCE_TABLE,
  DOWNWASH_TABLE,
  FORMULAS_TABLE,
  MARGINS_TABLE,
  MODES_TABLE,
  SHEAR_TABLE,
  WHOLE_ANGLES_TABLE,
  resultTables,
} from "../panels/results-tables";
import type { BodeDrawn } from "../panels/bode";
import type { ResponseDrawn } from "../panels/response";
import type { RootsDrawn } from "../panels/roots";
import { solved } from "./bundled";
import { removeFolder } from "./folders";

suite("commands", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  test("all registered; Show Modes and Trim run; Export STL, Run Sweep and Check Sweep File start a terminal", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.client, "the server is running");
    const all = await vscode.commands.getCommands(true);
    for (const c of Object.values(COMMANDS)) {
      assert.ok(all.includes(c), c);
    }
    // Show Modes answers as volar/run does (ok: false without a volar
    // program), and the results panel shows the run.
    const vanilla = vscode.Uri.file(path.join(vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "", "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(vanilla));
    const ran: RunEvent[] = [];
    const sub = a.runner?.onDidRun((e) => ran.push(e));
    const modes = (await vscode.commands.executeCommand(COMMANDS.showModes, vanilla, 1)) as RunAnswer | null;
    sub?.dispose();
    assert.ok(modes !== null && modes !== undefined && modes.schema === 1, JSON.stringify(modes));
    assert.deepStrictEqual(
      ran.map((e) => [e.case, e.modes]),
      [[1, true]],
    );
    if (solved(modes)) {
      assert.ok(modes.modes !== null && modes.modes !== undefined, "the modes JSON");
      // T2821: the line of the CG margin under the modes table.
      const tables = resultTables(modes, 1).tables;
      const table = tables.find((t) => t.title === MODES_TABLE);
      assert.match(table?.caption ?? "", /^(.*\n)*CG margin: /);
      // T3758: and that of the wing's wake cores at the tail.
      assert.match(table?.caption ?? "", /^H-stab inside the vortex cores of Wing's wake: .* 8\.5 % of Cref forward /m);
      // T3781: and the textbook's formulas under it, the phugoid's with the lag too.
      const formulas = tables.find((t) => t.title === FORMULAS_TABLE)?.rows ?? [];
      assert.deepStrictEqual(
        formulas.map((row) => [row[0], row[3]]),
        [
          ["roll", "11.5 %"],
          ["short period", "3.9 %"],
          ["spiral", "1.7 %"],
          ["phugoid", "11.3 %"],
          ["phugoid with lag", "1.9 %"],
          ["Dutch roll", "101.8 %"],
          ["Dutch roll with roll", "20.5 %"],
        ],
      );
      // T3153: and how far a derivative may be off before a mode turns.
      const found = modes.margins as Record<"down" | "up", { scale: number | null }[]>;
      const crossed = [...found.down, ...found.up].filter((m) => m.scale !== null).length;
      const margins = tables.find((t) => t.title === MARGINS_TABLE)?.rows ?? [];
      assert.deepStrictEqual([found.down.length, found.up.length, margins.length], [40, 40, crossed]);
      assert.ok(crossed > 3, String(crossed));
      const away = margins.map((row) => Math.abs(parseFloat(row[2]) - 100));
      assert.ok(
        away.every((x, i) => i === 0 || x >= away[i - 1] - 0.11),
        away.join(" "),
      );
    }
    // T3271: the modes as AVL's eigenvalue file, over one that is there: the program's own, of a trim too.
    const dirEig = fs.mkdtempSync(path.join(os.tmpdir(), "volar-eig-"));
    const [mine, own] = ["mine.eig", "own.eig"].map((f) => path.join(dirEig, f));
    fs.writeFileSync(mine, "old");
    const saveModes = () => a.results?.saveModes(vscode.Uri.file(mine));
    if (solved(modes)) {
      const program = path.join(path.dirname(a.serverPath ?? ""), `volar${process.platform === "win32" ? ".exe" : ""}`);
      const volar = (args: string[]) => {
        execFileSync(program, ["modes", vanilla.fsPath, "--case=1", "--quiet", "--force", "--eig", own, ...args]);
        return fs.readFileSync(own, "utf8");
      };
      assert.strictEqual((await saveModes())?.said, "VOLAR: wrote mine.eig, with the modes of one run case.");
      const plain = fs.readFileSync(mine, "utf8");
      assert.strictEqual(plain, volar([]));
      await a.runner?.run(vanilla, 1, { modes: true, trimCl: 0.5 });
      assert.ok(await saveModes());
      const trimmed = fs.readFileSync(mine, "utf8");
      assert.strictEqual(trimmed, volar(["--cl=0.5"]));
      assert.notStrictEqual(trimmed, plain);
      await a.runner?.run(vanilla, 1);
      assert.strictEqual(await saveModes(), undefined, "a run without modes");
      assert.strictEqual(fs.readFileSync(mine, "utf8"), trimmed);
    } else {
      assert.strictEqual(await saveModes(), undefined);
      assert.strictEqual(fs.readFileSync(mine, "utf8"), "old");
    }
    await removeFolder(dirEig);
    // T1912: Modes Options writes both settings and shows the modes again,
    // with their columns; the panel's Options... button asks for it.
    const optioned = (await vscode.commands.executeCommand(COMMANDS.modesOptions, vanilla, 1, {
      conditionNumbers: true,
      levels: "B,I",
    })) as RunAnswer | null;
    const config = () => vscode.workspace.getConfiguration("volar");
    try {
      assert.strictEqual(config().get("conditionNumbers"), true);
      assert.strictEqual(config().get("levels"), "B,I");
      assert.ok(optioned !== null && optioned !== undefined && optioned.schema === 1, JSON.stringify(optioned));
      if (solved(optioned)) {
        const table = resultTables(optioned, 1).tables.find((t) => t.title === MODES_TABLE);
        assert.deepStrictEqual(table?.columns.slice(8), ["condition", "level", "CAP (rad/s)^2/g"]);
        // T2895: the same case again: no number of any table changed, the
        // conjugate eigenvalues' neither.
        const again = a.results?.current?.tables ?? [];
        assert.deepStrictEqual(
          again.flatMap((t) => (t.diffs ?? []).flat()).filter((d) => d !== ""),
          [],
        );
        assert.ok(again.find((t) => t.title === MODES_TABLE)?.diffs !== undefined, "compared with Show Modes' run");
        const options = new Promise<void>((resolve) => {
          const d = a.results?.onDidAskModesOptions(() => {
            d?.dispose();
            resolve();
          });
        });
        assert.strictEqual(a.results?.press("options", MODES_TABLE), true);
        await options;
        await vscode.commands.executeCommand("workbench.action.closeQuickOpen");
        // Without an argument: the run shown, its modes again.
        const shown: RunEvent[] = [];
        const shownSub = a.runner?.onDidRun((e) => shown.push(e));
        await vscode.commands.executeCommand(COMMANDS.modesOptions, undefined, undefined, {
          conditionNumbers: false,
          levels: "",
        });
        shownSub?.dispose();
        assert.deepStrictEqual(
          shown.map((e) => [e.uri, e.case, e.modes, resultTables(e.answer as RunAnswer, 1).tables.length > 0]),
          [[vanilla.toString(), 1, true, true]],
        );
        assert.strictEqual(config().get("levels"), "");
      }
    } finally {
      await config().update("conditionNumbers", undefined, vscode.ConfigurationTarget.Global);
      await config().update("levels", undefined, vscode.ConfigurationTarget.Global);
    }
    // T2827: Check Mesh Convergence answers with the plain run's result and
    // the estimate, which the panel's table shows.
    const checked: RunEvent[] = [];
    const sub1 = a.runner?.onDidRun((e) => checked.push(e));
    const mesh = (await vscode.commands.executeCommand(COMMANDS.checkConvergence, vanilla, 1)) as RunAnswer | null;
    sub1?.dispose();
    assert.ok(mesh !== null && mesh !== undefined && mesh.schema === 1, JSON.stringify(mesh));
    assert.deepStrictEqual(checked, [
      { uri: vanilla.toString(), case: 1, apart: "beta 0", answer: mesh, convergence: true },
    ]);
    if (solved(mesh)) {
      assert.strictEqual(mesh.error, null);
      assert.deepStrictEqual(mesh.result, modes.result);
      const table = resultTables(mesh, 1).tables.find((t) => t.title === CONVERGENCE_TABLE);
      assert.deepStrictEqual(
        table?.rows.map((r) => r[0]),
        [
          "CLtot",
          "CDind",
          // T3791: what the run case's own target, no pitching moment, moves.
          ...["alpha", "aileron", "elevator", "rudder", "CLtot", "CDind"].map((n) => `${n}, trimmed again`),
        ],
      );
    }
    // T3245: Check Large Deflections, the same way.
    const turned: RunEvent[] = [];
    const turnedSub = a.runner?.onDidRun((e) => turned.push(e));
    const whole = (await vscode.commands.executeCommand(COMMANDS.checkDeflections, vanilla, 1)) as RunAnswer | null;
    turnedSub?.dispose();
    assert.ok(whole !== null && whole !== undefined && whole.schema === 1, JSON.stringify(whole));
    assert.deepStrictEqual(turned, [
      { uri: vanilla.toString(), case: 1, apart: "beta 0", answer: whole, wholeAngles: true },
    ]);
    if (solved(whole)) {
      assert.strictEqual(whole.error, null);
      assert.deepStrictEqual(whole.result, modes.result);
      const table = resultTables(whole, 1).tables.find((t) => t.title === WHOLE_ANGLES_TABLE);
      assert.strictEqual(table?.rows[0][0], "alpha");
      assert.strictEqual(table.rows.at(-1)?.[0], "Cntot");
    }
    // T3250: Show Downwash by Source, the same way.
    const washed: RunEvent[] = [];
    const washedSub = a.runner?.onDidRun((e) => washed.push(e));
    const wash = (await vscode.commands.executeCommand(COMMANDS.showDownwash, vanilla, 1)) as RunAnswer | null;
    washedSub?.dispose();
    assert.ok(wash !== null && wash !== undefined && wash.schema === 1, JSON.stringify(wash));
    assert.deepStrictEqual(washed, [
      { uri: vanilla.toString(), case: 1, apart: "beta 0", answer: wash, downwash: true },
    ]);
    if (solved(wash)) {
      const table = resultTables(wash, 1).tables.find((t) => t.title === DOWNWASH_TABLE);
      assert.deepStrictEqual(table?.rows.map((r) => r[0]).slice(0, 3), [
        "H-stab from the flight speed",
        "H-stab from the controls",
        "H-stab from Wing",
      ]);
      assert.ok(!resultTables(whole, 1).tables.some((t) => t.title === DOWNWASH_TABLE));
    }
    // T2671: Show Shear and Bending, the same way.
    const sheared: RunEvent[] = [];
    const shearSub = a.runner?.onDidRun((e) => sheared.push(e));
    const shear = (await vscode.commands.executeCommand(COMMANDS.showShear, vanilla, 1)) as RunAnswer | null;
    shearSub?.dispose();
    assert.ok(shear !== null && shear !== undefined && shear.schema === 1, JSON.stringify(shear));
    assert.deepStrictEqual(sheared, [
      { uri: vanilla.toString(), case: 1, apart: "beta 0", answer: shear, shear: true },
    ]);
    if (solved(shear)) {
      assert.strictEqual(shear.error, null);
      assert.deepStrictEqual(shear.result, modes.result);
      const table = resultTables(shear, 1).tables.find((t) => t.title === SHEAR_TABLE);
      assert.strictEqual(table?.rows.length, 15);
      assert.strictEqual(table.rows[0][0], "Wing: shear");
      assert.ok(!table.caption?.includes("goes on from"), table.caption);
      // T3965: supra's wing in two panels: the root loads with the outer one's.
      const supra = vanilla.with({ path: vanilla.path.replace("vanilla.avl", "supra.avl") });
      const panels = (await vscode.commands.executeCommand(COMMANDS.showShear, supra, 5)) as RunAnswer | null;
      assert.ok(panels !== null && solved(panels), JSON.stringify(panels)?.slice(0, 300));
      const wing = resultTables(panels, 5).tables.find((t) => t.title === SHEAR_TABLE);
      assert.match(wing?.caption ?? "", /\nOuter Wing goes on from the tip of Inner Wing at 2y\/Bref 0\.4706: /);
      assert.match(wing?.caption ?? "", /the root of Inner Wing carries shear 0\.0545581 .* and bending 0\.0110163 /);
    }
    // T1630: Trim with a CL target (given, so no input box) answers as
    // volar/run does and fires one run that remembers the target.
    const sub2 = a.runner?.onDidRun((e) => ran.push(e));
    const trimmed = (await vscode.commands.executeCommand(COMMANDS.trim, vanilla, 1, 0.8)) as RunAnswer | null;
    sub2?.dispose();
    assert.ok(trimmed !== null && trimmed !== undefined && trimmed.schema === 1, JSON.stringify(trimmed));
    assert.deepStrictEqual(ran[1], { uri: vanilla.toString(), case: 1, apart: "beta 0", answer: trimmed, trimCl: 0.8 });
    if (solved(trimmed)) {
      const cl = (trimmed.result as { cases: { totals: { CL: number } }[] }).cases[0].totals.CL;
      assert.ok(Math.abs(cl - 0.8) < 1e-10, String(cl));
    }
    // T3201: Show Shear and Bending with that run shown: its curves.
    if (solved(trimmed)) {
      const again: RunEvent[] = [];
      const sub4 = a.runner?.onDidRun((e) => again.push(e));
      const curves = (await vscode.commands.executeCommand(COMMANDS.showShear)) as RunAnswer | null;
      sub4?.dispose();
      assert.ok(curves !== null && solved(curves), JSON.stringify(curves));
      assert.deepStrictEqual(again[0], {
        uri: vanilla.toString(),
        case: 1,
        apart: "beta 0",
        answer: curves,
        trimCl: 0.8,
        shear: true,
      });
      assert.strictEqual(curves.error, null);
      assert.deepStrictEqual(curves.result, trimmed.result);
      const cl = (curves.shear as { cases: { CL: number }[] }).cases[0].CL;
      assert.ok(Math.abs(cl - 0.8) < 1e-10, String(cl));
      // T3205: and Check Mesh Convergence, at its trimmed state.
      const sub5 = a.runner?.onDidRun((e) => again.push(e));
      const fine = (await vscode.commands.executeCommand(COMMANDS.checkConvergence)) as RunAnswer | null;
      sub5?.dispose();
      assert.ok(fine !== null && solved(fine), JSON.stringify(fine));
      assert.deepStrictEqual(again[1], {
        uri: vanilla.toString(),
        case: 1,
        apart: "beta 0",
        answer: fine,
        trimCl: 0.8,
        convergence: true,
      });
      assert.strictEqual(fine.error, null);
      assert.deepStrictEqual(fine.result, trimmed.result);
      const lift = (fine.convergence as { CL: { mesh: number; twice: number } }).CL;
      assert.ok(Math.abs(lift.mesh - 0.8) < 1e-10 && Math.abs(lift.twice - 0.8) > 1e-6, JSON.stringify(lift));
      // T3791: the case trimmed again on the finer mesh has the lift there too.
      const own = fine.trimConvergence as { CL: { twice: number }; moved: { name: string }[] };
      assert.ok(Math.abs(own.CL.twice - 0.8) < 1e-10, JSON.stringify(own));
      const { tables } = resultTables(fine, 1);
      const rows = tables.find((t) => t.title === CONVERGENCE_TABLE)?.rows.map((r) => r[0]) ?? [];
      assert.ok(own.moved.length > 0 && own.moved[0].name === "alpha", JSON.stringify(own));
      assert.deepStrictEqual(rows, [
        "CLtot",
        "CDind",
        ...[...own.moved.map((m) => m.name), "CLtot", "CDind"].map((n) => `${n}, trimmed again`),
      ]);
    }
    // T1648: Trim with run options (given, so no questions) keeps only the
    // targets set: an empty zero-moment list is no target.
    const sub3 = a.runner?.onDidRun((e) => ran.push(e));
    const level = (await vscode.commands.executeCommand(COMMANDS.trim, vanilla, 1, {
      trimVelocity: 30,
      zeroMoments: { cm: [], roll: ["aileron"] },
      modes: true,
    })) as RunAnswer | null;
    sub3?.dispose();
    assert.ok(level !== null && level !== undefined && level.schema === 1, JSON.stringify(level));
    // T1673: with modes, the trimmed case's modes come too.
    assert.deepStrictEqual(ran[2], {
      uri: vanilla.toString(),
      case: 1,
      apart: "beta 0",
      answer: level,
      trimVelocity: 30,
      zeroMoments: { roll: ["aileron"] },
      modes: true,
    });
    if (solved(level)) {
      assert.ok(level.modes !== null && level.modes !== undefined, "the trimmed modes JSON");
    }
    // T1679: Trim to This CL with a given CL runs the trim as Trim does.
    const sub4 = a.runner?.onDidRun((e) => ran.push(e));
    const atCl = (await vscode.commands.executeCommand(COMMANDS.trimToCl, vanilla, 1, 0.9)) as RunAnswer | null;
    sub4?.dispose();
    assert.ok(atCl !== null && atCl !== undefined && atCl.schema === 1, JSON.stringify(atCl));
    assert.deepStrictEqual(ran[3], { uri: vanilla.toString(), case: 1, apart: "beta 0", answer: atCl, trimCl: 0.9 });
    if (solved(atCl)) {
      const cl = (atCl.result as { cases: { totals: { CL: number } }[] }).cases[0].totals.CL;
      assert.ok(Math.abs(cl - 0.9) < 1e-10, String(cl));
    }
    // T3316: Trim with the center of gravity at another place (vanilla's own
    // is x 0.65, its Cref 0.9): the static margin of the results panel's table
    // moves by the way it went, 0.09 or 10 % of Cref, and 0.9 % more, since
    // the trim there moves the neutral point aft.
    const sub5 = a.runner?.onDidRun((e) => ran.push(e));
    const margins: number[] = [];
    for (const x of [0.65, 0.56]) {
      const at = (await vscode.commands.executeCommand(COMMANDS.trim, vanilla, 1, { trimCg: x })) as RunAnswer | null;
      assert.ok(at !== null && at !== undefined && at.schema === 1, JSON.stringify(at));
      const { apart, ...e } = ran[ran.length - 1];
      assert.strictEqual(apart, "beta 0");
      assert.deepStrictEqual(e, { uri: vanilla.toString(), case: 1, answer: at, trimCg: x });
      if (solved(at)) {
        const table = resultTables(at, 1).tables.find((t) => t.title === "Stability");
        const row = table?.rows.find((r) => r[0].startsWith("Static margin"));
        margins.push(Number(row?.[1]));
      }
    }
    sub5?.dispose();
    if (margins.length > 0) {
      assert.strictEqual(margins.length, 2);
      const moved = margins[1] - margins[0];
      assert.ok(moved > 10 && moved < 12, margins.join(" "));
    }
    // T3914: Trim with the center of gravity at a static margin: 10 % is what the results panel's table says.
    const sub7 = a.runner?.onDidRun((e) => ran.push(e));
    const ten = { trimStaticMargin: 10 };
    const at10 = (await vscode.commands.executeCommand(COMMANDS.trim, vanilla, 1, ten)) as RunAnswer | null;
    sub7?.dispose();
    assert.ok(at10 !== null && at10 !== undefined && at10.schema === 1, JSON.stringify(at10));
    const { apart, ...e10 } = ran[ran.length - 1];
    assert.strictEqual(apart, "beta 0");
    assert.deepStrictEqual(e10, { uri: vanilla.toString(), case: 1, answer: at10, ...ten });
    if (solved(at10)) {
      const table = resultTables(at10, 1).tables.find((t) => t.title === "Stability");
      const row = table?.rows.find((r) => r[0].startsWith("Static margin"));
      assert.ok(Math.abs(Number(row?.[1]) - 10) < 1e-3, row?.join(" "));
    }
    // T3895: Trim with a load factor: the lift at 2 g is twice that at 1 g.
    const sub6 = a.runner?.onDidRun((e) => ran.push(e));
    const lifts: number[] = [];
    for (const g of [1, 2]) {
      const at = (await vscode.commands.executeCommand(COMMANDS.trim, vanilla, 1, {
        trimLoadFactor: g,
      })) as RunAnswer | null;
      assert.ok(at !== null && at !== undefined && at.schema === 1, JSON.stringify(at));
      if (solved(at)) {
        lifts.push((at.result as { cases: { totals: { CL: number } }[] }).cases[0].totals.CL);
      }
    }
    sub6?.dispose();
    assert.strictEqual(ran[ran.length - 1].trimLoadFactor, 2);
    if (lifts.length > 0) {
      assert.ok(Math.abs(lifts[1] / lifts[0] - 2) < 1e-10, lifts.join(" "));
    }
    // T1625: Open Settings searches VS Code's settings for VOLAR's own.
    assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.openSettings), "@ext:volar.volar");
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    // Copies, so nothing is written next to the samples.
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-commands-"));
    fs.copyFileSync(path.join(folder.uri.fsPath, "vanilla.avl"), path.join(dir, "vanilla.avl"));
    fs.writeFileSync(path.join(dir, "v.sweep.toml"), 'schema = 1\nmodel = "vanilla.avl"\n');
    const trusted = vscode.workspace.isTrusted;
    const before = vscode.window.terminals.length;
    assert.strictEqual(
      await vscode.commands.executeCommand(COMMANDS.exportStl, vscode.Uri.file(path.join(dir, "vanilla.avl"))),
      trusted,
    );
    assert.strictEqual(
      await vscode.commands.executeCommand(COMMANDS.runSweep, vscode.Uri.file(path.join(dir, "v.sweep.toml"))),
      trusted,
    );
    // T2227: Check Sweep File starts its own terminal.
    assert.strictEqual(
      await vscode.commands.executeCommand(COMMANDS.checkSweep, vscode.Uri.file(path.join(dir, "v.sweep.toml"))),
      trusted,
    );
    if (trusted) {
      const names = vscode.window.terminals.slice(before).map((t) => t.name);
      assert.deepStrictEqual(names, ["VOLAR STL", "VOLAR sweep", "VOLAR check"]);
    }
    // Without a sweep file (no argument, no sweep editor) it warns and starts nothing.
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    const count = vscode.window.terminals.length;
    assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.checkSweep), false);
    assert.strictEqual(vscode.window.terminals.length, count);
    vscode.window.terminals.slice(before).forEach((t) => t.dispose());
    // Run Case with a case number runs it (the results panel shows it).
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const answer = await vscode.commands.executeCommand<RunAnswer | null>(COMMANDS.runCase, uri, 3);
    assert.strictEqual(answer?.schema, 1);
    solved(answer);
    assert.strictEqual(a.results?.last?.case, 3);
  });

  test("T3218, T3233: Check All Models marks every model and the files beside it, open or not", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    const a = await ext?.activate();
    assert.ok(a?.client, "the server is running");
    const dir = vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? "";
    const models = fs.readdirSync(dir).filter((n) => /\.(avl|mass|run|polars|sweep\.toml)$/i.test(n));
    const count = (uri: vscode.Uri, severity: vscode.DiagnosticSeverity) =>
      vscode.languages.getDiagnostics(uri).filter((d) => d.severity === severity).length;
    try {
      const files = await vscode.commands.executeCommand<CheckedModel[]>(COMMANDS.checkModels);
      const uris = files.map((f) => vscode.Uri.parse(f.uri));
      assert.deepStrictEqual(uris.map((u) => path.basename(u.fsPath)).sort(), models.sort());
      const countOf = (end: string) => models.filter((n) => n.toLowerCase().endsWith(end)).length;
      const counts = [".avl", ".mass", ".run"].map(countOf);
      assert.ok(counts[0] > 50 && counts[1] >= 10 && counts[2] >= 16, counts.join(" "));
      // The Problems panel lists them: the marks counted in the answer.
      for (const [k, uri] of uris.entries()) {
        const { Error, Warning } = vscode.DiagnosticSeverity;
        assert.deepStrictEqual(
          [count(uri, Error), count(uri, Warning)],
          [files[k].errors, files[k].warnings],
          files[k].uri,
        );
      }
      // An editor of one with marks shows the same ones.
      const marked = uris[files.findIndex((f) => (f.warnings ?? 0) > 0)];
      const shown = () => vscode.languages.getDiagnostics(marked).map((d) => [d.range.start.line, d.message]);
      const before = shown();
      assert.ok(before.length > 0);
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(marked));
      // Any answer comes after the marks of the file just opened.
      await a.client.sendRequest("volar/runCases", { textDocument: { uri: marked.toString() } });
      assert.deepStrictEqual(shown(), before);
    } finally {
      await a.client.sendRequest("volar/checkFiles", { uris: [] });
    }
    // All gone, but for the models still open.
    const open = new Set(vscode.workspace.textDocuments.map((d) => d.uri.toString()));
    const left = vscode.languages
      .getDiagnostics()
      .filter(([uri, d]) => /\.(avl|mass|run)$/i.test(uri.path) && d.length > 0);
    assert.deepStrictEqual(
      left.map(([uri]) => uri.toString()).filter((u) => !open.has(u)),
      [],
    );
  });

  // T2588: from a folder whose name every shell would read otherwise, in the
  // system's own default shell, with the volar program itself.
  test("T2588: Export STL, Run Sweep and Check Sweep File work from a folder with an odd name", async function () {
    if (!vscode.workspace.isTrusted || process.env.VOLAR_EXPECT_BUNDLED !== "1") {
      this.skip();
    }
    this.timeout(150_000);
    const windows = process.platform === "win32";
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const base = fs.mkdtempSync(path.join(os.tmpdir(), "volar-odd-"));
    const dir = path.join(base, "it's b\u00fcndled \u7ffc $HOME `x` & 50%");
    fs.mkdirSync(dir);
    for (const f of ["vanilla.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const sweep = (name: string, model: string) => {
      const file = path.join(dir, `${name}.sweep.toml`);
      fs.writeFileSync(
        file,
        `[sweep]\nmodel = "${model}"\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n\n[output]\ncsv = "${name}.csv"\n`,
      );
      return vscode.Uri.file(file);
    };
    const good = sweep("good", "vanilla.avl");
    const bad = sweep("bad", "none.avl");
    const before = vscode.window.terminals.length;
    const codes: [string, number | undefined][] = [];
    // Every command each terminal ran (one), whatever line the shell reports for it.
    const lines: string[] = [];
    const sub = vscode.window.onDidEndTerminalShellExecution((e) => {
      codes.push([e.terminal.name, e.exitCode]);
      lines.push(e.execution.commandLine.value);
    });
    // The messages after each command come from the same report.
    const said: string[] = [];
    const { showInformationMessage: info, showErrorMessage: error } = vscode.window;
    const say = (text: string) => {
      said.push(text);
      return Promise.resolve(undefined);
    };
    const sayError = (text: string) => say(`error: ${text}`);
    Object.assign(vscode.window, { showInformationMessage: say, showErrorMessage: sayError });
    const until = async (done: () => boolean, ms = 40_000) => {
      const end = Date.now() + ms;
      while (!done() && Date.now() < end) {
        await new Promise((r) => setTimeout(r, 200));
      }
      return done();
    };
    const ends = (file: string, text: string) => fs.existsSync(file) && fs.readFileSync(file, "utf8").includes(text);
    try {
      const run = async (command: string, uri: vscode.Uri, to?: vscode.Uri) =>
        assert.strictEqual(await vscode.commands.executeCommand(command, uri, to), true);
      await run(COMMANDS.exportStl, vscode.Uri.file(path.join(dir, "vanilla.avl")));
      const stl = path.join(dir, "vanilla.stl");
      assert.ok(await until(() => fs.existsSync(stl) && fs.statSync(stl).size > 84), "no STL file");
      await run(COMMANDS.runSweep, good);
      const csv = path.join(dir, "good.csv");
      assert.ok(await until(() => ends(csv, "\n2,")), "no CSV file");
      // T2809: the sweep's one geometry with its airfoil, and the points' list.
      const models = path.join(dir, "the models");
      fs.mkdirSync(models);
      await run(COMMANDS.writeModels, good, vscode.Uri.file(models));
      const list = path.join(models, "models.csv");
      assert.ok(await until(() => ends(list, "\nmodel-1.avl,2\n")), "no list of models");
      assert.deepStrictEqual(fs.readdirSync(models).sort(), ["model-1.avl", "models.csv", "sd7037.dat"]);
      assert.strictEqual(fs.readFileSync(list, "utf8"), "model,alpha\nmodel-1.avl,0\nmodel-1.avl,2\n");
      // Over models that are there it asks first; "no" starts nothing.
      const { showWarningMessage: warning } = vscode.window;
      const asked: string[] = [];
      const no = (text: string) => Promise.resolve(void asked.push(text));
      Object.assign(vscode.window, { showWarningMessage: no });
      const count = vscode.window.terminals.length;
      try {
        const again = vscode.commands.executeCommand(COMMANDS.writeModels, good, vscode.Uri.file(models));
        assert.strictEqual(await again, false);
      } finally {
        Object.assign(vscode.window, { showWarningMessage: warning });
      }
      const shown = vscode.Uri.file(models).fsPath;
      assert.deepStrictEqual(asked, [`VOLAR: ${shown} has a sweep's models already. Replace those of the same names?`]);
      assert.strictEqual(vscode.window.terminals.length, count);
      await run(COMMANDS.checkSweep, good);
      await run(COMMANDS.checkSweep, bad);
      // Where the shell tells its commands' ends (always on the CI's Linux): the exit codes.
      // Elsewhere VS Code may report an end without its code (its shell scripts do when the
      // shell gives them no command line, and so it was once on GitHub's Mac): no message
      // comes for that command then, and the codes and messages of the others are right.
      const withCode = () => codes.filter(([, code]) => code !== undefined);
      const told = await until(() => withCode().length >= 5, process.platform === "linux" ? 40_000 : 15_000);
      if (process.platform === "linux") {
        assert.ok(told, JSON.stringify([codes, lines]));
        assert.strictEqual(codes.length, 5, JSON.stringify([codes, lines]));
      }
      const wanted = [
        ["VOLAR check", 0],
        ["VOLAR check", 1],
        ["VOLAR models", 0],
        ["VOLAR STL", 0],
        ["VOLAR sweep", 0],
      ];
      const messages = [
        // T2700: one message for each checked file.
        "VOLAR: good.sweep.toml has no errors; its terminal shows any warnings.",
        "error: VOLAR: bad.sweep.toml can't run as it is (exit code 1); its terminal says why.",
        `VOLAR: the models of good.sweep.toml are in ${shown}, and models.csv says which point has which.`,
        // T2970: with what the mesh lacks, as the server's program says it.
        "VOLAR: wrote vanilla.stl. Left out, with no thickness: H-stab, V-stab (see the setting volar.stlFlatThickness). Thinnest wing section: 0.0555 in the model's units (Wing, section 2).",
        "VOLAR: 2 points: 2 solved, 0 failed; wrote good.csv.",
      ];
      const ran = withCode().sort((a, b) => a[0].localeCompare(b[0]) || (a[1] ?? 0) - (b[1] ?? 0));
      const all = JSON.stringify([codes, lines, said]);
      const at = ran.map((r) => wanted.findIndex((w) => w[0] === r[0] && w[1] === r[1]));
      assert.ok(!at.includes(-1), all);
      assert.strictEqual(new Set(at).size, at.length, all);
      if (told) {
        assert.deepStrictEqual(ran, wanted);
      }
      if (codes.length >= 5) {
        assert.ok(await until(() => said.length >= ran.length, 10_000), all);
        assert.deepStrictEqual(said.sort(), at.map((k) => messages[k]).sort(), all);
      }
      if (ran.some(([name]) => name === "VOLAR models")) {
        const tabs = () => vscode.window.visibleTextEditors.map((e) => path.basename(e.document.fileName));
        assert.ok(await until(() => tabs().includes("models.csv"), 10_000), JSON.stringify(tabs()));
      }
      // Only these files: nothing written elsewhere under a misread name.
      assert.deepStrictEqual(fs.readdirSync(base), [path.basename(dir)]);
      assert.deepStrictEqual(fs.readdirSync(dir).sort(), [
        "bad.sweep.toml",
        "good.csv",
        "good.sweep.toml",
        "sd7037.dat",
        "the models",
        "vanilla.avl",
        "vanilla.stl",
      ]);
    } finally {
      sub.dispose();
      Object.assign(vscode.window, { showInformationMessage: info, showErrorMessage: error });
      vscode.window.terminals.slice(before).forEach((t) => t.dispose());
      // Windows can't remove a folder a closing shell still stands in.
      if (!windows) {
        await removeFolder(base);
      }
    }
  });

  // T2566: the terminal finds the program volar.cliPath names, not PATH's.
  test("Export STL's terminal runs the volar program of volar.cliPath", async function () {
    if (!vscode.workspace.isTrusted) {
      this.skip();
    }
    const windows = process.platform === "win32";
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    // T3737: the server starts with its own program also where no test ran before this one.
    await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar cli "));
    fs.copyFileSync(path.join(folder.uri.fsPath, "bd.avl"), path.join(dir, "bd.avl"));
    const program = path.join(dir, windows ? "volar.cmd" : "volar");
    const args = path.join(dir, "args.txt");
    fs.writeFileSync(
      program,
      windows
        ? "@echo %*> args.txt\r\n"
        : '#!/bin/sh\ncase "$*" in *--json*) exit 1;; esac\nprintf "%s\\n" "$@" > args.txt\n',
      {
        mode: 0o755,
      },
    );
    const config = vscode.workspace.getConfiguration("volar");
    const before = vscode.window.terminals.length;
    const said: string[][] = [];
    const { showInformationMessage: info, showErrorMessage: error } = vscode.window;
    /** T3737: the button pressed in the next messages, and the pages opened instead of a browser's. */
    let press: string | undefined;
    const opened: string[] = [];
    const { openExternal } = vscode.env;
    const say =
      (kind: string) =>
      (...words: string[]) => {
        said.push([kind, ...words]);
        return Promise.resolve(words.slice(1).find((button) => button === press));
      };
    Object.assign(vscode.window, { showInformationMessage: say("info"), showErrorMessage: say("error") });
    try {
      await config.update("cliPath", program, vscode.ConfigurationTarget.Global);
      await config.update("stlFlatThickness", 0.12, vscode.ConfigurationTarget.Global);
      const avl = vscode.Uri.file(path.join(dir, "bd.avl"));
      assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.exportStl, avl), true);
      const options = vscode.window.terminals[before].creationOptions as vscode.TerminalOptions;
      const value = Object.values(options.env ?? {})[0];
      assert.ok(value?.startsWith(dir + path.delimiter), String(value));
      // The shells of the CI's Linux and macOS read the line; Windows' take their own time.
      if (!windows) {
        const end = Date.now() + 20000;
        while (!fs.existsSync(args) && Date.now() < end) {
          await new Promise((r) => setTimeout(r, 200));
        }
        await new Promise((r) => setTimeout(r, 200));
        assert.deepStrictEqual(fs.readFileSync(args, "utf8").trimEnd().split("\n"), [
          "stl",
          avl.fsPath,
          "-o",
          path.join(path.dirname(avl.fsPath), "bd.stl"),
          "--flat-thickness",
          "0.12",
        ]);
      }
      // T2567: where the terminal tells when a command ends, one message with the
      // file's name comes after a good export and one with the exit code after a bad one.
      const tells = async (avlFile: vscode.Uri, at: number) => {
        assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.exportStl, avlFile), true);
        return told(vscode.window.terminals[at]);
      };
      /** What is said of the command in `term`, once it is. */
      const told = async (term: vscode.Terminal) => {
        const end = Date.now() + 20000;
        while (said.length === 0 && Date.now() < end) {
          await new Promise((r) => setTimeout(r, 200));
        }
        assert.ok(term.shellIntegration !== undefined, `no shell integration; said ${JSON.stringify(said)}`);
        return said.splice(0);
      };
      if (process.platform === "linux") {
        // T2982: the server's own program says it, where there is one.
        const thinnest =
          process.env.VOLAR_EXPECT_BUNDLED === "1"
            ? " Thinnest wing section: 0.36 in the model's units (Horizontal_tail, section 2)."
            : "";
        // T4014: the first export's own message, which a busy machine gives late: the next one's is not it.
        assert.deepStrictEqual(await told(vscode.window.terminals[before]), [
          ["info", `VOLAR: wrote bd.stl.${thinnest}`, "Show in Folder"],
        ]);
        assert.deepStrictEqual(await tells(avl, before + 1), [
          ["info", `VOLAR: wrote bd.stl.${thinnest}`, "Show in Folder"],
        ]);
        // T2574: with the file there already.
        fs.writeFileSync(path.join(dir, "bd.stl"), "solid old\nendsolid old\n");
        assert.deepStrictEqual(await tells(avl, before + 2), [
          ["info", `VOLAR: replaced bd.stl.${thinnest}`, "Show in Folder"],
        ]);
        // T3737: with a tail and a fin that cross the message names them, and a button
        // opens the page on what a mesher does with them.
        fs.copyFileSync(path.join(folder.uri.fsPath, "plane.avl"), path.join(dir, "plane.avl"));
        const plane = vscode.Uri.file(path.join(dir, "plane.avl"));
        Object.assign(vscode.env, {
          openExternal: (page: vscode.Uri) => Promise.resolve(opened.push(page.toString(true)) > 0),
        });
        press = "About Overlaps";
        const [[kind, words, ...buttons], ...others] = await tells(plane, before + 3);
        assert.deepStrictEqual([kind, others], ["info", []]);
        assert.ok(words.startsWith("VOLAR: wrote plane.stl."), words);
        if (thinnest === "") {
          assert.deepStrictEqual([buttons, opened], [["Show in Folder"], []]);
        } else {
          assert.match(words, / Solids that overlap: STAB with FIN\. OpenFOAM/);
          assert.deepStrictEqual(buttons, ["Show in Folder", "About Overlaps"]);
          await new Promise((r) => setTimeout(r, 200));
          assert.deepStrictEqual(opened, [
            "https://github.com/KAISHI0424/VOLAR/blob/main/docs/stl-export.md#solids-that-cross",
          ]);
        }
        press = undefined;
        fs.writeFileSync(program, "#!/bin/sh\nexit 3\n", { mode: 0o755 });
        assert.deepStrictEqual(await tells(avl, before + 4), [
          ["error", "VOLAR: Export STL failed (exit code 3); its terminal says why."],
        ]);
      }
    } finally {
      Object.assign(vscode.window, { showInformationMessage: info, showErrorMessage: error });
      Object.assign(vscode.env, { openExternal });
      await config.update("cliPath", undefined, vscode.ConfigurationTarget.Global);
      await config.update("stlFlatThickness", undefined, vscode.ConfigurationTarget.Global);
      vscode.window.terminals.slice(before).forEach((t) => t.dispose());
      // Windows can't remove a folder a closing shell still stands in.
      if (!windows) {
        await removeFolder(dir);
      }
    }
  });

  test("T3285: the root locus has a sweep to pick with a volar program, and says why there is none without", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.roots);
    const uri = vscode.Uri.file(path.join(vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "", "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { roots } = a;
    const drawn = new Promise<RootsDrawn>((resolve) => {
      const sub = roots.onDidDraw((d) => {
        if (d.title === "bd.avl, every run case") {
          sub.dispose();
          resolve(d);
        }
      });
    });
    const found = await vscode.commands.executeCommand("volar.showRootLocus", uri);
    const { roots: count, sweep, note } = await drawn;
    if (found === true) {
      assert.deepStrictEqual([count > 0, sweep, note], [true, { what: "" }, ""]);
    } else {
      assert.deepStrictEqual([count, sweep], [0, {}]);
      assert.match(note, /^can't (find the volar program|run )/);
    }
  });

  test("T3350: the frequency response has states with a volar program, and says why there are none without", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.bode);
    const { bode } = a;
    const uri = vscode.Uri.file(path.join(vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "", "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const drawn = new Promise<BodeDrawn>((resolve) => {
      const sub = bode.onDidDraw((d) => {
        if (d.title.startsWith("bd.avl, case 1")) {
          sub.dispose();
          resolve(d);
        }
      });
    });
    const found = await vscode.commands.executeCommand("volar.showFrequencyResponse", uri, 1);
    const { states, note, input } = await drawn;
    assert.strictEqual(input, "control:elevator");
    if (found === true) {
      assert.deepStrictEqual([states, note], [["u", "w", "q", "theta"], ""]);
    } else {
      assert.deepStrictEqual(states, []);
      assert.match(note, /^can't (find the volar program|run )/);
    }
  });

  test("T3354: the time response has states with a volar program, and says why there are none without", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.response);
    const { response } = a;
    const uri = vscode.Uri.file(path.join(vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "", "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const drawn = new Promise<ResponseDrawn>((resolve) => {
      const sub = response.onDidDraw((d) => {
        if (d.title.startsWith("bd.avl, case 1")) {
          sub.dispose();
          resolve(d);
        }
      });
    });
    const found = await vscode.commands.executeCommand("volar.showTimeResponse", uri, 1);
    const { states, note, input } = await drawn;
    assert.strictEqual(input, "control:elevator");
    if (found === true) {
      assert.deepStrictEqual([states, note], [["u", "w", "q", "theta"], ""]);
    } else {
      assert.deepStrictEqual(states, []);
      assert.match(note, /^can't (find the volar program|run )/);
    }
  });
});
