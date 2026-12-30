// The styles that several pages share: the notes put on a plot, and the boxes of
// wide tables.

/** T2887: the styles of media/plot-notes.js. */
export const NOTE_STYLE = `  .placing { cursor: crosshair; }
  svg .note { font-size: 12px; fill: currentColor; cursor: move; user-select: none; }
  svg .note.picked { text-decoration: underline; }
  .note-text { position: absolute; width: 14em; max-width: calc(100% - 8px); box-sizing: border-box; }`;

/** T3699: a box that a wide table scrolls in, with a shade at each side where columns are hidden (media/plot-page.js `shadeHidden`). */
export const SIDEWAYS_STYLE = `  .sideways { --shade: color-mix(in srgb, var(--vscode-foreground) 45%, transparent); overflow-x: auto; }
  .sideways[data-more="right"] { box-shadow: inset -10px 0 8px -8px var(--shade); }
  .sideways[data-more="left"] { box-shadow: inset 10px 0 8px -8px var(--shade); }
  .sideways[data-more="left right"] { box-shadow: inset 10px 0 8px -8px var(--shade), inset -10px 0 8px -8px var(--shade); }`;
