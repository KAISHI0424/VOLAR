// The VOLAR commands in the VS Code style (T135, replaces the Siemens
// ribbon of the old GUI plan): Run Case, Trim, Show Modes, Run Sweep and
// Export STL, in the command palette, the editor title bar and the VOLAR
// Model tree's context menus (package.json). Commands that start the
// `volar` program in a terminal need a trusted folder.

import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import type { Model, RunCases } from "../tree/model";
import { cantTrim, caseApart, titleApart, type Node } from "../tree/nodes";
import {
  COMMANDS,
  MESSAGES,
  columnItems,
  levelItems,
  modesOptionItems,
  type ModesOptions,
  pickedColumns,
  rerunNote,
  replaceQuestion,
  runAllSummary,
  OPEN_CSV,
  REPLACE,
  OVERLAPS_HELP,
  OVERLAPS_PAGE,
  SHOW_FILE,
  stlCommand,
  stlButtons,
  stlDone,
  stlFile,
  stopNote,
  isLineOf,
  mayBeLineOf,
  shellTells,
  shellOf,
  sweepCommand,
  sweepDone,
  checkSweepCommand,
  checkSweepDone,
  CHECKED_FILES,
  checkedModels,
  filesToCheck,
  type CheckedModel,
  holdsModels,
  MODELS_INDEX,
  modelsCommand,
  modelsDone,
  replaceModelsQuestion,
} from "./messages";
import {
  allCasesTables,
  caseOf,
  CONVERGENCE_TABLE,
  DOWNWASH_TABLE,
  failedCases,
  fileNameOf,
  mergedRuns,
  MODES_TABLE,
  SHEAR_TABLE,
  WHOLE_ANGLES_TABLE,
} from "../panels/results-tables";
import { ALL_CASES_QUANTITIES, DEFAULTS, readSettings } from "../settings";
import { SHOW_RESULTS_COMMAND, type ModelTreeProvider } from "../tree/provider";
import { progressText, type StatusText } from "../status/text";
import {
  TRIM_KINDS,
  compareOptions,
  trimOptions,
  trimTarget,
  trimmedRun,
  highAlphaWarning,
  velocityWarning,
  velocityTarget,
  loadFactorTarget,
  loadFactorWarning,
  marginReference,
  placeTarget,
  TRIM_MODES_ITEMS,
  clTarget,
  constraintSummary,
  zeroMomentItems,
  zeroMomentsOf,
  zeroMomentsParam,
  type AllCasesShown,
  type RunAnswer,
  type RunEvent,
  type RunOptions,
} from "./report";
import { avlOfRun, caseAtLine, otherModels } from "./autorun";
import { openForServer, type CaseRunner } from "./run";
import type { ResultsPanel } from "../panels/results";
import { sweepItemFile } from "../tree/sweeps";

/** T2554: whether `uri` names a `.run` file. */
const isRunFile = (uri: vscode.Uri) => /\.run$/i.test(uri.path);

/** T2554: the `.avl` file of the `.run` file `run` (the tree's when it fits, else the one beside it). */
function avlOfRunFile(run: vscode.Uri, tree: ModelTreeProvider | undefined): vscode.Uri | undefined {
  const known = tree?.document;
  const path = avlOfRun(run.fsPath, known?.fsPath, fs.existsSync, process.platform === "win32");
  return path === undefined ? undefined : path === known?.fsPath ? known : vscode.Uri.file(path);
}

/** T2901: the other `.avl` files in the folder of `uri`, in order; none when it can't be read. */
async function folderModels(uri: vscode.Uri): Promise<vscode.Uri[]> {
  const folder = vscode.Uri.joinPath(uri, "..");
  try {
    const names = (await vscode.workspace.fs.readDirectory(folder)).map(([name]) => name);
    return otherModels(names, path.posix.basename(uri.path)).map((n) => vscode.Uri.joinPath(folder, n));
  } catch {
    return [];
  }
}

/**
 * The `.avl` file a command acts on: the given one, else the active
 * editor's, else the tree's. T2554: a `.run` file, given or active, stands
 * for its `.avl` file.
 */
export function avlTarget(arg: unknown, tree: ModelTreeProvider | undefined): vscode.Uri | undefined {
  if (arg instanceof vscode.Uri) {
    return isRunFile(arg) ? avlOfRunFile(arg, tree) : arg;
  }
  const active = vscode.window.activeTextEditor?.document;
  if (active?.languageId === "avl") {
    return active.uri;
  }
  if (active?.languageId === "avl-run") {
    return avlOfRunFile(active.uri, tree);
  }
  return tree?.document;
}

/** T2554: the run case the cursor is in, when the command came from a `.run` file's editor. */
function caseAtCursor(arg: unknown): number | undefined {
  const editor = vscode.window.activeTextEditor;
  if (editor?.document.languageId !== "avl-run") {
    return undefined;
  }
  if (arg instanceof vscode.Uri && arg.toString() !== editor.document.uri.toString()) {
    return undefined;
  }
  return caseAtLine(editor.document.getText().split(/\r?\n/), editor.selection.active.line);
}

/** T2752: how long a new terminal's shell integration may take to start, ms, before the command goes without it. */
const SHELL_WAIT = 10_000;

/**
 * T2567: runs `command` in the new terminal `term` and calls `done` with its
 * exit code. Only a terminal with shell integration tells; without it, or
 * when the shell reports no exit code, `done` is never called.
 *
 * T2752: the integration runs the command itself once it has started, and
 * the first command the terminal starts after that is this one, however the
 * shell drew its line (VS Code itself knows it only when the line reads as
 * it was sent), unless its line is another program's (`mayBeLineOf`).
 * Without the integration (`SHELL_WAIT` over, or a shell that has none) the
 * command is typed, and its end is known by the line the terminal reports
 * (`isLineOf`).
 */
function runAndTell(term: vscode.Terminal, command: string, done: (code: number) => void): void {
  let sent = false;
  let mine: vscode.TerminalShellExecution | undefined;
  let first: vscode.TerminalShellExecution | undefined;
  const send = (shell: vscode.TerminalShellIntegration | undefined) => {
    if (!sent) {
      sent = true;
      clearTimeout(timer);
      if (shell === undefined) {
        term.sendText(command);
      } else {
        mine = shell.executeCommand(command);
      }
    }
  };
  const enabled = vscode.workspace.getConfiguration("terminal.integrated.shellIntegration").get("enabled") !== false;
  const waits = enabled && shellTells(vscode.env.shell, process.platform === "win32");
  // T3687, a second late: only a terminal without shell integration waits for it; the others start when that does.
  const timer = setTimeout(() => send(term.shellIntegration), waits ? SHELL_WAIT : 0);
  const stop = () => {
    clearTimeout(timer);
    subs.forEach((s) => s.dispose());
  };
  const subs = [
    vscode.window.onDidChangeTerminalShellIntegration((e) => {
      if (e.terminal === term) {
        send(e.shellIntegration);
      }
    }),
    vscode.window.onDidStartTerminalShellExecution((e) => {
      if (e.terminal === term && mine !== undefined && mayBeLineOf(e.execution.commandLine.value, command)) {
        first ??= e.execution;
      }
    }),
    vscode.window.onDidEndTerminalShellExecution((e) => {
      const ours =
        mine === undefined
          ? sent && isLineOf(e.execution.commandLine.value, command)
          : e.execution === mine || e.execution === first;
      if (e.terminal !== term || !ours) {
        return;
      }
      stop();
      if (e.exitCode !== undefined) {
        done(e.exitCode);
      }
    }),
    vscode.window.onDidCloseTerminal((t) => {
      if (t === term) {
        stop();
      }
    }),
  ];
}

/** T2567: the message after Export STL; a button shows the written file in the system's file manager, and (T3732) one opens the page on solids that overlap. */
async function tellStlDone(
  client: LanguageClient,
  uri: vscode.Uri,
  flat: number,
  code: number,
  replaced: boolean,
): Promise<void> {
  const out = stlFile(uri.fsPath);
  // T2970: what was left out and what overlaps; the message comes without them when the server can't say.
  const asked = { textDocument: { uri: uri.toString() }, flatThickness: flat };
  const facts =
    code === 0 ? await client.sendRequest<unknown>("volar/stlFacts", asked).then(undefined, () => undefined) : undefined;
  const text = stlDone(out, code, replaced, facts);
  if (code !== 0) {
    void vscode.window.showErrorMessage(text);
    return;
  }
  const pressed = await vscode.window.showInformationMessage(text, ...stlButtons(facts));
  if (pressed === OVERLAPS_HELP) {
    await vscode.env.openExternal(vscode.Uri.parse(OVERLAPS_PAGE));
  }
  if (pressed === SHOW_FILE) {
    // Files of a remote window are not on this computer: VS Code's own Explorer has them.
    const reveal = vscode.env.remoteName === undefined ? "revealFileInOS" : "revealInExplorer";
    await vscode.commands.executeCommand(reveal, vscode.Uri.file(out));
  }
}

/** The sweep file a command is for: the one given, a Sweeps tree item's (T1764) or the editor's. */
function sweepTarget(arg: unknown): vscode.Uri | undefined {
  const item = sweepItemFile(arg);
  if (arg instanceof vscode.Uri || item !== undefined) {
    return arg instanceof vscode.Uri ? arg : vscode.Uri.file(item as string);
  }
  const document = vscode.window.activeTextEditor?.document;
  return document?.languageId === "volar-sweep" ? document.uri : undefined;
}

/** T2570: the message after Run Sweep on `uri`; its button opens the CSV it wrote. */
async function tellSweepDone(client: LanguageClient, uri: vscode.Uri, code: number): Promise<void> {
  // The server reads the sweep file of an open document only.
  const summary =
    code === 0
      ? await vscode.workspace
          .openTextDocument(uri)
          .then(() => client.sendRequest<unknown>("volar/sweepSummary", { textDocument: { uri: uri.toString() } }))
          .then(undefined, () => undefined)
      : undefined;
  const { text, csv, failed } = sweepDone(code, summary);
  if (csv === undefined) {
    void (failed ? vscode.window.showErrorMessage(text) : vscode.window.showInformationMessage(text));
    return;
  }
  const say = failed ? vscode.window.showWarningMessage : vscode.window.showInformationMessage;
  if ((await say(text, OPEN_CSV)) === OPEN_CSV) {
    await vscode.window.showTextDocument(vscode.Uri.file(csv));
  }
}

/**
 * T2573: whether Run Sweep on `uri` may replace the CSV its `csv` key names:
 * false when there is none yet, asked when there is; undefined for "no".
 */
async function mayReplaceCsv(client: LanguageClient, uri: vscode.Uri): Promise<boolean | undefined> {
  const answer = await vscode.workspace
    .openTextDocument(uri)
    .then(() => client.sendRequest<unknown>("volar/sweep", { textDocument: { uri: uri.toString() } }))
    .then(undefined, () => undefined);
  const csv = (answer as { sweep?: { csv?: unknown } | null } | null | undefined)?.sweep?.csv;
  // `volar sweep` reads the path relative to the sweep file's folder.
  if (typeof csv !== "string" || !fs.existsSync(path.resolve(path.dirname(uri.fsPath), csv))) {
    return false;
  }
  const pick = await vscode.window.showWarningMessage(replaceQuestion(csv), { modal: true }, REPLACE);
  return pick === REPLACE ? true : undefined;
}

/**
 * Runs `command` in a new terminal called `name`, in `cwd`; refused in
 * untrusted folders. T2566: `env`: what the terminal needs to find the
 * `volar` program (src/program.ts). T2567: `done`: see `runAndTell`.
 */
export function runInTerminal(
  name: string,
  command: string,
  cwd: vscode.Uri,
  env?: Record<string, string>,
  done?: (code: number) => void,
): boolean {
  if (!vscode.workspace.isTrusted) {
    void vscode.window.showWarningMessage(MESSAGES.untrusted);
    return false;
  }
  const term = vscode.window.createTerminal({ name, cwd, env });
  term.show();
  if (done === undefined) {
    term.sendText(command);
  } else {
    runAndTell(term, command, done);
  }
  return true;
}

/** T2588: the kind of shell a new terminal starts (the default profile's). */
const terminalShell = () => shellOf(vscode.env.shell, process.platform === "win32");

const folderOf = (uri: vscode.Uri) => vscode.Uri.joinPath(uri, "..");

export function registerCommands(
  client: LanguageClient,
  runner: CaseRunner,
  tree: ModelTreeProvider | undefined,
  defaultCase: () => number = () => 0,
  results?: ResultsPanel,
  allCasesColumns: () => readonly string[] = () => DEFAULTS.allCasesColumns,
  progress: (t: StatusText | undefined) => void = () => undefined,
  /** T2565: `volar.stlFlatThickness`. */
  stlFlatThickness: () => number = () => DEFAULTS.stlFlatThickness,
  /** T2566: the terminals' extra variables. */
  programEnv: () => Record<string, string> | undefined = () => undefined,
  /** T1617: Run Sweep on this file has ended (where the terminal tells). */
  sweepRan: (uri: vscode.Uri) => void = () => undefined,
  /** T3009: solves and draws a run case's stall curve. */
  stallCurve: (uri: vscode.Uri, n: number) => Promise<RunAnswer | null> = () => Promise.resolve(null),
  /** T3350: works out and draws a run case's frequency response. */
  frequencyResponse: (uri: vscode.Uri, n: number) => Promise<RunAnswer | null> = () => Promise.resolve(null),
  /** T3354: and its time response. */
  timeResponse: (uri: vscode.Uri, n: number) => Promise<RunAnswer | null> = () => Promise.resolve(null),
): vscode.Disposable[] {
  /** T1813: the status bar's progress (named apart from withProgress's `progress`). */
  const showProgress = progress;
  /** T1814: the running Run All Cases' own cancel (volar.cancelRuns), if one runs. */
  let running: vscode.CancellationTokenSource | undefined;
  /**
   * T1816: the runs of Run All Cases and a Run Case started meanwhile go
   * one after the other in this queue, so a Run Case waits for the case
   * that runs and goes before the next one.
   */
  let queue: Promise<unknown> = Promise.resolve();
  /** T1822: the cases waiting in the queue, in order, and the progress shown (named in its tooltip). */
  const waiting: number[] = [];
  let progressShown: { k: number; n: number; file: string } | undefined;
  /** T1824: the last queued run answered while Run All Cases filled its table. */
  let late: RunEvent | undefined;
  function report(): void {
    const p = progressShown;
    showProgress(p === undefined ? undefined : progressText(p.k, p.n, p.file, waiting));
  }
  function queued<T>(run: () => Promise<T>): Promise<T> {
    const next = queue.then(run, run);
    queue = next.catch(() => undefined);
    return next;
  }
  /** T1816: a place in the queue now, for a run whose case is known only later; call `done` after it. */
  function reserve(): { start: Promise<void>; done: () => void } {
    let done = () => {};
    const finished = new Promise<void>((resolve) => (done = resolve));
    const start = queue.then(
      () => undefined,
      () => undefined,
    );
    queue = start.then(() => finished);
    return { start, done };
  }
  /**
   * T1816, T1821: the case chosen as Run Case chooses it, its run options
   * from `prepare` (undefined: cancelled), then `run`; during Run All Cases
   * the run waits in the queue: after the case that runs, before the next
   * (the table keeps its rows). A case and options given (`given`: a
   * click, or a command with every argument) take their place at once;
   * ones asked for, once they are answered.
   */
  async function inTurn(
    arg: unknown,
    n: unknown,
    given: number | undefined,
    prepare: (target: { uri: vscode.Uri; n: number }) => Promise<RunOptions | undefined>,
    run: (target: { uri: vscode.Uri; n: number }, opts: RunOptions) => Promise<RunAnswer | null>,
  ): Promise<RunAnswer | null | undefined> {
    const slot = running !== undefined && given !== undefined ? reserve() : undefined;
    // T1822, T1823: named in the status bar's tooltip (and counted by Stop
    // Running Cases) from the moment it waits until its turn comes.
    let listed: number | undefined;
    const list = (k: number) => {
      listed = k;
      waiting.push(k);
      report();
    };
    const unlist = () => {
      if (listed !== undefined) {
        waiting.splice(waiting.indexOf(listed), 1);
        listed = undefined;
        report();
      }
    };
    if (slot !== undefined && given !== undefined) {
      list(given);
    }
    try {
      const target = await chooseCase(arg, n);
      if (target === undefined) {
        return undefined;
      }
      const opts = await prepare(target);
      if (opts === undefined) {
        return undefined;
      }
      if (slot === undefined && running === undefined) {
        return await run(target, opts);
      }
      if (slot === undefined) {
        list(target.n);
      }
      const go = async () => {
        unlist();
        const answer = await run(target, opts);
        // T1824: the panel was quiet (the table filling): shown once the table is done.
        if (running !== undefined) {
          late = { uri: target.uri.toString(), case: target.n, answer, ...opts };
        }
        return answer;
      };
      if (slot !== undefined) {
        await slot.start;
        return await go();
      }
      return await queued(go);
    } finally {
      unlist();
      slot?.done();
    }
  }
  /** A run with options; with the modes (T1673), the mesh convergence (T2827), the whole angles (T3245), the downwash (T3250) or the shear curves (T2671), the results panel then shows their table. */
  async function trimRun(target: { uri: vscode.Uri; n: number }, opts: RunOptions): Promise<RunAnswer | null> {
    const answer = await runner.run(target.uri, target.n, opts);
    if (opts.modes === true) {
      void vscode.commands.executeCommand(SHOW_RESULTS_COMMAND, MODES_TABLE);
    } else if (opts.convergence === true && (answer?.convergence ?? null) !== null) {
      void vscode.commands.executeCommand(SHOW_RESULTS_COMMAND, CONVERGENCE_TABLE);
    } else if (opts.wholeAngles === true && (answer?.wholeAngles ?? null) !== null) {
      void vscode.commands.executeCommand(SHOW_RESULTS_COMMAND, WHOLE_ANGLES_TABLE);
    } else if (opts.downwash === true && answer?.ok === true) {
      void vscode.commands.executeCommand(SHOW_RESULTS_COMMAND, DOWNWASH_TABLE);
    } else if (opts.shear === true && (answer?.shear ?? null) !== null) {
      void vscode.commands.executeCommand(SHOW_RESULTS_COMMAND, SHEAR_TABLE);
    }
    return answer;
  }
  /** T1816: the case a command's arguments name (no question asked), if any. */
  function caseGiven(arg: unknown, n: unknown): number | undefined {
    if (typeof n === "number") {
      return n;
    }
    const k = typeof arg === "object" && arg !== null && "runCase" in arg ? arg.runCase : undefined;
    return typeof k === "number" ? k : undefined;
  }
  /** T3201: a case run with `more`: the case named, else the trimmed run shown (with its targets), else one asked for. */
  function runMore(arg: unknown, n: number | undefined, more: RunOptions) {
    const last = arg === undefined && n === undefined ? results?.last : undefined;
    const trimmed = trimmedRun(last, more);
    const at =
      last !== undefined && trimmed !== undefined
        ? { uri: vscode.Uri.parse(last.uri), n: last.case, opts: trimmed }
        : { uri: arg, n, opts: more };
    return inTurn(at.uri, at.n, caseGiven(at.uri, at.n), () => Promise.resolve(at.opts), trimRun);
  }
  /** T1731: the last Run All Cases answers of each file (by URI), for Run Failed Cases. */
  const allCasesRuns = new Map<string, readonly { n: number; answer: RunAnswer | null }[]>();

  /** T1912: Modes Options' questions; undefined when one is left. */
  async function askModesOptions(): Promise<ModesOptions | undefined> {
    const config = vscode.workspace.getConfiguration("volar");
    const now = readSettings((key) => config.get(key));
    const title = "VOLAR: Modes Options";
    const on = await vscode.window.showQuickPick(modesOptionItems(now), {
      canPickMany: true,
      title,
      placeHolder: "What the Modes table shows besides the eigenvalues",
    });
    if (on === undefined) {
      return undefined;
    }
    const conditionNumbers = on.some((x) => x.key === "conditionNumbers");
    if (!on.some((x) => x.key === "levels")) {
      return { conditionNumbers, levels: "" };
    }
    const category = await vscode.window.showQuickPick(levelItems(0, now.levels), {
      title: `${title}: flight phase`,
      placeHolder: "The levels' flight phase category",
    });
    const kind =
      category &&
      (await vscode.window.showQuickPick(levelItems(1, now.levels), {
        title: `${title}: airplane`,
        placeHolder: "The levels' airplane class",
      }));
    return category && kind && { conditionNumbers, levels: `${category.value},${kind.value}` };
  }

  /** T1721: the `.avl` file Run All Cases acts on: the tree's file for its Run cases node. */
  function runCasesTarget(arg: unknown): vscode.Uri | undefined {
    const node = arg as Node | undefined;
    return node !== undefined && typeof node === "object" && "id" in node && node.id === "runcases"
      ? tree?.document
      : avlTarget(arg, tree);
  }

  /**
   * T1721: run `cases` of `uri` in turn under one cancellable progress
   * notification, the All cases table (T1722) filling in as they run
   * (T1730) over the rows of `before` (T1731: those runs replaced, the
   * others kept); returns the summary it shows.
   */
  async function runInTable(
    uri: vscode.Uri,
    cases: readonly number[],
    before: readonly { n: number; answer: RunAnswer | null }[],
  ): Promise<string> {
    // T1815: one run of cases at a time.
    if (running !== undefined) {
      void vscode.window.showWarningMessage(MESSAGES.busy);
      return MESSAGES.busy;
    }
    const name = uri.path.split("/").pop() ?? uri.toString();
    const solved: boolean[] = [];
    const answers: { n: number; answer: RunAnswer | null }[] = [];
    let cancelled = false;
    const file = uri.toString();
    // T2835: what tells cases of one title apart, beside their titles.
    let apart: ReadonlyMap<number, string> = new Map();
    // The runs themselves don't replace the table in the panel meanwhile.
    // T1732: the quantity columns the setting asks for (T1733: read at each
    // drawing, so a change redraws the table without running).
    const table = (waiting: readonly number[], note = "") => {
      const rows = mergedRuns(before, answers);
      results?.showTables((format) => allCasesTables(rows, format, file, waiting, allCasesColumns(), note, apart), rows);
      return rows;
    };
    if (results !== undefined) {
      results.quiet = true;
    }
    table(before.length === 0 ? cases : []);
    const own = new vscode.CancellationTokenSource();
    running = own;
    void vscode.commands.executeCommand("setContext", "volar.runningCases", true);
    try {
      apart = new Map((await runCasesOf(uri))?.cases.map((c) => [c.number, caseApart(c)]));
      await vscode.window.withProgress(
        { location: vscode.ProgressLocation.Notification, title: `VOLAR: running ${name}`, cancellable: true },
        async (progress, token) => {
          for (const n of cases) {
            if (token.isCancellationRequested || own.token.isCancellationRequested) {
              cancelled = true;
              break;
            }
            progress.report({ message: `case ${n} of ${cases.length}`, increment: 100 / cases.length });
            // T1813: the status bar too.
            progressShown = { k: answers.length + 1, n: cases.length, file: name };
            report();
            const answer = await queued(() => runner.run(uri, n));
            solved.push(answer?.ok === true);
            answers.push({ n, answer });
            table(before.length === 0 ? cases.slice(answers.length) : []);
          }
        },
      );
    } finally {
      if (results !== undefined) {
        results.quiet = false;
      }
      progressShown = undefined;
      showProgress(undefined);
      if (running === own) {
        running = undefined;
        void vscode.commands.executeCommand("setContext", "volar.runningCases", false);
      }
      own.dispose();
    }
    if (answers.length > 0 || before.length > 0) {
      // T1812: a rerun of failed cases says how many solved now.
      allCasesRuns.set(file, table([], before.length > 0 ? rerunNote(solved) : ""));
    }
    // T1824: then the queued run's answer, if one came meanwhile (Back to all cases returns).
    const lateRun = late;
    late = undefined;
    if (lateRun !== undefined) {
      results?.show(lateRun);
    }
    // T3376: a table compared with another file's compares with fresh runs of that one too.
    const against = results?.allCasesShown;
    if (results !== undefined && against?.uri === file && against.against !== undefined && before.length === 0) {
      void compareAll(results, file, against.against);
    }
    const summary = runAllSummary(solved, cases, cancelled);
    void vscode.window.showInformationMessage(summary);
    return summary;
  }

  /**
   * T2924: the runs behind the All cases table `t` a restart brought back,
   * made again without a word: its buttons and rows work on them. The page
   * keeps its table when none solves or something else is shown meanwhile.
   */
  async function runTableAgain(panel: ResultsPanel, t: AllCasesShown): Promise<void> {
    const uri = vscode.Uri.parse(t.uri);
    const wanted = () => panel.current === undefined && panel.isOpen;
    const rows: { n: number; answer: RunAnswer | null }[] = [];
    for (const n of t.cases) {
      if (!wanted()) {
        return;
      }
      rows.push({ n, answer: await runner.answer(uri, n, {}, "") });
    }
    const apart = new Map((await runCasesOf(uri))?.cases.map((c) => [c.number, caseApart(c)]));
    if (wanted() && rows.some((r) => r.answer?.ok === true)) {
      allCasesRuns.set(t.uri, rows);
      panel.showTables((format) => allCasesTables(rows, format, t.uri, [], allCasesColumns(), "", apart), rows);
    }
  }

  /**
   * T3376: compare the All cases table of the file `shown` in `panel` with the
   * run cases of the other `.avl` file `of` (both URIs), or of one picked in
   * its folder; whether it shows the differences.
   */
  async function compareAll(panel: ResultsPanel, shown: string, of?: string): Promise<boolean> {
    const uri = vscode.Uri.parse(shown);
    let file = of === undefined ? undefined : vscode.Uri.parse(of);
    if (file === undefined) {
      const files = await folderModels(uri);
      if (files.length === 0) {
        void vscode.window.showWarningMessage(MESSAGES.noOtherModel);
        return false;
      }
      const pick = await vscode.window.showQuickPick(
        files.map((avl) => ({ label: path.posix.basename(avl.path), avl })),
        { placeHolder: `Compare all run cases of ${path.posix.basename(uri.path)} with those of` },
      );
      file = pick?.avl;
    }
    if (file === undefined) {
      return false;
    }
    const other = file;
    const own = await runCasesOf(uri);
    const theirs = await runCasesOf(other);
    // T2961: without a .run file it flies the shown file's cases.
    const from = theirs?.run === null && typeof own?.run === "string" ? own : theirs;
    const cases = from?.cases ?? [];
    const apart = new Map(cases.map((c) => [c.number, caseApart(c)]));
    const done = await panel.compareAllWhen(
      other.toString(),
      cases.map((c) => c.number),
      (n) => runner.answer(other, n, {}, undefined, shown),
      (runs, format) => allCasesTables(runs, format, undefined, [], allCasesColumns(), "", apart),
    );
    return done === "compared";
  }

  /** The `.avl` file and run case a command acts on (see Run Case). */
  async function chooseCase(arg: unknown, n: unknown): Promise<{ uri: vscode.Uri; n: number } | undefined> {
    const node = arg as Node | undefined;
    if (node !== undefined && typeof node === "object" && "runCase" in node && node.runCase !== undefined) {
      const uri = tree?.document;
      return uri === undefined ? undefined : { uri, n: node.runCase };
    }
    const uri = avlTarget(arg, tree);
    if (uri === undefined) {
      void vscode.window.showWarningMessage(MESSAGES.noAvl);
      return undefined;
    }
    if (typeof n === "number") {
      return { uri, n };
    }
    // T2554: from a .run file, the case the cursor is in (read before asking the server).
    const here = caseAtCursor(arg);
    await openForServer(uri);
    const rc = await client.sendRequest<RunCases | null>("volar/runCases", { textDocument: { uri: uri.toString() } });
    const cases = rc?.cases ?? [];
    if (cases.length === 0) {
      void vscode.window.showWarningMessage(rc?.error ?? MESSAGES.noCases);
      return undefined;
    }
    // T131: the default run case, when set and in the file, runs without asking.
    const preset = cases.find((c) => c.number === here) ?? cases.find((c) => c.number === defaultCase());
    const pick =
      cases.length === 1
        ? { n: cases[0].number }
        : preset !== undefined
          ? { n: preset.number }
          : await vscode.window.showQuickPick(
              cases.map((c) => ({
                label: `Case ${c.number}`,
                description: titleApart(c.title, caseApart(c)),
                detail: cantTrim(c) ?? (c.trim.length === 0 ? "untrimmed" : `trims ${c.trim.join(", ")}`),
                n: c.number,
              })),
              { placeHolder: "Run case" },
            );
    return pick === undefined ? undefined : { uri, n: pick.n };
  }
  /** T1679, T1717: the run cases of `uri`, from the tree when it shows that file. */
  async function runCasesOf(uri: vscode.Uri): Promise<RunCases | null | undefined> {
    if (tree?.document?.toString() === uri.toString()) {
      return tree.currentRunCases;
    }
    await openForServer(uri);
    return client.sendRequest<RunCases | null>("volar/runCases", { textDocument: { uri: uri.toString() } });
  }

  const modelOf = (uri: vscode.Uri) =>
    client.sendRequest<Model | null>("volar/model", { textDocument: { uri: uri.toString() } });

  /**
   * T1648: Trim's questions; undefined when one is dismissed. T1679: with
   * `cl`, the lift is a CL and its input box starts with that value.
   */
  async function askTrim(uri: vscode.Uri, n: number, cl?: string): Promise<RunOptions | undefined> {
    const kind =
      cl !== undefined
        ? { target: "cl" as const }
        : await vscode.window.showQuickPick(
            TRIM_KINDS.map((k) => ({ ...k })),
            { title: `VOLAR: Trim case ${n}`, placeHolder: "What sets the lift?" },
          );
    if (kind === undefined) {
      return undefined;
    }
    let lift: RunOptions = {};
    if (kind.target === "cl") {
      const typed = await vscode.window.showInputBox({
        title: `VOLAR: Trim case ${n}`,
        prompt: "Trim alpha to this lift coefficient CL (the run case's other constraints stay)",
        placeHolder: "blank: the run case's own constraints",
        value: cl,
        validateInput: (t) => {
          const r = trimTarget(t);
          if ("error" in r) {
            return r.error;
          }
          // T1680: a CL that needs a high alpha warns (the trim still runs).
          const warning = highAlphaWarning(runner.lastAnswer(uri, n), r.cl);
          return warning === undefined
            ? undefined
            : { message: warning, severity: vscode.InputBoxValidationSeverity.Warning };
        },
      });
      if (typed === undefined) {
        return undefined;
      }
      const r = trimTarget(typed);
      lift = "cl" in r && r.cl !== undefined ? { trimCl: r.cl } : {};
    } else if (kind.target === "velocity") {
      // T1717: the case's level-flight CL and velocity, for the warning.
      const level = (await runCasesOf(uri))?.cases.find((c) => c.number === n)?.level;
      const typed = await vscode.window.showInputBox({
        title: `VOLAR: Trim case ${n}`,
        prompt: "Trim for level flight at this velocity (in the .mass file's units)",
        validateInput: (t) => {
          const r = velocityTarget(t);
          if ("error" in r) {
            return r.error;
          }
          const warning = velocityWarning(level, runner.lastAnswer(uri, n), r.velocity);
          return warning === undefined
            ? undefined
            : { message: warning, severity: vscode.InputBoxValidationSeverity.Warning };
        },
      });
      if (typed === undefined) {
        return undefined;
      }
      const r = velocityTarget(typed);
      lift = "velocity" in r ? { trimVelocity: r.velocity } : {};
    } else if (kind.target === "loadFactor") {
      // T3895: the lift at so many times the weight, at the case's speed.
      const level = (await runCasesOf(uri))?.cases.find((c) => c.number === n)?.level;
      const typed = await vscode.window.showInputBox({
        title: `VOLAR: Trim case ${n}`,
        prompt: "Trim for a pull-up from level flight with the lift at this many times the weight (2: a 2 g pull-up)",
        validateInput: (t) => {
          const r = loadFactorTarget(t);
          if ("error" in r) {
            return r.error;
          }
          const warning = loadFactorWarning(level, runner.lastAnswer(uri, n), r.loadFactor);
          return warning === undefined
            ? undefined
            : { message: warning, severity: vscode.InputBoxValidationSeverity.Warning };
        },
      });
      if (typed === undefined) {
        return undefined;
      }
      const r = loadFactorTarget(typed);
      lift = "loadFactor" in r ? { trimLoadFactor: r.loadFactor } : {};
    } else if (kind.target === "cg") {
      // T3318: a static margin, with about where it is from the last run.
      const cref = (await modelOf(uri))?.header?.cref;
      const place = (t: string) => placeTarget(t, marginReference(runner.lastAnswer(uri, n), cref));
      // T3316: the box starts with the run case's own place.
      const own = (await runCasesOf(uri))?.cases.find((c) => c.number === n)?.xCg;
      const typed = await vscode.window.showInputBox({
        title: `VOLAR: Trim case ${n}`,
        prompt:
          "Put the center of gravity at this x (in the .avl file's lengths), or at this static margin (10 %); " +
          "the mass and the inertia stay",
        value: own === undefined ? undefined : String(own),
        validateInput: (t) => {
          const r = place(t);
          if ("error" in r) {
            return r.error;
          }
          const severity = vscode.InputBoxValidationSeverity.Info;
          return "note" in r ? { message: r.note, severity } : undefined;
        },
      });
      if (typed === undefined) {
        return undefined;
      }
      const r = place(typed);
      lift =
        "trimStaticMargin" in r ? { trimStaticMargin: r.trimStaticMargin } : "trimCg" in r ? { trimCg: r.trimCg } : {};
    }
    const controls = ((await modelOf(uri))?.controls ?? []).map((c) => c.name);
    let opts = lift;
    if (controls.length > 0) {
      const picked = await vscode.window.showQuickPick(zeroMomentItems(controls), {
        title: `VOLAR: Trim case ${n}`,
        placeHolder: "Controls to trim to zero moment (none: the run case's own)",
        canPickMany: true,
      });
      if (picked === undefined) {
        return undefined;
      }
      const zeroMoments = zeroMomentsParam(zeroMomentsOf(picked));
      opts = zeroMoments === undefined ? lift : { ...lift, zeroMoments };
    }
    // T3895: a pull-up is no steady flight, so it has no modes to ask for.
    if (opts.trimLoadFactor !== undefined) {
      return opts;
    }
    // T1673: the trimmed case's modes too (volar modes at the same targets).
    const shown = await vscode.window.showQuickPick(
      TRIM_MODES_ITEMS.map((k) => ({ ...k })),
      { title: `VOLAR: Trim case ${n}`, placeHolder: "Show the trimmed modes too?" },
    );
    if (shown === undefined) {
      return undefined;
    }
    return shown.modes ? { ...opts, modes: true } : opts;
  }

  if (results?.backWithAll !== undefined) {
    void runTableAgain(results, results.backWithAll);
  }
  return [
    ...(results === undefined ? [] : [results.onDidComeBackWithAll((t) => void runTableAgain(results, t))]),
    // From the tree: (uri, n) on a click, the node from the context menu;
    // from the palette or title bar: the active .avl file, asking which case.
    vscode.commands.registerCommand(COMMANDS.runCase, (arg?: unknown, n?: number) =>
      // T1816: during Run All Cases, in its turn.
      inTurn(
        arg,
        n,
        caseGiven(arg, n),
        () => Promise.resolve<RunOptions>({}),
        (t) => runner.run(t.uri, t.n),
      ),
    ),
    // T1630, T1648: the case chosen as Run Case chooses it, trimmed to the
    // targets picked: a lift coefficient, a velocity (level flight) or the
    // run case's own constraints, then any controls to drive to zero Cm, Cl
    // or Cn, and (T1673) whether to add the trimmed modes. A third argument
    // skips the questions: a CL, null for the run case's own constraints,
    // or the run options themselves ({trimCl, trimVelocity, trimLoadFactor,
    // trimCg, trimStaticMargin, zeroMoments, modes}).
    vscode.commands.registerCommand(COMMANDS.trim, (arg?: unknown, n?: number, targets?: number | null | RunOptions) =>
      // T1821: during Run All Cases, in its turn, as Run Case.
      inTurn(
        arg,
        n,
        targets === undefined ? undefined : caseGiven(arg, n),
        (t) => (targets === undefined ? askTrim(t.uri, t.n) : Promise.resolve(trimOptions(targets))),
        trimRun,
      ),
    ),
    // T1679: Trim with the case's own CL target filled in (the tree's run
    // case menu). A third argument skips the questions, as Trim's does.
    vscode.commands.registerCommand(
      COMMANDS.trimToCl,
      (arg?: unknown, n?: number, targets?: number | null | RunOptions) =>
        inTurn(
          arg,
          n,
          targets === undefined ? undefined : caseGiven(arg, n),
          async (t) =>
            targets === undefined
              ? askTrim(t.uri, t.n, clTarget((await runCasesOf(t.uri)) ?? undefined, t.n))
              : trimOptions(targets),
          trimRun,
        ),
    ),
    // T1721: every run case of the file in turn, with one cancellable
    // progress notification; each run marks its case in the tree.
    vscode.commands.registerCommand(COMMANDS.runAllCases, async (arg?: unknown) => {
      const uri = runCasesTarget(arg);
      if (uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noAvl);
        return undefined;
      }
      const cases = ((await runCasesOf(uri))?.cases ?? []).map((c) => c.number);
      if (cases.length === 0) {
        void vscode.window.showWarningMessage(MESSAGES.noCases);
        return undefined;
      }
      return runInTable(uri, cases, []);
    }),
    // T1731: only the cases whose last Run All Cases run failed, again; the
    // All cases table keeps the other rows.
    vscode.commands.registerCommand(COMMANDS.cancelRuns, () => {
      // T1814: stop after the case that runs now; whether one was running.
      if (running === undefined) {
        return false;
      }
      running.cancel();
      // T1823: the runs queued meanwhile still follow.
      const note = stopNote(waiting.length);
      if (note !== undefined) {
        void vscode.window.showInformationMessage(note);
      }
      return true;
    }),
    vscode.commands.registerCommand(COMMANDS.runFailedCases, async (arg?: unknown) => {
      const uri = runCasesTarget(arg);
      if (uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noAvl);
        return undefined;
      }
      const before = allCasesRuns.get(uri.toString());
      if (before === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noAllCases);
        return undefined;
      }
      const failed = failedCases(before);
      if (failed.length === 0) {
        void vscode.window.showInformationMessage(MESSAGES.noFailed);
        return MESSAGES.noFailed;
      }
      return runInTable(uri, failed, before);
    }),
    // T1733: the All cases table's quantities, picked (or given, for tests),
    // saved in volar.allCasesColumns; the table shown redraws with them.
    vscode.commands.registerCommand(COMMANDS.allCasesColumns, async (given?: readonly string[]) => {
      const current = allCasesColumns();
      let chosen: readonly string[] | undefined = given;
      if (chosen === undefined) {
        const items = await vscode.window.showQuickPick(columnItems(ALL_CASES_QUANTITIES, current), {
          canPickMany: true,
          title: "VOLAR: All Cases Columns",
          placeHolder: "The numbers the All cases table shows for each run case",
        });
        chosen = items?.map((i) => i.label);
      }
      if (chosen === undefined || chosen.length === 0) {
        return undefined;
      }
      const columns = pickedColumns(ALL_CASES_QUANTITIES, current, chosen);
      await vscode.workspace
        .getConfiguration("volar")
        .update("allCasesColumns", columns, vscode.ConfigurationTarget.Global);
      results?.redrawAllCases();
      return columns;
    }),
    // T1629: the case chosen as Run Case chooses it, run with its modes; the
    // results panel then shows its modes table.
    vscode.commands.registerCommand(COMMANDS.showModes, (arg?: unknown, n?: number) =>
      // T1821: during Run All Cases, in its turn.
      inTurn(arg, n, caseGiven(arg, n), () => Promise.resolve<RunOptions>({ modes: true }), trimRun),
    ),
    // T1912: what the Modes table shows, picked (or given, for tests),
    // saved in volar.conditionNumbers and volar.levels, then the case's
    // modes again: the Modes node's, the run the results panel shows (with
    // its trim), or the one Show Modes would choose.
    vscode.commands.registerCommand(COMMANDS.modesOptions, async (arg?: unknown, n?: number, given?: ModesOptions) => {
      const chosen = given ?? (await askModesOptions());
      if (chosen === undefined) {
        return undefined;
      }
      const config = vscode.workspace.getConfiguration("volar");
      for (const key of ["conditionNumbers", "levels"] as const) {
        // Where the setting is: the folder's own would hide the user's.
        const here = config.inspect(key)?.workspaceValue !== undefined;
        await config.update(
          key,
          chosen[key],
          here ? vscode.ConfigurationTarget.Workspace : vscode.ConfigurationTarget.Global,
        );
      }
      const node = arg as Node | undefined;
      const last = arg === undefined ? results?.last : undefined;
      const at =
        last !== undefined
          ? { uri: vscode.Uri.parse(last.uri), n: last.case }
          : typeof node === "object" && "commandCase" in node && node.commandCase !== undefined
            ? { uri: tree?.document, n: node.commandCase }
            : { uri: arg, n };
      // T3895: a pull-up has no modes: the case's own then.
      const trimmed = last === undefined || last.trimLoadFactor !== undefined ? {} : trimOptions(last);
      const opts: RunOptions = { ...trimmed, modes: true };
      return inTurn(at.uri, at.n, caseGiven(at.uri, at.n), () => Promise.resolve(opts), trimRun);
    }),
    // T2671: the case run with AVL's VM curves; the results panel then
    // shows their table.
    // T3201: with a trimmed run shown and no case named, that run's curves.
    vscode.commands.registerCommand(COMMANDS.showShear, (arg?: unknown, n?: number) =>
      runMore(arg, n, { shear: true }),
    ),
    // T3009: the case's lift curve past stall, in a panel of its own.
    vscode.commands.registerCommand(COMMANDS.showStallCurve, async (arg?: unknown, n?: number) => {
      const at = await chooseCase(arg, n);
      return at !== undefined && (await stallCurve(at.uri, at.n))?.ok === true;
    }),
    // T3350: how the case answers a sine of a control or a gust, in a panel of its own.
    vscode.commands.registerCommand(COMMANDS.showFrequencyResponse, async (arg?: unknown, n?: number) => {
      const at = await chooseCase(arg, n);
      return at !== undefined && (await frequencyResponse(at.uri, at.n))?.ok === true;
    }),
    // T3354: and how it moves after a step or a doublet of a control, or in a gust.
    vscode.commands.registerCommand(COMMANDS.showTimeResponse, async (arg?: unknown, n?: number) => {
      const at = await chooseCase(arg, n);
      return at !== undefined && (await timeResponse(at.uri, at.n))?.ok === true;
    }),
    // T2827: the case run with the estimate of its mesh error; the results
    // panel then shows that table. T3205: a trimmed run's, as above.
    vscode.commands.registerCommand(COMMANDS.checkConvergence, (arg?: unknown, n?: number) =>
      runMore(arg, n, { convergence: true }),
    ),
    // T3245: and with its controls turned by their whole angles.
    vscode.commands.registerCommand(COMMANDS.checkDeflections, (arg?: unknown, n?: number) =>
      runMore(arg, n, { wholeAngles: true }),
    ),
    // T3250: and with where the flow at its tail comes from.
    vscode.commands.registerCommand(COMMANDS.showDownwash, (arg?: unknown, n?: number) =>
      runMore(arg, n, { downwash: true }),
    ),
    // T1642: the results panel's case compared with another case of the
    // same file, picked (or given as the first argument), run in the
    // background. A second argument stands for that run's answer (tests).
    // T2901: or with a case of the folder's other .avl files (the third
    // argument: that file's URI), such as another version of the airplane.
    vscode.commands.registerCommand(COMMANDS.compareCase, async (n?: number, given?: RunAnswer | null, of?: string) => {
      const last = results?.last;
      // T3376: the All cases table, with every case of another file.
      const all = results?.allCasesShown;
      if (results !== undefined && all !== undefined) {
        return compareAll(results, all.uri, of);
      }
      if (results === undefined || last === undefined || results.current?.tables.length === 0) {
        void vscode.window.showWarningMessage(MESSAGES.noResults);
        return false;
      }
      const uri = vscode.Uri.parse(last.uri);
      let other = typeof n === "number" ? n : undefined;
      let file = typeof of === "string" && of !== last.uri ? vscode.Uri.parse(of) : undefined;
      if (other === undefined) {
        const casesOf = (avl: vscode.Uri) =>
          client.sendRequest<RunCases | null>("volar/runCases", { textDocument: { uri: avl.toString() } });
        // T1676: each case with what it trims.
        const items = (cases: RunCases["cases"]) =>
          cases.map((c) => ({
            label: `Case ${c.number}`,
            description: titleApart(c.title, caseApart(c)),
            detail: cantTrim(c) ?? constraintSummary(c),
            n: c.number,
            avl: undefined as vscode.Uri | undefined,
          }));
        const rc = await casesOf(uri);
        const cases = items((rc?.cases ?? []).filter((c) => c.number !== last.case));
        const files = await folderModels(uri);
        if (cases.length + files.length === 0) {
          void vscode.window.showWarningMessage(rc?.error ?? MESSAGES.nothingToCompare);
          return false;
        }
        const heading = { label: "Other models in this folder", kind: vscode.QuickPickItemKind.Separator };
        const models = files.map((avl) => ({ label: path.posix.basename(avl.path), n: 1, avl }));
        const pick = await vscode.window.showQuickPick(
          [...cases, ...(files.length === 0 ? [] : [{ ...heading, n: 0, avl: undefined }]), ...models],
          { placeHolder: `Compare case ${last.case} with` },
        );
        if (pick === undefined) {
          return false;
        }
        other = pick.n;
        file = pick.avl;
        if (file !== undefined) {
          await openForServer(file);
          const own = await casesOf(file);
          const theirs = items(own?.cases ?? []);
          if (own?.run === null && typeof rc?.run === "string") {
            // T2961: without a .run file it flies the shown case.
            other = last.case;
          } else if (theirs.length > 1) {
            // The case of the same number first, as the one most likely meant.
            theirs.sort((a, b) => Number(b.n === last.case) - Number(a.n === last.case));
            const which = await vscode.window.showQuickPick(theirs, {
              placeHolder: `Compare case ${last.case} with a case of ${pick.label}`,
            });
            if (which === undefined) {
              return false;
            }
            other = which.n;
          } else if (theirs.length === 1) {
            other = theirs[0].n;
          }
        }
      }
      // T1675: a trimmed run compares with the other case trimmed alike.
      const answered =
        given !== undefined ? Promise.resolve(given) : runner.answer(file ?? uri, other, compareOptions(last), undefined, file && last.uri);
      const done =
        given === undefined
          ? await results.compareWhen(other, answered, file?.toString())
          : results.compareWith(other, given, file?.toString())
            ? "compared"
            : "failed";
      if (done === "failed") {
        const answer = await answered;
        void vscode.window.showErrorMessage(
          `VOLAR: case ${caseOf(other, file && fileNameOf(file.toString()))} gave no tables to compare with: ${answer?.error ?? "no answer"}`,
        );
      }
      return done === "compared";
    }),
    vscode.commands.registerCommand(COMMANDS.runSweep, async (arg?: unknown) => {
      const uri = sweepTarget(arg);
      if (uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noSweep);
        return false;
      }
      const replace = vscode.workspace.isTrusted ? await mayReplaceCsv(client, uri) : false;
      if (replace === undefined) {
        return false;
      }
      return runInTerminal(
        "VOLAR sweep",
        sweepCommand(uri.fsPath, terminalShell(), replace),
        folderOf(uri),
        programEnv(),
        (code) => {
          sweepRan(uri);
          void tellSweepDone(client, uri, code);
        },
      );
    }),
    // T2226: the same targets, checked with `volar check` (T2223).
    vscode.commands.registerCommand(COMMANDS.checkSweep, (arg?: unknown) => {
      const uri = sweepTarget(arg);
      if (uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noSweep);
        return false;
      }
      const command = checkSweepCommand(uri.fsPath, terminalShell());
      // T2700: what it found, once it ended.
      return runInTerminal("VOLAR check", command, folderOf(uri), programEnv(), (code) => {
        const { text, failed } = checkSweepDone(uri.fsPath, code);
        void (failed ? vscode.window.showErrorMessage(text) : vscode.window.showInformationMessage(text));
      });
    }),
    // T3218: every .avl file of the workspace, open or not, marked by the
    // server; it follows them on disk from then on. T3233: and the files
    // beside them and the sweep files.
    vscode.commands.registerCommand(COMMANDS.checkModels, async (): Promise<CheckedModel[]> => {
      const found = await vscode.workspace.findFiles(CHECKED_FILES);
      const params = { uris: filesToCheck(found.filter((u) => u.scheme === "file").map(String)) };
      const { files } = await client.sendRequest<{ files: CheckedModel[] }>("volar/checkFiles", params);
      const { text, marked } = checkedModels(files);
      if (marked) {
        await vscode.commands.executeCommand("workbench.actions.view.problems");
      }
      void (marked ? vscode.window.showWarningMessage(text) : vscode.window.showInformationMessage(text));
      return files;
    }),
    // T2809: the same targets' geometries as files for AVL; `to`: the folder, asked for without it.
    vscode.commands.registerCommand(COMMANDS.writeModels, async (arg?: unknown, to?: unknown) => {
      const uri = sweepTarget(arg);
      if (uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noSweep);
        return false;
      }
      const picked =
        to instanceof vscode.Uri
          ? to
          : (
              await vscode.window.showOpenDialog({
                canSelectFiles: false,
                canSelectFolders: true,
                canSelectMany: false,
                defaultUri: folderOf(uri),
                openLabel: "Write models here",
                title: "Folder for the sweep's models",
              })
            )?.[0];
      if (picked === undefined) {
        return false;
      }
      const folder = picked.fsPath;
      const has = vscode.workspace.isTrusted && fs.existsSync(folder) && holdsModels(fs.readdirSync(folder));
      if (has) {
        const answer = await vscode.window.showWarningMessage(replaceModelsQuestion(folder), { modal: true }, REPLACE);
        if (answer !== REPLACE) {
          return false;
        }
      }
      const command = modelsCommand(uri.fsPath, folder, terminalShell(), has);
      return runInTerminal("VOLAR models", command, folderOf(uri), programEnv(), (code) => {
        const { text, failed } = modelsDone(uri.fsPath, folder, code);
        void (failed ? vscode.window.showErrorMessage(text) : vscode.window.showInformationMessage(text));
        if (!failed) {
          void vscode.window.showTextDocument(vscode.Uri.file(path.join(folder, MODELS_INDEX)));
        }
      });
    }),
    vscode.commands.registerCommand(COMMANDS.exportStl, (arg?: unknown) => {
      const uri = avlTarget(arg, tree);
      if (uri === undefined) {
        void vscode.window.showWarningMessage(MESSAGES.noAvl);
        return false;
      }
      const flat = stlFlatThickness();
      const command = stlCommand(uri.fsPath, terminalShell(), flat);
      // T2574: `volar stl` replaces an existing file without asking.
      const replaced = fs.existsSync(stlFile(uri.fsPath));
      return runInTerminal("VOLAR STL", command, folderOf(uri), programEnv(), (code) => {
        void tellStlDone(client, uri, flat, code, replaced);
      });
    }),
  ];
}
