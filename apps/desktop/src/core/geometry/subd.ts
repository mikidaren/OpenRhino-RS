/*
 * Pure-TypeScript Catmull-Clark SubD engine (Rhino 9 style SubD primitives).
 *
 * A SubDCage is the editable control cage: polygon faces (quads for the
 * primitive cages below), `smooth` selects the level-`level` Catmull-Clark
 * limit preview versus the crisp flat-shaded box cage, and
 * `subdCageToMesh` triangulates either representation into TriMeshData.
 */
import { biasPoint, refineSoftCreases, softStep, type SoftCrease } from "./subdSoftCrease";
import type { TriMeshData } from "../../types/blueprint";
import {
  addPt,
  centroidPt,
  clampInt,
  copyPt,
  crossPt,
  finiteOr,
  lengthPt,
  normalizePt,
  positiveOr,
  scalePt,
  type Pt,
} from "./math";

export interface SubDCage {
  vertices: [number, number, number][];
  faces: number[][];
  smooth: boolean;
  level: number;
  name: string;
  color: [number, number, number];
  layer: string;
  /** Rhino 7 creased edges (vertex-index pairs); honoured by `subdivideOnce`. */
  creases?: [number, number][];
  /** Finite endpoint sharpness on smooth interior control edges. */
  softCreases?: SoftCrease[];
}

type Tup = [number, number, number];

const SUBD_COLOR: Tup = [80, 180, 170];

function makeCage(
  vertices: Pt[],
  faces: number[][],
  name: string,
  color: Tup = SUBD_COLOR,
  layer = "Default",
): SubDCage {
  return {
    vertices: vertices.map(copyPt),
    faces: faces.map((f) => [...f]),
    smooth: true,
    level: 2,
    name,
    color: [...color] as Tup,
    layer,
  };
}

export function cloneSubDCage(cage: SubDCage): SubDCage {
  const out: SubDCage = {
    vertices: cage.vertices.map(copyPt),
    faces: cage.faces.map((f) => [...f]),
    smooth: cage.smooth,
    level: cage.level,
    name: cage.name,
    color: [...cage.color] as Tup,
    layer: cage.layer,
  };
  if (cage.softCreases?.length) out.softCreases = cage.softCreases.map(e => [...e]);
  if (cage.creases && cage.creases.length > 0) {
    out.creases = cage.creases.map((e) => [e[0], e[1]] as [number, number]);
  }
  return out;
}

function vert(cage: SubDCage, index: number): Pt {
  return cage.vertices[index] ?? [0, 0, 0];
}

/** Newell normal of a face (robust for planar n-gons), normalised. */
function faceNormal(cage: SubDCage, face: number[]): Pt {
  const n: Pt = [0, 0, 0];
  for (let i = 0; i < face.length; i += 1) {
    const a = vert(cage, face[i] as number);
    const b = vert(cage, face[(i + 1) % face.length] as number);
    n[0] += (a[1] - b[1]) * (a[2] + b[2]);
    n[1] += (a[2] - b[2]) * (a[0] + b[0]);
    n[2] += (a[0] - b[0]) * (a[1] + b[1]);
  }
  return normalizePt(n, [0, 0, 1]);
}

interface EdgeInfo {
  a: number;
  b: number;
  faces: number[];
}

function edgeKey(a: number, b: number): string {
  return a < b ? `${a}_${b}` : `${b}_${a}`;
}

export const subdivisionEdgeKey = edgeKey;

function collectEdges(cage: SubDCage): Map<string, EdgeInfo> {
  const edges = new Map<string, EdgeInfo>();
  cage.faces.forEach((face, fi) => {
    for (let i = 0; i < face.length; i += 1) {
      const a = face[i] as number;
      const b = face[(i + 1) % face.length] as number;
      if (a === b) continue;
      const key = edgeKey(a, b);
      const info = edges.get(key);
      if (info) {
        if (!info.faces.includes(fi)) info.faces.push(fi);
      } else {
        edges.set(key, { a: Math.min(a, b), b: Math.max(a, b), faces: [fi] });
      }
    }
  });
  return edges;
}

/* ===================================================================== */
/* Catmull-Clark subdivision                                             */
/* ===================================================================== */

/**
 * One standard Catmull-Clark subdivision step (interior + boundary rules).
 * Returns a new cage; the input cage is not mutated. The refined cage
 * stays editable and keeps the display settings of the source cage.
 */
export function subdivideOnce(
  cage: SubDCage,
  edgePointIndices = new Map<string, number>(),
  childFaceParents?: number[],
): SubDCage {
  const vertexCount = cage.vertices.length;
  const facePoints: Pt[] = cage.faces.map((face) =>
    centroidPt(face.map((vi) => vert(cage, vi))),
  );
  const edges = collectEdges(cage);
  const edgeList = [...edges.values()];
  const soft = cage.softCreases?.length ? softStep(cage.softCreases) : undefined;
  const creaseSet = new Set((cage.creases ?? []).map((e) => edgeKey(e[0], e[1])));

  // Edge points: interior edges average endpoints + adjacent face points;
  // boundary and creased edges (Rhino 7 SubDCrease) are plain midpoints.
  const edgePoints: Pt[] = edgeList.map((e) => {
    const pa = vert(cage, e.a);
    const pb = vert(cage, e.b);
    if (e.faces.length <= 1 || creaseSet.has(edgeKey(e.a, e.b))) return scalePt(addPt(pa, pb), 0.5);
    const sum = e.faces.reduce<Pt>(
      (acc, fi) => addPt(acc, facePoints[fi] as Pt),
      addPt(pa, pb),
    );
    const smooth = scalePt(sum, 1 / (2 + e.faces.length));
    const strength = soft?.edge.get(edgeKey(e.a,e.b));
    return strength ? biasPoint(smooth,scalePt(addPt(pa,pb),0.5),strength) : smooth;
  });
  const edgeIndex = edgePointIndices;
  edgeIndex.clear();
  edgeList.forEach((e, i) => edgeIndex.set(edgeKey(e.a, e.b), vertexCount + i));

  // Vertex adjacency, for the boundary rule and the R term below.
  const neighbours: Set<number>[] = cage.vertices.map(() => new Set<number>());
  const boundaryNeighbours: Set<number>[] = cage.vertices.map(() => new Set<number>());
  for (const e of edgeList) {
    neighbours[e.a]?.add(e.b);
    neighbours[e.b]?.add(e.a);
    if (e.faces.length <= 1) {
      boundaryNeighbours[e.a]?.add(e.b);
      boundaryNeighbours[e.b]?.add(e.a);
    }
  }
  const vertexFaces: number[][] = cage.vertices.map(() => []);
  cage.faces.forEach((face, fi) => {
    for (const vi of face) vertexFaces[vi]?.push(fi);
  });

  const creaseNeighbours: number[][] = cage.vertices.map(() => []);
  for (const e of cage.creases ?? []) {
    if (creaseNeighbours[e[0]]) creaseNeighbours[e[0]]?.push(e[1]);
    if (creaseNeighbours[e[1]]) creaseNeighbours[e[1]]?.push(e[0]);
  }

  const vertexPoints: Pt[] = cage.vertices.map((p, vi) => {
    const creased = creaseNeighbours[vi] ?? [];
    if (creased.length >= 2) {
      const prev = vert(cage, creased[0] as number);
      const next = vert(cage, creased[1] as number);
      return scalePt(addPt(addPt(prev, next), scalePt(p, 6)), 1 / 8);
    }
    const boundary = boundaryNeighbours[vi] ? [...boundaryNeighbours[vi]] : [];
    if (boundary.length >= 2) {
      const prev = vert(cage, boundary[0] as number);
      const next = vert(cage, boundary[1] as number);
      return scalePt(addPt(addPt(prev, next), scalePt(p, 6)), 1 / 8);
    }
    const faces = vertexFaces[vi] ?? [];
    const nbs = neighbours[vi] ? [...neighbours[vi]] : [];
    if (faces.length === 0 || nbs.length === 0) return copyPt(p);
    const q = centroidPt(faces.map((fi) => facePoints[fi] as Pt));
    const r = centroidPt(nbs.map((ni) => scalePt(addPt(p, vert(cage, ni)), 0.5)));
    const n = faces.length;
    // P = (Q + 2R + (n - 3) V) / n
    return scalePt(
      addPt(addPt(q, scalePt(r, 2)), scalePt(p, n - 3)),
      1 / Math.max(1, n),
    );
  });

  // One sharp end alone is a dart. Two sharp/hard ends bias towards
  // the crease stencil, three or more towards the control vertex.
  if (soft) for (const [vi,ends] of soft.vertex) {
    const ids = new Set([...ends.keys(), ...boundaryNeighbours[vi]!, ...creaseNeighbours[vi]!]);
    if (ids.size < 2) continue;
    const p = vert(cage,vi);
    let sharp = p;
    if (ids.size === 2) {
      const [a,b] = [...ids];
      sharp = scalePt(addPt(scalePt(p,6),addPt(vert(cage,a!),vert(cage,b!))),1/8);
    }
    let strength = 0;
    for (const value of ends.values()) strength = Math.max(strength,value);
    vertexPoints[vi] = biasPoint(vertexPoints[vi]!,sharp,strength);
  }

  const facePointOffset = vertexCount + edgePoints.length;
  const newFaces: number[][] = [];
  cage.faces.forEach((face, fi) => {
    const fp = facePointOffset + fi;
    for (let i = 0; i < face.length; i += 1) {
      const prev = face[(i + face.length - 1) % face.length] as number;
      const curr = face[i] as number;
      const next = face[(i + 1) % face.length] as number;
      const eCurr = edgeIndex.get(edgeKey(curr, next));
      const ePrev = edgeIndex.get(edgeKey(prev, curr));
      if (eCurr === undefined || ePrev === undefined) continue;
      const sector = [curr, eCurr, fp, ePrev];
      const clean = sector.filter((v, idx) => idx === 0 || v !== sector[idx - 1]);
      if (clean.length >= 3) {
        newFaces.push(clean);
        childFaceParents?.push(fi);
      }
    }
  });

  const out = cloneSubDCage(cage);
  out.vertices = [...vertexPoints, ...edgePoints, ...facePoints.map(copyPt)];
  out.faces = newFaces;
  if (cage.softCreases?.length) {
    const refined = refineSoftCreases(cage.softCreases,edgeIndex);
    if (refined.length) out.softCreases = refined; else delete out.softCreases;
  }
  // Remap creases onto the refined edge segments (vertex points keep their
  // original indices; edge points start at `vertexCount`).
  if (cage.creases && cage.creases.length > 0) {
    const refined: [number, number][] = [];
    for (const e of cage.creases) {
      const ei = edgeIndex.get(edgeKey(e[0], e[1]));
      if (ei === undefined) continue;
      refined.push([e[0], ei], [ei, e[1]]);
    }
    out.creases = refined;
  }
  return out;
}

function smoothNormals(cage: SubDCage, indices: number[]): Tup[] {
  const acc: Pt[] = cage.vertices.map(() => [0, 0, 0]);
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = indices[i] as number;
    const b = indices[i + 1] as number;
    const c = indices[i + 2] as number;
    const u = sub(cage.vertices[b] ?? [0, 0, 0], cage.vertices[a] ?? [0, 0, 0]);
    const v = sub(cage.vertices[c] ?? [0, 0, 0], cage.vertices[a] ?? [0, 0, 0]);
    const n = crossPt(u, v);
    for (const vi of [a, b, c]) {
      const slot = acc[vi];
      if (slot) {
        slot[0] += n[0];
        slot[1] += n[1];
        slot[2] += n[2];
      }
    }
  }
  return acc.map((n) => normalizePt(n, [0, 0, 1]) as Tup);
}

function sub(a: Pt, b: Pt): Pt {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

/**
 * Triangulate a cage into a renderable mesh.
 * - `smooth === true`: `level` Catmull-Clark iterations (default 2),
 *   smooth area-weighted vertex normals, no explicit edges (the renderer
 *   derives clean feature edges from the geometry).
 * - `smooth === false`: the crisp control cage itself — flat-shaded
 *   per-triangle vertices with the cage edges emitted as line segments.
 */
export function subdCageToMesh(cage: SubDCage, id: string): TriMeshData {
  const level = clampInt(Math.round(finiteOr(cage.level, 2)), 0, 4);
  let resolved: SubDCage = cage;
  if (cage.smooth) {
    for (let i = 0; i < level; i += 1) resolved = subdivideOnce(resolved);
  }

  const positions: Tup[] = [];
  const normals: Tup[] = [];
  const indices: number[] = [];

  if (!cage.smooth) {
    for (const face of resolved.faces) {
      if (face.length < 3) continue;
      for (let i = 1; i + 1 < face.length; i += 1) {
        const tri = [face[0] as number, face[i] as number, face[i + 1] as number];
        const pts = tri.map((vi) => vert(resolved, vi));
        const n = normalizePt(
          crossPt(sub(pts[1] as Pt, pts[0] as Pt), sub(pts[2] as Pt, pts[0] as Pt)),
          [0, 0, 1],
        ) as Tup;
        const base = positions.length;
        pts.forEach((p) => {
          positions.push(copyPt(p) as Tup);
          normals.push([...n] as Tup);
        });
        indices.push(base, base + 1, base + 2);
      }
    }
    const edges: Tup[] = [];
    for (const e of collectEdges(resolved).values()) {
      edges.push(copyPt(vert(resolved, e.a)) as Tup, copyPt(vert(resolved, e.b)) as Tup);
    }
    return {
      id,
      name: cage.name,
      layer: cage.layer,
      color: [...cage.color] as Tup,
      positions,
      normals,
      indices,
      edges,
    };
  }

  positions.push(...resolved.vertices.map((p) => copyPt(p) as Tup));
  for (const face of resolved.faces) {
    if (face.length < 3) continue;
    for (let i = 1; i + 1 < face.length; i += 1) {
      indices.push(face[0] as number, face[i] as number, face[i + 1] as number);
    }
  }
  return {
    id,
    name: cage.name,
    layer: cage.layer,
    color: [...cage.color] as Tup,
    positions,
    normals: smoothNormals(resolved, indices),
    indices,
    edges: [],
  };
}

/* ===================================================================== */
/* Cage constructors (Rhino 9 SubD primitives)                           */
/* ===================================================================== */

/** Cube-corner cage shared by SubDBox / SubDSphere. Top (+Z) face is last. */
function boxFaces(): number[][] {
  return [
    [0, 3, 2, 1], // bottom (-Z)
    [0, 1, 5, 4], // front (-Y)
    [2, 3, 7, 6], // back (+Y)
    [0, 4, 7, 3], // left (-X)
    [1, 2, 6, 5], // right (+X)
    [4, 5, 6, 7], // top (+Z) — last, so SubDExtrude/SubDInset act on it
  ];
}

function boxCorners(halfW: number, halfD: number, halfH: number, origin: Pt): Pt[] {
  const [cx, cy, cz] = origin;
  return [
    [cx - halfW, cy - halfD, cz - halfH],
    [cx + halfW, cy - halfD, cz - halfH],
    [cx + halfW, cy + halfD, cz - halfH],
    [cx - halfW, cy + halfD, cz - halfH],
    [cx - halfW, cy - halfD, cz + halfH],
    [cx + halfW, cy - halfD, cz + halfH],
    [cx + halfW, cy + halfD, cz + halfH],
    [cx - halfW, cy + halfD, cz + halfH],
  ];
}

export function createSubDBoxCage(
  w = 10,
  d = 10,
  h = 10,
  origin: Pt = [0, 0, 0],
): SubDCage {
  const verts = boxCorners(
    positiveOr(w, 10) / 2,
    positiveOr(d, 10) / 2,
    positiveOr(h, 10) / 2,
    origin,
  );
  return makeCage(verts, boxFaces(), "SubDBox");
}

/** Classic quad SubD sphere: a cube cage projected onto the sphere. */
export function createSubDSphereCage(r = 5, origin: Pt = [0, 0, 0]): SubDCage {
  const radius = positiveOr(r, 5);
  const half = radius / Math.sqrt(3);
  const verts = boxCorners(half, half, half, origin).map((p) =>
    addPt(origin, scalePt(normalizePt(sub(p, origin), [1, 1, 1]), radius)),
  );
  return makeCage(verts, boxFaces(), "SubDSphere", [132, 178, 92]);
}

export function createSubDCylinderCage(
  r = 5,
  h = 10,
  sides = 12,
  origin: Pt = [0, 0, 0],
): SubDCage {
  const radius = positiveOr(r, 5);
  const height = positiveOr(h, 10);
  const seg = clampInt(Math.round(finiteOr(sides, 12)), 3, 32);
  const rings = 3;
  const verts: Pt[] = [];
  for (let ring = 0; ring < rings; ring += 1) {
    const z = origin[2] - height / 2 + (height * ring) / (rings - 1);
    for (let i = 0; i < seg; i += 1) {
      const a = (i / seg) * Math.PI * 2;
      verts.push([origin[0] + radius * Math.cos(a), origin[1] + radius * Math.sin(a), z]);
    }
  }
  const faces: number[][] = [];
  for (let ring = 0; ring + 1 < rings; ring += 1) {
    for (let i = 0; i < seg; i += 1) {
      const next = (i + 1) % seg;
      const b0 = ring * seg + i;
      const b1 = ring * seg + next;
      faces.push([b0, b1, b1 + seg, b0 + seg]);
    }
  }
  const topStart = (rings - 1) * seg;
  faces.push(
    Array.from({ length: seg }, (_, i) => i), // bottom cap (-Z)
    Array.from({ length: seg }, (_, i) => topStart + i), // top cap (+Z, last)
  );
  return makeCage(verts, faces, "SubDCylinder", [72, 148, 196]);
}

export function createSubDTorusCage(
  majorR = 10,
  minorR = 3,
  uSegs = 16,
  vSegs = 10,
  origin: Pt = [0, 0, 0],
): SubDCage {
  const major = positiveOr(majorR, 10);
  const minor = positiveOr(minorR, 3);
  const u = clampInt(Math.round(finiteOr(uSegs, 16)), 3, 48);
  const v = clampInt(Math.round(finiteOr(vSegs, 10)), 3, 32);
  const verts: Pt[] = [];
  for (let iu = 0; iu < u; iu += 1) {
    const a = (iu / u) * Math.PI * 2;
    for (let iv = 0; iv < v; iv += 1) {
      const b = (iv / v) * Math.PI * 2;
      const ring = major + minor * Math.cos(b);
      verts.push([
        origin[0] + ring * Math.cos(a),
        origin[1] + ring * Math.sin(a),
        origin[2] + minor * Math.sin(b),
      ]);
    }
  }
  const idx = (iu: number, iv: number): number => ((iu % u) + u) % u * v + (((iv % v) + v) % v);
  const faces: number[][] = [];
  for (let iu = 0; iu < u; iu += 1) {
    for (let iv = 0; iv < v; iv += 1) {
      faces.push([idx(iu, iv), idx(iu + 1, iv), idx(iu + 1, iv + 1), idx(iu, iv + 1)]);
    }
  }
  return makeCage(verts, faces, "SubDTorus", [80, 180, 170]);
}

export function createSubDPlaneCage(
  w = 10,
  d = 10,
  sx = 4,
  sy = 4,
  origin: Pt = [0, 0, 0],
): SubDCage {
  const width = positiveOr(w, 10);
  const depth = positiveOr(d, 10);
  const nx = Math.max(1, clampInt(Math.round(finiteOr(sx, 4)), 1, 32));
  const ny = Math.max(1, clampInt(Math.round(finiteOr(sy, 4)), 1, 32));
  const verts: Pt[] = [];
  for (let j = 0; j <= ny; j += 1) {
    for (let i = 0; i <= nx; i += 1) {
      verts.push([
        origin[0] - width / 2 + (width * i) / nx,
        origin[1] - depth / 2 + (depth * j) / ny,
        origin[2],
      ]);
    }
  }
  const at = (i: number, j: number): number => j * (nx + 1) + i;
  const faces: number[][] = [];
  for (let j = 0; j < ny; j += 1) {
    for (let i = 0; i < nx; i += 1) {
      faces.push([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
    }
  }
  return makeCage(verts, faces, "SubDPlane", [170, 175, 182]);
}

/* ===================================================================== */
/* Cage edits (last/top face)                                            */
/* ===================================================================== */

/**
 * Extrude the last (top) face along its face normal by `dist`, replacing
 * it with the translated copy and stitching the side walls.
 */
export function extrudeSubDFace(cage: SubDCage, dist: number): SubDCage {
  const out = cloneSubDCage(cage);
  const face = out.faces[out.faces.length - 1];
  if (!face || face.length < 3) return out;
  const step = finiteOr(dist, 0);
  if (Math.abs(step) < 1e-12) return out;
  const normal = faceNormal(cage, face);
  const offset = scalePt(normal, step);
  const moved = face.map((vi) => {
    out.vertices.push(addPt(vert(cage, vi), offset));
    return out.vertices.length - 1;
  });
  for (let i = 0; i < face.length; i += 1) {
    const next = (i + 1) % face.length;
    out.faces.push([face[i] as number, face[next] as number, moved[next] as number, moved[i] as number]);
  }
  out.faces[out.faces.length - 1 - face.length] = moved;
  // The translated top face must remain the last face for chained edits.
  out.faces.push(out.faces.splice(out.faces.length - 1 - face.length, 1)[0] as number[]);
  return out;
}

function insetLike(cage: SubDCage, ratio: number, lift: number): SubDCage {
  const out = cloneSubDCage(cage);
  const face = out.faces[out.faces.length - 1];
  if (!face || face.length < 3) return out;
  const t = Math.min(0.9, Math.max(0.01, finiteOr(ratio, 0.2)));
  const pts = face.map((vi) => vert(cage, vi));
  const centre = centroidPt(pts);
  const normal = faceNormal(cage, face);
  const radius = Math.max(...pts.map((p) => lengthPt(sub(p, centre))));
  const liftVec = scalePt(normal, lift * radius);
  const inset = pts.map((p) => {
    const shrunk: Pt = [
      centre[0] + (p[0] - centre[0]) * (1 - t),
      centre[1] + (p[1] - centre[1]) * (1 - t),
      centre[2] + (p[2] - centre[2]) * (1 - t),
    ];
    return addPt(shrunk, liftVec);
  });
  const insetIdx = inset.map((p) => {
    out.vertices.push(p);
    return out.vertices.length - 1;
  });
  for (let i = 0; i < face.length; i += 1) {
    const next = (i + 1) % face.length;
    out.faces.push([face[i] as number, face[next] as number, insetIdx[next] as number, insetIdx[i] as number]);
  }
  out.faces[out.faces.length - 1 - face.length] = insetIdx;
  out.faces.push(out.faces.splice(out.faces.length - 1 - face.length, 1)[0] as number[]);
  return out;
}

/** Inset the last (top) face toward its centroid, coplanar with it. */
export function insetSubDFace(cage: SubDCage, ratio = 0.2): SubDCage {
  return insetLike(cage, ratio, 0);
}

/** Bevel the last (top) face: inset it and lift it along its normal. */
export function bevelSubDFace(cage: SubDCage, ratio = 0.15): SubDCage {
  return insetLike(cage, ratio, 0.5);
}

/** Mirror a cage across the X = 0 plane, reversing winding to keep normals outward. */
export function reflectSubDCage(cage: SubDCage): SubDCage {
  const out = cloneSubDCage(cage);
  out.vertices = cage.vertices.map((p) => [-p[0], p[1], p[2]] as Tup);
  out.faces = cage.faces.map((f) => [...f].reverse());
  return out;
}

/* Rhino 7/9 SubD suite + QuadRemesh (cone/loft/sweep/multi-pipe/knife/…). */
export * from "./subdR7";
