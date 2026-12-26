// T3194: an AVL file in Latin-1 (a byte per letter, as AVL reads any file)
// opened in VS Code, which reads files as UTF-8 and shows U+FFFD for each
// letter past ASCII. Free of the vscode module, so the unit tests read it;
// extension.ts shows the note.

/** VS Code's name of ISO 8859-1. */
export const LATIN1 = "iso88591";

/** The note's button. */
export const REOPEN = "Reopen as Latin-1";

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

/** The note for the file `name`. */
export function latin1Note(name: string): string {
  return `VOLAR: ${name} is not in UTF-8, so its accented letters show as ${UNREAD}, and saving it now would lose them. AVL and VOLAR read such a file as Latin-1.`;
}

/** What is said when the file can't be read again, because its editor has changes that would go. */
export function latin1Unsaved(name: string): string {
  return `VOLAR: undo the changes of ${name} first (File: Revert File), then reopen it as Latin-1.`;
}
