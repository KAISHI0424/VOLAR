import * as vscode from "vscode";

/** The code actions (all of them, or those of one `kind`) that VS Code offers
 * at `range` of `uri`. It gives up on the question ("Canceled") when any
 * extension registers a provider of code actions meanwhile, as its own do in the
 * first seconds of a window; the editor then asks again, and so does this
 * (T3957). */
export const codeActions = async (
  uri: vscode.Uri,
  range: vscode.Range,
  kind?: vscode.CodeActionKind,
): Promise<vscode.CodeAction[]> => {
  for (let left = 20; ; left--) {
    try {
      // None at all is `undefined` while no provider has started.
      const found = await vscode.commands.executeCommand<vscode.CodeAction[] | undefined>(
        "vscode.executeCodeActionProvider",
        uri,
        range,
        kind?.value,
      );
      return found ?? [];
    } catch (e) {
      if (left === 0 || !(e instanceof Error && e.message.includes("Canceled"))) {
        throw e;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
  }
};

/** The quick fixes alone. */
export const quickFixes = (uri: vscode.Uri, range: vscode.Range) =>
  codeActions(uri, range, vscode.CodeActionKind.QuickFix);
