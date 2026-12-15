import type { TriMeshData } from "../../types/blueprint";
import { boxDoorDifference } from "./boxDoorDifference";
import { MeshCsgEmptyResult } from "./meshCsgEmpty";

type Vec3 = [number, number, number];

interface Vec {
  x: number;
  y: number;
  z: number;
}

const EPSILON = 1e-5;
const MAX_DEPTH = 256;

const COPLANAR = 0;
const FRONT = 1;
const BACK = 2;
const SPANNING = 3;

function assertDepth(depth: number): void {
  if (!Number.isFinite(depth) || depth > MAX_DEPTH) {
    throw new Error(`meshCsg: BSP depth exceeds maximum depth of ${MAX_DEPTH}`);
  }
}

function dot(a: Vec, b: Vec): number {
  return a.x * b.x + a.y * b.y + a.z * b.z;
}

function cloneVec(v: Vec): Vec {
  return { x: v.x, y: v.y, z: v.z };
}

function planeFromTriangle(a: Vec, b: Vec, c: Vec): Plane {
  const ux = b.x - a.x;
  const uy = b.y - a.y;
  const uz = b.z - a.z;
  const vx = c.x - a.x;
  const vy = c.y - a.y;
  const vz = c.z - a.z;
  const nx = uy * vz - uz * vy;
  const ny = uz * vx - ux * vz;
  const nz = ux * vy - uy * vx;
  const len = Math.hypot(nx, ny, nz);
  if (len === 0 || !Number.isFinite(len)) {
    throw new Error("meshCsg: degenerate polygon");
  }
  const normal: Vec = { x: nx / len, y: ny / len, z: nz / len };
  return new Plane(normal, dot(normal, a));
}

function planeFromVertices(vertices: readonly Vec[]): Plane {
  const origin = vertices[0];
  if (origin === undefined) {
    throw new Error("meshCsg: polygon has no vertices");
  }
  let second: Vec | undefined;
  for (const v of vertices) {
    if (v.x !== origin.x || v.y !== origin.y || v.z !== origin.z) {
      second = v;
      break;
    }
  }
  if (second === undefined) {
    throw new Error("meshCsg: degenerate polygon");
  }
  const secondVertex = second;
  for (const v of vertices) {
    const ux = secondVertex.x - origin.x;
    const uy = secondVertex.y - origin.y;
    const uz = secondVertex.z - origin.z;
    const vx = v.x - origin.x;
    const vy = v.y - origin.y;
    const vz = v.z - origin.z;
    const nx = uy * vz - uz * vy;
    const ny = uz * vx - ux * vz;
    const nz = ux * vy - uy * vx;
    if (nx * nx + ny * ny + nz * nz > 0) {
      return planeFromTriangle(origin, secondVertex, v);
    }
  }
  throw new Error("meshCsg: degenerate polygon");
}

class Plane {
  normal: Vec;
  w: number;

  constructor(normal: Vec, w: number) {
    this.normal = cloneVec(normal);
    this.w = w;
  }

  clone(): Plane {
    return new Plane(this.normal, this.w);
  }

  flip(): void {
    this.normal.x = -this.normal.x;
    this.normal.y = -this.normal.y;
    this.normal.z = -this.normal.z;
    this.w = -this.w;
  }

  splitPolygon(
    polygon: Polygon,
    coplanarFront: Polygon[],
    coplanarBack: Polygon[],
    front: Polygon[],
    back: Polygon[],
  ): void {
    let polygonType = COPLANAR;
    const planeTypes: number[] = [];
    for (const vertex of polygon.vertices) {
      const t = dot(this.normal, vertex) - this.w;
      let type: number;
      if (t < -EPSILON) {
        type = BACK;
      } else if (t > EPSILON) {
        type = FRONT;
      } else {
        type = COPLANAR;
      }
      polygonType |= type;
      planeTypes.push(type);
    }

    switch (polygonType) {
      case COPLANAR: {
        if (dot(this.normal, polygon.plane.normal) > 0) {
          coplanarFront.push(polygon);
        } else {
          coplanarBack.push(polygon);
        }
        break;
      }
      case FRONT: {
        front.push(polygon);
        break;
      }
      case BACK: {
        back.push(polygon);
        break;
      }
      case SPANNING: {
        const f: Vec[] = [];
        const b: Vec[] = [];
        const vertices = polygon.vertices;
        for (let i = 0; i < vertices.length; i += 1) {
          const j = (i + 1) % vertices.length;
          const vi = vertices[i];
          const vj = vertices[j];
          const ti = planeTypes[i];
          const tj = planeTypes[j];
          if (vi === undefined || vj === undefined || ti === undefined || tj === undefined) {
            throw new Error("meshCsg: invalid polygon during splitting");
          }
          if (ti !== BACK) {
            f.push(cloneVec(vi));
          }
          if (ti !== FRONT) {
            b.push(cloneVec(vi));
          }
          if ((ti | tj) === SPANNING) {
            const denom = dot(this.normal, {
              x: vj.x - vi.x,
              y: vj.y - vi.y,
              z: vj.z - vi.z,
            });
            if (denom === 0 || !Number.isFinite(denom)) {
              throw new Error("meshCsg: invalid polygon splitting plane");
            }
            const t = (this.w - dot(this.normal, vi)) / denom;
            if (!Number.isFinite(t)) {
              throw new Error("meshCsg: invalid polygon splitting interpolation");
            }
            const v: Vec = {
              x: vi.x + (vj.x - vi.x) * t,
              y: vi.y + (vj.y - vi.y) * t,
              z: vi.z + (vj.z - vi.z) * t,
            };
            f.push(cloneVec(v));
            b.push(cloneVec(v));
          }
        }
        if (f.length >= 3) {
          front.push(new Polygon(f, polygon.plane));
        }
        if (b.length >= 3) {
          back.push(new Polygon(b, polygon.plane));
        }
        break;
      }
      default: {
        throw new Error("meshCsg: invalid polygon type during splitting");
      }
    }
  }
}

class Polygon {
  vertices: Vec[];
  plane: Plane;

  constructor(vertices: readonly Vec[], plane?: Plane) {
    this.vertices = vertices.map((v) => cloneVec(v));
    this.plane = plane !== undefined ? plane.clone() : planeFromVertices(this.vertices);
  }

  flip(): void {
    this.vertices.reverse();
    this.plane.flip();
  }
}

class Node {
  plane: Plane | undefined;
  front: Node | undefined;
  back: Node | undefined;
  polygons: Polygon[];

  constructor(polygons: Polygon[] = []) {
    this.plane = undefined;
    this.front = undefined;
    this.back = undefined;
    this.polygons = [];
    if (polygons.length > 0) {
      this.build(polygons, 0);
    }
  }

  invert(depth: number): void {
    assertDepth(depth);
    for (const polygon of this.polygons) {
      polygon.flip();
    }
    if (this.plane !== undefined) {
      this.plane.flip();
    }
    if (this.front !== undefined) {
      this.front.invert(depth + 1);
    }
    if (this.back !== undefined) {
      this.back.invert(depth + 1);
    }
    const front = this.front;
    this.front = this.back;
    this.back = front;
  }

  clipPolygons(polygons: Polygon[], depth: number): Polygon[] {
    assertDepth(depth);
    const plane = this.plane;
    if (plane === undefined) {
      return polygons.slice();
    }
    const front: Polygon[] = [];
    const back: Polygon[] = [];
    for (const polygon of polygons) {
      plane.splitPolygon(polygon, front, back, front, back);
    }
    const clippedFront =
      this.front !== undefined ? this.front.clipPolygons(front, depth + 1) : front;
    const clippedBack =
      this.back !== undefined ? this.back.clipPolygons(back, depth + 1) : [];
    return clippedFront.concat(clippedBack);
  }

  clipTo(bsp: Node, depth: number): void {
    assertDepth(depth);
    this.polygons = bsp.clipPolygons(this.polygons, depth);
    if (this.front !== undefined) {
      this.front.clipTo(bsp, depth + 1);
    }
    if (this.back !== undefined) {
      this.back.clipTo(bsp, depth + 1);
    }
  }

  allPolygons(): Polygon[] {
    const out: Polygon[] = [];
    this.collectPolygons(out, 0);
    return out;
  }

  collectPolygons(out: Polygon[], depth: number): void {
    assertDepth(depth);
    for (const polygon of this.polygons) {
      out.push(polygon);
    }
    if (this.front !== undefined) {
      this.front.collectPolygons(out, depth + 1);
    }
    if (this.back !== undefined) {
      this.back.collectPolygons(out, depth + 1);
    }
  }

  build(polygons: Polygon[], depth: number): void {
    assertDepth(depth);
    if (polygons.length === 0) {
      return;
    }
    let plane = this.plane;
    if (plane === undefined) {
      const first = polygons[0];
      if (first === undefined) {
        throw new Error("meshCsg: cannot build BSP from empty polygon list");
      }
      plane = first.plane.clone();
      this.plane = plane;
    }
    const front: Polygon[] = [];
    const back: Polygon[] = [];
    for (const polygon of polygons) {
      plane.splitPolygon(polygon, this.polygons, this.polygons, front, back);
    }
    if (front.length > 0) {
      if (this.front === undefined) {
        this.front = new Node();
      }
      this.front.build(front, depth + 1);
    }
    if (back.length > 0) {
      if (this.back === undefined) {
        this.back = new Node();
      }
      this.back.build(back, depth + 1);
    }
  }
}

function readPosition(positions: readonly Vec3[], index: number, label: string): Vec {
  if (!Number.isInteger(index) || index < 0 || index >= positions.length) {
    throw new Error(`meshCsg: ${label} index out of range`);
  }
  const p = positions[index];
  if (p === undefined) {
    throw new Error(`meshCsg: ${label} index out of range`);
  }
  const x = p[0];
  const y = p[1];
  const z = p[2];
  if (
    typeof x !== "number" ||
    typeof y !== "number" ||
    typeof z !== "number" ||
    !Number.isFinite(x) ||
    !Number.isFinite(y) ||
    !Number.isFinite(z)
  ) {
    throw new Error(`meshCsg: ${label} position is not finite`);
  }
  return { x, y, z };
}

function meshToPolygons(mesh: TriMeshData, label: string, knownOutward = false): Polygon[] {
  const positions = mesh.positions;
  const indices = mesh.indices;
  if (
    !Array.isArray(positions) ||
    positions.length === 0 ||
    !Array.isArray(indices) ||
    indices.length === 0 ||
    indices.length % 3 !== 0
  ) {
    throw new Error(`meshCsg: ${label} mesh is empty or invalid`);
  }

  const polygons: Polygon[] = [];
  let signedVolume6 = 0;

  for (let i = 0; i < indices.length; i += 3) {
    const ia = indices[i];
    const ib = indices[i + 1];
    const ic = indices[i + 2];
    if (ia === undefined || ib === undefined || ic === undefined) {
      throw new Error(`meshCsg: ${label} indices length must be a multiple of 3`);
    }
    const a = readPosition(positions, ia, label);
    const b = readPosition(positions, ib, label);
    const c = readPosition(positions, ic, label);

    const ux = b.x - a.x;
    const uy = b.y - a.y;
    const uz = b.z - a.z;
    const vx = c.x - a.x;
    const vy = c.y - a.y;
    const vz = c.z - a.z;
    const nx = uy * vz - uz * vy;
    const ny = uz * vx - ux * vz;
    const nz = ux * vy - uy * vx;
    if (nx === 0 && ny === 0 && nz === 0) {
      continue;
    }

    const cx = b.y * c.z - b.z * c.y;
    const cy = b.z * c.x - b.x * c.z;
    const cz = b.x * c.y - b.y * c.x;
    signedVolume6 += a.x * cx + a.y * cy + a.z * cz;

    polygons.push(new Polygon([a, b, c], planeFromTriangle(a, b, c)));
  }

  if (polygons.length === 0) {
    throw new Error(`meshCsg: ${label} mesh is empty or invalid`);
  }
  if (!knownOutward && signedVolume6 < 0) {
    for (const polygon of polygons) {
      polygon.flip();
    }
  }
  return polygons;
}

function polygonsToTriMesh(
  op: "Union" | "Difference" | "Intersection",
  a: TriMeshData,
  b: TriMeshData,
  polygons: Polygon[],
): TriMeshData {
  if (
    typeof a.id !== "string" ||
    typeof a.name !== "string" ||
    typeof a.layer !== "string" ||
    typeof b.id !== "string"
  ) {
    throw new Error("meshCsg: mesh metadata is invalid");
  }

  const positions: Vec3[] = [];
  const normalsAcc: Vec[] = [];
  const indices: number[] = [];
  const byKey = new Map<string, number>();

  const vertexIndex = (v: Vec): number => {
    const key = `${v.x},${v.y},${v.z}`;
    const existing = byKey.get(key);
    if (existing !== undefined) {
      return existing;
    }
    const idx = positions.length;
    byKey.set(key, idx);
    positions.push([v.x, v.y, v.z]);
    normalsAcc.push({ x: 0, y: 0, z: 0 });
    return idx;
  };

  for (const polygon of polygons) {
    const verts = polygon.vertices;
    if (verts.length < 3) {
      continue;
    }
    const first = verts[0];
    if (first === undefined) {
      throw new Error("meshCsg: invalid polygon vertex");
    }
    for (let i = 1; i < verts.length - 1; i += 1) {
      const second = verts[i];
      const third = verts[i + 1];
      if (second === undefined || third === undefined) {
        throw new Error("meshCsg: invalid polygon vertex");
      }
      const ux = second.x - first.x;
      const uy = second.y - first.y;
      const uz = second.z - first.z;
      const vx = third.x - first.x;
      const vy = third.y - first.y;
      const vz = third.z - first.z;
      const cx = uy * vz - uz * vy;
      const cy = uz * vx - ux * vz;
      const cz = ux * vy - uy * vx;
      if (cx === 0 && cy === 0 && cz === 0) {
        continue;
      }
      if (!Number.isFinite(cx) || !Number.isFinite(cy) || !Number.isFinite(cz)) {
        throw new Error("meshCsg: non-finite polygon in result");
      }
      const firstIndex = vertexIndex(first);
      const secondIndex = vertexIndex(second);
      const thirdIndex = vertexIndex(third);
      indices.push(firstIndex, secondIndex, thirdIndex);
      for (const vertexIdx of [firstIndex, secondIndex, thirdIndex]) {
        const acc = normalsAcc[vertexIdx];
        if (acc === undefined) {
          throw new Error("meshCsg: invalid result vertex");
        }
        acc.x += cx;
        acc.y += cy;
        acc.z += cz;
      }
    }
  }

  if (indices.length === 0 || positions.length === 0) {
    throw new Error("meshCsg: resulting mesh is empty");
  }

  const normals: Vec3[] = normalsAcc.map((acc): Vec3 => {
    const len = Math.hypot(acc.x, acc.y, acc.z);
    if (len === 0 || !Number.isFinite(len)) {
      return [0, 0, 1];
    }
    return [acc.x / len, acc.y / len, acc.z / len];
  });

  const result: TriMeshData = {
    ...a,
    id: `${a.id}-${op}-${b.id}`,
    name: `${a.name} ${op} ${b.name}`,
    layer: a.layer,
    color: [...a.color] as TriMeshData["color"],
    positions,
    normals,
    edges: [],
    indices,
  };
  delete result.vertexColors;
  delete result.heatmapMeta;
  return result;
}

export function meshCsg(
  op: "Union" | "Difference" | "Intersection",
  a: TriMeshData,
  b: TriMeshData,
): TriMeshData {
  if (op !== "Union" && op !== "Difference" && op !== "Intersection") {
    throw new Error(`meshCsg: unsupported operation ${String(op)}`);
  }

  if (op === "Difference") {
    const opening = boxDoorDifference(a,b);
    // The cap builder already guarantees outward winding. Do not re-infer
    // it from cancellation-prone world-space volume at survey coordinates.
    if (opening) return polygonsToTriMesh(op, a, b, meshToPolygons(opening, "doorway", true));
  }

  const aNode = new Node(meshToPolygons(a, "first"));
  const bNode = new Node(meshToPolygons(b, "second"));

  switch (op) {
    case "Union": {
      aNode.clipTo(bNode, 0);
      bNode.clipTo(aNode, 0);
      bNode.invert(0);
      bNode.clipTo(aNode, 0);
      bNode.invert(0);
      aNode.build(bNode.allPolygons(), 0);
      break;
    }
    case "Difference": {
      aNode.invert(0);
      aNode.clipTo(bNode, 0);
      bNode.clipTo(aNode, 0);
      bNode.invert(0);
      bNode.clipTo(aNode, 0);
      bNode.invert(0);
      aNode.build(bNode.allPolygons(), 0);
      aNode.invert(0);
      break;
    }
    case "Intersection": {
      aNode.invert(0);
      bNode.clipTo(aNode, 0);
      bNode.invert(0);
      aNode.clipTo(bNode, 0);
      bNode.clipTo(aNode, 0);
      aNode.build(bNode.allPolygons(), 0);
      aNode.invert(0);
      break;
    }
  }

  const polygons = aNode.allPolygons();
  if (polygons.length === 0) throw new MeshCsgEmptyResult();
  return polygonsToTriMesh(op, a, b, polygons);
}
