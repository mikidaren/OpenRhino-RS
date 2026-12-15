import { Vector3, type Camera, type Ray, type Vector2 } from "three";
import type { Pt } from "../core/geometry/math";
import { surfaceDistancePoint } from "./surfaceDistancePoint";

const ENTER_PX = 6;
const MIN_TRAVEL_PX = 8;
const MIN_WIN_PX = 1.25;
export const PENCIL_REFERENCE_COLOR = 0xd946ef;

/** Only a real, visible, editable straight segment may be certified by the caller.
 * 'source' is a live immutable occurrence/edge identity, not a layer/name/AABB. */
export type PencilReferenceEdge = {source:object; a:Pt; b:Pt};
type Scope = {session:object; view:object; revision:number};
type Pointer = {cursor:Vector2; ray:Ray; camera:Camera; size:{width:number;height:number}};
type Relation = "parallel" | "perpendicular";
type Lock = {kind:Relation; direction:Pt; anchor:Pt; edge:PencilReferenceEdge; scope:Scope};

/** Rendered curve indices are result-first; none of its preview IDs or
 * fallback IDs can certify a different authored occurrence of the same ID. */
export function findPencilAuthoredOccurrence<C extends {id?: string}>(
    generated: readonly C[], authored: readonly C[], id: string, renderIndex?: number): C | null {
  const index = authored.findIndex(curve => curve.id === id);
  const offset = generated.length;
  if (index < 0 || (renderIndex !== undefined && renderIndex !== offset+index) ||
      generated.some((curve,i) => (curve.id || "curve_"+i) === id) ||
      authored.some((curve,i) => i !== index && (curve.id || "curve_"+(offset+i)) === id)) return null;
  return authored[index] ?? null;
}

const samePoint = (a:Pt,b:Pt) => a.every((n,i)=>n===b[i]);
function onscreen(p:Pt,c:Camera) {
  const v = new Vector3(...p).project(c);
  return [v.x,v.y,v.z].every(Number.isFinite) && v.z >= -1 && v.z <= 1 ? v : null;
}

export function pointOnPencilReference(lock:Lock, edge:PencilReferenceEdge|null, scope:Scope, {ray,camera}:Pointer,
    spacing=0): {point:Pt} | null {
  if (!edge || edge.source !== lock.edge.source || !samePoint(edge.a,lock.edge.a) ||
      !samePoint(edge.b,lock.edge.b) || scope.session !== lock.scope.session ||
      scope.view !== lock.scope.view || scope.revision !== lock.scope.revision) return null;
  const {anchor,direction} = lock;
  const raw = surfaceDistancePoint(anchor,direction,ray);
  if (!raw || !onscreen(raw,camera) || !onscreen(anchor,camera)) return null;
  const axis = new Vector3(...direction);
  const start = new Vector3(...anchor);
  const offset = new Vector3(...raw).sub(start).dot(axis);
  const distance = spacing > 0 && Number.isFinite(spacing)
    ? Math.sign(offset) * Math.round(Math.abs(offset)/spacing) * spacing : offset;
  if (!Number.isFinite(distance) || Math.abs(distance) <= 1e-12) return null;
  const point = start.addScaledVector(axis,distance).toArray();
  return !samePoint(point,anchor) && onscreen(point,camera) ? {point} : null;
}

/** A proof for one already-acquired straight edge in the anchor's drawing
 * plane. The world-space directions are exact; only the decision between
 * directions comes from a comparison in actual pane pixels. No new world
 * axis, arbitrary perpendicular plane, or stale edge is synthesized. */
export function inferPencilReference(anchor:Pt, planeNormal:Pt, edges:readonly PencilReferenceEdge[], scope:Scope,
    pointer:Pointer): Lock | null {
  const {cursor,camera,size:{width,height}} = pointer;
  if (edges.length !== 1 || ![width,height,cursor.x,cursor.y,...anchor,...planeNormal].every(Number.isFinite) ||
      width <= 0 || height <= 0) return null;
  const edge = edges[0]!;
  if (![...edge.a,...edge.b].every(Number.isFinite)) return null;
  const start = new Vector3(...anchor), a = new Vector3(...edge.a), b = new Vector3(...edge.b);
  const normal = new Vector3(...planeNormal);
  const normalLength = Math.hypot(...planeNormal);
  const vector = b.clone().sub(a);
  const length = Math.hypot(vector.x,vector.y,vector.z);
  if (!Number.isFinite(normalLength) || normalLength <= 1e-12 ||
      !Number.isFinite(length) || length <= 1e-9) return null;
  normal.multiplyScalar(1/normalLength);
  const parallel = vector.multiplyScalar(1/length);
  if (Math.abs(normal.dot(parallel)) > 1e-10 ||
      Math.abs(a.sub(start).dot(normal)) > 1e-8 || Math.abs(b.sub(start).dot(normal)) > 1e-8) return null;
  const perpendicular = normal.clone().cross(parallel).normalize();
  const anchorScreen = onscreen(anchor,camera);
  const pixels = (a:{x:number;y:number},b:{x:number;y:number}) =>
    Math.hypot((a.x-b.x)*width*.5,(a.y-b.y)*height*.5);
  if (!anchorScreen || pixels(anchorScreen,cursor) < MIN_TRAVEL_PX) return null;
  const hits: {lock:Lock; score:number}[] = [];
  for (const [kind,direction] of [["parallel",parallel],["perpendicular",perpendicular]] as const) {
    const lock:Lock = {kind,direction:direction.toArray(),anchor:[...anchor],
      edge:{source:edge.source,a:[...edge.a],b:[...edge.b]},scope:{...scope}};
    const hit = pointOnPencilReference(lock,edge,scope,pointer);
    const projected = hit && onscreen(hit.point,camera);
    if (!projected || pixels(anchorScreen,projected) < MIN_TRAVEL_PX) continue;
    const score = pixels(projected,cursor);
    if (score <= ENTER_PX) hits.push({lock,score});
  }
  hits.sort((a,b)=>a.score-b.score);
  const winner = hits[0];
  return winner && (!hits[1] || hits[1].score-winner.score >= MIN_WIN_PX) ? winner.lock : null;
}
