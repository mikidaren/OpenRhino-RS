import type {KernelSessionCheckpoint} from "../api/kernelSession";
import {checkKernelSessionProjectKeys} from "./exactProjectKeys";
import {deserializeTomo3DProject,type Tomo3DProjectFile} from "./projectIO";

export const KERNEL_SESSION_PROJECT_VERSION="tomo3d.project.kernel-session/1" as const;
export type KernelSessionProjectArchive=Readonly<{
  app:"TOMO3D";
  schemaVersion:typeof KERNEL_SESSION_PROJECT_VERSION;
  kernelCheckpoint:KernelSessionCheckpoint;
  projectMetadata:Tomo3DProjectFile;
}>;
type ReadResult={kind:"legacy"}|{kind:"error";message:string}|{kind:"session";archive:KernelSessionProjectArchive};
const own=(v:object,k:string)=>Object.prototype.hasOwnProperty.call(v,k);
const record=(v:unknown):v is Record<string,unknown>=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const empty=(v:unknown)=>Array.isArray(v)&&v.length===0;
const outer=["app","schemaVersion","kernelCheckpoint","projectMetadata"];
const checkpointKeys=["format","documentId","revision","bodies","undo","redo"];
const metadataKeys=new Set([
  "schemaVersion","app","savedAt","name","meshes","curves","layers","activeLayer","blueprint",
  "commentGroups","annotations","layoutSheet","namedViews","cplane","lights","displayMode","options",
  "sunStudy","layerStates","referenceImages",
]);
function exactKeys(value:Record<string,unknown>,keys:string[]) {
  return Object.keys(value).length===keys.length&&keys.every(k=>own(value,k));
}
function sameJson(before:unknown,after:unknown):boolean {
  if(before===after)return true;
  if(Array.isArray(before))return Array.isArray(after)&&before.length===after.length&&
    before.every((item,i)=>sameJson(item,after[i]));
  if(!record(before)||!record(after))return false;
  const keys=Object.keys(before);
  return keys.length===Object.keys(after).length&&keys.every(k=>own(after,k)&&sameJson(before[k],after[k]));
}
function checkpointEnvelope(v:unknown):v is KernelSessionCheckpoint {
  if(!record(v)||!exactKeys(v,checkpointKeys)||v.format!=="tomo.kernel.session/1"||
    typeof v.documentId!=="string"||!v.documentId.length||new TextEncoder().encode(v.documentId).length>256||
    /\p{Cc}/u.test(v.documentId)||typeof v.revision!=="number"||!Number.isSafeInteger(v.revision)||v.revision<0)return false;
  const {bodies,undo,redo}=v;
  return Array.isArray(bodies)&&bodies.every(record)&&Array.isArray(undo)&&Array.isArray(redo)&&
    undo.length+redo.length<=v.revision&&[...undo,...redo].every(f=>Array.isArray(f)&&f.every(record));
}
function metadataEnvelope(raw:unknown):Tomo3DProjectFile {
  if(!record(raw)||raw.schemaVersion!==2||raw.app!=="TOMO3D"||!empty(raw.meshes)||!empty(raw.curves)||
    Object.keys(raw).some(key=>!metadataKeys.has(key)))throw Error("Unrepresentable Rust project metadata.");
  const stable=deserializeTomo3DProject(JSON.stringify(raw));
  if(!stable.ok||!sameJson(raw,stable.project))throw Error("Rust project metadata would change during validation.");
  if(stable.project.layers.some(layer=>[layer.layerHidden,layer.layerLocked].some(link=>
      link&&(link.meshIds.length||link.curveIds.length))))throw Error("Rust project metadata cannot assign unsupported object relationships.");
  return stable.project;
}

/** Archive framing only. A readable envelope has not been accepted by Rust;
 * stage it using Rust Open/validateRestore before any host publication. */
export function decodeKernelSessionProject(raw:string):ReadResult {
  try {
    const v:unknown=JSON.parse(raw);
    if(!record(v)||(!own(v,"kernelCheckpoint")&&v.schemaVersion!==KERNEL_SESSION_PROJECT_VERSION))return {kind:"legacy"};
    checkKernelSessionProjectKeys(raw);
    if(!exactKeys(v,outer)||v.app!=="TOMO3D"||v.schemaVersion!==KERNEL_SESSION_PROJECT_VERSION)
      throw Error("Invalid Rust project archive header.");
    // The opaque inner format evolves independently; current Rust validates
    // every body and retained history frame on authoritative Open/Restore.
    if(!checkpointEnvelope(v.kernelCheckpoint))throw Error("Unsupported or invalid Rust checkpoint envelope.");
    return {kind:"session",archive:{app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION,
      kernelCheckpoint:v.kernelCheckpoint,projectMetadata:metadataEnvelope(v.projectMetadata)}};
  } catch(e) {return {kind:"error",message:e instanceof Error?e.message:"Invalid Rust project archive."};}
}

/** Accept only a materialized metadata candidate and an acknowledged checkpoint
 * captured at the same host cut. This codec does not itself reserve that lease. */
export function encodeKernelSessionProject(checkpoint:KernelSessionCheckpoint,metadata:Tomo3DProjectFile):string {
  if(!checkpointEnvelope(checkpoint))throw Error("Unsupported or invalid Rust checkpoint envelope.");
  metadataEnvelope(metadata);
  const text=JSON.stringify({app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION,
    kernelCheckpoint:checkpoint,projectMetadata:metadata})+"\n";
  const prepared=decodeKernelSessionProject(text);
  if(prepared.kind!=="session"||!sameJson(checkpoint,prepared.archive.kernelCheckpoint))
    throw Error(prepared.kind==="error"?prepared.message:"Rust checkpoint would change during encoding.");
  return text;
}
