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
export function guidOf(id: string) {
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
// Project shared definition leaves into one temporary measurement cache per
// logical root. Authoring and exchange keep their original native identities.
export function mappedItems(
  graph: Graph,
  labels: ReadonlyMap<string, unknown>,
) {
  const views = new Map(
    graph.definitionViews.map((v) => [v.objectId, v.cache]),
  );
  const instances = new Map(graph.instances.map((i) => [i.id, i]));
  const defs = new Map(graph.definitions.map((d) => [d.id, d.members]));
  return graph.instances.flatMap((root) => {
    const guid = guidOf(root.id);
    if (root.owner.kind !== "model" || !labels.has(guid)) return [];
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
    function visit(node: typeof root, parent: Matrix4, depth: number) {
      if (depth >= 64 || ++steps > 32768) return;
      const transform = parent
        .clone()
        .multiply(
          new Matrix4().fromArray(node.metre_transform.flat()).transpose(),
        );
      for (const id of defs.get(node.definition) ?? []) {
        const next = instances.get(id);
        if (next) {
          visit(next, transform, depth + 1);
          continue;
        }
        const c = views.get(id);
        if (!c || !("bodyId" in c)) continue;
        const { origin: o, x_axis: x, y_axis: y, normal: z } = c.placement;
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
        const offset = positions.length;
        for (const p of c.positions)
          positions.push(new Vector3(...p).applyMatrix4(t).toArray());
        for (const n of c.normals)
          normals.push(new Vector3(...n).transformDirection(t).toArray());
        for (const p of c.edges)
          edges.push(new Vector3(...p).applyMatrix4(t).toArray());
        for (const k of c.indices) indices.push(k + offset);
        for (const id of c.triangleFaceIds) triangleFaceIds.push(id);
        for (const id of c.edgeSegmentIds) edgeSegmentIds.push(id);
      }
    }
    visit(root, new Matrix4(), 0);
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
    return [{ root, cache }];
  });
}
