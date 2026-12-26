// T3194: when an AVL file's letters were lost because VS Code read it as UTF-8.
import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { latin1Note, latin1Unsaved, lostLetters } from "../latin1";

const ACCENTS = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data", "accents");

const read = (bytes: Uint8Array) => new TextDecoder("utf-8").decode(bytes);

test("T3194: the Latin-1 model's files have lost letters, the UTF-8 one's have not", () => {
  let lost = 0;
  for (const encoding of ["latin1", "utf8"]) {
    for (const f of ["plane.avl", "plane.mass", "plane.run", "rumpf.dat"]) {
      const bytes = fs.readFileSync(path.join(ACCENTS, encoding, f));
      const accented = bytes.some((b) => b > 127);
      assert.strictEqual(lostLetters(read(bytes), bytes), encoding === "latin1" && accented, `${encoding}/${f}`);
      lost += Number(encoding === "latin1" && accented);
      // Read as Latin-1, nothing is lost.
      assert.strictEqual(lostLetters(bytes.toString("latin1"), bytes), false);
    }
  }
  assert.strictEqual(lost, 2);
});

test("T3194: a U+FFFD that the file itself holds is no lost letter", () => {
  const bytes = Buffer.from("Wing \uFFFD\n", "utf8");
  assert.strictEqual(lostLetters(read(bytes), bytes), false);
  assert.strictEqual(lostLetters("", new Uint8Array()), false);
  // One letter cut at the file's end.
  assert.strictEqual(lostLetters(read(Buffer.from([0x57, 0xc3])), Buffer.from([0x57, 0xc3])), true);
});

test("T3194: the words", () => {
  assert.strictEqual(
    latin1Note("plane.avl"),
    "VOLAR: plane.avl is not in UTF-8, so its accented letters show as \uFFFD, and saving it now would lose them. AVL and VOLAR read such a file as Latin-1.",
  );
  assert.strictEqual(
    latin1Unsaved("plane.avl"),
    "VOLAR: undo the changes of plane.avl first (File: Revert File), then reopen it as Latin-1.",
  );
});
