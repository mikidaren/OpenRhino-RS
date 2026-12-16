import type { Pt } from "../core/geometry/math";
import { extrudePlanarSurface } from "../core/geometry/extrudePlanarSurface";
import { partitionRectangleInset } from "../core/geometry/rectangleInset";
import { rectangleInsetGeometry } from "../core/geometry/rectangleInsetPull";
import { makeRectangleSurface } from "../core/geometry/rectangleSurface";
import type { RectangleDividerSource } from "../core/geometry/rectangleDivider";
import { buildRectangleDividerDisplay, type SketchRectangleDivider } from "../core/geometry/rectangleDividerDisplay";
import type { TriMeshData } from "../types/blueprint";

const FLAT_FORMAT = "tomo.sketch-rectangles/1";
const LIFT_FORMAT = "tomo.sketch-rectangles/2";
const DIVIDER_FORMAT = "tomo.sketch-rectangles/3";
const MAX_OWNERS = 256;
// Metres. Covers large survey coordinates without overflowing area arithmetic.
// Rectangle/partition certificates still enforce local precision.
const MAX_COORDINATE = 1e9;
type Four<T> = readonly [T, T, T, T];
type Point = Readonly<Pt>;
type Boundary = Readonly<{ corners: Four<Point>; edgeIds: Four<string> }>;
type Region = Readonly<{ regionId: string; boundary: Boundary }>;
type Inset = Region & Readonly<{ distance: number }>;
type Lift = Readonly<{
  height: number;
  top: Boundary;
  wallRegionIds: Four<string>;
  riserEdgeIds: Four<string>;
}>;
export type SketchRectangleOwner = Readonly<{
  meshId: string;
  outer: Region;
  inset?: Inset;
  lift?: Lift;
  divider?: SketchRectangleDivider;
}>;
export type SketchRectangleOwners = readonly SketchRectangleOwner[];
export const NO_SKETCH_RECTANGLE_OWNERS: SketchRectangleOwners = Object.freeze([]);
const verified = new WeakSet<SketchRectangleOwners>([NO_SKETCH_RECTANGLE_OWNERS]);
type ExpectedDisplay = Pick<TriMeshData,"positions"|"indices"|"normals"|"edges"> &
  { triangleRegionIds: string[] };
// Keep only a tiny derived pick table; the store has the sole display mesh.
const triangleRegions = new WeakMap<SketchRectangleOwner, readonly string[]>();
const boundDisplays = new WeakMap<SketchRectangleOwner, WeakSet<TriMeshData>>();

const invalid = () => { throw Error("Invalid SketchUp rectangle ownership archive."); };
const own=(object:object,key:string)=>Object.prototype.hasOwnProperty.call(object,key);
// JSON has one zero; signed zero is not a distinct position or direction.
const zero=(x:number)=>x===0 ? 0 : x;
function record(value: unknown, keys: readonly string[], optional: readonly string[] = []) {
  if (!value || typeof value !== "object" || Array.isArray(value)) return invalid();
  const raw = value as Record<string,unknown>;
  if (!keys.every(k=>own(raw,k)) ||
      Object.keys(raw).some(k=>!keys.includes(k) && !optional.includes(k))) return invalid();
  return raw;
}
function four<T>(value: unknown, read: (item:unknown)=>T): Four<T> {
  if (!Array.isArray(value) || value.length!==4) return invalid();
  return Object.freeze([read(value[0]),read(value[1]),read(value[2]),read(value[3])]);
}
function pair<T>(value:unknown,read:(item:unknown)=>T):readonly [T,T] {
  if(!Array.isArray(value)||value.length!==2)return invalid();
  return Object.freeze([read(value[0]),read(value[1])]);
}
function point(value: unknown): Point {
  if (!Array.isArray(value) || value.length!==3) return invalid();
  const coords = [value[0],value[1],value[2]];
  if (!coords.every(x=>typeof x==="number" && Number.isFinite(x) && Math.abs(x)<=MAX_COORDINATE))
    return invalid();
  return Object.freeze((coords as Pt).map(zero) as Pt);
}
function boundary(value:unknown,id:(v:unknown)=>string):Boundary {
  const b=record(value,["corners","edgeIds"]);
  return Object.freeze({corners:four(b.corners,point),edgeIds:four(b.edgeIds,id)});
}
function region(value: unknown,id:(v:unknown)=>string,distance=false):Region {
  const raw=record(value,distance?["regionId","boundary","distance"]:["regionId","boundary"]);
  return Object.freeze({regionId:id(raw.regionId),boundary:boundary(raw.boundary,id)});
}
function readDivider(value:unknown,outer:Region,id:(v:unknown)=>string):SketchRectangleDivider {
  const d=record(value,["anchors","cornerIds","ids","step","heights"]);
  const anchors=pair(d.anchors,value=>{
    const a=record(value,["edgeId","t","point"]);
    if(typeof a.edgeId!=="string"||typeof a.t!=="number")return invalid();
    return Object.freeze({edgeId:a.edgeId,t:a.t,point:point(a.point)});
  });
  // References are existing outer-edge IDs, not a second allocation. Their
  // canonical order keeps the two semantic owners independent of pencil direction.
  const [a,b]=anchors.map(anchor=>outer.boundary.edgeIds.indexOf(anchor.edgeId));
  if(a<0||b-a!==2)return invalid();
  const ids=record(d.ids,["newVertices","splitEdges","dividerEdge","newRegions"]);
  const step=record(d.step,["regionId","farSeamEdgeId","riserEdgeIds"]);
  const height=(x:unknown)=>typeof x==="number"&&Number.isFinite(x)&&Math.abs(x)<=MAX_COORDINATE?zero(x):invalid();
  return Object.freeze({anchors,cornerIds:four(d.cornerIds,id),heights:pair(d.heights,height),
    ids:Object.freeze({newVertices:pair(ids.newVertices,id),splitEdges:pair(ids.splitEdges,item=>pair(item,id)),
      dividerEdge:id(ids.dividerEdge),newRegions:pair(ids.newRegions,id)}),
    step:Object.freeze({regionId:id(step.regionId),farSeamEdgeId:id(step.farSeamEdgeId),riserEdgeIds:pair(step.riserEdgeIds,id)}),
  });
}
function equalArray<T>(a:readonly T[],b:readonly T[]) {
  return Array.isArray(a) && a.length===b.length && b.every((v,i)=>v===a[i]);
}
function equalPoints(a:readonly Point[],b:readonly Point[]) {
  return Array.isArray(a) && a.length===b.length && b.every((p,i)=>equalArray(a[i]!,p));
}
function sameBoundary(a:Boundary,b:Boundary) {
  return equalPoints(a.corners,b.corners) && equalArray(a.edgeIds,b.edgeIds);
}
function sameRegion(a:Region,b:Region) {
  return a.regionId===b.regionId && sameBoundary(a.boundary,b.boundary);
}
function sameInset(a?:Inset,b?:Inset) {
  return a && b ? a.distance===b.distance && sameRegion(a,b) : !a && !b;
}
function sameLift(a?:Lift,b?:Lift) {
  return a && b ? a.height===b.height && sameBoundary(a.top,b.top) &&
    equalArray(a.wallRegionIds,b.wallRegionIds) && equalArray(a.riserEdgeIds,b.riserEdgeIds) : !a && !b;
}
function sameDividerTopology(a:SketchRectangleDivider,b:SketchRectangleDivider) {
  // Both sides are canonical, strictly decoded DTOs. Leave only per-face
  // height out of the topology comparison, never an anchor or a seam ID.
  const {heights:_a,...l}=a,{heights:_b,...r}=b;
  return JSON.stringify(l)===JSON.stringify(r);
}
function sameDivider(a?:SketchRectangleDivider,b?:SketchRectangleDivider) {
  return a&&b ? sameDividerTopology(a,b)&&equalArray(a.heights,b.heights) : !a&&!b;
}
function sameOwner(a:SketchRectangleOwner,b:SketchRectangleOwner) {
  return a===b || (a.meshId===b.meshId && sameRegion(a.outer,b.outer) && sameInset(a.inset,b.inset) &&
    sameLift(a.lift,b.lift) && sameDivider(a.divider,b.divider));
}
function dividerDisplay(owner:SketchRectangleOwner,divider:SketchRectangleDivider) {
  const corners=owner.outer.boundary.corners.map(p=>[...p] as Pt) as unknown as RectangleDividerSource["corners"];
  return buildRectangleDividerDisplay({kind:"native-rectangle",ownerId:owner.meshId,regionId:owner.outer.regionId,
    corners,cornerIds:divider.cornerIds,outerEdgeIds:owner.outer.boundary.edgeIds},divider,MAX_COORDINATE)??invalid();
}

function expected(owner: SketchRectangleOwner): ExpectedDisplay {
  if(owner.divider)return dividerDisplay(owner,owner.divider);
  const pts = owner.outer.boundary.corners.map(([x,y,z])=>({x,y,z}));
  if (!owner.inset) {
    const mesh=makeRectangleSurface(pts);
    if (!mesh || mesh.indices.length!==6) return invalid();
    return {...mesh,triangleRegionIds:[owner.outer.regionId,owner.outer.regionId]};
  }
  const {distance,regionId}=owner.inset;
  const partition=partitionRectangleInset(pts,distance);
  if (!partition || !equalPoints(partition.inner,owner.inset.boundary.corners)) return invalid();
  const lift=owner.lift;
  const geometry=rectangleInsetGeometry(pts,distance,lift?.height ?? 0);
  if (!geometry || geometry.indices.length!==(lift ? 54 : 30) ||
      geometry.triangleRegions.walls.length!==(lift ? 4 : 0) ||
      (lift && !equalPoints(geometry.centerBoundary,lift.top.corners))) return invalid();
  const {positions,normals,indices,edges}=geometry;
  const triangleRegionIds=Array.from({length:indices.length/3},(_,i)=>{
    const face=geometry.hit(i);
    if (face?.kind==="center") return regionId;
    if (face?.kind==="ring") return owner.outer.regionId;
    if (face?.kind==="wall" && lift) return lift.wallRegionIds[face.edgeOrdinal]!;
    return invalid();
  });
  return {positions,normals,indices,edges,triangleRegionIds};
}

/** The prototype-owned member of a future project envelope. No old file reader
 * silently adds it; the host must authorize the format before setting the store. */
export function decodeSketchRectangleOwners(value:unknown): SketchRectangleOwners {
  const raw=record(value,["format","owners"]);
  const canDivide=raw.format===DIVIDER_FORMAT;
  const canLift=canDivide||raw.format===LIFT_FORMAT;
  if ((!canLift && raw.format!==FLAT_FORMAT) || !Array.isArray(raw.owners) || raw.owners.length>MAX_OWNERS) return invalid();
  const ids=new Set<string>();
  function id(v:unknown) {
    if (typeof v!=="string" || !/^[A-Za-z0-9][A-Za-z0-9_:./-]{0,95}$/.test(v) || ids.has(v)) return invalid();
    ids.add(v);
    return v;
  }
  const owners:SketchRectangleOwner[]=[];
  for(const data of raw.owners) {
    const a=record(data,["meshId","outer"],canDivide ? ["inset","lift","divider"] : canLift ? ["inset","lift"] : ["inset"]);
    const base={meshId:id(a.meshId),outer:region(a.outer,id)};
    let inset:Inset|undefined, lift:Lift|undefined;
    if (own(a,"inset")) {
      const insetRegion=region(a.inset,id,true);
      const distance=(a.inset as Record<string,unknown>).distance;
      if (typeof distance!=="number" || !(distance>0 && distance<=MAX_COORDINATE)) return invalid();
      inset=Object.freeze({...insetRegion,distance});
    }
    if (own(a,"lift")) {
      const l=record(a.lift,["height","top","wallRegionIds","riserEdgeIds"]);
      if (!inset || typeof l.height!=="number" || !(Math.abs(l.height)>0 && Math.abs(l.height)<=MAX_COORDINATE)) return invalid();
      lift=Object.freeze({height:l.height,top:boundary(l.top,id),wallRegionIds:four(l.wallRegionIds,id),riserEdgeIds:four(l.riserEdgeIds,id)});
    }
    const divider=own(a,"divider") ? readDivider(a.divider,base.outer,id) : undefined;
    if(divider&&(inset||lift))return invalid();
    const owner:SketchRectangleOwner=Object.freeze({...base,...(inset?{inset}:{}),...(lift?{lift}:{}),...(divider?{divider}:{})});
    triangleRegions.set(owner,Object.freeze(expected(owner).triangleRegionIds));
    owners.push(owner);
  }
  if(raw.format!==sketchRectangleOwnerFormat(owners))return invalid();
  if (!owners.length) return NO_SKETCH_RECTANGLE_OWNERS;
  verified.add(Object.freeze(owners));
  return owners;
}

export function sketchRectangleOwnerFormat(owners:SketchRectangleOwners) {
  return owners.some(owner=>owner.divider)?DIVIDER_FORMAT:owners.some(owner=>owner.lift)?LIFT_FORMAT:FLAT_FORMAT;
}
export function encodeSketchRectangleOwners(owners:SketchRectangleOwners) {
  if (!verified.has(owners)) return invalid();
  return {format:sketchRectangleOwnerFormat(owners),owners};
}

/** The two seam loops use the same edge IDs in opposite directions.
 * Neither coplanarity nor render triangle indices are persisted. */
export function sketchRectangleRegions(owner:SketchRectangleOwner) {
  if (!triangleRegions.has(owner)) return invalid();
  if(owner.divider)return dividerDisplay(owner,owner.divider).regions;
  const forward=(b:Boundary)=>b.edgeIds.map(edgeId=>({edgeId,reversed:false}));
  const outer=forward(owner.outer.boundary);
  if (!owner.inset) return [{regionId:owner.outer.regionId,loops:[outer]}];
  const seam=forward(owner.inset.boundary);
  const reversed=({edgeId}:{edgeId:string})=>({edgeId,reversed:true});
  const ring={regionId:owner.outer.regionId,loops:[outer,[...seam].reverse().map(reversed)]};
  const lift=owner.lift;
  if (!lift) return [ring,{regionId:owner.inset.regionId,loops:[seam]}];
  const top=forward(lift.top);
  const risers=lift.riserEdgeIds.map(edgeId=>({edgeId,reversed:false}));
  return [ring,{regionId:owner.inset.regionId,loops:[top]},
    ...lift.wallRegionIds.map((regionId,i)=>({regionId,
      loops:[[seam[i]!,risers[(i+1)%4]!,reversed(top[i]!),reversed(risers[i]!)]]}))];
}

export type SketchRectangleStyle = Pick<TriMeshData,"name"|"layer"|"color"|"opacity"|"roughness"|"metalness">;
function validStyle(style:SketchRectangleStyle) {
  const pbr=[style.opacity,style.roughness,style.metalness];
  return typeof style.name==="string" && Boolean(style.name.trim()) &&
    typeof style.layer==="string" && Boolean(style.layer.trim()) &&
    Array.isArray(style.color) && style.color.length===3 && [...style.color].every(v=>Number.isFinite(v) && v>=0 && v<=255) &&
    pbr.every(v=>v===undefined || (Number.isFinite(v) && v>=0 && v<=1));
}

/** A decoded owner is the only geometry authority; ordinary style cannot supply mesh buffers. */
export function buildSketchRectangleMesh(owner:SketchRectangleOwner,style:SketchRectangleStyle):TriMeshData {
  if (!triangleRegions.has(owner) || !validStyle(style)) return invalid();
  const {positions,normals,indices,edges}=expected(owner);
  return {id:owner.meshId,positions,normals,indices,edges,name:style.name,layer:style.layer,
    color:[...style.color],opacity:style.opacity,roughness:style.roughness,metalness:style.metalness};
}

export function matchesSketchRectangleDisplay(owner:SketchRectangleOwner,mesh:TriMeshData) {
  if (mesh.id!==owner.meshId) return false;
  if (boundDisplays.get(owner)?.has(mesh)) return true;
  if (!triangleRegions.has(owner) || mesh.bakeSource || mesh.vertexColors || mesh.heatmapMeta || !validStyle(mesh))
    return false;
  const g=expected(owner);
  return equalPoints(mesh.positions,g.positions) && equalPoints(mesh.normals,g.normals) &&
    equalPoints(mesh.edges,g.edges) && equalArray(mesh.indices,g.indices);
}

function bind(owner:SketchRectangleOwner,mesh:TriMeshData) {
  let known=boundDisplays.get(owner);
  if (!known) {known=new WeakSet();boundDisplays.set(owner,known);}
  known.add(mesh);
}

/** For a verified display pair only. Never fall back to flood-fill for a
 * known owner if this pick is stale or belongs to an unbound triangle. */
export function sketchRectangleRegionAt(owner:SketchRectangleOwner, mesh:TriMeshData, triangle:number) {
  if (!Number.isInteger(triangle) || triangle<0 || !matchesSketchRectangleDisplay(owner,mesh)) return;
  return triangleRegions.get(owner)?.[triangle];
}

type Scene = { sketchRectangleOwners: SketchRectangleOwners; sceneMeshes: TriMeshData[] };
function sameMaterial(a:TriMeshData,b:TriMeshData) {
  return a.layer===b.layer && a.name===b.name && equalArray(a.color,b.color) &&
    a.opacity===b.opacity && a.roughness===b.roughness && a.metalness===b.metalness;
}

function immutableDisplay(mesh:TriMeshData) {
  const points=(rows:Pt[])=>{
    const copy=rows.map(p=>p.map(zero) as Pt);
    for (const point of copy) Object.freeze(point);
    Object.freeze(copy);
    return copy;
  };
  const indices=[...mesh.indices], color:[number,number,number]=[...mesh.color];
  Object.freeze(indices);
  Object.freeze(color);
  return Object.freeze({id:mesh.id,name:mesh.name,layer:mesh.layer,color,indices,
    positions:points(mesh.positions),normals:points(mesh.normals),edges:points(mesh.edges),
    opacity:mesh.opacity,roughness:mesh.roughness,metalness:mesh.metalness});
}

/** Authorization to construct a legacy closed preview, not permission to publish.
 * Only a bound native sheet qualifies; an inset or previously lifted owner never does. */
export function prepareWholeSketchRectangleSolid(owner:SketchRectangleOwner,source:TriMeshData,height:number) {
  if (owner.inset || owner.lift || owner.divider || !boundDisplays.get(owner)?.has(source) ||
      !Number.isFinite(height) || !(Math.abs(height)>0 && Math.abs(height)<=MAX_COORDINATE)) return;
  try {
    const {positions,normals,indices,edges}=extrudePlanarSurface(source,height);
    return immutableDisplay({...source,positions,normals,indices,edges});
  } catch {
    return;
  }
}

export function withoutPromotedSketchRectangle(
  owners:SketchRectangleOwners,owner:SketchRectangleOwner,
):SketchRectangleOwners {
  if (!verified.has(owners) || !owners.includes(owner) || owner.inset || owner.lift || owner.divider) return invalid();
  if (owners.length===1) return NO_SKETCH_RECTANGLE_OWNERS;
  const next=Object.freeze(owners.filter(current=>current!==owner));
  verified.add(next);
  return next;
}

type AuthoredDivision = Readonly<{source:TriMeshData;draft:SketchRectangleOwner;owner:SketchRectangleOwner;mesh:TriMeshData}>;
type PromotedDisplay = Readonly<{owner:SketchRectangleOwner;source:TriMeshData;solid:TriMeshData}>;

export function stageSketchRectanglePairs(
  before:Scene,
  next:Scene,
  mode:"record"|"update"|"replace",
  promotion?:PromotedDisplay,
  authored?:AuthoredDivision,
): TriMeshData[] | null {
  if (!verified.has(next.sketchRectangleOwners)) return null;
  if (!before.sketchRectangleOwners.length && !next.sketchRectangleOwners.length) return next.sceneMeshes;
  const old=new Map(before.sketchRectangleOwners.map(owner=>[owner.meshId,owner]));
  const nextOwners=new Map(next.sketchRectangleOwners.map(owner=>[owner.meshId,owner]));
  const owned=new Set([...old.keys(),...nextOwners.keys()]);
  const oldById=new Map(before.sceneMeshes.filter(m=>owned.has(m.id)).map(m=>[m.id,m]));
  const seen=new Set<string>();
  const meshes:TriMeshData[]=[];
  for(const mesh of next.sceneMeshes) {
    const owner=nextOwners.get(mesh.id);
    const prior=old.get(mesh.id);
    if (!owner) {
      if (mode!=="replace" && prior &&
          (mode!=="record" || promotion?.owner!==prior || promotion.source!==oldById.get(mesh.id) || promotion.solid!==mesh))
        return null; // Only the store's private, certified whole-R conversion can retire a live owner.
      meshes.push(mesh);
      continue;
    }
    if (seen.has(mesh.id)) return null;
    seen.add(mesh.id);
    const oldMesh=oldById.get(mesh.id);
    if(mode!=="replace") {
      if (prior && sameOwner(prior,owner)) {
        if (mesh!==oldMesh || !boundDisplays.get(prior)?.has(mesh)) return null; // Includes style-only writes.
        bind(owner,mesh);
        meshes.push(mesh);
        continue;
      }
      if (mode!=="record") return null;
      if (prior) {
        // Only split a fresh face or lift the unchanged center of a flat split.
        // No transform, re-extrusion, demotion, or material change piggyback.
        const split=!prior.inset && !prior.divider && owner.inset && !owner.lift;
        const lift=prior.inset && !prior.lift && owner.lift && sameInset(prior.inset,owner.inset);
        const divide=!prior.inset && !prior.divider && owner.divider?.heights.every(h=>h===0);
        const a=prior.divider,b=owner.divider;
        const regionPull=a&&b&&sameDividerTopology(a,b)&&a.heights.filter((h,i)=>h!==b.heights[i]).length===1;
        if (!oldMesh || !sameRegion(prior.outer,owner.outer) || !(split || lift || divide || regionPull) || !sameMaterial(mesh,oldMesh))
          return null;
      } else if (oldMesh || owner.inset || owner.lift || owner.divider) {
        // Admission is only through DocumentStore's private authored ticket,
        // never through the generic staged patch or a lookalike mesh.
        if (!oldMesh || authored?.source!==oldMesh || authored.owner!==owner || authored.mesh!==mesh ||
            authored.draft.meshId!==owner.meshId || !sameRegion(authored.draft.outer,owner.outer) ||
            owner.inset || owner.lift || !owner.divider?.heights.every(h=>h===0) || !sameMaterial(mesh,oldMesh)) return null;
      }
    }
    if (!matchesSketchRectangleDisplay(owner,mesh)) return null;
    const protectedMesh=immutableDisplay(mesh);
    bind(owner,protectedMesh);
    meshes.push(protectedMesh);
  }
  if (seen.size!==nextOwners.size || (mode==="update" && [...old.keys()].some(id=>!nextOwners.has(id)))) return null;
  if (!nextOwners.size) return next.sceneMeshes;
  if (equalArray(meshes,next.sceneMeshes) && Object.isFrozen(next.sceneMeshes)) return next.sceneMeshes;
  Object.freeze(meshes);
  return meshes;
}
