// The 3D geometry panel's page. No vscode here (T2737), so that
// scripts/geometry-page.mjs builds the page for a plain browser from it too.

import { NOTE_STYLE } from "./note-style";

/** What a page's host gives it. */
export interface PageFrom {
  /** The content security policy's source for the host's own files. */
  readonly source: string;
  /** The content security policy's line for the scripts below. */
  readonly scriptSources: string;
  /** The tags that run media/geometry.js, for which `three` is three.js. */
  readonly scripts: string;
}

/** The page: its layout, its styles and its scripts. */
export function geometryPage(from: PageFrom): string {
  const csp = [
    "default-src 'none'",
    `style-src ${from.source} 'unsafe-inline'`,
    from.scriptSources,
    `img-src ${from.source} data:`,
  ].join("; ");
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>VOLAR 3D Geometry</title>
<style>
  html, body { margin: 0; padding: 0; height: 100%; overflow: hidden; }
  /* T2917: clipped, not hidden: a box or a numbers' picture past the edge can't scroll the view sideways. */
  body { position: relative; overflow: clip; }
  body { background: var(--vscode-editor-background); color: var(--vscode-foreground); font-family: var(--vscode-font-family); }
  canvas { display: block; }
  #tip { position: fixed; pointer-events: none; padding: 3px 8px; font-size: 12px; white-space: nowrap; color: var(--vscode-editorHoverWidget-foreground, var(--vscode-foreground)); background: var(--vscode-editorHoverWidget-background, var(--vscode-editor-background)); border: 1px solid var(--vscode-editorHoverWidget-border, var(--vscode-panel-border)); z-index: 3; }
  /* T2557: one row when both fit, else the counts under the toolbar. */
  #head { display: flex; flex-wrap: wrap-reverse; align-items: center; padding: 4px 8px; gap: 2px 8px; }
  #status { flex: 1 1 auto; font-size: 12px; opacity: 0.8; }
  #toolbar { display: flex; flex-wrap: wrap; justify-content: flex-end; margin-left: auto; }
  #toolbar button, #show-menu button, #more-menu button { color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); border: 1px solid var(--vscode-button-border, transparent); padding: 1px 7px; margin-left: 4px; cursor: pointer; font-family: inherit; }
  #legend { position: absolute; top: calc(var(--head, 28px) + 8px); right: 8px; pointer-events: none; }
  #legend svg { display: block; }
  /* T3942: in a narrow panel it lies under the drawing, and what stands at the lower edge goes above it. */
  .flat #legend { top: auto; bottom: 8px; }
  .flat #triad, .flat #player { bottom: calc(var(--under, 0px) + 8px); }
  #range { width: 9em; margin-left: 8px; color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); font-family: inherit; padding: 1px 4px; }
  #quantity { margin-left: 8px; color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, transparent); font-family: inherit; }
  #change[aria-pressed="false"] { opacity: 0.65; }
  /* T2900: a narrow panel's toolbar: its buttons used less, one under the other. */
  #more-menu { position: absolute; top: calc(var(--head, 28px) + 4px); right: 8px; padding: 6px 10px 6px 6px; display: flex; flex-direction: column; gap: 4px; background: var(--vscode-menu-background, var(--vscode-editor-background)); border: 1px solid var(--vscode-menu-border, var(--vscode-panel-border)); z-index: 2; max-height: calc(100% - var(--head, 28px) - 24px); overflow-y: auto; box-sizing: border-box; }
  #more-menu[hidden] { display: none; }
  #more-menu #range { margin-left: 4px; }
  #range.bad { border-color: var(--vscode-inputValidation-errorBorder); }
  #keys-help { position: absolute; top: calc(var(--head, 28px) + 4px); right: 8px; max-width: 26em; padding: 4px 8px; font-size: 12px; color: var(--vscode-editorHoverWidget-foreground, var(--vscode-foreground)); background: var(--vscode-editorHoverWidget-background, var(--vscode-editor-background)); border: 1px solid var(--vscode-editorHoverWidget-border, var(--vscode-panel-border)); z-index: 2; max-height: calc(100% - var(--head, 28px) - 24px); overflow-y: auto; box-sizing: border-box; }
  /* T2837: beside the colour scale (150 pixels wide), not over it. */
  .scaled:not(.flat) #keys-help { right: 166px; max-width: min(26em, calc(100% - 174px)); }
  #labels text { paint-order: stroke; stroke: var(--vscode-editor-background); stroke-width: 2.5px; stroke-linejoin: round; }
  #show-menu { position: absolute; top: calc(var(--head, 28px) + 4px); left: 8px; padding: 6px 10px; font-size: 12px; color: var(--vscode-menu-foreground, var(--vscode-foreground)); background: var(--vscode-menu-background, var(--vscode-editor-background)); border: 1px solid var(--vscode-menu-border, var(--vscode-panel-border)); z-index: 2; }
  #show-menu label { display: block; padding: 2px 0; cursor: pointer; }
  #show-menu label[hidden] { display: none; }
  #show-menu .without { opacity: 0.6; }
  #show-menu .title { display: flex; justify-content: space-between; align-items: center; gap: 8px; margin-top: 6px; padding: 6px 0 2px; border-top: 1px solid var(--vscode-menu-separatorBackground, var(--vscode-panel-border)); }
  #show-menu { max-height: calc(100% - var(--head, 28px) - 24px); overflow-y: auto; box-sizing: border-box; }
  #show-menu .sub { padding-left: 20px; }
  .scale, #angles { width: 4em; color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); font-family: inherit; padding: 0 4px; }
  #angles { width: 7em; }
  #survey { width: 13em; color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); font-family: inherit; padding: 0 4px; }
  #show-menu .error { max-width: 22em; color: var(--vscode-errorForeground); overflow-wrap: anywhere; }
  .scale.bad, #angles.bad, #survey.bad { border-color: var(--vscode-inputValidation-errorBorder); }
  #labels { position: absolute; left: 0; top: var(--head, 28px); width: 100%; height: calc(100% - var(--head, 28px)); overflow: hidden; pointer-events: none; }
  #notes { position: absolute; left: 0; top: var(--head, 28px); pointer-events: none; }
  #notes .note { pointer-events: all; paint-order: stroke; stroke: var(--vscode-editor-background); stroke-width: 2.5px; stroke-linejoin: round; }
  #notes.placing svg { pointer-events: all; }
${NOTE_STYLE}
  .note-text { color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); font-family: inherit; font-size: 12px; z-index: 2; }
  #triad { position: absolute; left: 8px; bottom: 8px; pointer-events: none; }
  #motion { position: absolute; left: 8px; top: calc(var(--head, 28px) + 4px); pointer-events: none; font-variant-numeric: tabular-nums; }
  #motion text { fill: currentColor; }
  #player { position: absolute; left: 50%; bottom: 8px; transform: translateX(-50%); display: flex; flex-wrap: wrap; justify-content: center; align-items: center; gap: 4px 14px; padding: 4px 8px; width: max-content; max-width: calc(100% - 120px); box-sizing: border-box; font-size: 12px; font-variant-numeric: tabular-nums; background: var(--vscode-editorWidget-background, var(--vscode-editor-background)); border: 1px solid var(--vscode-editorWidget-border, var(--vscode-panel-border)); }
  #player[hidden] { display: none; }
  #player button { color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); border: 1px solid var(--vscode-button-border, transparent); padding: 1px 7px; cursor: pointer; font-family: inherit; font-size: inherit; }
  #player button[aria-pressed="false"] { opacity: 0.6; }
  #player div { display: flex; align-items: center; gap: 4px; }
  #player button + span { min-width: 3.2em; text-align: center; }
</style>
</head>
<body>
<div id="head"><div id="status">Loading…</div>
<div id="toolbar"><button id="show" title="Show the other items of AVL's geometry plot" aria-expanded="false" aria-controls="show-menu">Show</button><button data-view="front" title="Front view (1)">Front</button><button data-view="top" title="Top view (2)">Top</button><button data-view="side" title="Side view (3)">Side</button><button data-view="iso" title="Iso view (4); 0 frames the whole model">Iso</button><select id="quantity" hidden title="Colour by" aria-label="Colour by"></select><button id="change" hidden aria-pressed="false" title="Colour by the change from the run the results panel compares with">Change</button><input id="range" hidden placeholder="auto" title="Colour range: auto, symmetric, or the min and max" aria-label="Colour range"><button id="save" title="Save the view as a PNG picture, twice the size it has here">Save PNG</button><button id="copy-picture">Copy picture</button><button id="keys" title="Keyboard shortcuts" aria-expanded="false">?</button><button id="more" hidden title="Look from a side, save or copy the view, and more" aria-expanded="false" aria-controls="more-menu">More</button></div></div>
<div id="more-menu" role="group" aria-label="More" hidden></div>
<div id="keys-help" hidden></div>
<div id="show-menu" role="group" aria-label="Show" hidden></div>
<svg id="labels" text-anchor="middle" dominant-baseline="central"></svg>
<div id="notes"></div>
<svg id="motion" width="260" height="260" font-size="12"></svg>
<div id="player" role="toolbar" aria-label="Animation of the mode" hidden></div>
<div id="legend" hidden></div>
<div id="tip" hidden role="tooltip"></div>
<svg id="triad" width="90" height="90" viewBox="-45 -45 90 90" font-size="12"></svg>
${from.scripts}
</body>
</html>`;
}
