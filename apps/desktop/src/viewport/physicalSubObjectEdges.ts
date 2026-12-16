import { axisBox } from "../core/geometry/axisBox";
import { crossPt, dotPt, subPt } from "../core/geometry/math";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import type { TriMeshData } from "../types/blueprint";

type Point = [number, number, number];
export type PhysicalSubObjectEdge = {edge: readonly [number, number]; a: Point; b: Point};
const axes = [0, 1, 2], bits = [1, 2, 4], fanSize = 48;

function bounds(positions: readonly Point[]) {
  const lo = axes.map((k) => Math.min(...positions.map((p) => p[k])));
  const hi = axes.map((k) => Math.max(...positions.map((p) => p[k])));
  if (axes.some((k) => !Number.isFinite(hi[k] - lo[k]) || hi[k] === lo[k])) return null;
  const corners = positions.map((p) => {
    let mask = 0;
    for (const k of axes) {
      if (p[k] === hi[k]) mask |= 1 << k;
      else if (p[k] !== lo[k]) return -1; // A cap center, never an eligible endpoint.
    }
    return mask;
  });
  return new Set(corners.filter((k) => k >= 0)).size === 8 ? {lo, hi, corners} : null;
}

/** Proof only: complete four actual walls with two opposite hypothetical
 * lids to reuse the exact closed-box certificate. No synthetic edge leaves here. */
function certifyWalls(mesh: TriMeshData, corners: readonly number[], endAxis?: number): boolean {
  if (mesh.indices.length !== 24 || new Set(mesh.indices).size !== mesh.positions.length) return false;
  const vertex = Array.from({length:8}, (_, k) => corners.indexOf(k));
  if (vertex.includes(-1)) return false;
  const lid = (s: number, u: number, v: number, reverse: boolean) => {
    const [a, b, c, d] = [s, s | u, s | u | v, s | v].map((k) => vertex[k]);
    return reverse ? [a,c,b,a,d,c] : [a,b,c,a,c,d];
  };
  for (const axis of endAxis === undefined ? axes : [endAxis]) {
    const s=1<<axis, u=1<<((axis+1)%3), v=1<<((axis+2)%3);
    for (const reverse of [false,true]) {
      if (axisBox({...mesh,indices:[...mesh.indices,...lid(0,u,v,reverse),...lid(s,u,v,!reverse)]})) return true;
    }
  }
  return false;
}

/** A native closed rectangular extrusion has two true center fans and four
 * rectangles. An indexed diagonal or cap spoke is not an object edge. */
function certifyFans(mesh: TriMeshData, {lo,hi,corners}: NonNullable<ReturnType<typeof bounds>>): boolean {
  const {positions, indices} = mesh;
  const walls: number[] = [];
  const fans = new Map<string,{end:number;sides:Set<number>}>();
  const scale=Math.max(...positions.flat().map(Math.abs), ...hi.map((value,k)=>value-lo[k]));
  let capAxis: number | undefined;
  for (let i=0; i<indices.length; i+=3) {
    const tri=indices.slice(i,i+3), interior=tri.filter((k)=>corners[k]===-1);
    if (!interior.length) {walls.push(...tri);continue;}
    if (interior.length!==1) return false;
    const p=positions[interior[0]], axis=axes.find(k=>p[k]===lo[k] || p[k]===hi[k]);
    if (axis===undefined || (capAxis!==undefined && axis!==capAxis)) return false;
    capAxis=axis;
    const bit=1<<axis, end=p[axis]===hi[axis]?bit:0;
    const [a,b]=tri.filter(k=>k!==interior[0]).map(k=>corners[k]);
    if ((a&bit)!==end || (b&bit)!==end || !bits.includes(a^b)) return false;
    for (const k of axes) if (k!==axis) {
      const span=hi[k]-lo[k];
      if (Math.abs((p[k]-lo[k])-span/2)>Math.min(64*Number.EPSILON*scale,span*1e-9)) return false;
    }
    const key=p.join(","), side=Math.min(a,b)*8+Math.max(a,b);
    const fan=fans.get(key)??{end,sides:new Set<number>()};
    if (fan.sides.has(side)) return false;
    fan.sides.add(side); fans.set(key,fan);
  }
  if (capAxis===undefined || walls.length!==24 || fans.size!==2 ||
      new Set([...fans.values()].map(f=>f.end)).size!==2 || [...fans.values()].some(f=>f.sides.size!==4)) return false;
  const used=[...new Set(walls)], remap=new Map(used.map((j,i)=>[j,i]));
  return certifyWalls({...mesh, positions:used.map(j=>positions[j]), indices:walls.map(j=>remap.get(j)!)},
    used.map(j=>corners[j]),capAxis);
}

function certify(mesh: TriMeshData): number[] | null {
  const b=bounds(mesh.positions);
  if (!b) return null;
  if (mesh.indices.length===fanSize) return certifyFans(mesh,b)?b.corners:null;
  if (b.corners.includes(-1)) return null;
  return (mesh.indices.length===36?axisBox(mesh):certifyWalls(mesh,b.corners))?b.corners:null;
}

function unit(p: Point): Point | null {
  const l=Math.hypot(...p);
  return l>0 && Number.isFinite(l)?[p[0]/l,p[1]/l,p[2]/l]:null;
}

/** The shortest segment of a rectangular half-face is a side, not a diagonal.
 * Try this frame then re-certify the complete geometry, without editing source XYZ. */
function rotated(mesh: TriMeshData, pointKeys: readonly string[], hasFans: boolean): number[] | null {
  for (let seed=0; seed<(hasFans?mesh.indices.length:3);seed+=3) {
    const [a,b,c]=mesh.indices.slice(seed,seed+3).map(i=>mesh.positions[i]);
    const e=subPt(b,a),f=subPt(c,b),g=subPt(a,c), eUnit=unit(e),fUnit=unit(f);
    const u=unit([e,f,g].sort((p,q)=>Math.hypot(...p)-Math.hypot(...q))[0]);
    const w=eUnit&&fUnit?unit(crossPt(eUnit,fUnit)):null;
    const v=w&&u?unit(crossPt(w,u)):null;
    if (!u || !v || !w) continue;
    const local: Point[]=mesh.positions.map(p=>{const q=subPt(p,a);return [dotPt(q,u),dotPt(q,v),dotPt(q,w)];});
    const lo=axes.map(k=>Math.min(...local.map(p=>p[k]))),hi=axes.map(k=>Math.max(...local.map(p=>p[k])));
    const scale=Math.max(...mesh.positions.flat().map(Math.abs),...hi.map((h,k)=>h-lo[k]));
    const roundoff=64*Number.EPSILON*scale;
    // A thin planar projection must not obtain thickness from rounding.
    if (axes.some(k=>!Number.isFinite(hi[k]-lo[k]) || !(hi[k]-lo[k]>4*roundoff))) continue;
    let rejected=false;
    for (const k of axes) {
      const tolerance=Math.min(roundoff,(hi[k]-lo[k])*1e-9);
      for (const p of local) {
        if (p[k]-lo[k]<=tolerance) p[k]=lo[k];
        else if (hi[k]-p[k]<=tolerance) p[k]=hi[k];
        else if (!hasFans) rejected=true;
      }
    }
    if (rejected) continue;
    const corners=certify({...mesh,positions:local});
    if (!corners) continue;
    const sourceByPoint=new Map<string,string>();
    for (let i=0;i<local.length;i++) {
      const key=local[i].join(","), previous=sourceByPoint.get(key);
      if (previous!==undefined && previous!==pointKeys[i]) {rejected=true;break;}
      sourceByPoint.set(key,pointKeys[i]);
    }
    if (!rejected) return corners;
  }
  return null;
}

/** Certified ordinary Box/open rectangular sides/native center-fan extrusion.
 * Return exactly the original indexed side, sorted and deduplicated by exact
 * physical corner, plus original coordinates before any viewport anchoring. */
export function physicalSubObjectEdges(mesh: TriMeshData): readonly PhysicalSubObjectEdge[] {
  const {positions,indices}=mesh;
  if (mesh.bakeSource || mesh.vertexColors || mesh.heatmapMeta ||
      ![24,36,fanSize].includes(indices.length) || positions.length<8 || positions.length>indices.length ||
      positions.some(p=>!p || p.length!==3 || !p.every(Number.isFinite)) ||
      indices.some(i=>!Number.isInteger(i) || i<0 || i>=positions.length)) return [];
  const hasFans=indices.length===fanSize, keys=positions.map(p=>p.join(","));
  if (new Set(keys).size!==(hasFans?10:8) ||
      (hasFans && (new Set(indices).size!==positions.length || !hasClosedTriangleShell(mesh)))) return [];
  const corners=certify(mesh)??rotated(mesh,keys,hasFans);
  if (!corners) return [];
  const edges=new Map<number,PhysicalSubObjectEdge>();
  for (let i=0;i<indices.length;i+=3) for (let j=0;j<3;j++) {
    const pair=[indices[i+j],indices[i+((j+1)%3)]];
    const a=Math.min(...pair),b=Math.max(...pair),x=corners[a],y=corners[b];
    if (x<0 || y<0 || !bits.includes(x^y)) continue;
    const key=Math.min(x,y)*8+Math.max(x,y),old=edges.get(key);
    if (!old || a<old.edge[0] || (a===old.edge[0] && b<old.edge[1]))
      edges.set(key,{edge:[a,b],a:[...positions[a]],b:[...positions[b]]});
  }
  return edges.size===12?[...edges.values()].sort((a,b)=>a.edge[0]-b.edge[0] || a.edge[1]-b.edge[1]):[];
}
