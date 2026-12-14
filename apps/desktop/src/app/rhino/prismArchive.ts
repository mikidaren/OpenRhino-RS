import type { PrismBody, PlacedPrismBody } from "../../api/prismKernel";
import type { OpenRhinoProjectFile } from "../../core/projectIO";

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
export function exactEnvelope(value: unknown, file: OpenRhinoProjectFile,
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


export function validateBindings(count:number,file:OpenRhinoProjectFile,source?:Record<string,unknown>){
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
