import { affinePointTransform } from "../core/geometry/meshPlacement";
import { subdivisionEdgeKey, type SubDCage } from "../core/geometry/subdKey";
import type { GumballTransformDelta, SubObjectSelection } from "../types/blueprint";
import { clone } from "./sceneHelpers";

type Point = [number, number, number];
type Picks = readonly Pick<SubObjectSelection, "meshId" | "controlComponent">[];
type Cages = ReadonlyMap<string, SubDCage>;
type Failure = { ok: false; message: string };
type Selection = { ok: true; groups: Map<string, Set<number>>; center: Point; count: number };
type Delta = Partial<Omit<GumballTransformDelta, "mode">> & { scalePoint?: (p: Point) => Point };
type Edit = { ok: true; nextCages: Map<string, SubDCage>; touched: Set<string>; changed: number };

const invalid = (message: string): Failure => ({ ok: false, message });
const finite = (v: number[], n = 3) => Array.isArray(v) && v.length === n && Array.from(v).every(Number.isFinite);

/** Only authored topology is addressable. Never infer indices from triangles or subdivision samples. */
export function resolveControlVertices(cages: Cages, picks: Picks, eligible: ReadonlySet<string>): Selection | Failure {
  const groups = new Map<string, Set<number>>();
  const edges = new Map<string, Set<string>>();
  const lo: Point = [Infinity,Infinity,Infinity];
  const hi: Point = [-Infinity,-Infinity,-Infinity];
  let count = 0;
  for (const { meshId, controlComponent: component } of picks) {
    const cage = cages.get(meshId);
    if (!component || !cage || !eligible.has(meshId)) {
      return invalid("Select visible, unlocked SubD control components.");
    }
    let indices: number[];
    if (component.kind === "edge") {
      const [a,b] = component.vertices;
      let keys = edges.get(meshId);
      if (!keys) {
        keys = new Set();
        for (const face of cage.faces) {
          for (let i=0; i<face.length; i++) keys.add(subdivisionEdgeKey(face[i],face[(i+1)%face.length]));
        }
        edges.set(meshId,keys);
      }
      if (a === b || !keys.has(subdivisionEdgeKey(a,b))) return invalid("Select a current SubD control edge.");
      indices = [a,b];
    } else if (component.kind === "face") {
      indices = cage.faces[component.index];
      if (!Number.isInteger(component.index) || !indices || indices.length < 3) return invalid("Invalid SubD face.");
    } else if (component.kind === "vertex") {
      indices = [component.index];
    } else return invalid("Unsupported SubD component.");
    const vertices = groups.get(meshId) ?? new Set<number>();
    groups.set(meshId, vertices);
    for (const index of indices) {
      if (vertices.has(index)) continue;
      const point = cage.vertices[index];
      if (!Number.isInteger(index) || !point || !finite(point)) return invalid("Invalid SubD control vertex.");
      vertices.add(index);
      count++;
      for (let k=0; k<3; k++) {
        lo[k] = Math.min(lo[k],point[k]);
        hi[k] = Math.max(hi[k],point[k]);
      }
    }
  }
  if (!count) return invalid("Select SubD control components first.");
  const center = lo.map((x,i) => x/2 + hi[i]/2) as Point;
  return { ok:true, groups, center, count };
}

/** Preview and commit both start from the unmodified drag-start cages. */
export function stageComponentTransform(
  cages: Cages, picks: Picks, eligible: ReadonlySet<string>, delta: Delta,
): Edit | Failure {
  if (delta.copy) return invalid("Copying SubD components is not supported.");
  if ([delta.pivot,delta.translate,delta.scale,delta.rotateDeg].some(v => v !== undefined && !finite(v)) ||
      (delta.scaleMatrix !== undefined && !finite(delta.scaleMatrix,9))) {
    return invalid("Invalid SubD transform.");
  }
  const selection = resolveControlVertices(cages,picks,eligible);
  if (!selection.ok) return selection;
  const transform = delta.scalePoint ?? affinePointTransform({
    translate: delta.translate, scale: delta.scale, scaleMatrix: delta.scaleMatrix,
    rotateDeg: delta.rotateDeg, pivot: delta.pivot ?? selection.center,
  });
  const nextCages = new Map(cages);
  const touched = new Set<string>();
  let changed = 0;
  for (const [id,indices] of selection.groups) {
    const cage = cages.get(id)!;
    let updated: SubDCage | undefined;
    for (const index of indices) {
      const p = cage.vertices[index];
      const q = transform(p);
      if (!finite(q)) return invalid("SubD transform exceeded the coordinate range.");
      if (p.every((x,k) => x === q[k])) continue;
      updated ??= clone(cage);
      updated.vertices[index] = q;
      changed++;
    }
    if (updated) {
      touched.add(id);
      nextCages.set(id,updated);
    }
  }
  return { ok:true, nextCages, touched, changed };
}
