// Puts the extension and the packages it needs into one file, dist/extension.js
// (T3253), which the .vsix ships instead of hundreds, and the licences of those
// packages into dist/LICENSES.txt. With --watch it does so again after every
// change. The types are tsc's to check (`npm run compile`).
import { build, context } from "esbuild";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

/** The folders of the packages that the bundle holds a file of, sorted. */
function packages(metafile) {
  const inside = Object.keys(metafile.inputs)
    .map((file) => /^(.*node_modules\/(?:@[^/]+\/)?[^/]+)\//.exec(file)?.[1])
    .filter((folder) => folder !== undefined);
  return [...new Set(inside)].sort();
}

/** Each package's name, version and licence text; an error for one without. */
function licences(metafile) {
  return packages(metafile)
    .map((folder) => {
      const at = join(root, folder);
      const { name, version, license } = JSON.parse(readFileSync(join(at, "package.json"), "utf8"));
      const file = readdirSync(at).find((f) => /^licen[cs]e(\.(txt|md))?$/i.test(f));
      if (file === undefined) {
        throw new Error(`${folder} has no licence file`);
      }
      const text = readFileSync(join(at, file), "utf8").replace(/\r\n/g, "\n").trim();
      return `${name} ${version} (${license})\n\n${text}\n`;
    })
    .join(`\n${"-".repeat(72)}\n\n`);
}

const options = {
  absWorkingDir: root,
  entryPoints: ["src/extension.ts"],
  outfile: "dist/extension.js",
  bundle: true,
  // VS Code gives this one to every extension.
  external: ["vscode"],
  format: "cjs",
  platform: "node",
  // The Node.js of VS Code 1.95, the oldest that package.json allows.
  target: "node20",
  sourcemap: true,
  metafile: true,
  logLevel: "warning",
  plugins: [
    {
      name: "licences",
      setup: (b) =>
        b.onEnd(({ metafile }) => {
          if (metafile !== undefined) {
            writeFileSync(join(root, "dist", "LICENSES.txt"), licences(metafile));
          }
        }),
    },
  ],
};

if (process.argv.includes("--watch")) {
  await (await context(options)).watch();
} else {
  await build(options);
}
