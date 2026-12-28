// T3503: the plot of a model whose file, or a folder it is in, got another
// name: the page keeps its plot, limits and notes under the new one.

/** The new address of `uri` after the renames `files` ([{from, to}], files or folders), or `uri`. */
export function renamedUri(uri, files) {
  const file = files.find(({ from }) => uri === from || uri.startsWith(`${from}/`));
  return file === undefined ? uri : file.to + uri.slice(file.from.length);
}

/** The file name of `uri`, as the headings begin with it. */
const fileName = (uri) => decodeURIComponent(uri.split("/").pop());

/** The page's plot, model or run `message` (null: none) after the renames `files`; the same object when they aren't of its file. */
export function renamedMessage(message, files) {
  if (typeof message?.uri !== "string") {
    return message;
  }
  const uri = renamedUri(message.uri, files);
  if (uri === message.uri) {
    return message;
  }
  const name = fileName(message.uri);
  const heading = message.heading?.startsWith(name) && {
    heading: fileName(uri) + message.heading.slice(name.length),
  };
  return { ...message, uri, ...heading };
}

/** The notes `all` by their plots' keys after the renames `files`: a key is a file's address, alone or before "#" or " ". */
export function renamedNotes(all, files) {
  const keys = Object.keys(all).map((key) => {
    const end = key.search(/[# ]/);
    const uri = end < 0 ? key : key.slice(0, end);
    return [key, renamedUri(uri, files) + key.slice(uri.length)];
  });
  // Those of a file that the renamed one took the place of go.
  const kept = keys.filter(([key, now]) => key !== now || !keys.some(([k, to]) => k !== key && to === key));
  return Object.fromEntries(kept.map(([key, now]) => [now, all[key]]));
}
