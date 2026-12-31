// T3871: the parts of "New Mass File" (mass.ts) without VS Code.

/** volar-lsp's answer to `volar/massFile` (docs/vscode-model.md). */
export type MassAnswer =
  | { readonly error: string }
  | {
      readonly file: string;
      readonly path: string;
      /** null when the file is there already. */
      readonly text: string | null;
      /** The run file whose numbers `text` has; null for made up ones. */
      readonly run: string | null;
    };

/** The length units a model may be in (`LENGTHS` in crates/volar-lsp/src/new_mass.rs). */
export const LENGTH_UNITS: { id: string; label: string }[] = [
  { id: "m", label: "metres" },
  { id: "ft", label: "feet" },
  { id: "in", label: "inches" },
  { id: "cm", label: "centimetres" },
  { id: "mm", label: "millimetres" },
];

/** What the message says when the file is there. */
export function massWritten(got: Exclude<MassAnswer, { error: string }>): string {
  if (got.text === null) {
    return `VOLAR: ${got.file} is there already`;
  }
  return got.run === null
    ? `VOLAR: ${got.file} is written with a made-up mass and inertias: put in your own`
    : `VOLAR: ${got.file} is written with the mass and inertias of ${got.run}'s first run case`;
}
