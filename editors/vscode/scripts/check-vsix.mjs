// Checks that a .vsix holds the given programs in extension/server/ (T1618),
// and besides them one file for the extension's code, the pages' own files and
// nothing that belongs in neither (T3253), all of that in no more than a tenth
// over PACKED bytes, so that no page or picture is packed by mistake (T3149):
// node scripts/check-vsix.mjs volar-linux-x64.vsix volar-lsp volar
// Reads the zip's central directory itself: unzip is not on every runner.
import * as fs from "fs";

const [file, ...programs] = process.argv.slice(2);
const zip = fs.readFileSync(file);

/** The names in the central directory (a 46-byte header, then the name). */
function* entries() {
  const end = zip.lastIndexOf("PK\x05\x06", undefined, "latin1");
  if (end < 0) {
    throw new Error(`${file} is not a zip file`);
  }
  let at = zip.readUInt32LE(end + 16);
  for (let k = zip.readUInt16LE(end + 10); k > 0; k--) {
    const [name, extra, comment] = [28, 30, 32].map((o) => zip.readUInt16LE(at + o));
    const [packed, size] = [20, 24].map((o) => zip.readUInt32LE(at + o));
    yield { name: zip.toString("utf8", at + 46, at + 46 + name), packed, size };
    at += 46 + name + extra + comment;
  }
}

/** The bytes of the package's files but the programs, compressed (2026-12-27).
 * When a new page or feature needs more, write the size this script prints. */
const PACKED = 929_040;

const listed = [...entries()];
const sizes = new Map(listed.map((e) => [e.name, e.size]));
const missing = programs.filter((p) => !(sizes.get(`extension/server/${p}`) > 0));
if (programs.length === 0 || missing.length > 0) {
  console.error(`${file}: no ${missing.join(", ") || "programs named"} in extension/server/`);
  process.exit(1);
}
/** What the extension runs on besides its programs. */
const NEEDED = [
  "package.json",
  "dist/extension.js",
  "dist/LICENSES.txt",
  "media/geometry.js",
  "out/vendor/three/three.module.js",
  "out/vendor/three/three.core.js",
  "out/vendor/three/LICENSE",
  "out/schemas/solve.schema.json",
];
const absent = NEEDED.filter((f) => !(sizes.get(`extension/${f}`) > 0));
/** Where a package's files lie: at its top, and in these folders. */
const PLACES =
  /^(\[Content_Types\]\.xml|extension\.vsixmanifest|extension\/(?:[^/]+|(?:server|media|syntaxes|out\/schemas|out\/vendor\/three)\/[^/]+|dist\/(?:extension\.js|LICENSES\.txt)))$/;
const odd = [...sizes.keys()].filter((name) => !PLACES.test(name) || name.endsWith(".map"));
if (absent.length > 0 || odd.length > 0) {
  console.error(
    `${file}: ${[...absent.map((f) => `no ${f}`), ...odd.map((f) => `${f} belongs in no package`)].join("; ")}`,
  );
  process.exit(1);
}
const own = listed.filter((e) => !e.name.startsWith("extension/server/")).sort((a, b) => b.packed - a.packed);
const packed = own.reduce((sum, e) => sum + e.packed, 0);
const largest = own.slice(0, 5).map((e) => `${e.name.replace("extension/", "")} ${e.packed}`);
const say = `${packed} bytes without the programs, the largest ${largest.join(", ")}`;
if (packed > 1.1 * PACKED) {
  console.error(`${file}: ${say}; that is over a tenth more than the ${PACKED} in check-vsix.mjs`);
  process.exit(1);
}
console.log(`${file}: ${sizes.size} files, ${say}`);
for (const p of programs) {
  console.log(`${file}: extension/server/${p}, ${sizes.get(`extension/server/${p}`)} bytes`);
}
