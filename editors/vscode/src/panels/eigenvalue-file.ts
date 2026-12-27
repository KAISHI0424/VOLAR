// T3286, T3271: AVL's eigenvalue file, which the program writes (`--eig`) with
// the modes of a panel: where it goes, and what is said of it.

import * as vscode from "vscode";
import type { RunAnswer } from "../commands/report";
import { fileName } from "./plot";

/** AVL's NRMAX: the run cases of an eigenvalue file that it reads. */
const AVL_CASES = 25;

/** An eigenvalue file written, with what the message about it says. */
export interface SavedEigenvalues {
  readonly uri: vscode.Uri;
  readonly said: string;
}

/**
 * Has `write` write an eigenvalue file to `target`, or where the user says
 * (`offered` first, a file that is there asked about), and says how many run
 * cases it holds (`cases` of the answer, 0 for a file that isn't written,
 * whose reason is shown). Undefined without a file.
 */
export async function saveEigenvalues(
  offered: vscode.Uri,
  target: vscode.Uri | undefined,
  write: (path: string) => Promise<RunAnswer | null>,
  cases: (answer: RunAnswer) => number,
): Promise<SavedEigenvalues | undefined> {
  const uri =
    target ??
    (await vscode.window.showSaveDialog({
      defaultUri: offered,
      filters: { "Eigenvalue files": ["eig"] },
      title: "Save the modes as AVL's eigenvalue file",
    }));
  if (uri === undefined) {
    return undefined;
  }
  const answer = await write(uri.fsPath);
  const name = fileName(uri.toString());
  const count = answer === null ? 0 : cases(answer);
  if (count === 0) {
    void vscode.window.showErrorMessage(`VOLAR: ${name} isn't written: ${answer?.error ?? "the model can't be read"}`);
    return undefined;
  }
  const said = `VOLAR: wrote ${name}, with the modes of ${count === 1 ? "one run case" : `${count} run cases`}.${count > AVL_CASES ? ` AVL and the root locus plot read the first ${AVL_CASES}.` : ""}`;
  void vscode.window.showInformationMessage(said);
  return { uri, said };
}
