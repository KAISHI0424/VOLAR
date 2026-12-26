// What a model-tree item selects in the 3D view (T513). Kept free of the
// vscode module so the unit tests can load it; media/geometry-scene.js has
// the same rule for the webview.

/**
 * What the panel selects: a surface or body by its 0-based file index (T2881:
 * and one of the surface's sections, `section` from 0), or
 * (T136) one strip of a drawn surface (`index`: the surface's place in the
 * geometry, images included; `strip`: from 0).
 */
export type Selection =
  | { readonly kind: "surface" | "body"; readonly index: number; readonly section?: number }
  | { readonly kind: "strip"; readonly index: number; readonly strip: number };

/** The selection for a model-tree item id (same rule as the webview's). */
export function selectionOf(nodeId: string | undefined): Selection | null {
  if (nodeId === undefined) {
    return null;
  }
  const strip = /^runcase\/\d+\/strips\/(\d+)\/(\d+)$/.exec(nodeId);
  if (strip !== null) {
    return { kind: "strip", index: Number(strip[1]), strip: Number(strip[2]) };
  }
  const section = /^surface\/(\d+)\/section\/([1-9]\d*)(\/|$)/.exec(nodeId);
  if (section !== null) {
    return { kind: "surface", index: Number(section[1]), section: Number(section[2]) - 1 };
  }
  const m = /^(surface|body)\/(\d+)(\/|$)/.exec(nodeId);
  return m === null ? null : { kind: m[1] as "surface" | "body", index: Number(m[2]) };
}

/** T2853: the surface or body (by its 0-based file index) that is a tree item itself, not a section of one. */
export function partOf(nodeId: string | undefined): { kind: "surface" | "body"; index: number } | null {
  const m = nodeId === undefined ? null : /^(surface|body)\/(\d+)$/.exec(nodeId);
  return m === null ? null : { kind: m[1] as "surface" | "body", index: Number(m[2]) };
}

/** T1626: the run case, surface and strip (from 0) of a tree's strip node. */
export function stripNodeOf(nodeId: string | undefined): { case: number; index: number; strip: number } | null {
  const m = nodeId === undefined ? null : /^runcase\/(\d+)\/strips\/(\d+)\/(\d+)$/.exec(nodeId);
  return m === null ? null : { case: Number(m[1]), index: Number(m[2]), strip: Number(m[3]) };
}
