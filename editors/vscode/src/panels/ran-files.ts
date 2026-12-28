// T2837, T2863: whether a file is still the one a run read, for the panels
// that keep a run's drawing while the file is edited.

import * as fs from "fs";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import type { RunCases } from "../tree/model";
import { caseApart } from "../tree/nodes";
import { sameText } from "./run-notes";

/** The file `uri` names as it is saved, or undefined when it can't be read. */
function savedText(uri: string): string | undefined {
  try {
    return fs.readFileSync(vscode.Uri.parse(uri).fsPath, "utf8");
  } catch {
    return undefined;
  }
}

/** The text of each file (by URI) that its last run read. */
export class RanFiles {
  private readonly texts = new Map<string, string>();

  /** A run of `uri` came in: runs read the saved file. */
  ran(uri: string): void {
    const text = savedText(uri);
    if (text === undefined) {
      this.texts.delete(uri);
    } else {
      this.texts.set(uri, text);
    }
  }

  /** T3503: the files got the names that `now` gives. */
  renamed(now: (uri: string) => string): void {
    const texts = [...this.texts].map(([uri, text]) => [now(uri), text] as const);
    this.texts.clear();
    texts.forEach(([uri, text]) => this.texts.set(uri, text));
  }

  /** Whether `uri`, as its editor has it (else as it is saved), reads otherwise than when it ran. */
  changed(uri: string): boolean {
    const ran = this.texts.get(uri);
    const open = vscode.workspace.textDocuments.find((d) => d.uri.toString() === uri)?.getText();
    const now = open ?? savedText(uri);
    return ran !== undefined && now !== undefined && !sameText(ran, now);
  }
}

/** T2863, T2867: what tells each run case of `uri` from the others of its title (T2835), by number. */
export async function casesApart(client: LanguageClient, uri: string): Promise<ReadonlyMap<number, string>> {
  const rc = await client.sendRequest<RunCases | null>("volar/runCases", { textDocument: { uri } }).catch(() => null);
  return new Map((rc?.cases ?? []).map((c) => [c.number, caseApart(c)]));
}
