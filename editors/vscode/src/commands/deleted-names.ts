// T3519: the message of T3515, what still names a deleted file, with a button
// that opens each of the lines in turn.

import * as vscode from "vscode";

import { revealLine } from "../tree/provider";
import { keptText } from "./renamed-names";

/** A line of the file `file` that names a deleted one, and what is said of it. */
export interface NamedLine {
  readonly file: string;
  /** From 0. */
  readonly line: number;
  readonly said: string;
}

export const SHOW = "Show";

/** Says the first of `lines`; "Show" opens the first and says the rest. */
export async function sayNamed(lines: readonly NamedLine[]): Promise<void> {
  for (let rest = lines; rest.length > 0; rest = rest.slice(1)) {
    const picked = await vscode.window.showWarningMessage(keptText(rest.map(({ said }) => said)), SHOW);
    if (picked !== SHOW) {
      return;
    }
    await revealLine(vscode.Uri.file(rest[0].file), rest[0].line);
  }
}
