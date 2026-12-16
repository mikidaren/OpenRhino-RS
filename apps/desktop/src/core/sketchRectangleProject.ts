import { checkSketchRectangleProjectKeys } from "./exactProjectKeys";
import {
  TOMO3D_PROJECT_APP, isTomo3DProjectApp, TOMO3D_PROJECT_SCHEMA_VERSION, serializeTomo3DProjectStrict,
  type Tomo3DProjectFile, type Tomo3DProjectState,
} from "./projectIO";
import {
  buildSketchRectangleMesh, decodeSketchRectangleOwners, encodeSketchRectangleOwners,
  matchesSketchRectangleDisplay, type SketchRectangleOwners, type SketchRectangleStyle,
} from "../app/sketchRectangleOwners";
import type { TriMeshData } from "../types/blueprint";

/** Explicit newer envelope. The old project parser never partially opens this file. */
export const SKETCH_RECTANGLE_PROJECT_VERSION = 7;
type OwnedStyle = SketchRectangleStyle & {meshId:string;slot:number};
type SketchRectangleProjectResult =
  | {ok:true;project:Tomo3DProjectFile;owners:SketchRectangleOwners}
  | {ok:false;error:string};

function invalid(why:string):never { throw Error("Rectangle project: "+why); }
const own=(obj:object,key:string)=>Object.prototype.hasOwnProperty.call(obj,key);

/** A future Open router must never fall back to legacy handling after seeing
 * an ownership marker, even if its header is malformed. */
export function declaresSketchRectangleProject(parsed:unknown) {
  if (!parsed || typeof parsed!=="object" || Array.isArray(parsed)) return false;
  const data=parsed as Record<string,unknown>;
  return data.schemaVersion===SKETCH_RECTANGLE_PROJECT_VERSION ||
    own(data,"sketchRectangleOwners") || own(data,"ownedRectangleStyles");
}
function object(value:unknown,label:string) {
  if (!value || typeof value!=="object" || Array.isArray(value)) return invalid("invalid "+label+".");
  return value as Record<string,unknown>;
}
function keys(value:unknown,required:readonly string[],optional:readonly string[]=[]) {
  const raw=object(value,"envelope record");
  if (required.some(k=>!own(raw,k)) || Object.keys(raw).some(k=>!required.includes(k) && !optional.includes(k)))
    return invalid("incomplete or unknown envelope fields.");
  return raw;
}

/** Both sides are JSON values. This rejects lossy legacy normalization instead of
 * accepting a V7 blob that would change its nested payload at the next Save. */
function sameJson(a:unknown,b:unknown):boolean {
  if (a===b) return true;
  if (!a || !b || typeof a!=="object" || typeof b!=="object") return false;
  if (Array.isArray(a) || Array.isArray(b))
    return Array.isArray(a) && Array.isArray(b) && a.length===b.length && a.every((v,i)=>sameJson(v,b[i]));
  const x=a as Record<string,unknown>,y=b as Record<string,unknown>;
  const fields=Object.keys(x);
  return fields.length===Object.keys(y).length && fields.every(k=>own(y,k) && sameJson(x[k],y[k]));
}

function isolatedBase(value:Tomo3DProjectState & {schemaVersion?:number}) {
  if ((value.schemaVersion!==undefined && value.schemaVersion!==TOMO3D_PROJECT_SCHEMA_VERSION) ||
      value.cadLineReferences!==undefined || value.exactBodies!==undefined || value.canonicalBodies!==undefined)
    return invalid("this rectangle format does not mix with exact documents or retained CAD references.");
}
function strictBase(state:Tomo3DProjectState) {
  const project=JSON.parse(serializeTomo3DProjectStrict(state)) as Tomo3DProjectFile;
  if (project.schemaVersion!==TOMO3D_PROJECT_SCHEMA_VERSION) return invalid("unsupported nested project version.");
  return project;
}
function confirmRelations(project:Tomo3DProjectState,owners:SketchRectangleOwners) {
  const ids=new Set(owners.map(o=>o.meshId));
  const has=(values?:readonly string[])=>values?.some(id=>ids.has(id));
  const layers=project.layers && new Set(project.layers.map(l=>l.name));
  if (project.curves?.some(c=>c.id && ids.has(c.id)) ||
      (layers && project.meshes?.some(m=>ids.has(m.id) && !layers.has(m.layer))) ||
      project.groups?.some(g=>has(g.ids) || has(g.memberIds)) ||
      project.blockInstances?.some(b=>ids.has(b.id) || has(b.objectIds) || has(b.memberIds)) ||
      project.subdCages?.some(c=>ids.has(c.meshId)) ||
      project.historyLinks?.some(has)) return invalid("conflicting rectangle relationships or layer.");
}
function styleOf(mesh:TriMeshData,slot:number):OwnedStyle {
  const {id,name,layer,color,opacity,roughness,metalness}=mesh;
  return {meshId:id,slot,name,layer,color,opacity,roughness,metalness};
}
function readStyle(value:unknown):OwnedStyle {
  const raw=keys(value,["meshId","slot","name","layer","color"],["opacity","roughness","metalness"]);
  const {meshId,slot,name,layer,color}=raw;
  if (typeof meshId!=="string" || typeof slot!=="number" || !Number.isSafeInteger(slot) || slot<0 ||
      typeof name!=="string" || typeof layer!=="string" || !Array.isArray(color))
    return invalid("invalid rectangle style or slot.");
  const style:OwnedStyle={meshId,slot,name,layer,color:color as OwnedStyle["color"]};
  for(const k of ["opacity","roughness","metalness"] as const) {
    if (!own(raw,k)) continue;
    const scalar=raw[k];
    if (typeof scalar!=="number") return invalid("invalid rectangle material.");
    style[k]=scalar;
  }
  return style;
}

/** V7 is only for a document that really has rectangle owners. The legacy
 * codec remains the only writer for ordinary or legacy retained-CAD projects. */
export function serializeSketchRectangleProject(
  state:Tomo3DProjectState & {schemaVersion?:number},
  owners:SketchRectangleOwners,
):string {
  isolatedBase(state);
  const sketchRectangleOwners=encodeSketchRectangleOwners(owners);
  if (!owners.length || !state.meshes) return invalid("no rectangle owners.");
  const byId=new Map(owners.map(o=>[o.meshId,o]));
  const checked=new Set<string>();
  for(const mesh of state.meshes) {
    const owner=byId.get(mesh.id);
    if (!owner) continue;
    if (checked.has(mesh.id) || !matchesSketchRectangleDisplay(owner,mesh)) return invalid("owner/display mismatch.");
    checked.add(mesh.id);
  }
  if (checked.size!==owners.length) return invalid("missing rectangle display.");
  confirmRelations(state,owners);
  // Apply normal metadata restrictions with the reconstructed/live meshes
  // present, so hiding, locking and object properties do not get trimmed.
  const full=strictBase(state);
  confirmRelations(full,owners);
  const ownedRectangleStyles=full.meshes.flatMap((mesh,slot)=>byId.has(mesh.id)?[styleOf(mesh,slot)]:[]);
  if (ownedRectangleStyles.length!==owners.length) return invalid("project normalization removed a rectangle display.");
  const project={...full,meshes:full.meshes.filter(mesh=>!byId.has(mesh.id))};
  return JSON.stringify({schemaVersion:SKETCH_RECTANGLE_PROJECT_VERSION,app:TOMO3D_PROJECT_APP,
    project,sketchRectangleOwners,ownedRectangleStyles},null,2)+"\n";
}

/** Stage the complete restored document before a caller takes an Open/replace lease.
 * No fallback to old input, no stored triangles for an owned rectangle. */
export function deserializeSketchRectangleProject(raw:string):SketchRectangleProjectResult {
  try {
    const parsed:unknown=JSON.parse(raw);
    checkSketchRectangleProjectKeys(raw);
    const wire=keys(parsed,["schemaVersion","app","project","sketchRectangleOwners","ownedRectangleStyles"]);
    if (wire.schemaVersion!==SKETCH_RECTANGLE_PROJECT_VERSION || !isTomo3DProjectApp(wire.app))
      return invalid("unsupported version or app.");
    const base=object(wire.project,"nested project");
    if (base.schemaVersion!==TOMO3D_PROJECT_SCHEMA_VERSION || base.app!==wire.app ||
        !Array.isArray(base.meshes) || !Array.isArray(base.curves)) return invalid("unsupported nested project.");
    isolatedBase(base);
    const owners=decodeSketchRectangleOwners(wire.sketchRectangleOwners);
    if (!owners.length || !Array.isArray(wire.ownedRectangleStyles) || wire.ownedRectangleStyles.length!==owners.length)
      return invalid("owner and rectangle style counts differ.");
    const byId=new Map(owners.map(o=>[o.meshId,o]));
    const objectId=(v:unknown)=>object(v,"nested geometry").id;
    if ([...base.meshes,...base.curves].some(v=>byId.has(objectId(v) as string)))
      return invalid("owned rectangle already exists as ordinary geometry.");
    const slots=new Map<number,TriMeshData>();
    const seen=new Set<string>();
    const total=base.meshes.length+owners.length;
    for(const item of wire.ownedRectangleStyles) {
      const style=readStyle(item), owner=byId.get(style.meshId);
      if (!owner || seen.has(style.meshId) || slots.has(style.slot) || style.slot>=total)
        return invalid("unmatched or duplicate rectangle style/slot.");
      seen.add(style.meshId);
      slots.set(style.slot,buildSketchRectangleMesh(owner,style));
    }
    let cursor=0;
    const meshes=Array.from({length:total},(_,i)=>slots.get(i) ?? (base.meshes as TriMeshData[])[cursor++]!);
    // Only normalize a matched legacy header pair. All other fields still round-trip strictly.
    const hydrated={...base,app:TOMO3D_PROJECT_APP,meshes};
    const full=strictBase(hydrated);
    confirmRelations(full,owners);
    // Optional mesh material keys absent in the file may be undefined in the
    // constructed TypeScript record; compare only the actual JSON payload.
    if (!sameJson(full,JSON.parse(JSON.stringify(hydrated)))) return invalid("nested project would lose data.");
    return {ok:true,project:full,owners};
  } catch (error) {
    return {ok:false,error:error instanceof Error?error.message:"Cannot read rectangle project."};
  }
}
