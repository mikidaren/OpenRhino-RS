import type { CanonicalBody, CanonicalPlane } from "./canonicalKernel";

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

export function sameResizePlane(a:CanonicalPlane,b:CanonicalPlane) {
  return (["origin","x_axis","y_axis","normal"] as const).every(k=>
    (["x","y","z"] as const).every(c=>Number.isFinite(a?.[k]?.[c]) && a[k][c]===b?.[k]?.[c]));
}

// The input graph has already been certified by Rust. Identify the opposing
// cap by its entire loop, never by a face name or a convenient seam vertex.
function isBaseCap(body:CanonicalBody, faceId:string) {
  const face = body.faces.find(row=>row.id===faceId);
  if (!face?.loops.length || !body.shell.faces.includes(faceId)) return false;
  const base = new Set(body.vertices.filter(v=>v.point[2]===0).map(v=>v.id));
  const edges = new Map(body.edges.map(e=>[e.id,e]));
  const uses = new Map(body.coedges.map(c=>[c.id,c]));
  const rims = new Map(body.loops.map(r=>[r.id,r]));
  return face.loops.every(id=>{
    const first = rims.get(id)?.first;
    if (!first) return false;
    let current = first;
    const seen = new Set<string>();
    while (!seen.has(current)) {
      const use = uses.get(current);
      const edge = use && edges.get(use.edge);
      if (!use || !edge || !base.has(edge.start) || !base.has(edge.end)) return false;
      seen.add(current);
      current = use.next;
    }
    return current===first && seen.size>=3;
  });
}

/** Correlate the Rust receipt for either certified extrusion cap. The base
 * remains at local z=0; moving it shifts the frame by the effective local
 * height change so the opposite cap remains fixed in the world. */
export function resizeReceipt(before:CanonicalBody, faceId:string, distance:number) {
  if (!Number.isFinite(distance) || !distance) return;
  const top = faceId===before.shell.topFace;
  if (!top && !isBaseCap(before,faceId)) return;
  const height = before.vertices.reduce((h,v)=>Math.max(h,v.point[2]),0);
  const next = height+distance;
  if (!(height>0 && next>0 && next!==height) || !Number.isFinite(next)) return;
  const frame = before.placement;
  const offset = height-next;
  const placement = top ? frame : {...frame,origin:{
    x:frame.origin.x+frame.normal.x*offset,
    y:frame.origin.y+frame.normal.y*offset,
    z:frame.origin.z+frame.normal.z*offset,
  }};
  return {placement,matches(after:CanonicalBody) {
    return !!after && after.format===before.format && after.shell?.id===before.shell.id &&
      after.shell.topFace===before.shell.topFace && sameResizePlane(placement,after.placement) &&
      sameRefs(before.shell.faces,after.shell.faces) &&
      sameRows(before.vertices,after.vertices,(a,b)=>Array.isArray(b.point) && b.point.length===3 &&
        a.point[0]===b.point[0] && a.point[1]===b.point[1] && b.point[2]===(a.point[2]===0 ? 0 : next)) &&
      sameRows(before.edges,after.edges,(a,b)=>a.start===b.start && a.end===b.end) &&
      sameRows(before.coedges,after.coedges,(a,b)=>a.edge===b.edge && a.reversed===b.reversed &&
        a.next===b.next && a.twin===b.twin) &&
      sameRows(before.loops,after.loops,(a,b)=>a.first===b.first && a.inner===b.inner) &&
      sameRows(before.faces,after.faces,(a,b)=>sameRefs(a.loops,b.loops));
  }};
}
