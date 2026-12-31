// T3194: an AVL file in Latin-1 (a byte per letter, as AVL reads any file)
// opened in VS Code, which reads files as UTF-8 and shows U+FFFD for each
// letter past ASCII. Free of the vscode module, so the unit tests read it;
// extension.ts shows the note.

/** VS Code's name of ISO 8859-1. */
export const LATIN1 = "iso88591";

/** VS Code's name of UTF-8. */
export const UTF8 = "utf8";

/** The note's button. */
export const REOPEN = "Reopen as Latin-1";

/** T3849: the command of volar-lsp's quick fix on a name with lost letters; its argument is the file's URI. */
export const REOPEN_COMMAND = "volar.reopenAsLatin1";

/** What VS Code shows for bytes it can't read. */
const UNREAD = "\uFFFD";

/** Whether an editor's `text` has lost letters of the file's `bytes`, because they are not UTF-8. */
export function lostLetters(text: string, bytes: Uint8Array): boolean {
  if (!text.includes(UNREAD)) {
    return false;
  }
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    return false;
  } catch {
    return true;
  }
}

/**
 * T3847: the text of a file's `bytes` that are Latin-1, a letter per byte as
 * AVL reads them, to be saved in UTF-8; undefined when they are UTF-8.
 */
export function inUtf8(bytes: Uint8Array): string | undefined {
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    return undefined;
  } catch {
    // Not a TextDecoder: its "latin1" is Windows-1252, with other letters at 0x80 to 0x9F.
    return Buffer.from(bytes).toString("latin1");
  }
}

/** T3847: what is said when the file can't be saved in UTF-8, because its editor has changes. */
export function utf8Unsaved(name: string): string {
  return `VOLAR: save or undo the changes of ${name} first, then save it as UTF-8.`;
}

/** The note for the file `name`; AVL itself does not read a `.polars` file (T3850). */
export function latin1Note(name: string): string {
  const readers = name.toLowerCase().endsWith(".polars") ? "VOLAR reads" : "AVL and VOLAR read";
  return `VOLAR: ${name} is not in UTF-8, so its accented letters show as ${UNREAD}, and saving it now would lose them. ${readers} such a file as Latin-1.`;
}

/** What is said when the file can't be read again, because its editor has changes that would go. */
export function latin1Unsaved(name: string): string {
  return `VOLAR: undo the changes of ${name} first (File: Revert File), then reopen it as Latin-1.`;
}
