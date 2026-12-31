// Puts the extension and the packages it needs into one file, dist/extension.js
// (T3253), which the .vsix ships instead of hundreds, and the licences of those
// packages into dist/LICENSES.txt. With --watch it does so again after every
// change. The types are tsc's to check (`npm run compile`). With --sizes it writes
// nothing and prints the table of docs/ci.md, "What the extension's package
// weighs" (T3741): each package's part of the bundle and the other files.
import { build, context } from "esbuild";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateRawSync } from "node:zlib";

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

/** The rows of the size table: a part's name, its KB (1,000 bytes), and its KB in the .vsix where it is files of its own. */
async function sizes() {
  const { metafile, outputFiles } = await build({ ...options, plugins: [], sourcemap: false, write: false });
  const inside = new Map();
  for (const [file, { bytesInOutput }] of Object.entries(Object.values(metafile.outputs)[0].inputs)) {
    const name = /node_modules\/((?:@[^/]+\/)?[^/]+)\//.exec(file)?.[1] ?? "the extension's own code";
    inside.set(name, (inside.get(name) ?? 0) + bytesInOutput);
  }
  const kb = (bytes) => String(Math.round(bytes / 1000));
  const files = (part, contents) => {
    const total = (size) => kb(contents.reduce((sum, content) => sum + size(content), 0));
    return [part, total((c) => c.length), total((c) => deflateRawSync(c).length)];
  };
  const folder = (...at) => readdirSync(join(root, ...at)).map((f) => readFileSync(join(root, ...at, f)));
  return [
    files("`dist/extension.js`", [Buffer.from(outputFiles[0].contents)]),
    ...[...inside].sort((a, b) => b[1] - a[1]).map(([name, bytes]) => [`- ${name}`, kb(bytes), ""]),
    files("`media/`, the pages' scripts", folder("media")),
    files("three.js, what the 3D view uses of it", folder("out", "vendor", "three")),
    files("the schemas of the programs' JSON", folder("out", "schemas")),
    files(
      "README, package.json and the licences",
      ["README.md", "package.json", "LICENSE", "dist/LICENSES.txt"].map((f) => readFileSync(join(root, f))),
    ),
    files("`syntaxes/`", folder("syntaxes")),
  ];
}

if (process.argv.includes("--sizes")) {
  const rows = [["Part", "KB", "KB in the .vsix"], ["---", "---:", "---:"], ...(await sizes())];
  console.log(rows.map((row) => `| ${row.join(" | ")} |`).join("\n"));
} else if (process.argv.includes("--watch")) {
  await (await context(options)).watch();
} else {
  await build(options);
}
