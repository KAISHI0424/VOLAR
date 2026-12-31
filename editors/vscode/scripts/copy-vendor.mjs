// Puts the parts of three.js that the 3D geometry panel uses (T513) into one
// module, out/vendor/three/three.js, minified (T3484): a third of the whole
// library's bytes in the .vsix, which leaves node_modules/three out. The page's
// `import * as THREE from "three"` loads it by its import map.
import { buildSync } from "esbuild";
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const to = join(root, "out", "vendor", "three");
// Without the files that an earlier version of this script put there.
rmSync(to, { recursive: true, force: true });
mkdirSync(to, { recursive: true });
copyFileSync(join(root, "node_modules", "three", "LICENSE"), join(to, "LICENSE"));
const pages = readdirSync(join(root, "media")).filter((f) => f.endsWith(".js"));
const used = pages.flatMap((f) =>
  [...readFileSync(join(root, "media", f), "utf8").matchAll(/\bTHREE\.(\w+)/g)].map((m) => m[1]),
);
buildSync({
  stdin: { contents: `export { ${[...new Set(used)].sort().join(", ")} } from "three";`, resolveDir: root },
  outfile: join(to, "three.js"),
  bundle: true,
  minify: true,
  format: "esm",
  // The browser of VS Code 1.95, the oldest that package.json allows.
  target: "chrome128",
  logLevel: "warning",
});

// T1409: the JSON schemas of the volar program's --json outputs
// (docs/schema), for package.json's jsonValidation (files named
// *.volar-COMMAND.json), without their line breaks and indents (T3840): VS Code
// alone reads them there.
const schemas = join(root, "..", "..", "docs", "schema");
const schemasTo = join(root, "out", "schemas");
mkdirSync(schemasTo, { recursive: true });
for (const f of readdirSync(schemas).filter((n) => n.endsWith(".schema.json"))) {
  writeFileSync(join(schemasTo, f), JSON.stringify(JSON.parse(readFileSync(join(schemas, f), "utf8"))));
}
