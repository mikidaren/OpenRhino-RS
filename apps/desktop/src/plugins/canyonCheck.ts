import type { TriMeshData } from "../types/blueprint";
import { solveScene } from "./science";

export async function canyonCheck() {
  const walls = [-5, 5].map((x): TriMeshData => ({
    id: String(x), name: "Wall", layer: "Validation", color: [128,128,128],
    positions: [[x,-5000,0],[x,5000,0],[x,5000,10],[x,-5000,10]],
    indices: [0,1,2,0,2,3], normals: [], edges: [],
  }));
  const { factors, beam, hits } = await solveScene(walls, {
    classes: ["building","building"],
    probes: new Float32Array([0,0,0,0,0,1]), samples: 16384,
    rays: new Float32Array([0,0,1,2,0,0]),
    sun: { direction: new Float32Array([0,0,1]), dni: 900 },
  });
  const expected = Math.cos(Math.atan(2));
  const svf = factors?.[0] ?? NaN;
  if (!(Math.abs(svf - expected) <= 0.02 && beam?.[0] === 900 && hits?.[0] === 5)) {
    throw new Error(`SVF ${svf} / ${expected}, DNI ${beam?.[0]}, distance ${hits?.[0]}`);
  }
  return `Rust BVH · 10 m 等高街谷 SVF ${svf.toFixed(6)}（理论 ${expected.toFixed(6)}）· 正午 900 W/m² · 首交 5 m`;
}
