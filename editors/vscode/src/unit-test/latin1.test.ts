// T3194: when an AVL file's letters were lost because VS Code read it as UTF-8.
import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { inUtf8, latin1Note, latin1Unsaved, lostLetters, utf8Unsaved } from "../latin1";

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
  assert.match(latin1Note("sub/Plane.POLARS"), /would lose them\. VOLAR reads such a file as Latin-1\.$/);
  assert.strictEqual(
    latin1Unsaved("plane.avl"),
    "VOLAR: undo the changes of plane.avl first (File: Revert File), then reopen it as Latin-1.",
  );
});

test("T3847: a Latin-1 file's text for UTF-8, a letter per byte, and none for one in UTF-8", () => {
  const every = Uint8Array.from({ length: 256 }, (_, k) => k);
  const text = inUtf8(every) ?? "";
  assert.deepStrictEqual(
    Array.from(text, (c) => c.codePointAt(0)),
    Array.from(every),
  );
  assert.strictEqual(inUtf8(Buffer.from("Kl\u00f6ppe\r\n", "latin1")), "Kl\u00f6ppe\r\n");
  // Written in UTF-8 it is in UTF-8.
  assert.strictEqual(inUtf8(Buffer.from(text, "utf8")), undefined);
  for (const already of ["", "plain\n", "Kl\u00f6ppe\n", "\uFEFFWing\n", "Wing \uFFFD\n"]) {
    assert.strictEqual(inUtf8(Buffer.from(already, "utf8")), undefined, already);
  }
  // One byte that UTF-8 does not have makes the whole file Latin-1.
  assert.strictEqual(inUtf8(Buffer.from([0xc3, 0xb6, 0xf6])), "\u00c3\u00b6\u00f6");
  assert.strictEqual(
    utf8Unsaved("plane.run"),
    "VOLAR: save or undo the changes of plane.run first, then save it as UTF-8.",
  );
});
