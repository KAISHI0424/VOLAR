// T519: Restricted Mode support and where the 3D view command shows up.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { serverEnv, serverPathSetting } from "../trust";

const PKG = JSON.parse(fs.readFileSync(path.resolve(__dirname, "..", "..", "package.json"), "utf8"));

test("the extension runs in Restricted Mode with the server path restricted", () => {
  const u = PKG.capabilities.untrustedWorkspaces;
  assert.strictEqual(u.supported, "limited");
  assert.match(u.description, /volar\.serverPath/);
  assert.match(u.description, /volar\.cliPath/);
  // Every setting is restricted unless it is known to be safe in an
  // untrusted folder; volar.serverPath names a program to run. T121's
  // volar.autoRun only re-runs a case the user ran (the `volar` program
  // comes from VOLAR_CLI, beside volar-lsp or PATH, never from the folder);
  // T131's other settings only choose a case, colours and number format
  // (T1665: and how changes are written).
  const settings = Object.keys(PKG.contributes.configuration.properties).sort();
  const SAFE: string[] = [
    "volar.autoRun",
    "volar.allCasesColumns",
    "volar.defaultRunCase",
    "volar.colourMap",
    "volar.numberFormat",
    "volar.differences",
    // T1907: a category and class for the modes' levels.
    "volar.levels",
    // T1890: a column of the modes table.
    "volar.conditionNumbers",
    // T2507: hints in a .run file.
    "volar.startValueHints",
    // T2565: a number for `volar stl`.
    "volar.stlFlatThickness",
    "volar.technologyFactor",
    "volar.sectionPolars",
    "volar.forceOptions",
  ];
  assert.deepStrictEqual(
    [...u.restrictedConfigurations].sort(),
    settings.filter((s) => !SAFE.includes(s)),
  );
  // T1633: volar.cliPath names a program to run too.
  assert.deepStrictEqual(u.restrictedConfigurations, ["volar.serverPath", "volar.cliPath"]);
});

test("activation needs no trust-only event", () => {
  assert.deepStrictEqual(PKG.activationEvents, [
    "onLanguage:avl",
    "onLanguage:avl-mass",
    "onLanguage:avl-run",
    "onLanguage:avl-polars", // T3066
    "onLanguage:volar-sweep",
    // T131: the results and 3D panels come back after a reload.
    "onWebviewPanel:volar.results",
    "onWebviewPanel:volar.geometry",
    "onWebviewPanel:volar.trefftz",
    "onWebviewPanel:volar.roots",
    "onWebviewPanel:volar.stall",
    "onWebviewPanel:volar.bode",
    "onWebviewPanel:volar.response",
  ]);
});

test("T2908: every panel that comes back after a reload starts the extension", () => {
  const src = path.resolve(__dirname, "..", "..", "src");
  const read = (f: string) => fs.readFileSync(path.join(src, f), "utf8");
  const panels = fs.readdirSync(path.join(src, "panels")).map((f) => read(path.join("panels", f)));
  const types = [...read("extension.ts").matchAll(/registerWebviewPanelSerializer\((\w+),/g)].map(([, name]) => {
    const found = panels.map((p) => new RegExp(`export const ${name} = "([^"]+)";`).exec(p)?.[1]).filter(Boolean);
    assert.strictEqual(found.length, 1, name);
    return `onWebviewPanel:${found[0]}`;
  });
  const events = (PKG.activationEvents as string[]).filter((e) => e.startsWith("onWebviewPanel:"));
  assert.strictEqual(types.length, 7);
  assert.deepStrictEqual(types.sort(), events.sort());
});

test("the 3D view command is on the .avl editor title bar, the tree title bar and the palette", () => {
  const menus = PKG.contributes.menus;
  const has = (menu: string, entry: object) =>
    assert.ok(
      (menus[menu] as object[]).some((e) => JSON.stringify(e) === JSON.stringify(entry)),
      `${menu}: ${JSON.stringify(entry)}`,
    );
  has("editor/title", { command: "volar.showGeometry", when: "resourceLangId == avl", group: "navigation" });
  has("editor/title", { command: "volar.openSweepEditor", when: "resourceLangId == volar-sweep", group: "navigation" });
  assert.deepStrictEqual(menus["view/title"], [
    { command: "volar.showGeometry", when: "view == volar.model", group: "navigation" },
    { command: "volar.openSettings", when: "view == volar.model", group: "navigation" },
    // T3218: under the title bar's "...".
    { command: "volar.checkModels", when: "view == volar.model", group: "1_volar" },
  ]);
  has("commandPalette", {
    command: "volar.showGeometry",
    when: "editorLangId == avl || view == volar.model || activeWebviewPanelId == volar.geometry",
  });
  has("commandPalette", { command: "volar.openSweepEditor", when: "editorLangId == volar-sweep" });
  // The whole menus are checked in commands.test.ts (T135).
  const cmd = PKG.contributes.commands.find((c: { command: string }) => c.command === "volar.showGeometry");
  assert.deepStrictEqual(cmd, { command: "volar.showGeometry", title: "VOLAR: Show 3D Geometry", icon: "$(globe)" });
});

test("trusted folders use the most specific volar.serverPath", () => {
  assert.strictEqual(serverPathSetting(undefined, true), "");
  assert.strictEqual(serverPathSetting({}, true), "");
  assert.strictEqual(serverPathSetting({ globalValue: " /u/volar-lsp " }, true), "/u/volar-lsp");
  assert.strictEqual(serverPathSetting({ globalValue: "/u", workspaceValue: "/w" }, true), "/w");
  assert.strictEqual(
    serverPathSetting({ globalValue: "/u", workspaceValue: "/w", workspaceFolderValue: "/f" }, true),
    "/f",
  );
  // An empty folder value still wins over the user's, as VS Code's get() does.
  assert.strictEqual(serverPathSetting({ globalValue: "/u", workspaceValue: "" }, true), "");
});

test("untrusted folders use only the user's own volar.serverPath", () => {
  assert.strictEqual(serverPathSetting(undefined, false), "");
  assert.strictEqual(serverPathSetting({ workspaceValue: "./evil" }, false), "");
  assert.strictEqual(serverPathSetting({ workspaceFolderValue: "./evil" }, false), "");
  assert.strictEqual(
    serverPathSetting({ globalValue: "/u/volar-lsp", workspaceValue: "./evil", workspaceFolderValue: "./evil" }, false),
    "/u/volar-lsp",
  );
  assert.strictEqual(serverPathSetting({ globalValue: "  " }, false), "");
});

// T1633: volar.cliPath reaches the server as VOLAR_CLI; an untrusted folder's
// own value is ignored (the same pick as volar.serverPath).
test("the server's environment for volar.cliPath", () => {
  const base = { PATH: "/usr/bin", HOME: "/h" };
  assert.strictEqual(serverEnv("", base), undefined);
  assert.deepStrictEqual(serverEnv("/u/volar", base), { PATH: "/usr/bin", HOME: "/h", VOLAR_CLI: "/u/volar" });
  assert.deepStrictEqual(serverEnv("C:\\dev\\VOLAR\\volar.exe", { VOLAR_CLI: "/old" }), {
    VOLAR_CLI: "C:\\dev\\VOLAR\\volar.exe",
  });
  assert.deepStrictEqual(base, { PATH: "/usr/bin", HOME: "/h" }, "base unchanged");
  const untrusted = serverPathSetting({ globalValue: "/u/volar", workspaceValue: "./evil" }, false);
  assert.deepStrictEqual(serverEnv(untrusted, base), { ...base, VOLAR_CLI: "/u/volar" });
  assert.strictEqual(serverEnv(serverPathSetting({ workspaceValue: "./evil" }, false), base), undefined);
});
