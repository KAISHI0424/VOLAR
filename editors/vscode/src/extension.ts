// VOLAR extension entry point (T500, T506).
//
// Every feature registers itself here: commands live in `src/commands/`,
// tree nodes in `src/tree/`, side panels in `src/panels/` (the 3D view, T513) (see the design plan,
// https://claude.ai/artifact/2zVZaKdha9JCV3MmJ29Gs2).

import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { startClient } from "./server";
import { serverPathSetting } from "./trust";
import { watchOutsideFolders } from "./sweep-watch";
import {
  GeometryPanel,
  SHOW_GEOMETRY_COMMAND,
  TOGGLE_IN_GEOMETRY_COMMAND,
  VIEW_TYPE,
  type AnimationWanted,
} from "./panels/geometry";
import { SHOW_TREFFTZ_COMMAND, TREFFTZ_VIEW_TYPE, TrefftzPanel } from "./panels/trefftz";
import { ROOTS_VIEW_TYPE, RootsPanel, SHOW_ROOTS_COMMAND } from "./panels/roots";
import { BODE_VIEW_TYPE, BodePanel } from "./panels/bode";
import { RESPONSE_VIEW_TYPE, ResponsePanel } from "./panels/response";
import { STALL_VIEW_TYPE, StallPanel } from "./panels/stall";
import { newNames } from "./panels/rename-order";
import { followRenames } from "./panels/renamed-forms";
import { RESULTS_VIEW_TYPE, ResultsPanel } from "./panels/results";
import { partOf, stripNodeOf } from "./panels/selection";
import {
  COPY_FAILED_PARAMETERS_COMMAND,
  RERUN_FAILED_SWEEP_COMMAND,
  NEW_SWEEP_FILE_COMMAND,
  OPEN_SWEEP_EDITOR_COMMAND,
  SWEEP_EDITOR_VIEW_TYPE,
  SweepEditorProvider,
} from "./panels/sweep";
import {
  RERUN_CHOICES,
  type SweepKind,
  freeSweepName,
  polarCase,
  polarSweep,
  starterSweep,
  sweepCsvName,
  sweepKinds,
} from "./panels/sweep-files";
import { SavedFiles, affects, companionRenames, polarFiles } from "./commands/autorun";
import { COMMANDS, MESSAGES, SETTINGS_QUERY } from "./commands/messages";
import { COMPARE_SAVED_COMMAND, compareSaved } from "./commands/compare-saved";
import { DUPLICATE_COMMAND, duplicateModel } from "./commands/duplicate";
import { NEW_MASS_COMMAND, newMassFile } from "./commands/mass";
import { MASS_TABLE_COMMAND, MassTables } from "./commands/mass-table";
import { NEW_POLARS_COMMAND, newPolarsFile } from "./commands/polars";
import { writeNew } from "./save-file";
import { SAVE_UTF8_COMMAND, saveAsUtf8 } from "./commands/save-utf8";
import { NACA_AIRFOIL_COMMAND, NEW_AIRFOIL_COMMAND, newAirfoilFile, useNacaAirfoil, type NacaFix } from "./commands/naca";
import { avlTarget, registerCommands } from "./commands/palette";
import { terminalEnv, volarProgram } from "./program";
import { readSettings } from "./settings";
import { CaseRunner, openForServer } from "./commands/run";
import { compareOptions, optionsOf } from "./commands/report";
import { ModelStatusBar } from "./status/bar";
import { ModelTreeProvider, REVEAL_COMMAND, SHOW_RESULTS_COMMAND, revealLine, showFile } from "./tree/provider";
import { LATIN1, REOPEN, REOPEN_COMMAND, UTF8, latin1Note, latin1Unsaved, lostLetters } from "./latin1";
import { HIDDEN, nulRuns } from "./nul-bytes";
import type { RunCases } from "./tree/model";
import { runFileOf, sameFile } from "./tree/nodes";
import { sayNamed, type NamedLine } from "./commands/deleted-names";
import { keptLine, keptText, mayName, namedLines } from "./commands/renamed-names";
import type { RenamedNames } from "./commands/renamed-names";
import { sweepItemFile, sweepRenames } from "./tree/sweeps";

/** Language ids contributed in `package.json`, one per AVL file kind. */
export const LANGUAGE_IDS = {
  configuration: "avl",
  mass: "avl-mass",
  run: "avl-run",
  polars: "avl-polars",
  sweep: "volar-sweep",
} as const;

/** What `activate` returns; tests use it to reach the extension's parts. */
export interface VolarApi {
  /** The extension's version from `package.json`. */
  readonly version: string;
  /** The language client, if the server was found and started. */
  readonly client: LanguageClient | undefined;
  /** The VOLAR Model tree, if the server is running. */
  readonly tree: ModelTreeProvider | undefined;
  /** The server binary in use, if one was found. */
  readonly serverPath: string | undefined;
  /** The status bar item with the active model's counts, if the server is running. */
  readonly status: ModelStatusBar | undefined;
  /** The 3D geometry panel (T513), if the server is running. */
  readonly geometry: GeometryPanel | undefined;
  /** The Trefftz plane panel (T2842), if the server is running. */
  readonly trefftz: TrefftzPanel | undefined;
  /** The root locus panel (T2845), if the server is running. */
  readonly roots: RootsPanel | undefined;
  /** The stall curve panel (T3009), if the server is running. */
  readonly stall: StallPanel | undefined;
  /** The frequency response panel (T3350), if the server is running. */
  readonly bode: BodePanel | undefined;
  /** The time response panel (T3354), if the server is running. */
  readonly response: ResponsePanel | undefined;
  /** The sweep editor (T1616), if the server is running. */
  readonly sweepEditor: SweepEditorProvider | undefined;
  /** Runs run cases from the tree (T119), if the server is running. */
  readonly runner: CaseRunner | undefined;
  /** The results panel (T120), if the server is running. */
  readonly results: ResultsPanel | undefined;
  /** T2840: how many runs of NUL bytes are hidden in the visible editor of a file (0 when it has none). */
  readonly nuls: (uri: vscode.Uri) => number;
  /** T3194: the notes on Latin-1 files shown as UTF-8. */
  readonly latin1: Latin1Notes;
}

/** T3194: which files a note was shown for, and what its button does. */
export interface Latin1Notes {
  /** Whether the note came for the file. */
  readonly noted: (uri: vscode.Uri) => boolean;
  /** The note's button: reads the file again as Latin-1; false when its editor has changes. */
  readonly reopen: (document: vscode.TextDocument) => Promise<boolean>;
}

let client: LanguageClient | undefined;

/** The `volar.*` settings now (T131). */
export function settings() {
  const c = vscode.workspace.getConfiguration("volar");
  return readSettings((k) => c.get(k));
}

export async function activate(context: vscode.ExtensionContext): Promise<VolarApi> {
  const version: string = context.extension.packageJSON.version;
  context.subscriptions.push(
    vscode.commands.registerCommand("volar.showVersion", () =>
      vscode.window.showInformationMessage(`VOLAR ${version}`),
    ),
    vscode.commands.registerCommand(REVEAL_COMMAND, revealLine),
    // T1625: VS Code's Settings editor filtered to VOLAR's settings (the
    // query is returned, for tests).
    vscode.commands.registerCommand(COMMANDS.openSettings, async () => {
      await vscode.commands.executeCommand("workbench.action.openSettings", SETTINGS_QUERY);
      return SETTINGS_QUERY;
    }),
  );
  const nuls = hideNuls(context);
  const latin1 = noteLatin1(context);
  const started = await startClient(context);
  client = started?.client;
  let tree: ModelTreeProvider | undefined;
  let status: ModelStatusBar | undefined;
  let geometry: GeometryPanel | undefined;
  let trefftz: TrefftzPanel | undefined;
  let roots: RootsPanel | undefined;
  let stall: StallPanel | undefined;
  let bode: BodePanel | undefined;
  let response: ResponsePanel | undefined;
  let sweepEditor: SweepEditorProvider | undefined;
  let runner: CaseRunner | undefined;
  let results: ResultsPanel | undefined;
  if (client !== undefined) {
    // T2385, T3904: files outside the workspace follow the files they read too.
    context.subscriptions.push(watchOutsideFolders(client));
    const r = new CaseRunner(client, () => settings());
    runner = r;
    const rp = new ResultsPanel(
      context.extensionUri,
      () => settings().numberFormat,
      () => settings().differences,
    );
    results = rp;
    context.subscriptions.push(
      r,
      rp,
      r.onDidRun((e) => rp.show(e)),
      // T131: panels come back after a reload.
      vscode.window.registerWebviewPanelSerializer(RESULTS_VIEW_TYPE, {
        deserializeWebviewPanel: async (p) => rp.restore(p),
      }),
      // T2919: the run of a restored page again, for its buttons and comparison; a failure leaves the page as it is.
      rp.onDidComeBack(
        (w) => void r.run(vscode.Uri.parse(w.uri), w.case, w.options, () => rp.current === undefined && rp.isOpen),
      ),
      ...autoRun(client, r, rp),
    );
    // T2566: the program Run Case uses, for the terminal commands and the sweep editor.
    const windows = process.platform === "win32";
    const program = (): string | undefined => {
      const cli = serverPathSetting(
        vscode.workspace.getConfiguration("volar").inspect<string>("cliPath"),
        vscode.workspace.isTrusted,
      );
      return volarProgram(cli, process.env, started?.serverPath, fs.existsSync, windows);
    };
    sweepEditor = new SweepEditorProvider(context.extensionUri, client);
    context.subscriptions.push(
      sweepEditor,
      vscode.window.registerCustomEditorProvider(SWEEP_EDITOR_VIEW_TYPE, sweepEditor),
      followRenames(SWEEP_EDITOR_VIEW_TYPE, /\.sweep\.toml$/i),
    );
    tree = new ModelTreeProvider(client, () => settings().stlFlatThickness);
    const view = vscode.window.createTreeView("volar.model", { treeDataProvider: tree, showCollapseAll: true });
    tree.view = view;
    const t = tree;
    const isShownRun = (d: vscode.TextDocument) =>
      d.languageId === LANGUAGE_IDS.run &&
      t.document !== undefined &&
      sameFile(d.uri.fsPath, runFileOf(t.document.fsPath));
    context.subscriptions.push(
      tree,
      view,
      vscode.window.onDidChangeActiveTextEditor((e) => t.turned(e)),
      vscode.workspace.onDidChangeConfiguration((e) => {
        if (e.affectsConfiguration("volar.stlFlatThickness")) {
          t.rebuild();
        }
      }),
      // A saved .run file changes the run cases.
      vscode.workspace.onDidSaveTextDocument((d) => {
        if (d.languageId === LANGUAGE_IDS.run) {
          t.schedule();
        }
      }),
      // T1619: so do edits to the shown file's .run editor (the server
      // reads it unsaved), and closing it unsaved.
      vscode.workspace.onDidChangeTextDocument((e) => {
        if (e.document.uri.toString() === t.document?.toString() || isShownRun(e.document)) {
          t.schedule();
        }
      }),
      vscode.workspace.onDidCloseTextDocument((d) => {
        if (isShownRun(d)) {
          t.schedule();
        }
      }),
    );
    context.subscriptions.push(
      ...registerCommands(
        client,
        r,
        tree,
        () => settings().defaultRunCase,
        rp,
        () => settings().allCasesColumns,
        // T1813: Run All Cases' progress in the status bar (created below).
        (p) => status?.setProgress(p),
        () => settings().stlFlatThickness,
        () => terminalEnv(program(), process.env, windows),
        (uri) => sweepEditor?.sweepRan(uri),
        (uri, n) => stall?.show(uri, n) ?? Promise.resolve(null),
        (uri, n) => bode?.show(uri, n) ?? Promise.resolve(null),
        (uri, n) => response?.show(uri, n) ?? Promise.resolve(null),
      ),
    );
    // T136: runs add their results nodes to the tree; those nodes show their table.
    const t2 = tree;
    context.subscriptions.push(
      r.onDidRun((e) => t2.addRun(e)),
      // T1653: a re-run of a case compared with another runs that one too.
      rp.onDidNeedComparison((c) =>
        // T1675: trimmed to the shown run's targets.
        rp.compareWhen(
          c.case,
          r.answer(vscode.Uri.parse(c.file ?? c.uri), c.case, compareOptions(rp.last ?? {}), undefined, c.file && c.uri),
          // T2901: and of another file, when it was compared with one.
          c.file,
        ),
      ),
      vscode.commands.registerCommand(SHOW_RESULTS_COMMAND, (title: string) => rp.reveal(title)),
      // T1626: a strip node also scrolls the results panel to its row.
      view.onDidChangeSelection((e) => {
        const s = stripNodeOf(e.selection[0]?.id);
        if (s !== null) {
          rp.revealStrip(s.case, s.index, s.strip);
        }
      }),
    );
    status = new ModelStatusBar(tree);
    context.subscriptions.push(status);
    const panel = new GeometryPanel(context.extensionUri, client, tree, () => settings().colourMap);
    // T1651: a click on a panel of the run shown scrolls the results panel to its strip.
    context.subscriptions.push(
      panel.onDidPickStrip((p) => {
        const last = rp.last;
        if (last !== undefined && last.uri === tree?.document?.toString()) {
          rp.revealStrip(last.case, p.surface, p.strip, p.quantity);
        }
      }),
    );
    // T3271: the modes of the run shown as AVL's eigenvalue file, with its trim's targets.
    rp.modesFile = ({ uri, case: n, fresh, trimCl, trimVelocity, trimCg, trimStaticMargin, zeroMoments }, eig) =>
      r.answer(
        vscode.Uri.parse(uri),
        n,
        { modes: true, fresh, trimCl, trimVelocity, trimCg, trimStaticMargin, zeroMoments, eig },
        " for its eigenvalue file",
      );
    // T1733: the All cases table's Columns... button picks its quantities.
    context.subscriptions.push(rp.onDidAskColumns(() => void vscode.commands.executeCommand(COMMANDS.allCasesColumns)));
    context.subscriptions.push(
      rp.onDidAskModesOptions(() => void vscode.commands.executeCommand(COMMANDS.modesOptions)),
    );
    context.subscriptions.push(
      rp.onDidAskMassFile((uri) => void vscode.commands.executeCommand(NEW_MASS_COMMAND, vscode.Uri.parse(uri))),
    );
    // T3298: the modes of a run case that another one keeps from trimming, by itself.
    context.subscriptions.push(
      rp.onDidAskAlone((e) => void r.run(vscode.Uri.parse(e.uri), e.case, { ...optionsOf(e), fresh: true })),
    );
    // T1723: a click on a row of the All cases table runs that case and shows its results.
    context.subscriptions.push(
      rp.onDidPickCase(async (p) => {
        await vscode.commands.executeCommand(COMMANDS.runCase, vscode.Uri.parse(p.uri), p.case);
        // T3662: a click on its least margin goes on to that strip.
        if (p.leastMargin === true) {
          rp.pickLeastMargin(p.uri, p.case);
        }
      }),
    );
    // T1657: a click on a strip row of the results outlines that strip in the 3D view of its file.
    context.subscriptions.push(
      rp.onDidPickStrip((p) => {
        if (p.uri === tree?.document?.toString()) {
          panel.showStrip(p.surface, p.strip);
        }
      }),
    );
    context.subscriptions.push(
      vscode.window.registerWebviewPanelSerializer(VIEW_TYPE, { deserializeWebviewPanel: (p) => panel.restore(p) }),
    );
    geometry = panel;
    // T138: a run colours the 3D view of its file.
    context.subscriptions.push(r.onDidRun((e) => panel.colour(e)));
    context.subscriptions.push(panel);
    // T2842: the Trefftz plane plot of each file's last run; a click on a
    // strip shows its row in the results panel and its place in the 3D view.
    const plane = new TrefftzPanel(context.extensionUri, client);
    trefftz = plane;
    const outline = (at: { uri: string; surface: number; strip: number; vortex?: number } | null) =>
      panel.mark(at !== null && at.uri === tree?.document?.toString() ? at : null);
    context.subscriptions.push(
      plane,
      r.onDidRun((e) => void plane.ran(e)),
      t.onDidRefresh(() => plane.edited()),
      // T2903: the run compared in the results panel, thin behind the plot's
      // own; T2905: the 3D view can colour by the change from it; T2902:
      // its roots are joined to the run's own.
      rp.onDidCompare((c) => {
        plane.compare(c);
        panel.compare(c);
        roots?.compare(c);
      }),
      plane.onDidPickStrip((p) => {
        if (rp.last?.uri === p.uri && rp.last.case === p.case) {
          rp.revealStrip(p.case, p.surface, p.strip);
        }
        if (panel.visible && p.uri === tree?.document?.toString()) {
          panel.showStrip(p.surface, p.strip);
        }
      }),
      // T2874, T2880: the strip under the mouse in one of the three panels
      // is marked in the others while it is there; T1710: a dot of the
      // Delta Cp chart outlines its own panel in the 3D view.
      plane.onDidHoverStrip((p) => {
        rp.markStrip(p !== null && rp.last?.uri === p.uri && rp.last.case === p.case ? p : null);
        outline(p);
      }),
      rp.onDidHoverStrip((p) => {
        plane.markStrip(p);
        outline(p);
      }),
      rp.onDidHoverVortex((v) => {
        plane.markStrip(v);
        outline(v);
      }),
      // T2882: a strip chosen by a click there stays marked in the plot.
      rp.onDidPickStrip((p) => plane.choose(p)),
      panel.onDidPickStrip((p) => {
        const uri = tree?.document?.toString();
        if (uri !== undefined) {
          plane.choose({ uri, surface: p.surface, strip: p.strip });
        }
      }),
      panel.onDidHoverStrip((p) => {
        const uri = tree?.document?.toString();
        rp.markStrip(p !== null && rp.last?.uri === uri ? p : null);
        plane.markStrip(p !== null && uri !== undefined ? { uri, ...p } : null);
      }),
      vscode.window.registerWebviewPanelSerializer(TREFFTZ_VIEW_TYPE, {
        deserializeWebviewPanel: async (p) => plane.restore(p),
      }),
    );
    // T1640: the 3D view shows the model tree's file: another one opens first.
    const animate = async (wanted: AnimationWanted) => {
      if (t.document?.toString() !== wanted.uri) {
        await showFile(vscode.Uri.parse(wanted.uri));
        await t.refresh();
      }
      await panel.animate(wanted);
    };
    // T2845: the root locus of a file's run cases; T2846: a click on a root
    // shows its mode in the results panel, which runs the case for it.
    const locus = new RootsPanel(
      context.extensionUri,
      client,
      () => settings().sectionPolars,
      () => settings().forceOptions,
      () => settings().levels,
    );
    roots = locus;
    context.subscriptions.push(
      locus,
      locus.onDidPickMode(async (p) => {
        if (!rp.revealMode(p.uri, p.case, p.mode)) {
          rp.beside = locus.column;
          try {
            await vscode.commands.executeCommand(COMMANDS.showModes, vscode.Uri.parse(p.uri), p.case);
          } finally {
            rp.beside = undefined;
          }
          rp.revealMode(p.uri, p.case, p.mode);
        }
      }),
      // T3336: with another of the settings that its runs take, it finds them again.
      vscode.workspace.onDidChangeConfiguration((e) => {
        if (["sectionPolars", "forceOptions", "levels"].some((name) => e.affectsConfiguration(`volar.${name}`))) {
          void locus.resolve();
        }
      }),
      // T3288: the modes of the run case shown, over its speed.
      rp.onDidAskOverSpeed((p) => void locus.show(vscode.Uri.parse(p.uri), p.case)),
      // T1640: their Animate buttons show a mode's motion in the 3D view.
      rp.onDidAskAnimation((wanted) => void animate(wanted)),
      locus.onDidAskAnimation((wanted) => void animate(wanted)),
      vscode.window.registerWebviewPanelSerializer(ROOTS_VIEW_TYPE, {
        deserializeWebviewPanel: async (p) => locus.restore(p),
      }),
    );
    // T3009: a run case's lift curve past stall.
    const curve = new StallPanel(
      context.extensionUri,
      client,
      () => settings().sectionPolars,
      () => settings().forceOptions,
    );
    stall = curve;
    context.subscriptions.push(
      curve,
      // T3337: with another of the settings that change it or its note, it is solved again.
      vscode.workspace.onDidChangeConfiguration((e) => {
        if (["sectionPolars", "forceOptions"].some((name) => e.affectsConfiguration(`volar.${name}`))) {
          void curve.resolve();
        }
      }),
      vscode.window.registerWebviewPanelSerializer(STALL_VIEW_TYPE, {
        deserializeWebviewPanel: async (p) => curve.restore(p),
      }),
    );
    // T3350, T3354: a run case's frequency response and its time response.
    const taken = [
      () => settings().sectionPolars,
      () => settings().forceOptions,
    ] as const;
    const [inFrequency, inTime] = [
      new BodePanel(context.extensionUri, client, ...taken),
      new ResponsePanel(context.extensionUri, client, ...taken),
    ];
    [bode, response] = [inFrequency, inTime];
    context.subscriptions.push(
      inFrequency,
      inTime,
      // With another of the settings that their runs take, they are worked out again.
      vscode.workspace.onDidChangeConfiguration((e) => {
        if (["sectionPolars", "forceOptions"].some((name) => e.affectsConfiguration(`volar.${name}`))) {
          void inFrequency.resolve();
          void inTime.resolve();
        }
      }),
      vscode.window.registerWebviewPanelSerializer(BODE_VIEW_TYPE, {
        deserializeWebviewPanel: async (p) => inFrequency.restore(p),
      }),
      vscode.window.registerWebviewPanelSerializer(RESPONSE_VIEW_TYPE, {
        deserializeWebviewPanel: async (p) => inTime.restore(p),
      }),
    );
    // T3504: the runs and views of a model stay with it under a new name.
    const named = tree;
    // T3506: the sweep files to save once a rename has changed the names in them.
    const toSave = new Set<string>();
    // T3507: the names that could not follow, said once the files are renamed.
    const kept: string[] = [];
    context.subscriptions.push(
      // T3505: and its files, in the same step for Undo; VS Code asks before it takes them along.
      vscode.workspace.onWillRenameFiles((e) => {
        const files = e.files.filter(({ oldUri, newUri }) => [oldUri, newUri].every((u) => u.scheme === "file"));
        const paths = files.map(({ oldUri, newUri }) => ({ from: oldUri.fsPath, to: newUri.fsPath }));
        if (paths.length > 0) {
          e.waitUntil(alongWith(paths, windows, client, toSave, kept));
        }
      }),
      vscode.workspace.onDidRenameFiles((e) => {
        const files = e.files.map(({ oldUri, newUri }) => ({ from: oldUri.toString(), to: newUri.toString() }));
        const now = newNames(files);
        r.renamed(now);
        named.renamed(now);
        panel.renamed(files, now);
        rp.renamed(now);
        // T3507: the marks were made with the new names before the files had them; the server watches the workspace's folders only.
        const changes = files.flatMap(({ from, to }) => [
          { uri: from, type: 3 },
          { uri: to, type: 1 },
        ]);
        void client?.sendNotification("workspace/didChangeWatchedFiles", { changes });
        const saved = [...toSave].map(now);
        toSave.clear();
        for (const d of vscode.workspace.textDocuments) {
          if (d.isDirty && saved.includes(d.uri.toString())) {
            void d.save();
          }
        }
        if (kept.length > 0) {
          void vscode.window.showWarningMessage(keptText(kept.splice(0)));
        }
      }),
    );
    // T3515: asked while the files are there, said once they are gone; VS Code waits for no answer to a message.
    const naming: NamedLine[] = [];
    context.subscriptions.push(
      vscode.workspace.onWillDeleteFiles((e) => {
        const gone = e.files.filter((u) => u.scheme === "file").map((u) => u.fsPath);
        e.waitUntil(stillNamed(gone, windows, client).then((lines) => naming.splice(0, naming.length, ...lines)));
      }),
      vscode.workspace.onDidDeleteFiles(() => {
        if (naming.length > 0) {
          void sayNamed(naming.splice(0));
        }
      }),
    );
    await tree.refresh();
  }
  context.subscriptions.push(
    vscode.commands.registerCommand(SHOW_GEOMETRY_COMMAND, async () => {
      if (geometry === undefined) {
        void vscode.window.showWarningMessage("VOLAR: the 3D view needs the volar-lsp server, which is not running.");
        return;
      }
      await geometry.show();
    }),
    // T2853: from the model tree's menu: its surface or body.
    vscode.commands.registerCommand(TOGGLE_IN_GEOMETRY_COMMAND, async (node?: { readonly id?: string }) => {
      const part = partOf(node?.id);
      if (part !== null) {
        await geometry?.togglePart(part.kind, part.index);
      }
    }),
  );
  context.subscriptions.push(
    vscode.commands.registerCommand(SHOW_ROOTS_COMMAND, async (arg?: unknown) => {
      const uri = avlTarget(arg, tree);
      if (roots === undefined || uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noAvl);
        return false;
      }
      return (await roots.show(uri))?.ok === true;
    }),
  );
  // T2842: from a run case of the tree, that case's plot; else the file's
  // last run. A case not run yet runs first (Run Case asks which).
  context.subscriptions.push(
    vscode.commands.registerCommand(SHOW_TREFFTZ_COMMAND, async (arg?: unknown, n?: number) => {
      const uri = avlTarget(arg, tree);
      if (trefftz === undefined || uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noAvl);
        return false;
      }
      const node = typeof arg === "object" && arg !== null && "runCase" in arg ? arg.runCase : undefined;
      const wanted = n ?? (typeof node === "number" ? node : undefined);
      const has = trefftz.caseOf(uri);
      if (has === undefined || (wanted !== undefined && has !== wanted)) {
        const answer = (await vscode.commands.executeCommand(COMMANDS.runCase, arg ?? uri, wanted)) as {
          ok?: boolean;
        } | null;
        if (answer?.ok !== true) {
          return false;
        }
      }
      await trefftz.show(uri);
      return true;
    }),
  );
  context.subscriptions.push(
    vscode.commands.registerCommand(OPEN_SWEEP_EDITOR_COMMAND, async (uri?: vscode.Uri) => {
      const target = uri ?? vscode.window.activeTextEditor?.document.uri;
      if (target === undefined) {
        return;
      }
      if (sweepEditor === undefined) {
        void vscode.window.showWarningMessage("VOLAR: the sweep editor needs the volar-lsp server, which is not running.");
        return;
      }
      await vscode.commands.executeCommand("vscode.openWith", target, SWEEP_EDITOR_VIEW_TYPE);
    }),
  );
  // T3849: volar-lsp's quick fix for a name whose letters are lost.
  context.subscriptions.push(
    vscode.commands.registerCommand(REOPEN_COMMAND, async (uri: string) =>
      latin1.reopen(await vscode.workspace.openTextDocument(vscode.Uri.parse(uri))),
    ),
  );
  // T3847: volar-lsp's quick fix for a model and a run case file in different encodings.
  context.subscriptions.push(
    vscode.commands.registerCommand(SAVE_UTF8_COMMAND, (uri: string) =>
      saveAsUtf8(
        vscode.Uri.parse(uri),
        (u) => openLatin1(u, UTF8),
        (u) => {
          const changes = [{ uri: u.toString(), type: 2 }];
          void client?.sendNotification("workspace/didChangeWatchedFiles", { changes });
        },
      ),
    ),
  );
  // T2577: volar-lsp's quick fix for a NACA number AVL misreads.
  if (client !== undefined) {
    const c = client;
    context.subscriptions.push(
      vscode.commands.registerCommand(NACA_AIRFOIL_COMMAND, (fix: NacaFix) => useNacaAirfoil(c, fix)),
    );
  }
  context.subscriptions.push(
    vscode.commands.registerCommand(NEW_AIRFOIL_COMMAND, async (uri?: vscode.Uri) => {
      // T2581: beside the .avl file, never over a file.
      const avl = uri ?? vscode.window.activeTextEditor?.document.uri;
      if (avl === undefined || avl.scheme !== "file" || !/\.avl$/i.test(avl.fsPath)) {
        void vscode.window.showWarningMessage("VOLAR: open an .avl file first.");
        return undefined;
      }
      if (client === undefined) {
        void vscode.window.showWarningMessage("VOLAR: this needs the volar-lsp server, which is not running.");
        return undefined;
      }
      return newAirfoilFile(client, avl);
    }),
  );
  const massTables = new MassTables();
  context.subscriptions.push(
    // T3156: from the Explorer the file and all that are selected.
    vscode.commands.registerCommand(COMPARE_SAVED_COMMAND, async (file?: vscode.Uri, selected?: vscode.Uri[]) => {
      if (results === undefined) {
        void vscode.window.showWarningMessage("VOLAR: this needs the volar-lsp server, which is not running.");
        return false;
      }
      return compareSaved(results, file, selected);
    }),
    vscode.commands.registerCommand(DUPLICATE_COMMAND, async (arg?: unknown) => {
      // T3510: from the Explorer or an editor its file, from the model tree the model shown there.
      const avl = arg instanceof vscode.Uri || arg === undefined ? avlTarget(arg, tree) : tree?.document;
      if (avl === undefined || avl.scheme !== "file" || !/\.avl$/i.test(avl.fsPath)) {
        void vscode.window.showWarningMessage(MESSAGES.noAvl);
        return undefined;
      }
      return duplicateModel(avl, client);
    }),
    vscode.commands.registerCommand(NEW_POLARS_COMMAND, async (uri?: vscode.Uri) => {
      // T3059: beside the .avl file, never over a file.
      const avl = uri ?? vscode.window.activeTextEditor?.document.uri;
      if (avl === undefined || avl.scheme !== "file" || !/\.avl$/i.test(avl.fsPath)) {
        void vscode.window.showWarningMessage("VOLAR: open an .avl file first.");
        return undefined;
      }
      if (client === undefined) {
        void vscode.window.showWarningMessage("VOLAR: this needs the volar-lsp server, which is not running.");
        return undefined;
      }
      return newPolarsFile(client, avl);
    }),
    vscode.commands.registerCommand(NEW_MASS_COMMAND, async (uri?: vscode.Uri, unit?: unknown) => {
      // T3871: beside the .avl file, never over a file (`unit` skips the QuickPick).
      const avl = uri ?? vscode.window.activeTextEditor?.document.uri;
      if (avl === undefined || avl.scheme !== "file" || !/\.avl$/i.test(avl.fsPath)) {
        void vscode.window.showWarningMessage("VOLAR: open an .avl file first.");
        return undefined;
      }
      if (client === undefined) {
        void vscode.window.showWarningMessage("VOLAR: this needs the volar-lsp server, which is not running.");
        return undefined;
      }
      return newMassFile(client, avl, typeof unit === "string" ? unit : undefined);
    }),
    massTables,
    vscode.commands.registerCommand(MASS_TABLE_COMMAND, async (uri?: vscode.Uri) => {
      const mass = uri ?? vscode.window.activeTextEditor?.document.uri;
      if (mass === undefined || mass.scheme !== "file" || !/\.mass$/i.test(mass.fsPath)) {
        void vscode.window.showWarningMessage("VOLAR: open a .mass file first.");
        return undefined;
      }
      if (client === undefined) {
        void vscode.window.showWarningMessage("VOLAR: this needs the volar-lsp server, which is not running.");
        return undefined;
      }
      return (await massTables.show(client, mass))?.document.uri;
    }),
  );
  context.subscriptions.push(
    vscode.commands.registerCommand(NEW_SWEEP_FILE_COMMAND, async (uri?: vscode.Uri, kind?: unknown) => {
      // T1762: a starter sweep file beside the .avl file, never over one.
      const avl = uri ?? vscode.window.activeTextEditor?.document.uri;
      if (avl === undefined || avl.scheme !== "file" || !/\.avl$/i.test(avl.fsPath)) {
        void vscode.window.showWarningMessage("VOLAR: open an .avl file first.");
        return undefined;
      }
      const dir = path.dirname(avl.fsPath);
      const base = path.basename(avl.fsPath);
      // T2592: the trimmed drag polar too when a run case trims alpha to CL (`kind` skips the QuickPick).
      const n = client === undefined ? undefined : await polarCaseOf(client, avl);
      let id: SweepKind | undefined = "alpha";
      if (n !== undefined) {
        const pick = { title: "New sweep file", placeHolder: "Sweep what?" };
        id = kind === "alpha" || kind === "polar" ? kind : (await vscode.window.showQuickPick(sweepKinds(n), pick))?.id;
      }
      if (id === undefined) {
        return undefined;
      }
      // T2834: a name whose CSV is free too, so that the sweep's run writes over nothing.
      const name = freeSweepName(base.replace(/\.avl$/i, ""), (n) =>
        [n, sweepCsvName(n)].some((f) => fs.existsSync(path.join(dir, f))),
      );
      const csv = sweepCsvName(name);
      const text = id === "polar" && n !== undefined ? polarSweep(base, n, csv) : starterSweep(base, csv);
      const file = vscode.Uri.file(path.join(dir, name));
      if (!(await writeNew(file.fsPath, name, text))) {
        return undefined;
      }
      // T1763: the tree's Sweeps node lists it.
      void tree?.refresh();
      await vscode.commands.executeCommand("vscode.openWith", file, SWEEP_EDITOR_VIEW_TYPE);
      return file;
    }),
  );
  context.subscriptions.push(
    vscode.commands.registerCommand(COPY_FAILED_PARAMETERS_COMMAND, async (arg?: unknown) => {
      // T1805: a sweep file from the tree's Sweeps item, the argument or the active editor.
      const uri = sweepTarget(arg);
      if (uri === undefined) {
        void vscode.window.showWarningMessage("VOLAR: open a sweep file first.");
        return undefined;
      }
      if (sweepEditor === undefined) {
        void vscode.window.showWarningMessage("VOLAR: this needs the volar-lsp server, which is not running.");
        return undefined;
      }
      const got = await sweepEditor.copyFailedParameters(await vscode.workspace.openTextDocument(uri));
      if (typeof got === "string") {
        void vscode.window.showWarningMessage(`VOLAR: ${got}`);
        return undefined;
      }
      void vscode.window.showInformationMessage("VOLAR: copied the failed points as [[parameter]] tables");
      return got.text;
    }),
  );
  context.subscriptions.push(
    vscode.commands.registerCommand(RERUN_FAILED_SWEEP_COMMAND, async (arg?: unknown, choice?: "csv" | "file") => {
      // T1808: the sweep editor's Rerun failed, from the tree (`choice` skips the QuickPick).
      const uri = sweepTarget(arg);
      if (uri === undefined) {
        void vscode.window.showWarningMessage("VOLAR: open a sweep file first.");
        return undefined;
      }
      if (sweepEditor === undefined) {
        void vscode.window.showWarningMessage("VOLAR: this needs the volar-lsp server, which is not running.");
        return undefined;
      }
      const id = choice ?? (await vscode.window.showQuickPick(RERUN_CHOICES, { title: "Rerun failed points" }))?.id;
      if (id === undefined) {
        return undefined;
      }
      const doc = await vscode.workspace.openTextDocument(uri);
      const got = id === "csv" ? await sweepEditor.completeCsv(doc) : await sweepEditor.rerunFailed(doc);
      if (typeof got === "string") {
        void vscode.window.showWarningMessage(`VOLAR: ${got}`);
      }
      return got;
    }),
  );
  return { version, client, tree, serverPath: started?.serverPath, status, geometry, trefftz, roots, stall, bode, response, sweepEditor, runner, results, nuls, latin1 };
}

/** T2840: hides the NUL bytes of the visible AVL files, now and as they change. */
function hideNuls(context: vscode.ExtensionContext): (uri: vscode.Uri) => number {
  const hidden = vscode.window.createTextEditorDecorationType({ textDecoration: HIDDEN });
  const drawn = new Map<string, number>();
  const languages: readonly string[] = [LANGUAGE_IDS.configuration, LANGUAGE_IDS.mass, LANGUAGE_IDS.run];
  const draw = (e: vscode.TextEditor) => {
    if (languages.includes(e.document.languageId)) {
      const runs = nulRuns(e.document.getText());
      e.setDecorations(
        hidden,
        runs.map((r) => new vscode.Range(r.line, r.start, r.line, r.end)),
      );
      drawn.set(e.document.uri.toString(), runs.length);
    }
  };
  vscode.window.visibleTextEditors.forEach(draw);
  context.subscriptions.push(
    hidden,
    vscode.window.onDidChangeVisibleTextEditors((all) => all.forEach(draw)),
    vscode.workspace.onDidChangeTextDocument((c) =>
      vscode.window.visibleTextEditors.filter((e) => e.document === c.document).forEach(draw),
    ),
  );
  return (uri) => drawn.get(uri.toString()) ?? 0;
}

/** The file at `uri` read as Latin-1, or in another `encoding`, by VS Code from 1.100 on; the types are those of the oldest version. */
function openLatin1(uri: vscode.Uri, encoding = LATIN1): Thenable<vscode.TextDocument> {
  const open = vscode.workspace.openTextDocument as (
    uri: vscode.Uri,
    options: { encoding: string },
  ) => Thenable<vscode.TextDocument>;
  return open(uri, { encoding });
}

/** T3194: says when an AVL file's accented letters are shown wrong, once per file, and offers to read it as Latin-1. */
function noteLatin1(context: vscode.ExtensionContext): Latin1Notes {
  const noted = new Set<string>();
  const ids = LANGUAGE_IDS;
  const languages: readonly string[] = [ids.configuration, ids.mass, ids.run, ids.polars];
  const reopen = async (document: vscode.TextDocument): Promise<boolean> => {
    if (document.isDirty) {
      void vscode.window.showWarningMessage(latin1Unsaved(vscode.workspace.asRelativePath(document.uri)));
      return false;
    }
    const read = await openLatin1(document.uri);
    if (lostLetters(read.getText(), await vscode.workspace.fs.readFile(read.uri))) {
      await vscode.window.showTextDocument(read);
      await vscode.commands.executeCommand("workbench.action.editor.changeEncoding");
    }
    return true;
  };
  const look = async (e: vscode.TextEditor) => {
    const { document } = e;
    const key = document.uri.toString();
    if (!languages.includes(document.languageId) || document.uri.scheme !== "file" || noted.has(key)) {
      return;
    }
    const bytes = await vscode.workspace.fs.readFile(document.uri).then(
      (b) => b,
      () => undefined,
    );
    if (bytes === undefined || noted.has(key) || !lostLetters(document.getText(), bytes)) {
      return;
    }
    noted.add(key);
    const note = latin1Note(vscode.workspace.asRelativePath(document.uri));
    if ((await vscode.window.showWarningMessage(note, REOPEN)) === REOPEN) {
      await reopen(document);
    }
  };
  const all = (editors: readonly vscode.TextEditor[]) => editors.forEach((e) => void look(e));
  all(vscode.window.visibleTextEditors);
  context.subscriptions.push(vscode.window.onDidChangeVisibleTextEditors(all));
  return { noted: (uri) => noted.has(uri.toString()), reopen };
}

/** T2592: the run case of `avl` New Sweep File offers the trimmed drag polar of, if any. */
async function polarCaseOf(client: LanguageClient, avl: vscode.Uri): Promise<number | undefined> {
  try {
    await openForServer(avl);
    const rc = await client.sendRequest<RunCases | null>("volar/runCases", { textDocument: { uri: avl.toString() } });
    return polarCase(rc?.cases ?? []);
  } catch {
    // An unreadable file: the angle-of-attack sweep, as before.
    return undefined;
  }
}

/** The text of the file `path`, undefined when it can't be read. */
function textOf(path: string): string | undefined {
  try {
    return fs.readFileSync(path, "utf8");
  } catch {
    return undefined;
  }
}

/** T3507: the file at `path` as AVL and VOLAR read it: in UTF-8, or else in Latin-1, for an editor to save it as it is; undefined: it can't be read. */
function encodedText(path: string): { readonly text: string; readonly encoding: string } | undefined {
  try {
    const bytes = fs.readFileSync(path);
    const text = bytes.toString("utf8");
    return lostLetters(text, bytes)
      ? { text: bytes.toString("latin1"), encoding: LATIN1 }
      : { text, encoding: "utf8" };
  } catch {
    return undefined;
  }
}

/**
 * T121: re-run the results panel's case when a file it reads is saved
 * (the `.avl` file, its `.run` and `.mass` files, its AFILE and BFILE
 * files; T3004: with `volar.sectionPolars` its section polars' files too), 300 ms after the last such save, while `volar.autoRun` is on.
 */
function autoRun(c: LanguageClient, runner: CaseRunner, panel: ResultsPanel): vscode.Disposable[] {
  const run = () => {
    const last = panel.last;
    if (last !== undefined && panel.isOpen) {
      void runner.run(vscode.Uri.parse(last.uri), last.case, {
        modes: last.modes,
        fresh: last.fresh,
        downwash: last.downwash,
        shear: last.shear,
        trimCl: last.trimCl,
        trimVelocity: last.trimVelocity,
        trimLoadFactor: last.trimLoadFactor,
        trimCg: last.trimCg,
        trimStaticMargin: last.trimStaticMargin,
        zeroMoments: last.zeroMoments,
      });
    }
  };
  const affected = async (files: readonly string[]) => {
    const last = panel.last;
    if (last === undefined) {
      return false;
    }
    let links: string[] = [];
    try {
      const answer = await c.sendRequest<{ target?: string }[] | null>("textDocument/documentLink", {
        textDocument: { uri: last.uri },
      });
      links = (answer ?? []).flatMap((l) => (l.target === undefined ? [] : [vscode.Uri.parse(l.target).fsPath]));
    } catch {
      // The .avl file is not open in the server: its own files still count.
    }
    // T2901: and those of the file it is compared with.
    const other = panel.comparingFile;
    const windows = process.platform === "win32";
    const read = (uri: string, also: readonly string[]) => {
      const avl = vscode.Uri.parse(uri).fsPath;
      const polars = settings().sectionPolars ? polarFiles(avl, textOf) : [];
      return files.some((file) => affects(file, avl, [...also, ...polars], windows));
    };
    return read(last.uri, links) || (other !== undefined && read(other, []));
  };
  const rerun = new SavedFiles(affected, run);
  const save = vscode.workspace.onDidSaveTextDocument((doc) => {
    if (panel.last !== undefined && panel.isOpen && settings().autoRun) {
      rerun.saved(doc.uri.fsPath);
    }
  });
  return [save, rerun];
}

/**
 * T3505: what goes with the renames `files` (paths): models' companion files,
 * and the names in the sweep files (T3506) and, as the server `c` reads them,
 * in the models and polars files (T3507). `toSave` gets those of them without
 * other changes, and `kept` a line for each name that can't be written there;
 * undefined: nothing.
 */
async function alongWith(
  files: readonly { readonly from: string; readonly to: string }[],
  windows: boolean,
  c: LanguageClient | undefined,
  toSave: Set<string>,
  kept: string[],
): Promise<vscode.WorkspaceEdit | undefined> {
  const also = companionRenames(files, namesIn, windows);
  const edit = new vscode.WorkspaceEdit();
  const all = [...files, ...also];
  for await (const { file, editor, saved, names } of namings(files, all, windows, c)) {
    // Its editor's text: VS Code asks again for the companion files' renames, with the names below just changed.
    const latin = editor === undefined && saved?.encoding === LATIN1;
    const uri = vscode.Uri.file(file);
    const document = await (latin ? openLatin1(uri) : vscode.workspace.openTextDocument(uri));
    // An editor that shows a Latin-1 file as UTF-8 would lose its letters.
    const whole = saved === undefined || !lostLetters(document.getText(), fs.readFileSync(file));
    const now = await names(document.getText());
    for (const { line, from, to, text } of now.edits) {
      edit.replace(document.uri, new vscode.Range(line, from, line, to), text);
      if (!document.isDirty && whole) {
        toSave.add(document.uri.toString());
      }
    }
    kept.push(...now.kept.map((k) => keptLine(path.basename(file), k)));
  }
  // After the names, for that.
  also.forEach(({ from, to }) => edit.renameFile(vscode.Uri.file(from), vscode.Uri.file(to)));
  // VS Code would ask about an empty edit too.
  return edit.size > 0 || also.length > 0 ? edit : undefined;
}

/** A file that names others, with its editor and what the disk has of it. */
interface Naming {
  readonly file: string;
  readonly editor: vscode.TextDocument | undefined;
  readonly saved: ReturnType<typeof encodedText>;
  /** The names in `text` that change. */
  readonly names: (text: string) => Promise<RenamedNames>;
}

/** The workspace's sweep files, models and polars files, those beside `files` and those that are open, in which the renames `all` change a name. */
async function* namings(
  files: readonly { readonly from: string }[],
  all: readonly { readonly from: string; readonly to: string }[],
  windows: boolean,
  c: LanguageClient | undefined,
): AsyncGenerator<Naming> {
  const isSweep = (file: string) => file.toLowerCase().endsWith(".sweep.toml");
  const isNaming = (file: string) => isSweep(file) || /\.(?:avl|polars)$/i.test(file);
  const beside = files.flatMap(({ from }) => namesIn(path.dirname(from)).map((n) => path.join(path.dirname(from), n)));
  const found = await vscode.workspace.findFiles("**/*.{sweep.toml,avl,polars}");
  const open = vscode.workspace.textDocuments.filter((d) => !d.isClosed && d.uri.scheme === "file");
  const naming = [...found, ...open.map((d) => d.uri)].map((u) => u.fsPath).concat(beside);
  for (const file of new Set(naming.filter(isNaming))) {
    const editor = open.find((d) => d.uri.fsPath === file);
    const names = async (text: string): Promise<RenamedNames> =>
      isSweep(file)
        ? { edits: sweepRenames(file, text, all, windows), kept: [] }
        : mayName(file, text, all)
          ? await namesOf(c, file, text, all)
          : { edits: [], kept: [] };
    const saved = encodedText(file);
    const before = await names(editor?.getText() ?? saved?.text ?? "");
    if (before.edits.length + before.kept.length > 0) {
      yield { file, editor, saved, names };
    }
  }
}

/** T3515: the lines that still name the files or folders `gone`, in files that stay. */
async function stillNamed(
  gone: readonly string[],
  windows: boolean,
  c: LanguageClient | undefined,
): Promise<NamedLine[]> {
  // What would change if they were renamed is what names them.
  const files = gone.map((from) => ({ from, to: `${from}.deleted` }));
  const lines: NamedLine[] = [];
  for await (const { file, editor, saved, names } of namings(files, files, windows, c)) {
    if (!gone.some((g) => file === g || file.startsWith(g + path.sep))) {
      const text = editor?.getText() ?? saved?.text ?? "";
      lines.push(...namedLines(path.basename(file), text, await names(text)).map((l) => ({ file, ...l })));
    }
  }
  return lines;
}

/** T3507: what the server says of the names in the model or polars file `file` of `text`; none where it does not answer. */
async function namesOf(
  c: LanguageClient | undefined,
  file: string,
  text: string,
  files: readonly { readonly from: string; readonly to: string }[],
): Promise<RenamedNames> {
  const uri = (name: string) => vscode.Uri.file(name).toString();
  const renames = files.map(({ from, to }) => ({ from: uri(from), to: uri(to) }));
  try {
    const asked = { textDocument: { uri: uri(file) }, text, files: renames };
    return (await c?.sendRequest<RenamedNames>("volar/renamedNames", asked)) ?? { edits: [], kept: [] };
  } catch {
    return { edits: [], kept: [] };
  }
}

/** The names of the files in `folder`; none where it can't be read. */
function namesIn(folder: string): string[] {
  try {
    return fs.readdirSync(folder);
  } catch {
    return [];
  }
}

export async function deactivate(): Promise<void> {
  await client?.stop();
}

/** T1805/T1808: a sweep file from a Sweeps tree item, a URI argument or the active sweep editor's text. */
function sweepTarget(arg: unknown): vscode.Uri | undefined {
  const item = sweepItemFile(arg);
  const active = vscode.window.activeTextEditor?.document;
  return arg instanceof vscode.Uri
    ? arg
    : item !== undefined
      ? vscode.Uri.file(item)
      : active?.languageId === "volar-sweep"
        ? active.uri
        : undefined;
}
