// Removes from out/ what tsc made of a file of src/ that is no more (T3669):
// it leaves such a file there, and a deleted or renamed test then ran on, as
// well as one of another branch. out/vendor is copy-vendor.mjs's. The folder
// that holds out/ and src/ is the extension's, or for a test the one named.
import { existsSync, readdirSync, rmSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "out");
const made = existsSync(out) ? readdirSync(out, { recursive: true, withFileTypes: true }) : [];
for (const file of made.filter((f) => f.isFile() && /\.js(\.map)?$/.test(f.name))) {
  const path = join(file.parentPath, file.name);
  const own = relative(out, path);
  if (own.split(sep)[0] !== "vendor" && !existsSync(join(root, "src", own.replace(/\.js(\.map)?$/, ".ts")))) {
    rmSync(path);
  }
}
