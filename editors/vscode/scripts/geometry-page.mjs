// Writes the 3D geometry panel as a page for a plain browser (T2737), to look
// at or to drive with Playwright without VS Code:
//
//   npm run compile
//   node scripts/geometry-page.mjs DIR [ANSWERS.json] [--light] [--run]
//   python3 -m http.server --bind 127.0.0.1 --directory DIR 8767
//
// The page is the panel's own (out/panels/geometry-page.js) with media/'s
// scripts. Three things stand in for VS Code: the theme's colours, the
// `acquireVsCodeApi` functions and, once the page says `ready`, the message
// with a model: ANSWERS.json holds the server's `volar/geometry` answer, alone
// or as `geometry` beside the Show menu's `items` (`volar/geometryItems`); AVL's
// bd sample without it. With --run the run of its `case` follows (T2890), which
// colours the panels. `window.sent` holds the messages the page has posted;
// `window.postMessage(MESSAGE)` sends it one as the extension does.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const light = args.includes("--light");
const [to, sample] = args.filter((a) => !["--light", "--run"].includes(a));
if (to === undefined) {
  console.error("usage: node scripts/geometry-page.mjs DIR [ANSWERS.json] [--light] [--run]");
  process.exit(2);
}
const panels = (file) => createRequire(import.meta.url)(join(root, "out", "panels", file));
const { geometryPage } = panels("geometry-page.js");
const { pageScript } = panels("page-load.js");

/** The colours of VS Code's Dark Modern and Light Modern the page uses. */
const THEME = {
  "button-border": ["#ffffff12", "#0000001a"],
  "button-secondaryBackground": ["#313131", "#e5e5e5"],
  "button-secondaryForeground": ["#cccccc", "#3b3b3b"],
  "dropdown-background": ["#313131", "#ffffff"],
  "dropdown-border": ["#3c3c3c", "#cecece"],
  "dropdown-foreground": ["#cccccc", "#3b3b3b"],
  "editor-background": ["#1f1f1f", "#ffffff"],
  "editorHoverWidget-background": ["#202020", "#f8f8f8"],
  "editorHoverWidget-border": ["#454545", "#c8c8c8"],
  "editorHoverWidget-foreground": ["#cccccc", "#3b3b3b"],
  errorForeground: ["#f85149", "#f85149"],
  focusBorder: ["#0078d4", "#005fb8"],
  "font-family": ["system-ui, sans-serif", "system-ui, sans-serif"],
  foreground: ["#cccccc", "#3b3b3b"],
  "input-background": ["#313131", "#ffffff"],
  "input-border": ["#3c3c3c", "#cecece"],
  "input-foreground": ["#cccccc", "#3b3b3b"],
  "inputValidation-errorBorder": ["#be1100", "#be1100"],
  "panel-border": ["#2b2b2b", "#e5e5e5"],
};

const answers = JSON.parse(
  readFileSync(sample ?? join(root, "..", "..", "tests", "data", "plots", "bd", "case-1.json"), "utf8"),
);
const message = {
  type: "geometry",
  uri: "file:///sample.avl",
  geometry: answers.geometry ?? answers,
  items: answers.items ?? null,
  selection: null,
};
const run = {
  type: "run",
  uri: message.uri,
  result: { cases: [answers.case] },
  map: "rainbow",
  notes: [],
  other: null,
};
const sent = [message, ...(args.includes("--run") ? [run] : [])];

const nonce = "sample";
const colours = Object.entries(THEME).map(([name, c]) => `--vscode-${name}: ${c[light ? 1 : 0]};`);
const stand = `<style>:root { ${colours.join(" ")} }</style>
<script nonce="${nonce}">
  window.sent = [];
  let state;
  window.acquireVsCodeApi = () => ({
    getState: () => state,
    setState: (s) => (state = s),
    postMessage: (m) => {
      window.sent.push(m);
      if (m.type === "ready") {
        ${sent.map((m) => `window.postMessage(${JSON.stringify(m).replaceAll("<", "\\u003c")});`).join("\n        ")}
      }
    },
  });
</script>
</head>`;

const page = geometryPage({
  source: "'self'",
  scriptSources: `script-src 'nonce-${nonce}' 'self'`,
  // The files themselves (the panel's own page has them in it, T3929), so that an edit shows on a reload.
  scripts: `<script type="importmap" nonce="${nonce}">{"imports": {"three": "./three/three.js"}}</script>
${pageScript(nonce, "./media/geometry.js")}`,
});
mkdirSync(to, { recursive: true });
cpSync(join(root, "media"), join(to, "media"), { recursive: true });
cpSync(join(root, "out", "vendor", "three"), join(to, "three"), { recursive: true });
writeFileSync(
  join(to, "index.html"),
  page.replace("</head>", () => stand),
);
