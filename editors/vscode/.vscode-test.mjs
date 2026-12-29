// Extension tests run inside a real VS Code (T500). The workspace is the AVL
// sample folder, so tests open AVL's own files.
import { defineConfig } from "@vscode/test-cli";
import * as path from "path";
import { fileURLToPath } from "url";

const here = path.dirname(fileURLToPath(import.meta.url));

// T2868: WebGL drawn by software, the same on every system: the tests compare
// the 3D view's pictures, and a CI machine may have no graphics driver.
// VS Code doesn't know these flags and would take the folder after the last one
// for its value, so a flag it knows comes after them.
const softwareWebgl = ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"];

// T3057: the window itself is put together without those: a progress bar that
// moves in a notification had the whole window drawn again by the software
// WebGL at every frame, on 2.7 of 4 cores (3.5 on Windows, where the volar
// program then waited 25 s for its one second of work); now on 0.04.
const plainWindow = ["--disable-gpu-compositing"];

// On a CI machine nobody brings the test window to the front. Chromium then
// puts its pages in the background, and on GitHub's Intel Macs a page's timers
// and animation frames stop until a message arrives (#740). Chromium knows
// this flag, VS Code doesn't.
const awake = ["--disable-renderer-backgrounding"];

// T2923: for tools/vscode_tests.py: a VS Code that is on this machine instead
// of a downloaded one (on GitHub's machines the one that scripts/get-vscode.mjs
// downloaded, T3545), and a user-data folder of the run's own. Chromium's
// sandbox does not start for root (a container).
const { VOLAR_TEST_CODE: code, VOLAR_TEST_PROFILE: profile } = process.env;
const root = process.getuid?.() === 0 ? ["--no-sandbox", "--disable-gpu-sandbox"] : [];
const onThisMachine = (set) => ({
  ...set,
  ...(code ? { useInstallation: { fromPath: code } } : {}),
  launchArgs: [...(profile ? [...root, `--user-data-dir=${profile}`] : []), ...set.launchArgs],
});

const sets = [
  {
    label: "main",
    files: "out/test/**/*.test.js",
    workspaceFolder: "../../reference/avl-3.52/runs",
    launchArgs: [...softwareWebgl, ...plainWindow, ...awake, "--disable-extensions"],
    mocha: { ui: "tdd", timeout: 60000 },
    // T510: CI sets this when the server is bundled in server/.
    env: { VOLAR_EXPECT_BUNDLED: process.env.VOLAR_EXPECT_BUNDLED ?? "" },
  },
  {
    // T1833: the same, with a stand-in `volar` program (test/stand-in) that
    // answers bd.avl's cases 1 and 2 from the volar-lsp test fixtures.
    label: "stand-in",
    files: "out/test-standin/**/*.test.js",
    workspaceFolder: "../../reference/avl-3.52/runs",
    launchArgs: [...softwareWebgl, ...plainWindow, ...awake, "--disable-extensions"],
    mocha: { ui: "tdd", timeout: 60000 },
    env: {
      VOLAR_CLI: path.join(here, "test", "stand-in", process.platform === "win32" ? "volar.cmd" : "volar.js"),
    },
  },
  {
    // T2586: the tests that run cases, with a `volar` program that is not
    // there, so that every run fails (T1618 bundles a real one for "main").
    label: "no-program",
    files: ["commands", "results", "tree"].map((f) => `out/test/${f}.test.js`),
    workspaceFolder: "../../reference/avl-3.52/runs",
    launchArgs: [...softwareWebgl, ...plainWindow, ...awake, "--disable-extensions"],
    mocha: { ui: "tdd", timeout: 60000 },
    env: { VOLAR_CLI: path.join(here, "no-such-volar"), VOLAR_EXPECT_BUNDLED: "" },
  },
];

export default defineConfig(sets.map(onThisMachine));
