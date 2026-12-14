import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import type { Pt } from "./math";
import { extrudeCurveMesh } from "./meshBuilders";

/** Only the native ExtrudeCrv layout: two wall triangles per segment,
 * then paired cap triangles. Replay the simple-ring builder at unit height
 * to prove both caps and every vertical rectangle, never to replace the mesh.
 * Exact XY and layer matches only; no welding, name or bounds heuristic. */
export function preparePushPullPrism(mesh: TriMeshData, sub: SubObjectSelection): ((distance:number) => TriMeshData) | null {
  const { positions, indices, edges } = mesh;
  if (sub.kind !== "face" || sub.normal[0] !== 0 || sub.normal[1] !== 0 ||
      positions.length < 24 || positions.length % 6 || positions.length > 12 * 2048 ||
      indices.length !== positions.length ||
      indices.some((v,i) => v !== i)) return null;

  const base = positions[0][2], end = positions[2][2];
  if (base === end) return null;
  let wallEnd = 0;
  while (wallEnd < positions.length && positions[wallEnd][2] !== positions[wallEnd+2][2]) {
    wallEnd += 6;
  }
  // An n-gon contributes 6n wall vertices, then 6n (center fan) or 6(n-2) cap vertices.
  if (wallEnd < 18 || wallEnd > 6 * 2048 ||
      ![2 * wallEnd, 2 * wallEnd - 12].includes(positions.length)) return null;
  const points = [];
  for (let i=0; i<wallEnd; i+=6) points.push({x:positions[i][0],y:positions[i][1],z:0});
  const dir = Math.sign(end - base);
  const proof = extrudeCurveMesh({kind:"Polyline",closed:true,points}, {x:0,y:0,z:dir}, true);
  const matches = (actual: Pt[], expected: Pt[]) => actual.length === expected.length &&
    expected.every(([x,y,z],i) => actual[i][0] === x && actual[i][1] === y && actual[i][2] === (z === 0 ? base : end));
  if (!matches(positions,proof.positions) || !matches(edges,proof.edges) || !hasClosedTriangleShell(mesh)) return null;

  const sign = Math.sign(sub.normal[2]);
  const level = sign === dir ? end : base;
  const selected = new Set(sub.triangleIndices);
  if (sub.meshId !== mesh.id || !sign || selected.size !== (positions.length - wallEnd)/6 ||
      [...selected].some(i => !Number.isInteger(i) || i*3 < wallEnd || positions[i*3]?.[2] !== level)) {
    throw new Error("Select one complete extrusion cap again.");
  }
  return (distance) => {
    const moved = level + sign * distance;
    const opposite = level === end ? base : end;
    if (!Number.isFinite(moved) || moved === level || sign * (moved - opposite) <= Math.abs(end - base)*1e-12) {
      throw new Error("Choose a shorter distance that stays clear of the opposite cap.");
    }
    const move = ([x,y,z]:Pt):Pt => [x,y,z === level ? moved : z];
    const next = { ...mesh, positions:positions.map(move), edges:edges.map(move) };
    if (!hasClosedTriangleShell(next)) throw new Error("The extrusion would collapse.");
    return next;
  };
}
