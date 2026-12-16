import type { CanonicalBody } from "../../api/canonicalKernel";
import type { Tomo3DProjectFile } from "../../core/projectIO";
import { isCertifiedRetainedDxf } from "../../cad/retainedDxfSeal";
import { checkExactBudget, MAX_EXACT_BODIES, validateBindings, type ExactBox, type ExactOwner } from "./prismArchive";

// This internal discriminator is not a shape version. Only the raw graphs go
// in canonicalBodies. Neither the legacy input nor the mesh is an authority.
export type GraphRecord = {version:"canonical"; body:CanonicalBody};
export type DocumentRecord = GraphRecord | ExactBox;
export type DocumentOwner = Omit<ExactOwner,"archive"> & {archive:DocumentRecord};

// Canonical placements are independent of shape. Only the legacy v2 record
// has a frame; never invent one for historical unplaced archives.
export function translatable(record:DocumentRecord | undefined):
  record is GraphRecord | Extract<ExactBox,{version:2}> {
  return record?.version==="canonical" || record?.version===2;
}
export const moveUsage="Select one whole placed ExactBox or canonical solid → ExactMove 1 0 0 Preview (world m)";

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
