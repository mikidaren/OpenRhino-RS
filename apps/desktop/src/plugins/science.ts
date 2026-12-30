import { isTauri } from "@tauri-apps/api/core";
import type { TriMeshData } from "../types/blueprint";

export type SurfaceClass = "vegetation" | "building" | "ground";
export const codes = { vegetation: 1, building: 2, ground: 3 } as const;

export interface SolarSchedule {
  /** Consecutive [sun x, y, z, DNI W/m²] midpoint samples. */
  weather: Float32Array;
  stepsPerHour: number;
  groupHours: number;
}

export interface RadiationInput {
  /** Sun xyz, DNI, DHI, sky °C, lower boundary °C, body absorptivity and emissivity. */
  environment: Float32Array;
  /** [albedo, emissivity, °C] per mesh then vegetation/building/ground asset defaults.
   * At the worker boundary these are expanded per definition triangle. */
  surfaces: Float32Array;
}

export function packRadiation(owners: Uint32Array, labels: Uint8Array, input: RadiationInput): RadiationInput {
  if (!input || !input.surfaces || input.surfaces.length < 9 || input.surfaces.length % 3 !== 0) {
    throw new Error("Missing surface calibration");
  }
  const surfaces = new Float32Array(owners.length * 3);
  const count = input.surfaces.length / 3 - 3;
  owners.forEach((owner, i) => {
    const label = labels[i];
    const idx = owner === 0xffffffff ? (label >= 1 && label <= 3 ? count + label - 1 : -1) : owner;
    if (idx < 0 || idx >= count + 3) throw new Error("Missing surface calibration");
    surfaces.set(input.surfaces.subarray(3*idx, 3*idx+3), 3*i);
  });
  return { environment: input.environment, surfaces };
}

export interface ScienceQuery {
  radiation?: RadiationInput;
  schedule?: SolarSchedule;
  /** One explicit class per mesh, in snapshot order. */
  classes: readonly SurfaceClass[];
  /** Opt into visible TOMO Asset instances, classified by document layer. */
  assetLayers?: { vegetation: string; ground: string };
  /** Rows of [x,y,z,nx,ny,nz] in metres, Z up. */
  probes?: Float32Array;
  samples?: number;
  sun?: { direction: Float32Array; dni: number };
  /** Rows of [origin xyz, direction xyz]. */
  rays?: Float32Array;
}

export interface ScienceResult {
  /** Six [direct, diffuse, reflected, longwave] planes and MRT per probe. */
  radiation?: Float64Array;
  /** Probe-major [sunshine hours, direct kWh/m²] pairs by reporting interval. */
  solar?: Float64Array;
  /** Sky, vegetation, building, ground in projected hemisphere then uniform sphere. */
  factors?: Float64Array;
  /** Direct beam W/m², in probe order. */
  beam?: Float64Array;
  /** Distance (m), source triangle, facing normal xyz. Distance -1 means miss. */
  hits?: Float64Array;
  assets?: { instances: number; sourceFaces: number; placedFaces: number; masked: boolean };
  /** Source triangle to snapshot mesh index. 0xffffffff denotes an asset. */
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
    const key = classes[meshIndex];
    const code = Object.prototype.hasOwnProperty.call(codes, key) ? codes[key] : NaN;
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
  placements?: Float32Array;
  mask?: { tiles: Float32Array; maps: Uint8Array; assetBase: number };
}

export type SceneSolver = (meshes: readonly TriMeshData[], query: ScienceQuery) => Promise<ScienceResult>;

export async function solveScene(
  meshes: readonly TriMeshData[], { classes, ...query }: ScienceQuery, source?: import("./scene").SceneSource,
): Promise<ScienceResult> {
  if (query.samples !== undefined && (!Number.isInteger(query.samples) || query.samples < 1 || query.samples > 0xffffffff))
    throw new Error("Invalid hemisphere sample count");
  if (query.radiation && (query.schedule || !query.samples || query.samples < 8
    || query.radiation.surfaces.length !== (meshes.length + 3) * 3)) throw new Error("Invalid radiant query");
  if (query.schedule) {
    const { stepsPerHour, groupHours, weather } = query.schedule;
    if (![stepsPerHour, groupHours].every(n => Number.isInteger(n) && n >= 1 && n <= 0xffffffff)
      || !weather.length || weather.length % (4 * stepsPerHour * groupHours)) throw new Error("Incomplete solar schedule");
  }
  if ((query.samples || query.sun || query.schedule) && !query.probes?.length) throw new Error("Missing probes");
  if (!query.rays?.length && !query.samples && !query.sun && !query.schedule) throw new Error("Empty BVH query");
  const ordinary = packTriangles(meshes, classes);
  const packed = source?.assets?.instances.length && query.assetLayers
    ? await (await import("./scienceAssets")).appendAssets(ordinary, source, query.assetLayers)
    : { ...ordinary, placements: undefined, mask: undefined, assets: undefined };
  const { vertices, labels, owners, placements, mask, assets } = packed;
  if (query.radiation) query.radiation = packRadiation(owners, labels, query.radiation);
  if (isTauri()) {
    const { nativeScience } = await import("./nativeScience");
    const result = await nativeScience({ vertices, labels, placements, mask, query });
    return { ...result, owners, assets };
  }
  const url = new URL(import.meta.env.BASE_URL + "tomo-render/tomo_render.js", document.baseURI).href;
  const worker = new Worker(new URL("./science.worker.ts", import.meta.url), { type: "module" });
  try {
    return await new Promise<ScienceResult>((resolve, reject) => {
      worker.onerror = e => reject(new Error(e.message));
      worker.onmessageerror = () => reject(new Error("Invalid BVH worker response"));
      worker.onmessage = ({ data }) => {
        if (!data || typeof data !== "object") {
          reject(new Error("Invalid BVH worker response"));
          return;
        }
        if (data.error !== undefined) reject(new Error(data.error));
        else resolve({ ...data, owners, assets });
      };
      const transferSet = new Set<Transferable>([vertices.buffer, labels.buffer]);
      if (query.radiation) transferSet.add(query.radiation.surfaces.buffer);
      if (placements) transferSet.add(placements.buffer);
      if (mask) {
        transferSet.add(mask.tiles.buffer);
        transferSet.add(mask.maps.buffer);
      }
      worker.postMessage({ url, vertices, labels, query, placements, mask } satisfies ScienceJob, [...transferSet]);
    });
  } finally {
    worker.terminate();
  }
}
