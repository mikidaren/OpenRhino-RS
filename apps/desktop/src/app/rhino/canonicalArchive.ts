import type { CanonicalBody } from "../../api/canonicalKernel";
import type { Tomo3DProjectFile } from "../../core/projectIO";
import { isCertifiedRetainedDxf } from "../../cad/retainedDxfSeal";
import type { PrismBody, PlacedPrismBody, PiercedTopology } from "../../api/prismKernel";

export type ExactBox =
  | {version:1; unit:"m"; body: PrismBody}
  | {version:4; unit:"m"; body: PrismBody}
  | {version:3; unit:"m"; body: PrismBody}
  | {version:2; unit:"m"; body: PlacedPrismBody};
export type ExactOwner = {archive: ExactBox; volume:number; shellId:string; triangleFaceIds: string[]};

// Each record requires a separate kernel read before publishing the document.
export const MAX_EXACT_BODIES = 64;

export function exactShellId(box: ExactBox): string {
  // Unknown siblings may change placement or meaning; never discard them.
  const local = box?.version===2 ? box.body?.local : (box?.version===1 || box?.version===3 || box?.version===4) ? box.body : undefined;
  if (!box || typeof box!=="object" || Array.isArray(box) || Object.keys(box).length!==3 ||
      !["version","unit","body"].every(key=>Object.prototype.hasOwnProperty.call(box,key)) ||
      box.unit!=="m" || typeof local?.shellId!=="string" || (box.version===2 && !box.body.placement) ||
      !/^[A-Za-z0-9_.:-]{1,128}$/.test(local.shellId) || !local.solid)
    throw Error("Invalid exact prism envelope.");
  return local.shellId;
}

// Match Rust prism_command's UTF-8 limits for the actual compact read
// request. Limit the sum before dispatching even the first worker call.
export function exactReadBytes(archive: ExactBox): number {
  const limit = archive.version <= 2 ? 128 * 1024 : 1024 * 1024;
  const json = JSON.stringify({...archive,op:"read"});
  const bytes = json.length > limit ? json.length : new TextEncoder().encode(json).length;
  if (bytes > limit) throw Error("Exact body exceeds the kernel read limit of "+limit/1024+" KiB.");
  return bytes;
}

export function checkExactBudget(bytes: number) {
  if (bytes > 16 * 1024 * 1024) throw Error("Exact bodies exceed the 16 MiB document read budget.");
}

// Envelope only. No body or renderer is trusted before the kernel's read.
export function exactEnvelope(value: unknown, file: Tomo3DProjectFile,
    source?: Record<string,unknown>): ExactBox[] {
  const schema=source ? source["schemaVersion"] : file.schemaVersion;
  if (!Array.isArray(value) || !value.length || value.length>MAX_EXACT_BODIES)
    throw Error("Invalid exact body count: schemaVersion 3 requires one, 4 requires 2–"+MAX_EXACT_BODIES+".");
  if (schema!==undefined && schema!==(value.length===1 ? 3 : 4))
    throw Error("Exact schemaVersion 3 requires one body; schema 4 requires multiple bodies.");
  validateBindings(value.length,file,source);
  const ids=new Set<string>();
  let bytes=0;
  for (const record of value) {
    const id=exactShellId(record);
    if (ids.has(id)) throw Error("Duplicate exact shell.");
    ids.add(id);
    bytes+=exactReadBytes(record);
    checkExactBudget(bytes);
  }
  for (const mesh of file.meshes) {
    if (mesh.bakeSource || !ids.delete(mesh.id)) throw Error("Unmatched or duplicate exact display mesh.");
  }
  return value;
}


export function validateBindings(count:number,file:Tomo3DProjectFile,source?:Record<string,unknown>){
  // Legacy sanitation can omit malformed records, synthesize IDs or strip
  // bakeSource. Neither an omitted record nor an invented binding is valid.
  if (source) {
    const raw=source["meshes"];
    if (!Array.isArray(raw) || raw.length!==file.meshes.length ||
        raw.some((mesh,i)=>!mesh || mesh.id!==file.meshes[i]?.id || mesh.bakeSource!==undefined))
      throw Error("Missing or invalid exact display binding.");
    for (const key of ["curves","blocks","groups","subdCages","blockInstances","historyLinks"]) {
      const items=source[key];
      if (items!==undefined && (!Array.isArray(items) || items.length))
        throw Error("Exact projects require independent bodies: "+key+".");
    }
  }
  if (file.meshes.length!==count || file.curves.length || file.blocks?.length ||
      file.groups?.length || file.subdCages?.length || file.blockInstances?.length || file.historyLinks?.length)
    throw Error("Invalid exact project: independent bodies required.");
  if(file.meshes.some(m=>m.bakeSource)) throw Error("Unmatched or duplicate exact display mesh.");
}

// Only the Rust reply can bind authored faces to display triangles. Both
// historical profiles must match all declared roles/counts, with no extras.
function checkTriangleFaceMap(faces: Iterable<string>, faceCount: number,
    expected: Map<string, number>, ids: string[], message: string) {
  const declared = new Set(faces);
  if (declared.size !== faceCount || declared.size !== expected.size ||
      [...declared].some(id => !expected.has(id))) throw Error(message);
  for (const id of ids) {
    const remaining = expected.get(id);
    if (!remaining) throw Error(message);
    expected.set(id, remaining - 1);
  }
  if ([...expected.values()].some(Boolean)) throw Error(message);
}

/** The v3 contract is a single ring with two triangulated caps and N quads. */
export function checkProfileMap(shell: string, faces: {faceId: string}[], ids: string[]) {
  const sides = faces.length - 2;
  const message = "Invalid profile face map.";
  if (sides < 3 || sides > 128) throw Error(message);
  const expected = new Map([[shell+"/face/z+",sides-2],[shell+"/face/z-",sides-2]]);
  for (let i=0;i<sides;i++) expected.set(shell+"/face/wall/"+i,2);
  checkTriangleFaceMap(faces.map(f=>f.faceId),faces.length,expected,ids,message);
}

/** The v4 contract has two single-hole caps and separate reveal-face IDs. */
export function checkHoleMap({shellId,faces}:PiercedTopology, ids:string[]) {
  const caps = [shellId+"/face/z+", shellId+"/face/z-"];
  const sizes = faces.find(f=>f.faceId===caps[0])?.loops.map(l=>l.edgeIds.length);
  if (!sizes || sizes.length!==2 || sizes.some(n=>n<3 || n>128)) throw Error("Invalid cap loops.");
  const [outer, inner] = sizes as [number,number];
  const expected = new Map(caps.map(id=>[id,outer+inner]));
  for (let i=0;i<outer;i++) expected.set(shellId+"/face/wall/"+i,2);
  for (let i=0;i<inner;i++) expected.set(shellId+"/hole/face/wall/"+i,2);
  const message = "Invalid pierced face map.";
  for (const {faceId,loops} of faces) {
    const lengths=caps.includes(faceId) ? sizes : [4];
    if (loops.length!==lengths.length || loops.some((l,i)=>l.edgeIds.length!==lengths[i])) throw Error(message);
  }
  checkTriangleFaceMap(faces.map(f=>f.faceId),faces.length,expected,ids,message);
}

// This internal discriminator is not a shape version. Only the raw graphs go
// in canonicalBodies. Neither the legacy input nor the mesh is an authority.
export type GraphRecord = {version:"canonical"; body:CanonicalBody};
export type DocumentRecord = GraphRecord | ExactBox;
export type DocumentOwner = Omit<ExactOwner,"archive"> & {archive:DocumentRecord};

export function graphId(graph:CanonicalBody) {
  const id=graph?.shell?.id;
  if (graph?.format!=="tomo.brep/1" || typeof id!=="string" || !id)
    throw Error("Invalid canonical body envelope.");
  return id;
}

export function readBytes(graph:CanonicalBody) {
  const json=JSON.stringify({protocolVersion:1,unit:"m",op:"read",body:graph});
  const limit=4*1024*1024;
  const bytes=json.length>limit ? json.length : new TextEncoder().encode(json).length;
  if (bytes>limit) throw Error("Canonical read exceeds 4 MiB.");
  return bytes;
}

/** Validate document ownership only; Rust validates the complete graph. */
export function canonicalEnvelope(value:unknown,file:Tomo3DProjectFile,source?:Record<string,unknown>):CanonicalBody[] {
  const schema=source ? source["schemaVersion"] : file.schemaVersion;
  if ((schema!==undefined && schema!==5) || source?.["exactBodies"]!==undefined || file.exactBodies!==undefined ||
      !Array.isArray(value) || !value.length || value.length>MAX_EXACT_BODIES)
    throw Error("Schema 5 requires only canonical bodies.");
  validateBindings(value.length,file,source);
  const ids=new Set(file.meshes.map(m=>m.id));
  let bytes=0;
  for(const graph of value){
    if(!ids.delete(graphId(graph))) throw Error("Unmatched or duplicate canonical shell.");
    bytes+=readBytes(graph);
    checkExactBudget(bytes);
  }
  return value;
}

const MIXED_INDEPENDENT = ["blocks","groups","subdCages","blockInstances","historyLinks","sketchRectangleOwners","ownedRectangleStyles"] as const;

/** First mixed slice has loose ordinary objects; never discard relations
 * to put a document into scope. Retained references are separate, non-editable authority. */
export function mixedCanonicalIndependent(value:object) {
  const data=value as Record<string,unknown>;
  return MIXED_INDEPENDENT.every(key=>{
    const items=data[key];
    return items===undefined || (Array.isArray(items) && items.length===0);
  });
}

/** This wire-only marker distinguishes a stranded exact display from an ordinary mesh
 * when a partial write loses both the body and its binding. It is not geometry. */
export const CANONICAL_CACHE_OWNER = "canonicalDisplayOwner";

export function mixedCanonicalEnvelope(
  value:unknown, displayIds:unknown, file:Tomo3DProjectFile,
  wire?:{source:Record<string,unknown>;open:boolean},
):{canonicalBodies:CanonicalBody[];canonicalDisplayIds:string[]} {
  const source=wire?.source;
  if (!mixedCanonicalIndependent(file) || (source && !mixedCanonicalIndependent(source)) ||
      file.exactBodies!==undefined || source?.["exactBodies"]!==undefined)
    throw Error("Mixed canonical projects require loose ordinary objects without ownership links.");
  const fixed=file.cadLineReferences;
  if (fixed!==undefined && (!Array.isArray(fixed) || !fixed.length || !isCertifiedRetainedDxf(fixed)))
    throw Error("Mixed canonical projects require certified retained CAD references.");
  if (source && (source["cadLineReferences"]!==undefined)!==(fixed!==undefined))
    throw Error("Mixed canonical project would lose retained CAD references.");
  if (!Array.isArray(value) || !value.length || value.length>MAX_EXACT_BODIES ||
      !Array.isArray(displayIds) || displayIds.length!==value.length)
    throw Error("Schema 9 requires canonical bodies and explicit display bindings.");

  const bound=new Set<string>();
  for (const id of displayIds) {
    if (typeof id!=="string" || !id || bound.has(id)) throw Error("Invalid or duplicate canonical display binding.");
    bound.add(id);
  }
  const remaining=new Set(bound);
  let bytes=0;
  for (const graph of value) {
    if (!remaining.delete(graphId(graph))) throw Error("Canonical shells do not match display bindings.");
    bytes+=readBytes(graph);
    checkExactBudget(bytes);
  }

  const ids=new Set<string>();
  const paired=new Set<string>();
  const rawMeshes=source?.["meshes"];
  if (source && (!Array.isArray(rawMeshes) || rawMeshes.length!==file.meshes.length))
    throw Error("Invalid mixed display meshes.");
  for (const [i,mesh] of file.meshes.entries()) {
    const raw=Array.isArray(rawMeshes) ? rawMeshes[i] : undefined;
    if (!mesh.id || ids.has(mesh.id) || (source && raw?.id!==mesh.id))
      throw Error("Mixed geometry IDs must be distinct, stable IDs.");
    ids.add(mesh.id);
    const exact=bound.has(mesh.id);
    const marker=raw?.[CANONICAL_CACHE_OWNER];
    if ((wire?.open || marker!==undefined) && marker!==(exact ? mesh.id : undefined))
      throw Error("Unmatched canonical display ownership marker.");
    if (exact) {
      if (mesh.bakeSource || raw?.bakeSource!==undefined) throw Error("Exact display cannot also be a baked object.");
      paired.add(mesh.id);
    }
  }
  if (paired.size!==bound.size) throw Error("Missing canonical display mesh.");

  const rawCurves=source?.["curves"];
  if (rawCurves!==undefined && (!Array.isArray(rawCurves) || rawCurves.length!==file.curves.length))
    throw Error("Invalid mixed curves.");
  for (const [i,curve] of file.curves.entries()) {
    if (Array.isArray(rawCurves) && rawCurves[i]?.id!==curve.id)
      throw Error("Invalid ordinary curve ID.");
    if (curve.id===undefined) continue;
    if (ids.has(curve.id)) throw Error("Mixed geometry IDs must be distinct, stable IDs.");
    ids.add(curve.id);
  }
  return {canonicalBodies:value,canonicalDisplayIds:[...bound]};
}
