import { Matrix4, Vector3 } from "three";
import type { KernelDisplayPlacementV2, KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { captureSelection } from "./capture";
import type { Site } from "./scatter";

type Picks = Parameters<typeof captureSelection>[3];
export type ScatterSelection = () => [Picks, KernelReadProjectionV2 | undefined];

function frame({ origin: o, x_axis: x, y_axis: y, normal: z }: KernelDisplayPlacementV2) {
  return new Matrix4().set(x.x, y.x, z.x, o.x, x.y, y.y, z.y, o.y, x.z, y.z, z.z, o.z, 0, 0, 0, 1);
}

// Read the same tessellated paths and trimmed face triangles that the architect selected.
export function scatterSites(picks: Picks, view: KernelReadProjectionV2 | undefined): Site[] {
  if (!view || picks.view !== view) return [];
  const sites: Site[] = [];
  const curves = new Set((picks.group?.curves ?? []).map((c) => c.entityId));
  if (picks.curve) curves.add(picks.curve.entityId);
  if (curves.size) {
    for (const cache of view.curveCaches ?? []) {
      if (!curves.has(cache.entityId)) continue;
      const matrix = frame(cache.placement);
      const points = cache.positions.map((p) => new Vector3(...p).applyMatrix4(matrix));
      for (let j = 1; j < points.length; j++) sites.push([points[j - 1], points[j]]);
    }
    return sites;
  }
  const faces = [...(picks.subObjects ?? [])];
  if (picks.body?.intent === "subObject") {
    faces.push(picks.body.pick);
    if (picks.body.previous) faces.push(picks.body.previous);
  }
  const sheets = new Set((picks.group?.bodies ?? []).map((b) => b.bodyId));
  if (picks.body?.intent === "body") sheets.add(picks.body.pick.bodyId);
  for (const cache of view.caches) {
    const all = cache.planarSheet && sheets.has(cache.bodyId);
    const ids = new Set(faces.filter((f) => f.kind === "face" && f.bodyId === cache.bodyId).map((f) => f.id));
    if (!all && !ids.size) continue;
    const matrix = frame(cache.placement);
    const vertex = (index: number) =>
      new Vector3(...cache.positions[cache.indices[index]]).applyMatrix4(matrix);
    cache.triangleFaceIds.forEach((id, j) => {
      if (all || ids.has(id)) sites.push([vertex(3 * j), vertex(3 * j + 1), vertex(3 * j + 2)]);
    });
  }
  return sites;
}
