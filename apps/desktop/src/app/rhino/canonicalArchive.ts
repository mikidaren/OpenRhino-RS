import type { CanonicalBody } from "../../api/canonicalKernel";
import type { OpenRhinoProjectFile } from "../../core/projectIO";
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
export function canonicalEnvelope(value:unknown,file:OpenRhinoProjectFile,source?:Record<string,unknown>):CanonicalBody[] {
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
