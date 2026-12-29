// T3597: files written whole or not at all, with writers that stop in the
// middle as on a full disk; and that every file of the extension goes this way.

import * as assert from "node:assert/strict";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { test } from "node:test";

import { LOCAL, writeNewFile, writeWhole, type Disk } from "../whole-files";

const FULL = "ENOSPC: no space left on device, write";

/** `body` in a folder of its own. */
async function inFolder(body: (dir: string) => Promise<void>): Promise<void> {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-whole-"));
  try {
    await body(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** A disk with room for `room` bytes a file: what goes in is there, and then it is full. */
const small = (room: number): Disk<string> => ({
  ...LOCAL,
  write: async (file, data) => {
    await LOCAL.write(file, data.subarray(0, room));
    if (data.length > room) {
      throw new Error(FULL);
    }
  },
});

test("a file is written whole, new or over another one", () =>
  inFolder(async (dir) => {
    const file = path.join(dir, "a.csv");
    for (const text of ["alpha,CL\n0,0.1\n", "", "\u00e9"]) {
      assert.equal(await writeWhole(LOCAL, file, Buffer.from(text, "utf8")), undefined);
      assert.equal(fs.readFileSync(file, "utf8"), text);
    }
  }));

test("on a full disk nothing of a new file stays", () =>
  inFolder(async (dir) => {
    const file = path.join(dir, "a.csv");
    for (const room of [0, 5]) {
      assert.equal(await writeWhole(small(room), file, Buffer.from("alpha,CL\n")), FULL);
      assert.deepEqual(fs.readdirSync(dir), []);
    }
  }));

test("on a full disk the file that was there gets its bytes back, if they fit", () =>
  inFolder(async (dir) => {
    const file = path.join(dir, "a.csv");
    const old = Buffer.from([0xff, 0, 10]);
    fs.writeFileSync(file, old);
    assert.equal(
      await writeWhole(small(5), file, Buffer.from("alpha,CL\n")),
      `${FULL}; the file that was there is as before`,
    );
    assert.deepEqual(fs.readFileSync(file), old);
    // Not even that: the message promises nothing.
    assert.equal(await writeWhole(small(2), file, Buffer.from("alpha,CL\n")), FULL);
    assert.deepEqual(fs.readdirSync(dir), ["a.csv"]);
  }));

test("what is there and can't be read or written is not removed", () =>
  inFolder(async (dir) => {
    const removed: string[] = [];
    const locked: Disk<string> = {
      there: () => Promise.resolve(true),
      read: () => Promise.reject(new Error("EACCES")),
      write: () => Promise.reject(new Error("EACCES: permission denied")),
      remove: async (file) => void removed.push(file),
    };
    assert.equal(await writeWhole(locked, "a.csv", Buffer.from("x")), "EACCES: permission denied");
    assert.deepEqual(removed, []);
    // A folder of that name.
    const folder = path.join(dir, "b");
    fs.mkdirSync(folder);
    assert.match((await writeWhole(LOCAL, folder, Buffer.from("x"))) ?? "", /EISDIR|EPERM|EACCES/);
    assert.deepEqual(fs.readdirSync(dir), ["b"]);
  }));

test("a new file is never written over another one, and goes when it is not whole", () =>
  inFolder(async (dir) => {
    const file = path.join(dir, "a.dat");
    const half = async (f: string, text: string): Promise<void> => {
      fs.writeFileSync(f, text.slice(0, text.length / 2), { flag: "wx" });
      throw new Error(FULL);
    };
    await assert.rejects(writeNewFile(file, "1 0\n0 0\n", half), { message: FULL });
    assert.deepEqual(fs.readdirSync(dir), []);
    await writeNewFile(file, "1 0\n0 0\n");
    assert.equal(fs.readFileSync(file, "utf8"), "1 0\n0 0\n");
    await assert.rejects(writeNewFile(file, "other"), { code: "EEXIST" });
    await assert.rejects(writeNewFile(file, "other", half), { code: "EEXIST" });
    assert.equal(fs.readFileSync(file, "utf8"), "1 0\n0 0\n");
  }));

test("every file that the extension writes goes through these", () => {
  const src = path.join(__dirname, "..", "..", "src");
  const writers = fs
    .readdirSync(src, { recursive: true, encoding: "utf8" })
    .filter((f) => f.endsWith(".ts") && !/^(\w+-)?test(-\w+)?[\\/]/.test(f))
    .filter((f) =>
      /\b(writeFile|writeFileSync|createWriteStream|appendFile)\w*\(/.test(fs.readFileSync(path.join(src, f), "utf8")),
    )
    .sort();
  assert.deepEqual(writers, ["save-file.ts", "whole-files.ts"]);
});
