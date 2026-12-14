import { ShapeUtils, Vector2 } from "three";
import { parseModelLength } from "../measurement";
import type { RhinoUnitSystem, TriMeshData } from "../../types/blueprint";
import { twiceSignedAreaXY } from "./ringArea";
import type { Pt } from "./math";
import { addEdge, addTri } from "./meshBuilders";

type Ring = readonly (readonly [number, number, number])[];
type PlazaGrade = { depth: number } | { floorZ: number };
const EPS = 1e-9;

/** Read the original argument: parsed options always inject Depth=1, even
 * for explicit FloorZ. The no-argument legacy drop is one model metre. */
export function parseSiteGrade(raw: string, units: RhinoUnitSystem): PlazaGrade {
  const text = raw.trim();
  if (!text) return { depth: 1 };
  if (/depth\s*=/i.test(text) && /floorz\s*=/i.test(text)) {
    throw new Error("Specify either Depth or FloorZ, not both");
  }
  const key = /^(depth|floorz)\s*=/i.exec(text);
  const value = parseModelLength(text.slice(key?.[0].length ?? 0), units);
  if (value === null) throw new Error("Expected one length: Depth=450mm or FloorZ=1.5m");
  if (key?.[1]?.toLowerCase() === "floorz") return { floorZ: value };
  if (value <= 0) throw new Error("Depth must be positive");
  return { depth: value };
}

const crossXY = (a: Pt, b: Pt, c: Pt) =>
  (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);

const sameXY = (a: Pt, b: Pt) => a[0] === b[0] && a[1] === b[1];

function onEdge(a: Pt, b: Pt, p: Pt) {
  return Math.abs(crossXY(a, b, p)) <= EPS &&
    p[0] >= Math.min(a[0], b[0]) - EPS && p[0] <= Math.max(a[0], b[0]) + EPS &&
    p[1] >= Math.min(a[1], b[1]) - EPS && p[1] <= Math.max(a[1], b[1]) + EPS;
}

function edgesMeet(a: Pt, b: Pt, c: Pt, d: Pt) {
  const strictOpposite = (x: number, y: number) => (x < -EPS && y > EPS) || (x > EPS && y < -EPS);
  return (strictOpposite(crossXY(a, b, c), crossXY(a, b, d)) &&
    strictOpposite(crossXY(c, d, a), crossXY(c, d, b))) ||
    onEdge(a, b, c) || onEdge(a, b, d) || onEdge(c, d, a) || onEdge(c, d, b);
}

function cleanRing(input: Ring, label: string): Pt[] {
  const ring = input.map(([x, y, z]): Pt => [x, y, z]);
  if (ring.some((p) => !p.every(Number.isFinite))) throw new Error(`${label}: nonfinite coordinate`);
  if (ring.length > 1 && sameXY(ring[0], ring[ring.length - 1])) {
    if (ring[0][2] !== ring[ring.length - 1][2]) throw new Error(`${label}: conflicting closing elevations`);
    ring.pop();
  }
  if (ring.length < 3 || Math.abs(twiceSignedAreaXY(ring)) <= EPS) throw new Error(`${label}: degenerate ring`);
  for (let i = 0; i < ring.length; i += 1) {
    const a = ring[i], b = ring[(i + 1) % ring.length], c = ring[(i + 2) % ring.length];
    if (sameXY(a, b) || onEdge(a, b, c) || onEdge(b, c, a)) throw new Error(`${label}: doubled-back edge`);
    for (let j = i + 2; j < ring.length; j += 1) {
      if (i === 0 && j === ring.length - 1) continue;
      if (edgesMeet(a, b, ring[j], ring[(j + 1) % ring.length])) throw new Error(`${label}: self-intersection`);
    }
  }
  return twiceSignedAreaXY(ring) > 0 ? ring : ring.reverse();
}

export { cleanRing as cleanSiteRing };

function isInside(p: Pt, ring: Pt[]) {
  let inside = false;
  for (let i = 0; i < ring.length; i += 1) {
    const a = ring[i], b = ring[(i + 1) % ring.length];
    if (onEdge(a, b, p)) return false;
    if ((a[1] > p[1]) !== (b[1] > p[1]) &&
        p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])) inside = !inside;
  }
  return inside;
}

function makeMesh(id: string, color: Pt): TriMeshData {
  return { id, name: id, layer: "Site", color, positions: [], normals: [], indices: [], edges: [] };
}

function gradeSurface(mesh: TriMeshData, outer: Pt[], holes: Pt[][]) {
  const rings = [outer, ...holes];
  const flat = rings.flat();
  // Earcut's horizontal bridge can merge aligned hole edges. Rotate only
  // its 2D input by 90 degrees; every check and emitted point stays in XYZ.
  const minY = (ring: Pt[]) => Math.min(...ring.map(p => p[1]));
  const rotate = holes.length === 2 && minY(holes[0]) === minY(holes[1]);
  const toXY = (r: Pt[]) => r.map(([x, y]) => rotate
    ? new Vector2(flat[0][1] - y, x - flat[0][0])
    : new Vector2(x - flat[0][0], y - flat[0][1]));
  const tris = ShapeUtils.triangulateShape(toXY(outer), holes.map(toXY));
  const edges = new Set<string>();
  const edgeKey = (i: number, j: number) => i < j ? `${i}/${j}` : `${j}/${i}`;
  let area = 0;
  for (const [i, j, k] of tris) {
    const a = flat[i], b = flat[j], c = flat[k];
    const cross = crossXY(a, b, c);
    if (Math.abs(cross) <= EPS) continue;
    area += Math.abs(cross);
    edges.add(edgeKey(i, j)); edges.add(edgeKey(j, k)); edges.add(edgeKey(k, i));
    if (cross > 0) addTri(mesh, a, b, c);
    else addTri(mesh, a, c, b);
  }
  const expectedArea = twiceSignedAreaXY(outer) - holes.reduce((sum, r) => sum + twiceSignedAreaXY(r), 0);
  if (Math.abs(area - expectedArea) > Math.max(EPS, 1e-8 * expectedArea)) {
    throw new Error("Site triangulation does not cover the specified area");
  }
  let start = 0;
  for (const ring of rings) {
    for (let i = 0; i < ring.length; i += 1) {
      const j = (i + 1) % ring.length;
      if (!edges.has(edgeKey(start + i, start + j))) throw new Error("Site triangulation dropped a grade constraint");
      addEdge(mesh, ring[i], ring[j]);
    }
    start += ring.length;
  }
}

function boundariesMeet(a: Pt[], b: Pt[]) {
  return a.some((p, i) => b.some((q, j) =>
    edgesMeet(p, a[(i + 1) % a.length], q, b[(j + 1) % b.length])));
}

function requireInside(outer: Pt[], lip: Pt[]) {
  if (!lip.every((p) => isInside(p, outer)) || boundariesMeet(lip, outer)) {
    throw new Error("Plaza lip must lie strictly inside the site boundary");
  }
}

/** Single flat open surface. No grade offsets, inserted vertices or sidewalls. */
export function flatRingSurface(boundary: Ring, ...voidRings: Ring[]) {
  if (voidRings.length > 2) throw Error("At most two holes");
  const outer = cleanRing(boundary, "Boundary");
  const holes = voidRings.map(r => cleanRing(r, "Hole"));
  for (const hole of holes) requireInside(outer, hole);
  if (holes.length === 2) {
    const [a, b] = holes;
    // Disjoint boundaries alone do not rule out a nested island.
    if (boundariesMeet(a, b) || isInside(a[0], b) || isInside(b[0], a)) throw Error("Holes must be disjoint");
  }
  const points = [outer, ...holes].flat();
  if (points.some(p => p[2] !== outer[0][2])) throw Error("Non-horizontal boundary");
  const mesh = makeMesh("", [0,0,0]);
  gradeSurface(mesh, outer, holes);
  const triangles = points.length + 2 * holes.length - 2;
  if (mesh.positions.length !== 3 * triangles) throw Error("Incomplete surface");
  return { positions: mesh.positions, edges: mesh.edges };
}

/**
 * Create three editable Z-up surface meshes from two simple XY rings in metres.
 * Both rings' Z values are prescribed grade constraints. `depth` lowers each
 * plaza-lip grade equally; `floorZ` makes a flat pad strictly below every lip
 * vertex. No contour/survey elevation is inferred beyond linear triangle
 * interpolation; interior breaklines are not accepted.
 */
export function buildRecessedSite(outerRing: Ring, plazaRing: Ring, grade: PlazaGrade) {
  const outer = cleanRing(outerRing, "Site boundary");
  const lip = cleanRing(plazaRing, "Plaza lip");
  requireInside(outer, lip);
  const bottom = lip.map(([x, y, z]): Pt => [x, y, "depth" in grade ? z - grade.depth : grade.floorZ]);
  if (bottom.some((p, i) => !Number.isFinite(p[2]) || lip[i][2] - p[2] <= EPS)) {
    throw new Error("Recess floor must be strictly below every plaza lip vertex");
  }
  const terrain = makeMesh("SITE-GRADE", [0.53, 0.58, 0.49]);
  const plaza = makeMesh("PLAZA-FLOOR", [0.73, 0.75, 0.77]);
  const curb = makeMesh("PLAZA-CURB", [0.62, 0.65, 0.67]);
  gradeSurface(terrain, outer, [lip]);
  gradeSurface(plaza, bottom, []);
  for (let i = 0; i < lip.length; i += 1) {
    const j = (i + 1) % lip.length;
    addTri(curb, lip[i], lip[j], bottom[j]);
    addTri(curb, lip[i], bottom[j], bottom[i]);
    addEdge(curb, lip[i], lip[j]);
    addEdge(curb, bottom[i], bottom[j]);
  }
  return { terrain, plaza, curb };
}
