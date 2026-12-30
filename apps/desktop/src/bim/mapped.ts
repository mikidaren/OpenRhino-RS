import { Matrix4, Vector3 } from "three";
import type {
  KernelReadProjectionV2,
  KernelRenderCacheV2,
} from "../app/kernelReadProjectionV2";
type Graph = Extract<
  KernelReadProjectionV2["documentGraph"],
  { status: "ready" }
>;
type Vec = readonly [number, number, number];

function isFiniteVec3(v: unknown): v is Vec {
  return (
    Array.isArray(v) &&
    v.length >= 3 &&
    typeof v[0] === "number" &&
    typeof v[1] === "number" &&
    typeof v[2] === "number" &&
    Number.isFinite(v[0]) &&
    Number.isFinite(v[1]) &&
    Number.isFinite(v[2])
  );
}

function isFiniteVec3Array(v: unknown): v is Vec[] {
  return Array.isArray(v) && v.every(isFiniteVec3);
}

export function guidOf(id: unknown) {
  if (typeof id !== "string") return "";
  if (!/^[\da-f-]{36}$/i.test(id) || id.replace(/-/g, "").length !== 32)
    return "";
  let n = BigInt("0x" + id.replace(/-/g, "")),
    guid = "";
  for (let i = 0; i < 22; i++) {
    guid =
      "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$"[
        Number(n & 63n)
      ] + guid;
    n >>= 6n;
  }
  return guid;
}

export function mappedItems(
  graph: Graph | null | undefined,
  labels: ReadonlyMap<string, unknown> | null | undefined,
) {
  if (!graph || graph.status !== "ready") return [];
  const safeLabels =
    labels instanceof Map ? labels : new Map(Array.isArray(labels) ? labels : []);
  const views = new Map(
    Array.isArray(graph.definitionViews)
      ? graph.definitionViews
          .filter((v) => v && typeof v === "object" && v.objectId != null)
          .map((v) => [String(v.objectId), v.cache] as const)
      : [],
  );
  const instances = new Map(
    Array.isArray(graph.instances)
      ? graph.instances
          .filter((i) => i && typeof i === "object" && i.id != null)
          .map((i) => [String(i.id), i] as const)
      : [],
  );
  const defs = new Map(
    Array.isArray(graph.definitions)
      ? graph.definitions
          .filter((d) => d && typeof d === "object" && d.id != null)
          .map((d) => [
            String(d.id),
            Array.isArray(d.members) ? d.members : [],
          ] as const)
      : [],
  );
  const result: { root: (typeof graph.instances)[number]; cache: KernelRenderCacheV2 }[] = [];
  for (const root of Array.isArray(graph.instances) ? graph.instances : []) {
    if (!root || typeof root !== "object") continue;
    const guid = guidOf(root.id);
    if (root.owner?.kind !== "model" || !safeLabels.has(guid)) continue;
    const positions: Vec[] = [],
      indices: number[] = [],
      normals: Vec[] = [],
      triangleFaceIds: string[] = [];
    const edges: Vec[] = [],
      edgeSegmentIds: string[] = [];
    const origin = { x: 0, y: 0, z: 0 },
      x_axis = { ...origin, x: 1 },
      y_axis = { ...origin, y: 1 },
      normal = { ...origin, z: 1 };
    const placement = { origin, x_axis, y_axis, normal };
    let steps = 0;
    let aborted = false;
    function visit(node: any, parent: Matrix4, depth: number) {
      if (aborted || depth >= 64 || ++steps > 32768) {
        if (steps > 32768) aborted = true;
        return;
      }
      if (!node || typeof node !== "object") return;
      // transform
      let transform: Matrix4;
      const mt = node.metre_transform;
      let matrix: Matrix4 | null = null;
      if (Array.isArray(mt)) {
        const flat = mt.flat();
        if (
          flat.length >= 16 &&
          flat.slice(0, 16).every((n) => Number.isFinite(n))
        ) {
          try {
            matrix = new Matrix4().fromArray(flat.slice(0, 16)).transpose();
          } catch {
            matrix = null;
          }
        }
      }
      if (!matrix) matrix = new Matrix4();
      transform = parent.clone().multiply(matrix);
      const members = defs.get(String(node.definition));
      const memberList = Array.isArray(members) ? members : [];
      for (const id of memberList) {
        const key = String(id);
        const next = instances.get(key);
        if (next) {
          visit(next, transform, depth + 1);
          if (aborted) return;
          continue;
        }
        const c = views.get(key);
        if (!c || typeof c !== "object" || !("bodyId" in c)) continue;
        const pl = (c as { placement?: unknown }).placement;
        if (!pl || typeof pl !== "object") continue;
        const o = (pl as any).origin;
        const x = (pl as any).x_axis;
        const y = (pl as any).y_axis;
        const z = (pl as any).normal;
        if (
          !o ||
          !x ||
          !y ||
          !z ||
          !["x", "y", "z"].every((k) =>
            Number.isFinite(o[k]) &&
            Number.isFinite(x[k]) &&
            Number.isFinite(y[k]) &&
            Number.isFinite(z[k]),
          )
        )
          continue;
        const t = transform
          .clone()
          .multiply(
            new Matrix4().set(
              x.x,
              y.x,
              z.x,
              o.x,
              x.y,
              y.y,
              z.y,
              o.y,
              x.z,
              y.z,
              z.z,
              o.z,
              0,
              0,
              0,
              1,
            ),
          );
        const cpos = (c as any).positions;
        const cidx = (c as any).indices;
        const cnorm = (c as any).normals;
        const cedges = (c as any).edges;
        const ctf = (c as any).triangleFaceIds;
        const ces = (c as any).edgeSegmentIds;
        if (!isFiniteVec3Array(cpos) || !Array.isArray(cidx)) continue;
        if (!cidx.every((k: unknown) => Number.isInteger(k) && (k as number) >= 0)) continue;
        if (cnorm != null && !isFiniteVec3Array(cnorm)) continue;
        if (cedges != null && !isFiniteVec3Array(cedges)) continue;
        const offset = positions.length;
        let skip = false;
        for (const k of cidx) {
          if (typeof k !== "number" || !Number.isInteger(k) || k < 0 || k >= cpos.length) {
            skip = true;
            break;
          }
        }
        if (skip) continue;
        for (const p of cpos) positions.push(p as Vec);
        if (Array.isArray(cnorm))
          for (const n of cnorm) normals.push(n as Vec);
        if (Array.isArray(cedges))
          for (const p of cedges) edges.push(p as Vec);
        for (const k of cidx) indices.push((k as number) + offset);
        if (Array.isArray(ctf))
          for (const id of ctf) triangleFaceIds.push(String(id));
        if (Array.isArray(ces))
          for (const id of ces) edgeSegmentIds.push(String(id));
      }
    }
    visit(root, new Matrix4(), 0);
    if (aborted) continue;
    const cache: KernelRenderCacheV2 = {
      bodyId: "ifc4:" + guid,
      positions,
      indices,
      placement,
      edges,
      edgeSegmentIds,
      normals,
      triangleFaceIds,
    };
    result.push({ root, cache });
  }
  return result;
}
