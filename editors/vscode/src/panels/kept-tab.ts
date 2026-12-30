// T2911: the tabs VS Code kept over a restart. It gives a panel's tab back
// (registerWebviewPanelSerializer) only once the tab shows, so a tab behind
// another one is still there when a command wants its panel.

import * as vscode from "vscode";

const GROUPS = ["First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth"];
const focusGroup = (column: vscode.ViewColumn) =>
  vscode.commands.executeCommand(`workbench.action.focus${GROUPS[column - 1]}EditorGroup`);

/** The tab of the view type `viewType` (VS Code puts a prefix of its own before it). */
export function keptTab(viewType: string): vscode.Tab | undefined {
  return vscode.window.tabGroups.all
    .flatMap((g) => g.tabs)
    .find((t) => t.input instanceof vscode.TabInputWebview && t.input.viewType.replace(/^.*?-/, "") === viewType);
}

/**
 * Shows the kept tab `tab` for VS Code to give its panel back, with what was
 * in it, and the focus where it was; true once `back` says that it came. A tab
 * that doesn't come back in `wait` milliseconds is closed: false.
 */
export function takeBack(tab: vscode.Tab, back: () => boolean, wait = 5000): Promise<boolean> {
  // One at a time: each moves the focus and puts it back.
  const next = last.then(() => take(tab, back, wait));
  last = next.catch(() => undefined);
  return next;
}
let last: Promise<unknown> = Promise.resolve();

async function take(tab: vscode.Tab, back: () => boolean, wait: number): Promise<boolean> {
  if (!tab.isActive) {
    const before = vscode.window.tabGroups.activeTabGroup.viewColumn;
    await focusGroup(tab.group.viewColumn);
    await vscode.commands.executeCommand("workbench.action.openEditorAtIndex", tab.group.tabs.indexOf(tab));
    await focusGroup(before);
  }
  for (const start = Date.now(); !back(); ) {
    if (Date.now() - start > wait) {
      await vscode.window.tabGroups.close(tab, true);
      return back();
    }
    // T3687, a second late: the panel's results come a second later; `wait` is by the clock, not by turns.
    await new Promise((r) => setTimeout(r, 25));
  }
  return true;
}

/** T3309: says that VS Code did not hand a panel its script, however often it was asked. */
export function scriptMissing(): void {
  void vscode.window.showErrorMessage(
    "VOLAR: VS Code couldn't load the panel's script, so the panel stays blank. Close it and open it again.",
  );
}
