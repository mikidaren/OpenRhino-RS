import type { CanonicalBody, CanonicalPlane } from "./canonicalKernel";
import {boxSideReceipt} from "./canonicalBoxSide";
import {piercedSideReceipt} from "./canonicalPiercedSide";

function sameRefs(before:readonly string[], after:readonly string[]) {
  if (!Array.isArray(before) || !Array.isArray(after) || before.length !== after.length) return false;
  if (!before.every(id => typeof id === "string") || !after.every(id => typeof id === "string")) return false;
  const ids = new Set(after);
  return ids.size === after.length && before.every(id => ids.has(id));
}

function sameRows<T extends {id:string}>(before:readonly T[], after:readonly T[],
  same:(a:T,b:T)=>boolean) {
  if (!Array.isArray(before) || !Array.isArray(after) || before.length !== after.length) return false;
  if (!before.every(row => row && typeof row.id === "string") || !after.every(row => row && typeof row.id === "string")) return false;
  const rows = new Map(after.map(row => [row.id,row] as const));
  return rows.size === after.length && before.every(a => {
    const b = rows.get(a.id);
    return !!b && same(a,b);
  });
}

export function sameResizePlane(a:CanonicalPlane,b:CanonicalPlane) {
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  return (["origin","x_axis","y_axis","normal"] as const).every(k => {
    const ak = (a as any)[k];
    const bk = (b as any)[k];
    if (!ak || !bk || typeof ak !== "object" || typeof bk !== "object") return false;
    return (["x","y","z"] as const).every(c => Number.isFinite(ak[c]) && ak[c] === bk[c]);
  });
}

// The input graph has already been certified by Rust. Identify the opposing
// cap by its entire loop, never by a face name or a convenient seam vertex.
function isBaseCap(body:CanonicalBody, faceId:string) {
  if (!body || typeof body !== "object" || typeof faceId !== "string" || !faceId) return false;
  const face = Array.isArray(body.faces) ? body.faces.find(row => row && row.id === faceId) : undefined;
  if (!face || !Array.isArray(face.loops) || !face.loops.length) return false;
  if (!body.shell || !Array.isArray(body.shell.faces) || !body.shell.faces.includes(faceId)) return false;
  if (!Array.isArray(body.vertices) || !Array.isArray(body.edges) ||
      !Array.isArray(body.coedges) || !Array.isArray(body.loops)) return false;
  const base = new Set(body.vertices
    .filter(v => v && typeof v.id === "string" && Array.isArray(v.point) && v.point.length === 3 && v.point[2] === 0)
    .map(v => v.id));
  const edges = new Map(body.edges.map(e => [e.id, e]));
  const uses = new Map(body.coedges.map(c => [c.id, c]));
  const rims = new Map(body.loops.map(r => [r.id, r]));
  return face.loops.every(id => {
    const rim = rims.get(id);
    if (!rim || !rim.first) return false;
    let current = rim.first;
    const seen = new Set<string>();
    while (!seen.has(current)) {
      const use = uses.get(current);
      const edge = use && edges.get(use.edge);
      if (!use || !edge || !base.has(edge.start) || !base.has(edge.end)) return false;
      seen.add(current);
      current = use.next;
    }
    return current === rim.first && seen.size >= 3;
  });
}

/** Correlate the Rust receipt for a certified extrusion cap or an
 * orthogonal box side. Never use display vertices to identify the support. */
export function resizeReceipt(before:CanonicalBody, faceId:string, distance:number) {
  if (!before || typeof before !== "object" || typeof faceId !== "string" || !faceId) return;
  if (!Number.isFinite(distance) || !distance) return;
  if (!before.shell || typeof before.shell.topFace !== "string") return;
  const top = faceId === before.shell.topFace;
  const base = !top && isBaseCap(before, faceId);
  const side = !top && !base ? (boxSideReceipt(before, faceId, distance) ?? piercedSideReceipt(before, faceId, distance)) : undefined;
  if (!top && !base && !side) return;
  if (!Array.isArray(before.vertices)) return;
  const height = before.vertices.reduce((h, v) => {
    if (!v || !Array.isArray(v.point) || v.point.length !== 3) return h;
    const z = v.point[2];
    return Number.isFinite(z) ? Math.max(h, z) : h;
  }, 0);
  const next = height + distance;
  if (!side && (!(height > 0 && next > 0 && next !== height) || !Number.isFinite(next))) return;
  if (!before.placement || typeof before.placement !== "object") return;
  const frame = before.placement;
  if (!frame.origin || typeof frame.origin !== "object" || !frame.normal || typeof frame.normal !== "object") return;
  if (!["x","y","z"].every(c => Number.isFinite((frame.origin as any)[c]) && Number.isFinite((frame.normal as any)[c]))) return;
  const offset = height - next;
  const placement = !base ? frame : { ...frame, origin: {
    x: frame.origin.x + frame.normal.x * offset,
    y: frame.origin.y + frame.normal.y * offset,
    z: frame.origin.z + frame.normal.z * offset,
  } };
  if (!sameResizePlane(placement, placement)) return;
  return { placement, matches(after: CanonicalBody) {
    if (!after || typeof after !== "object") return false;
    return !!after && after.format === before.format && after.shell?.id === before.shell.id &&
      after.shell.topFace === before.shell.topFace && sameResizePlane(placement, after.placement) &&
      sameRefs(before.shell.faces, after.shell?.faces ?? []) &&
      sameRows(before.vertices, Array.isArray(after.vertices) ? after.vertices : [], (a, b) =>
        Array.isArray(a.point) && a.point.length === 3 && Array.isArray(b.point) && b.point.length === 3 &&
        a.point.every((v, k) => b.point[k] === (side ? (k === side.axis && v === side.level ? side.next : v)
          : (k === 2 && v !== 0 ? next : v)))) &&
      sameRows(before.edges, Array.isArray(after.edges) ? after.edges : [], (a, b) =>
        typeof a.start === "string" && a.start === b.start && typeof a.end === "string" && a.end === b.end) &&
      sameRows(before.coedges, Array.isArray(after.coedges) ? after.coedges : [], (a, b) =>
        a.edge === b.edge && a.reversed === b.reversed &&
        a.next === b.next && a.twin === b.twin) &&
      sameRows(before.loops, Array.isArray(after.loops) ? after.loops : [], (a, b) =>
        a.first === b.first && a.inner === b.inner) &&
      sameRows(before.faces, Array.isArray(after.faces) ? after.faces : [], (a, b) =>
        sameRefs(a.loops, b.loops));
  } };
}