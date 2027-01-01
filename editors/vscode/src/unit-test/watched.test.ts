// T2384: the language client watches the model, mass and run files.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { test } from "node:test";
import {
  FOLDER_FILES,
  FolderWatches,
  MARK_FILES,
  TREE_WATCH_GLOB,
  WATCHED_FILES,
  namedFolders,
  readFiles,
  treeWatches,
  fileStamp,
  UnreadFile,
} from "../watched";

test("T2384: the watched files are the .avl, .mass and .run files", () => {
  assert.strictEqual(WATCHED_FILES, "**/*.{avl,mass,run,dat,polars,csv,pol,txt,sweep.toml}"); // T2391: .dat too; T3066: polars; T3233: sweep files
  // The client hands the watcher to the server as its file events.
  const src = fs.readFileSync(path.join(__dirname, "..", "..", "src", "server.ts"), "utf8").replace(/\r\n/g, "\n");
  assert.ok(src.includes("vscode.workspace.createFileSystemWatcher(WATCHED_FILES)"));
  assert.ok(src.includes("synchronize: { fileEvents: watcher,"));
  assert.ok(src.includes("context.subscriptions.push(watcher)"));
});

test("T2385: one folder watcher while any sweep file of the folder is open", () => {
  const w = new FolderWatches();
  assert.strictEqual(w.open("/a"), true, "the first opens the watcher");
  assert.strictEqual(w.open("/a"), false, "a second shares it");
  assert.strictEqual(w.open("/b"), true);
  assert.deepStrictEqual(w.folders(), ["/a", "/b"]);
  assert.strictEqual(w.close("/a"), false, "one still open");
  assert.strictEqual(w.close("/a"), true, "the last closes it");
  assert.deepStrictEqual(w.folders(), ["/b"]);
  assert.strictEqual(w.close("/a"), false, "nothing left to close");
  assert.strictEqual(w.close("/c"), false, "never opened");
  assert.strictEqual(w.close("/b"), true);
  assert.deepStrictEqual(w.folders(), []);
  assert.strictEqual(FOLDER_FILES, "*.{avl,mass,run,dat,polars}"); // T2391: .dat too
});

test("T3904: the watchers outside the workspace look at what the client's own does", () => {
  const ends = (glob: string) => glob.replace(/^.*\{|\}$/g, "").split(",");
  // Sweep files are marked when they are open alone.
  assert.deepStrictEqual([...ends(MARK_FILES), "sweep.toml"], ends(WATCHED_FILES));
  const src = fs.readFileSync(path.join(__dirname, "..", "..", "src", "sweep-watch.ts"), "utf8");
  assert.ok(src.includes("vscode.Uri.file(folder), MARK_FILES)"));
});

test("T3232: a sweep file's folders change with the files it names", () => {
  const w = new FolderWatches();
  assert.deepStrictEqual(w.change([], ["/a"]), { start: ["/a"], end: [] }, "opened");
  assert.deepStrictEqual(w.change(["/a"], ["/a", "/m"]), { start: ["/m"], end: [] }, "a model in /m");
  // A second file beside the first, with the same model.
  assert.deepStrictEqual(w.change([], ["/a", "/m"]), { start: [], end: [] });
  assert.deepStrictEqual(w.change(["/a", "/m"], ["/a", "/n"]), { start: ["/n"], end: [] }, "/m has the other one");
  assert.deepStrictEqual(w.folders(), ["/a", "/m", "/n"]);
  assert.deepStrictEqual(w.change(["/a", "/m"], ["/a"]), { start: [], end: ["/m"] });
  assert.deepStrictEqual(w.change(["/a"], ["/a"]), { start: [], end: [] }, "nothing new");
  assert.deepStrictEqual(w.change(["/a", "/n"], []), { start: [], end: ["/n"] }, "closed");
  assert.deepStrictEqual(w.change(["/a"], []), { start: [], end: ["/a"] });
  assert.deepStrictEqual(w.folders(), []);
});

test("T2387: the model tree rebuilds on model, mass and run changes too", () => {
  assert.strictEqual(TREE_WATCH_GLOB, "{*.sweep.toml,*.csv,*.avl,*.mass,*.run,*.dat}"); // T2393: .dat too
  for (const name of ["b.sweep.toml", "out.csv", "plane.avl", "plane.MASS", "plane.run"]) {
    assert.strictEqual(treeWatches(name), true, name);
  }
  for (const name of ["notes.txt", "sweep.toml.bak", "plane.dat.bak", "run"]) {
    assert.strictEqual(treeWatches(name), false, name);
  }
  const src = fs
    .readFileSync(path.join(__dirname, "..", "..", "src", "tree", "provider.ts"), "utf8")
    .replace(/\r\n/g, "\n");
  assert.ok(src.includes("new vscode.RelativePattern(vscode.Uri.file(folder), TREE_WATCH_GLOB)"));
});

test("T2388: the sweep editor form refetches on model, mass and run changes", () => {
  const src = fs
    .readFileSync(path.join(__dirname, "..", "..", "src", "panels", "sweep.ts"), "utf8")
    .replace(/\r\n/g, "\n");
  assert.ok(
    src.includes("new vscode.RelativePattern(vscode.Uri.file(path.dirname(document.uri.fsPath)), FOLDER_FILES)"),
  );
  for (const event of ["onDidCreate", "onDidChange", "onDidDelete"]) {
    assert.ok(src.includes(`files?.${event}(refetch)`), event);
  }
  assert.ok(src.includes("const refetch = (): void => void sendForm();"));
  // T3495: an answer that comes after the editor closed goes nowhere.
  assert.ok(src.includes("(closed || panel.webview.postMessage(m))"));
  assert.strictEqual(src.split("panel.webview.postMessage(").length, 2);
  // Disposed with the panel.
  assert.ok(src.includes("{ dispose: () => files?.dispose() },"));
});

test("T3231: the folders of the files a sweep names, apart from its own", () => {
  const of = (sweep: unknown, dir = "/w/s") => namedFolders({ sweep }, dir, path.posix);
  assert.deepStrictEqual(of({ model: "plane.avl", mass: null, run: null }), []);
  assert.deepStrictEqual(of({ model: "./plane.avl", run: "../s/plane.run" }), []);
  assert.deepStrictEqual(of({ model: "../m/plane.avl", mass: "a/b/p.mass", run: "/r/p.run" }), [
    "/r",
    "/w/m",
    "/w/s/a/b",
  ]);
  assert.deepStrictEqual(of({ model: "m/plane.avl", mass: "m/p.mass", polars: { file: "p/w.polars" } }), [
    "/w/s/m",
    "/w/s/p",
  ]);
  assert.deepStrictEqual(of({ model: "", polars: null }, "/w/s/"), []);
  // A file that does not parse names none.
  for (const answer of [null, undefined, {}, { sweep: null }, { sweep: {} }, { sweep: { model: 3 } }]) {
    assert.deepStrictEqual(namedFolders(answer, "/w", path.posix), [], JSON.stringify(answer));
  }
  const win = (model: string) => namedFolders({ sweep: { model } }, "C:\\w", path.win32);
  assert.deepStrictEqual(win("m/plane.avl"), ["C:\\w\\m"]);
  assert.deepStrictEqual(win("D:\\m\\plane.avl"), ["D:\\m"]);
  assert.deepStrictEqual(win("plane.avl"), []);
});

test("T2390: docs/vscode-model.md names the watched files and the refresh", () => {
  const doc = fs
    .readFileSync(path.join(__dirname, "..", "..", "..", "..", "docs", "vscode-model.md"), "utf8")
    .replace(/\r\n/g, "\n");
  const at = doc.indexOf("\n# Files changed on disk (T2383)\n");
  assert.ok(at >= 0, "the section is there");
  const section = doc.slice(at).replace(/\s+/g, " ");
  for (const words of [
    `\`${WATCHED_FILES}\``,
    `\`${FOLDER_FILES}\``,
    "`workspace/didChangeWatchedFiles`",
    "`workspace/inlayHint/refresh`",
  ]) {
    assert.ok(section.includes(words), words);
  }
});

test("T2393: the 3D view follows airfoil and body files through the tree", () => {
  for (const name of ["sd7037.dat", "FUSE.DAT"]) {
    assert.strictEqual(treeWatches(name), true, name);
  }
  // The geometry panel redraws on every tree refresh.
  const src = fs
    .readFileSync(path.join(__dirname, "..", "..", "src", "panels", "geometry.ts"), "utf8")
    .replace(/\r\n/g, "\n");
  assert.ok(src.includes("tree.onDidRefresh(() => void this.update())"));
});

test("T3881: the files that decide a sweep's numbers", () => {
  const p = path.posix;
  const polars = { file: "p/a.polars" };
  const uses = { model: "/w/a.avl", mass: "/w/a.mass", run: null };
  const all = readFiles({ sweep: { model: "a.avl", mass: null, run: "gone.run", polars }, uses }, "/w", p);
  assert.deepStrictEqual(all, ["/w/a.avl", "/w/a.mass", "/w/gone.run", "/w/p/a.polars"]);
  // A model that does not read, a file that does not parse, and no answer.
  const own = { model: "../m/a.avl", mass: "b.mass", run: "", polars: null };
  assert.deepStrictEqual(readFiles({ sweep: own, uses: null }, "/w", p), ["/m/a.avl", "/w/b.mass"]);
  assert.deepStrictEqual(readFiles({ sweep: null, error: "line 1" }, "/w", p), []);
  assert.deepStrictEqual(readFiles(null, "/w", p), []);
});

test("T3995: a change that no watcher told of is found in two looks", () => {
  const looks = (read: string | null | undefined, ...now: (string | null)[]): boolean[] => {
    const unread = new UnreadFile(read);
    return now.map((n) => unread.missed(n));
  };
  assert.deepStrictEqual(looks("a", "a", "a", "a"), [false, false, false], "nothing changed");
  assert.deepStrictEqual(
    looks(null, null, null, "a", "a", "a"),
    [false, false, false, true, false],
    "written, told once",
  );
  assert.deepStrictEqual(looks(null, "a", "a"), [false, true], "written before the first look");
  assert.deepStrictEqual(looks(null, "a", "b", "c", "c"), [false, false, false, true], "still being written");
  assert.deepStrictEqual(looks("a", null, null, "a", "a"), [false, true, false, true], "deleted, and back");
  assert.deepStrictEqual(looks("a", "b", "a", "a"), [false, false, false], "and as it was");
  assert.deepStrictEqual(looks(undefined, "a", "a", "b", "b"), [false, false, false, true], "no stamp of the reading");
  // A watcher told of it: read between two looks.
  const heard = new UnreadFile(null);
  assert.strictEqual(heard.missed("a"), false);
  heard.reading("a");
  assert.deepStrictEqual([heard.missed("a"), heard.missed("b"), heard.missed("b")], [false, false, true]);
});

test("T3995: a file's stamp is of its time and its size", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-stamp-"));
  const file = path.join(dir, "out.csv");
  assert.strictEqual(await fileStamp(file), null);
  const write = async (text: string, time: number): Promise<string | null> => {
    fs.writeFileSync(file, text);
    fs.utimesSync(file, time, time);
    return fileStamp(file);
  };
  const first = await write("a", 1_000_000);
  assert.ok(first !== null);
  assert.strictEqual(await fileStamp(file), first);
  assert.strictEqual(await write("b", 1_000_000), first);
  assert.notStrictEqual(await write("b", 1_000_001), first);
  assert.notStrictEqual(await write("ab", 1_000_000), first);
  fs.rmSync(dir, { recursive: true });
});
