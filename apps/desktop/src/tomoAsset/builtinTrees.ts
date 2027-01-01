import type { Point } from "./archive";

/** Physically scaled, self-contained tree from Poly Haven's CC0 Tree Small 02.
 * Root offset is measured relative to the decoder's recentered bottom plane.
 * The identity is content-addressed, so an independently imported copy uses
 * the same anchor without overriding user-adjusted placement settings. */
export const treeSmall02 = {
  slug: "polyhaven-tree-small-02",
  name: "Tree Small 02 · 写实阔叶树",
  folder: "绿植",
  id: "d40a3ee4616596c7ab09a9f2f9f1889f48f73491228bff12a45b10fbb79418e9",
  root: [-0.14614378023543395, 0.7653925211634487, 0.0012634973973035812] as const,
};

export function authoredTreeRoot(id?: string): Point {
  return id === treeSmall02.id ? [...treeSmall02.root] : [0, 0, 0];
}
