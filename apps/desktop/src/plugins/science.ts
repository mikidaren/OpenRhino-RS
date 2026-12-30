import type { TriMeshData } from "../types/blueprint";

export type SurfaceClass = "vegetation" | "building" | "ground";
const codes = { vegetation: 1, building: 2, ground: 3 } as const;

export interface ScienceQuery {
  /** One explicit class per mesh, in snapshot order. */
  classes: readonly SurfaceClass[];
  /** Rows of [x,y,z,nx,ny,nz] in metres, Z up. */
  probes?: Float32Array;
  samples?: number;
  sun?: { direction: Float32Array; dni: number };
  /** Rows of [origin xyz, direction xyz]. */
  rays?: Float32Array;
}

export interface ScienceResult {
  /** Sky, vegetation, building, ground in projected hemisphere then uniform sphere. */
  factors?: Float64Array;
  /** Direct beam W/m², in probe order. */
  beam?: Float64Array;
  /** Distance (m), source triangle, facing normal xyz. Distance -1 means miss. */
  hits?: Float64Array;
  /** Source triangle to snapshot mesh index. */
  owners: Uint32Array;
}

export function packTriangles(meshes: readonly TriMeshData[], classes: readonly SurfaceClass[]) {
  if (classes.length !== meshes.length) throw new Error("One surface class per mesh required");
  const count = meshes.reduce((n, mesh) => n + mesh.indices.length, 0);
  const vertices = new Float32Array(count * 12);
  const labels = new Uint8Array(count / 3);
  const owners = new Uint32Array(count / 3);
  let offset = 0;
  meshes.forEach(({ positions, indices, id }, meshIndex) => {
    const code = codes[classes[meshIndex]];
    if (!Number.isInteger(code) || indices.length % 3) throw new Error("Invalid triangle mesh: " + id);
    for (let i = 0; i < indices.length; i += 3) {
      const points = [positions[indices[i]], positions[indices[i + 1]], positions[indices[i + 2]]];
      if (points.some(p => p?.length !== 3 || !p.every(v => Number.isFinite(Math.fround(v))))) {
        throw new Error("Invalid triangle coordinates: " + id);
      }
      const [a,b,c] = points;
      const ux=b[0]-a[0], uy=b[1]-a[1], uz=b[2]-a[2];
      const vx=c[0]-a[0], vy=c[1]-a[1], vz=c[2]-a[2];
      const x=uy*vz-uz*vy, y=uz*vx-ux*vz, z=ux*vy-uy*vx;
      const length=Math.hypot(x,y,z) || 1;
      labels[offset / 36] = code;
      owners[offset / 36] = meshIndex;
      for (const p of points) {
        vertices.set(p,offset);
        vertices[offset+3]=x/length;
        vertices[offset+4]=y/length;
        vertices[offset+5]=z/length;
        vertices[offset+9]=1;
        offset+=12;
      }
    }
  });
  return { vertices, labels, owners };
}

export interface ScienceJob {
  url: string;
  vertices: Float32Array;
  labels: Uint8Array;
  query: Omit<ScienceQuery, "classes">;
}

export async function solveScene(meshes: readonly TriMeshData[], { classes, ...query }: ScienceQuery): Promise<ScienceResult> {
  if (query.samples !== undefined && (!Number.isInteger(query.samples) || query.samples < 1 || query.samples > 0xffffffff))
    throw new Error("Invalid hemisphere sample count");
  if ((query.samples || query.sun) && !query.probes?.length) throw new Error("Missing probes");
  if (!query.rays?.length && !query.samples && !query.sun) throw new Error("Empty BVH query");
  const { vertices, labels, owners } = packTriangles(meshes, classes);
  const url = new URL(import.meta.env.BASE_URL + "tomo-render/tomo_render.js", document.baseURI).href;
  const worker = new Worker(new URL("./science.worker.ts", import.meta.url), { type: "module" });
  try {
    return await new Promise<ScienceResult>((resolve, reject) => {
      worker.onerror = e => reject(new Error(e.message));
      worker.onmessageerror = () => reject(new Error("Invalid BVH worker response"));
      worker.onmessage = ({ data }) => data.error !== undefined
        ? reject(new Error(data.error)) : resolve({ ...data, owners });
      worker.postMessage({ url, vertices, labels, query } satisfies ScienceJob, [vertices.buffer, labels.buffer]);
    });
  } finally {
    worker.terminate();
  }
}
