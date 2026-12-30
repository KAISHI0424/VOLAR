// ESLint flat config for the VOLAR extension (T500).
import tseslint from "typescript-eslint";

/** What a page's script takes from the browser and VS Code; an element's id is not among them. */
const BROWSER = [
  "Blob",
  "ClipboardItem",
  "Event",
  "HTMLButtonElement",
  "HTMLInputElement",
  "HTMLSelectElement",
  "Image",
  "KeyboardEvent",
  "MessageChannel",
  "MouseEvent",
  "Option",
  "ResizeObserver",
  "XMLSerializer",
  "acquireVsCodeApi",
  "atob",
  "cancelAnimationFrame",
  "clearTimeout",
  "document",
  "getComputedStyle",
  "navigator",
  "performance",
  "queueMicrotask",
  "requestAnimationFrame",
  "setTimeout",
  "window",
];

export default tseslint.config(
  { ignores: ["out/**", "node_modules/**", ".vscode-test/**"] },
  ...tseslint.configs.strict,
  {
    rules: {
      eqeqeq: "error",
      curly: "error",
      "no-console": "error",
    },
  },
  // The pages' scripts are not type-checked: a name declared twice, or by
  // nobody, stops the whole page (src/unit-test/media.test.ts, T2933).
  {
    files: ["media/**/*.js"],
    languageOptions: { globals: Object.fromEntries(BROWSER.map((name) => [name, "readonly"])) },
    rules: { "no-redeclare": "error", "no-undef": "error" },
  },
);
