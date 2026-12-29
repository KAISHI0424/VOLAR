// T2883: the file a saved plot goes to: an SVG file, or a PNG picture of
// twice the plot's size for slides and documents that take no SVG.

import * as vscode from "vscode";

import { saveFile } from "../save-file";

/** A plot as its page sends it: the SVG file's text, and its picture (a PNG file in base 64). */
export interface PlotFile {
  readonly svg: string;
  readonly png: string;
}

/** The plot in the message `m` of a page. */
export const plotOf = (m: Record<string, unknown>): PlotFile => ({
  svg: String(m.svg ?? ""),
  png: String(m.png ?? ""),
});

/** T2884: the PNG picture a page put on the clipboard, or `error`: why VS Code refused it. */
export interface CopiedPicture {
  readonly width: number;
  readonly height: number;
  readonly error: string | null;
}

/** T2870, for tests: a plot as its page draws it (a PNG file of twice its size), and where the page differs once it was narrow and wide again (T3577; "" nowhere). */
export interface ShownPlot {
  readonly png: Buffer;
  readonly sized: string;
}

/** The {@link ShownPlot} of a page's message `m`. */
export const shownPlot = (m: Record<string, unknown>): ShownPlot => ({
  png: Buffer.from(String(m.png), "base64"),
  sized: String(m.sized),
});

/** T2884: what the page's Copy picture did, by its message `m`; a refusal is shown, with what to do instead. */
export function pictureCopied(m: Record<string, unknown>): CopiedPicture {
  const error = typeof m.error === "string" ? m.error : null;
  if (error !== null) {
    void vscode.window.showWarningMessage(
      `VOLAR: VS Code didn't put the picture on the clipboard (${error}). Save it as a PNG file instead.`,
    );
  }
  return { width: Number(m.width), height: Number(m.height), error };
}

/**
 * Writes `plot` to `target`, or to a file the user picks (`offered` first,
 * under `title`): as a picture when its name ends in `.png`, else as SVG.
 * The file written, if any.
 */
export async function writePlot(
  plot: PlotFile,
  target: vscode.Uri | undefined,
  offered: vscode.Uri | undefined,
  title: string,
): Promise<vscode.Uri | undefined> {
  if (plot.svg === "") {
    return undefined;
  }
  const uri =
    target ??
    (await vscode.window.showSaveDialog({
      defaultUri: offered,
      filters: { "SVG drawing": ["svg"], "PNG picture": ["png"] },
      title,
    }));
  if (uri === undefined) {
    return undefined;
  }
  const data = /\.png$/i.test(uri.path) ? Buffer.from(plot.png, "base64") : plot.svg;
  return (await saveFile(uri, data)) ? uri : undefined;
}
