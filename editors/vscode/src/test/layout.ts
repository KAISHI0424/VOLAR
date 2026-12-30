// T2899: how wide the tests' editors are.

import * as assert from "assert";
import * as vscode from "vscode";
import type { PlotPlace } from "../panels/plot";

/** T3670: in a narrow panel the plot has half of the height, or all that is left under what chooses it, and `under` follow it. */
export function assertRoomy(place: PlotPlace, under: readonly string[]): void {
  assert.deepStrictEqual([...place.under].sort(), [...under]);
  const least = Math.max(180, Math.min(place.height / 2, place.height - place.top - 9));
  assert.ok(place.tall >= least, `${place.tall} of ${place.height} pixels, from ${place.top}`);
}

/**
 * Gives the first editor and the one beside it these shares of the window's
 * width, with the side bar closed. A share is at least 0.25: VS Code leaves
 * the editors as they are when one would get less than its least width, 220
 * pixels, and the window on GitHub's Windows machines is 1024 wide.
 */
export async function layout(first: number, beside: number): Promise<void> {
  await vscode.commands.executeCommand("workbench.action.closeSidebar");
  await vscode.commands.executeCommand("workbench.action.closeAuxiliaryBar");
  await vscode.commands.executeCommand("vscode.setEditorLayout", {
    orientation: 0,
    // As pixels of a small window: VS Code takes shares below 1 only at times.
    groups: [{ size: 900 * first }, { size: 900 * beside }],
  });
}
