import type { CanonicalBody } from "./canonicalKernel";

function sameRefs(before:readonly string[], after:readonly string[]) {
  if (!Array.isArray(after) || before.length !== after.length) return false;
  const ids = new Set(after);
  return ids.size === after.length && before.every(id => ids.has(id));
}

function sameRows<T extends {id:string}>(before:readonly T[], after:readonly T[],
  same:(a:T,b:T)=>boolean) {
  if (!Array.isArray(after) || before.length !== after.length) return false;
  const rows = new Map(after.map(row => [row?.id,row] as const));
  return rows.size === after.length && before.every(a => {
    const b = rows.get(a.id);
    return !!b && same(a,b);
  });
}

/** A receipt for the certified local cap edit, not a second edit solver.
 * The existing straight-extrusion family has its base at local z=0.
 * Every non-base vertex belongs to the local top, including vertices
 * around holes. World Z is irrelevant. */
export function matchesResize(before:CanonicalBody, after:CanonicalBody, faceId:string, distance:number) {
  if (!after || after.format !== before.format || !after.shell || !Number.isFinite(distance) ||
      !distance || before.shell.id !== after.shell.id || before.shell.topFace !== faceId ||
      after.shell.topFace !== faceId || !sameRefs(before.shell.faces,after.shell.faces)) return false;
  let moved = false;
  return sameRows(before.vertices,after.vertices,(a,b)=>{
    const [x,y,z] = a.point;
    const height = z === 0 ? 0 : z+distance;
    if (z > 0 && height > 0 && height !== z) moved = true;
    return Array.isArray(b.point) && b.point.length === 3 && Number.isFinite(height) &&
      (z === 0 || height > 0) && b.point[0] === x && b.point[1] === y && b.point[2] === height;
  }) && moved && sameRows(before.edges,after.edges,(a,b)=>a.start===b.start && a.end===b.end) &&
    sameRows(before.coedges,after.coedges,(a,b)=>a.edge===b.edge && a.reversed===b.reversed &&
      a.next===b.next && a.twin===b.twin) &&
    sameRows(before.loops,after.loops,(a,b)=>a.first===b.first && a.inner===b.inner) &&
    sameRows(before.faces,after.faces,(a,b)=>sameRefs(a.loops,b.loops));
}
