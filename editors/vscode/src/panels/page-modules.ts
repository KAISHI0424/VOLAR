// T3929: a panel's page with its scripts in it. VS Code hands a page the files
// that it names through a cache of its own, and a panel closed while it loads
// can leave a cut-off script there, which every later page of its kind then
// gets: the panel stays blank until the cache is emptied (seen with 1.151 on
// GitHub's Windows, and here once in some 70 panels closed while they loaded).
// Free of the vscode module, for the unit tests.

import * as fs from "fs";
import * as path from "path";
import { scriptGuard } from "./page-load";

/** What the page's import map has in front of a module's file name. */
const PREFIX = "volar/";

/** An import's or an export's file: `from "./numbers.js"`, `import"./a.js"`. */
const FROM = /\b(from|import)(\s*)(["'])\.\/([^"'/]+\.js)\3/g;

/**
 * The module `main` of folder `media` and every one that it imports, by the
 * names that they then have for each other: `volar/plot-page.js`. `others`: the
 * files of imports by a bare name (`three`).
 */
export function pageModules(
  media: string,
  main: string,
  others: Readonly<Record<string, string>> = {},
): Record<string, string> {
  const modules: Record<string, string> = {};
  const add = (name: string, file: string): void => {
    if (name in modules) {
      return;
    }
    const text = fs.readFileSync(file, "utf8");
    const imported: string[] = [];
    modules[name] = text.replace(FROM, (_, word: string, blank: string, quote: string, other: string) => {
      imported.push(other);
      return `${word}${blank}${quote}${PREFIX}${other}${quote}`;
    });
    imported.forEach((other) => add(PREFIX + other, path.join(path.dirname(file), other)));
  };
  add(PREFIX + main, path.join(media, main));
  Object.entries(others).forEach(([name, file]) => add(name, file));
  return modules;
}

/** The sources that the content security policy of a page with {@link pageScripts} allows its scripts. */
export const scriptSources = (nonce: string): string => `script-src 'nonce-${nonce}' blob:`;

/**
 * The tags that run module `main` of `modules` ({@link pageModules}), which
 * they hold, at the end of a page's body: each gets an address of the page's
 * own, and an import map the names they have for each other.
 */
export function pageScripts(nonce: string, modules: Readonly<Record<string, string>>, main: string): string {
  // No `</script>` and no `<!--` of a module's own ends the element early.
  const texts = JSON.stringify(modules).replace(/</g, "\\u003c");
  return `${scriptGuard(nonce)}
<script type="application/json" id="page-modules">${texts}</script>
<script nonce="${nonce}">
  {
    const imports = {};
    for (const [name, text] of Object.entries(JSON.parse(document.getElementById("page-modules").textContent))) {
      imports[name] = URL.createObjectURL(new Blob([text], { type: "text/javascript" }));
    }
    const { nonce } = document.currentScript;
    const add = (set) => document.body.append(Object.assign(document.createElement("script"), { nonce }, set));
    add({ type: "importmap", textContent: JSON.stringify({ imports }) });
    add({ type: "module", src: imports[${JSON.stringify(PREFIX + main)}] });
  }
</script>`;
}
