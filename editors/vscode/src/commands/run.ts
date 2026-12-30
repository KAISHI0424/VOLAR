// Running a run case from the VOLAR Model tree (T119): the click sends
// `volar/run` for the case (with its derivatives, T120). The results panel
// shows the answer (it listens to onDidRun); the "VOLAR Results" output
// channel keeps the JSON `volar solve --json` and `volar derivs --json`
// print.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { casesApart } from "../panels/ran-files";
import { fileNameOf } from "../panels/results-tables";
import {
  runDescription,
  runParams,
  runReport,
  type ModesSettings,
  type RunAnswer,
  type RunEvent,
  type RunOptions,
} from "./report";

export type { RunAnswer, RunEvent } from "./report";

export const RUN_CASE_COMMAND = "volar.runCase";

/** T3385: how long a run takes before a notification offers to cancel it (milliseconds). */
export const PATIENCE_MS = 5000;

/**
 * T2554: the server answers for open documents only, and a command from a
 * `.run` file names an `.avl` file no editor may show: open it (without
 * showing it) first. A file that can't be read stays closed, and the
 * server answers null as before.
 */
export async function openForServer(uri: vscode.Uri): Promise<void> {
  try {
    await vscode.workspace.openTextDocument(uri);
  } catch {
    // The server's null answer says it.
  }
}

/** T3385: a run on its way: what ends it, and the answer of the one that did. */
interface Run {
  readonly stop: vscode.CancellationTokenSource;
  later?: Promise<RunAnswer | null>;
}

export class CaseRunner implements vscode.Disposable {
  private readonly ran = new vscode.EventEmitter<RunEvent>();
  /** Fires after each run (tests and the results panel wait on it). */
  readonly onDidRun = this.ran.event;
  private readonly offered = new vscode.EventEmitter<string>();
  /** T3385: fires with the title of the notification that offers to cancel a run (for the tests). */
  readonly onDidOfferCancel = this.offered.event;
  /** T3385: `PATIENCE_MS`, shorter in a test. */
  patience = PATIENCE_MS;
  private channel: vscode.OutputChannel | undefined;
  /** T1680: each case's last answer, by "uri#n". */
  private readonly answers = new Map<string, RunAnswer | null>();
  /** T3504: the renames of files, in turn: what each made of an address. */
  private readonly renames: ((uri: string) => string)[] = [];
  /** T3385: the runs the server has not answered yet, by what they ask. */
  private readonly running = new Map<string, Run>();

  /** `modesSettings`: the settings a run with modes takes (T1907, T1890), read at each run. */
  constructor(
    private readonly client: LanguageClient,
    private readonly modesSettings: () => ModesSettings = () => ({}),
  ) {}

  /**
   * T1642: case `n`'s answer without showing it (no output channel, no
   * run event), for a comparison; T1675: trimmed to `opts`' targets;
   * T2924: or for what `why` ends the progress message with. T2961: a file
   * without a `.run` file flies the case of the file `casesOf`.
   */
  async answer(
    uri: vscode.Uri,
    n: number,
    opts: RunOptions = {},
    why = " to compare",
    casesOf?: string,
  ): Promise<RunAnswer | null> {
    const name = uri.path.split("/").pop() ?? uri.toString();
    return vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Window,
        title: `VOLAR: ${runDescription(opts)} ${name} case ${n}${why}`,
      },
      async () => {
        await openForServer(uri);
        return this.client.sendRequest<RunAnswer | null>(
          "volar/run",
          runParams(uri.toString(), n, opts, this.modesSettings(), casesOf),
        );
      },
    );
  }

  /**
   * Runs case `n` of the `.avl` file `uri` and shows the answer; `opts`
   * also asks for the case's modes (T1629) or trims to a CL (T1630).
   * T2919: with `wanted`, a run that fails, or is not wanted any more when it
   * ends, says and shows nothing. T3385: asked for again while it runs (a
   * later save), the run before it is ended and answers with this one's; one
   * that is cancelled answers null and shows nothing.
   */
  run(uri: vscode.Uri, n: number, opts: RunOptions = {}, wanted?: () => boolean): Promise<RunAnswer | null> {
    const stop = new vscode.CancellationTokenSource();
    if (wanted !== undefined) {
      return this.runOnce(uri, n, opts, stop, wanted);
    }
    const key = JSON.stringify(runParams(uri.toString(), n, opts, this.modesSettings()));
    const before = this.running.get(key);
    const run: Run = { stop };
    this.running.set(key, run);
    const done = this.runOnce(uri, n, opts, stop)
      .then((answer) => run.later ?? answer)
      .finally(() => {
        if (this.running.get(key) === run) {
          this.running.delete(key);
        }
      });
    if (before !== undefined) {
      before.later = done;
      before.stop.cancel();
    }
    return done;
  }

  /** T3385: ends every run that the server has not answered. */
  cancel(): void {
    for (const { stop } of this.running.values()) {
      stop.cancel();
    }
  }

  private async runOnce(
    uri: vscode.Uri,
    n: number,
    opts: RunOptions,
    stop: vscode.CancellationTokenSource,
    wanted?: () => boolean,
  ): Promise<RunAnswer | null> {
    const before = this.renames.length;
    const title = `VOLAR: ${runDescription(opts)} ${fileNameOf(uri.toString())} case ${n}`;
    const got = await vscode.window.withProgress({ location: vscode.ProgressLocation.Window, title }, async () => {
      await openForServer(uri);
      const asked = Promise.all([
        this.client.sendRequest<RunAnswer | null>(
          "volar/run",
          runParams(uri.toString(), n, opts, this.modesSettings()),
          stop.token,
        ),
        casesApart(this.client, uri.toString()),
      ]).catch((e: unknown) => {
        if (stop.token.isCancellationRequested) {
          return undefined;
        }
        throw e;
      });
      // T3687, a second late: the Cancel button of a long run comes a second later, and not at all if the run has ended.
      const offer = setTimeout(() => this.offerCancel(title, stop, asked), this.patience);
      return asked.finally(() => clearTimeout(offer));
    });
    if (got === undefined) {
      return null;
    }
    const [answer, apart] = got;
    // T3504: a file renamed meanwhile has its new name.
    const file = this.renames.slice(before).reduce((u, now) => now(u), uri.toString());
    const name = fileNameOf(file);
    if (wanted !== undefined && (answer?.ok !== true || !wanted())) {
      return answer;
    }
    this.channel ??= vscode.window.createOutputChannel("VOLAR Results");
    this.channel.clear();
    for (const line of runReport(name, n, answer)) {
      this.channel.appendLine(line);
    }
    if (answer !== null && !answer.ok) {
      void vscode.window.showErrorMessage(`VOLAR: ${name} case ${n} failed: ${answer.error ?? "no message"}`);
    }
    this.answers.set(`${file}#${n}`, answer);
    this.ran.fire({ uri: file, case: n, answer, ...opts, apart: apart.get(n) ?? "" });
    return answer;
  }

  /** T3385: a notification with a Cancel button until the run `asked` ends. */
  private offerCancel(title: string, stop: vscode.CancellationTokenSource, asked: Promise<unknown>): void {
    this.offered.fire(title);
    const options = { location: vscode.ProgressLocation.Notification, title, cancellable: true };
    void vscode.window.withProgress(options, async (_progress, token) => {
      token.onCancellationRequested(() => stop.cancel());
      await asked.catch(() => undefined);
    });
  }

  /** T1680: case `n`'s last answer from `run`, if it has run. */
  lastAnswer(uri: vscode.Uri, n: number): RunAnswer | null | undefined {
    return this.answers.get(`${uri.toString()}#${n}`);
  }

  /** T3504: files got the names that `now` gives: their answers, and the runs that are on, go by those. */
  renamed(now: (uri: string) => string): void {
    this.renames.push(now);
    const answers = [...this.answers].map(([key, answer]) => [key.replace(/^.*(?=#\d+$)/, now), answer] as const);
    this.answers.clear();
    answers.forEach(([key, answer]) => this.answers.set(key, answer));
  }

  dispose(): void {
    this.cancel();
    this.ran.dispose();
    this.offered.dispose();
    this.channel?.dispose();
  }
}
