import type { Native3dmPlan } from "./nativeExchange";
import type { Pt } from "./math";

type Batch = Exclude<Native3dmPlan,{ status:"empty" }>;

function guardStatus(plan: Pick<Batch,"status"|"skipped">) {
  if (!Array.isArray(plan.skipped) || !(plan.status === "complete" && !plan.skipped.length ||
      plan.status === "partial" && plan.skipped.length && plan.skipped.every(row=>row?.safeToOmit === true)))
    throw Error("Incomplete import");
}

// Private worker wire format only. Preserve every field outside the four
// large arrays. Two backing stores avoid a transfer per object or edge.
export function packNative(plan: Batch) {
  guardStatus(plan);
  const source = plan.candidate.meshes;
  const xyz = new Float64Array(3 * source.reduce((n,m) => n+m.positions.length+m.normals.length+m.edges.length, 0));
  const triangles = new Uint32Array(source.reduce((n,m) => n+m.indices.length, 0));
  let p = 0, t = 0;
  function points(list: Pt[]) {
    const start = p;
    for (const v of list) {
      xyz[p++] = v[0]; xyz[p++] = v[1]; xyz[p++] = v[2];
    }
    return xyz.subarray(start,p);
  }
  const meshes = source.map(({positions,normals,edges,indices,...meta}) => {
    // readCompleteNative3dm already bounds every index by the 250k vertex budget.
    const start = t;
    triangles.set(indices,t);
    t += indices.length;
    return { ...meta, positions:points(positions), normals:points(normals), edges:points(edges),
      indices:triangles.subarray(start,t) };
  });
  return { plan:{...plan,candidate:{...plan.candidate,meshes}}, transfer:[xyz.buffer,triangles.buffer] };
}

export function unpackNative(plan: ReturnType<typeof packNative>["plan"]): Batch {
  guardStatus(plan);
  if (!Array.isArray(plan.candidate.curves)) throw Error("Incomplete import");
  function points(a: Float64Array): Pt[] {
    if (!(a instanceof Float64Array) || a.length % 3) throw Error("Invalid mesh buffer");
    const out: Pt[] = [];
    for (let i=0; i<a.length; i+=3) {
      const x=a[i], y=a[i+1], z=a[i+2];
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) throw Error("Invalid mesh coordinate");
      out.push([x,y,z]);
    }
    return out;
  }
  const meshes = plan.candidate.meshes.map(({positions,normals,edges,indices,...meta}) => {
    if (!(indices instanceof Uint32Array) || !indices.length || indices.length % 3 ||
        !positions.length || !edges.length || normals.length !== positions.length || edges.length % 6) throw Error("Invalid mesh buffer");
    const ids: number[] = [];
    for (const i of indices) {
      if (i >= positions.length / 3) throw Error("Invalid mesh index");
      ids.push(i);
    }
    return { ...meta, positions:points(positions), normals:points(normals), edges:points(edges), indices:ids };
  });
  return {...plan,candidate:{...plan.candidate,meshes}};
}
