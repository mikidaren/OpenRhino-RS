import type { Vec3 } from "../../types/blueprint";
import { addPt, crossPt, emptyMeshData, lengthPt, scalePt, subPt, type Pt } from "./math";
import { addEdge, addQuad } from "./meshBuilders";
import { triangleMetrics } from "./triangleMetrics";
import { partitionRectangleInset } from "./rectangleInset";

type Pair = readonly [number, number];
export type RectangleInsetHit = { kind: "ring" | "center" } | { kind: "wall"; edgeOrdinal: number };

/** Transient view of a single rectangular owner; caller owns all durable IDs
 * and must use this per-triangle address for known partition owners rather than
 * infer semantic boundaries by flood-filling coplanar display triangles. */
export function rectangleInsetGeometry(points: readonly Vec3[], inset: number, height=0) {
  const partition = partitionRectangleInset(points, inset);
  if (!partition || !Number.isFinite(height)) return null;
  const { outer, inner, ring } = partition;
  const normal = crossPt(subPt(outer[1],outer[0]),subPt(outer[3],outer[0]));
  const magnitude = lengthPt(normal);
  if (!(magnitude > 0 && Number.isFinite(magnitude))) return null;
  const direction = scalePt(normal,1/magnitude);
  const lifted = height === 0 ? inner : inner.map(p=>addPt(p,scalePt(direction,height))) as [Pt,Pt,Pt,Pt];
  // The published vertex buffers must remain finite after GPU float conversion.
  if (![...outer,...inner,...lifted].every(p=>p.every(x=>Number.isFinite(Math.fround(x))))) return null;
  if (height !== 0) {
    const eps = 64*Number.EPSILON*Math.max(1,...outer.flat().map(Math.abs),...lifted.flat().map(Math.abs));
    if (!(Math.abs(height)>Math.max(1e-9,4*eps))) return null;
  }
  const buffers = emptyMeshData();
  const quad = (points: readonly [Pt,Pt,Pt,Pt]): Pair | undefined => {
    // addQuad uses a fallback normal for an overflowing cross length; reject instead.
    const [a,b,c,d]=points;
    for (const [p,q] of [[b,c],[c,d]]) {
      const twiceArea=lengthPt(crossPt(subPt(p,a),subPt(q,a)));
      if (!(Number.isFinite(twiceArea) && twiceArea >= 1e-12)) return;
    }
    const index = buffers.indices.length/3;
    addQuad(buffers,...points);
    return buffers.indices.length/3 === index+2 ? [index,index+1] : undefined;
  };
  const ringTriangles: number[] = [];
  for(const tile of ring) {
    const pair = quad(tile);
    if (!pair) return null;
    ringTriangles.push(...pair);
  }
  const center = quad(lifted);
  if (!center) return null;
  const wallTriangles: Pair[] = [];
  for(let i=0;i<4;i++) {
    const j=(i+1)%4;
    addEdge(buffers,outer[i],outer[j]);
    addEdge(buffers,inner[i],inner[j]);
    if (height !== 0) {
      // Both seams pair oppositely: ring-j→i with wall-i→j; wall-top-j→i with center-i→j.
      const wall=quad([inner[i],inner[j],lifted[j],lifted[i]]);
      if(!wall) return null;
      wallTriangles.push(wall);
      addEdge(buffers,lifted[i],lifted[j]);
      addEdge(buffers,inner[i],lifted[i]);
    }
  }
  const walls: readonly Pair[] = wallTriangles;
  const triangleRegions={ring:ringTriangles,center,walls};
  const {positions,normals,indices,edges}=buffers;
  const {surfaceArea,signedVolume}=triangleMetrics(positions,indices);
  if (!(surfaceArea>0 && Number.isFinite(surfaceArea) && Number.isFinite(signedVolume))) return null;
  function hit(triangle: number): RectangleInsetHit | undefined {
    if (!Number.isInteger(triangle)) return;
    if (triangleRegions.center.includes(triangle)) return {kind:"center"};
    if (ringTriangles.includes(triangle)) return {kind:"ring"};
    const edgeOrdinal=walls.findIndex(([a,b])=>a===triangle || b===triangle);
    if (edgeOrdinal>=0) return {kind:"wall",edgeOrdinal};
  }
  return { positions,normals,indices,edges,triangleRegions,hit,centerBoundary:lifted };
}
