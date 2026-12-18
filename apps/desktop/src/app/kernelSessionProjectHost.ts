import {createKernelSessionTransport,type KernelSessionCheckpoint,type KernelSessionTransport} from "../api/kernelSession";
import {encodeKernelSessionProject} from "../core/kernelSessionProject";
import {serializeTomo3DProjectStrict,type Tomo3DProjectState,type Tomo3DProjectFile} from "../core/projectIO";
import type {KernelReadReply} from "./kernelReadProjection";

export type ColdKernelOpen=Readonly<{carrier:KernelSessionTransport;reply:KernelReadReply;token:object}>;
export function retireColdKernel(open:ColdKernelOpen) {
  void open.carrier.retire().catch(()=>open.carrier.dispose());
}
export async function stageColdKernel(checkpoint:KernelSessionCheckpoint):Promise<ColdKernelOpen> {
  const saved=structuredClone(checkpoint);
  const carrier=createKernelSessionTransport(saved.documentId);
  try {
    const reply=await carrier.request({op:"open",checkpoint:saved});
    if(!reply.ok)throw Error(reply.error.message);
    if(reply.documentId!==saved.documentId||reply.revision<saved.revision)
      throw Error("The cold Rust checkpoint receipt did not match the file.");
    if(reply.revision>saved.revision){
      // A retired same-ID stage leaves Rust a tombstone, not another saved
      // model. Prove the entire persisted history survived the revision bump.
      const current=await carrier.request({op:"checkpoint"});
      if(!current.ok||current.documentId!==saved.documentId||current.revision!==reply.revision||
          !sameData(current.checkpoint,{...saved,revision:reply.revision})||
          !sameData(current.bodies,reply.bodies)||
          !sameData(reply.bodies.map(({body})=>body),saved.bodies))
        throw Error("The reopened Rust checkpoint did not match the file.");
    }
    return {carrier,reply,token:{}};
  } catch(e) {
    void carrier.retire().catch(()=>carrier.dispose());
    throw e;
  }
}

const unsupported=new Set(["exactBodies","canonicalBodies","canonicalDisplayIds","cadLineReferences",
  "archPropsMap","historyLinks","groups","blocks","blockInstances","hiddenMeshIds","hiddenCurveIds",
  "lockedMeshIds","lockedCurveIds","subdCages"]);
const neutral=(v:unknown)=>v===undefined||(Array.isArray(v)&&!v.length)||
  (typeof v==="object"&&v!==null&&!Object.keys(v).length);
function sameData(a:unknown,b:unknown):boolean {
  if(a===b)return true;
  if(Array.isArray(a))return Array.isArray(b)&&a.length===b.length&&a.every((v,i)=>sameData(v,b[i]));
  if(!a||!b||typeof a!=="object"||typeof b!=="object"||Array.isArray(b))return false;
  const left=a as Record<string,unknown>,right=b as Record<string,unknown>;
  return Object.keys(left).length===Object.keys(right).length&&Object.keys(left).every(k=>
    Object.prototype.hasOwnProperty.call(right,k)&&sameData(left[k],right[k]));
}
function metadataWire(input:Tomo3DProjectState) {
  if(input.meshes?.length||input.curves?.length)throw Error("Rust session Save supports standalone models only.");
  for(const [key,value] of Object.entries(input))
    if(unsupported.has(key)&&!neutral(value))throw Error("Unsupported Rust session project metadata: "+key);
  const allowed=Object.fromEntries(Object.entries(input).filter(([k,v])=>!unsupported.has(k)&&v!==undefined));
  const wire=JSON.parse(serializeTomo3DProjectStrict({...allowed,savedAt:"2000-01-01T00:00:00.000Z"})) as Tomo3DProjectFile;
  // Compare the full JSON snapshot, apart from defaults when a member is absent.
  // A legacy sanitizer cannot decline part of an existing metadata record.
  for(const [key,original] of Object.entries(JSON.parse(JSON.stringify(allowed))))
    if(key!=="savedAt"&&!sameData(original,(wire as unknown as Record<string,unknown>)[key]))
      throw Error("Rust session metadata cannot be preserved: "+key);
  return wire;
}
/** Conservative warm profile: only geometry/history changes are admitted
 * when the complete validated, representable host metadata still matches. */
export function matchesWarmKernelMetadata(live:Tomo3DProjectState,archived:Tomo3DProjectFile) {
  try {return sameData(metadataWire(live),{...archived,savedAt:"2000-01-01T00:00:00.000Z"});}
  catch {return false;}
}
export async function prepareKernelSessionDownload(
  checkpoint:()=>Promise<KernelSessionCheckpoint>,read:()=>Tomo3DProjectState,current:()=>boolean,
) {
  if(!current())throw Error("Rust session is busy or changed before Save.");
  const metadata=metadataWire(read()),stable=JSON.stringify(metadata);
  const receipt=await checkpoint();
  if(!current()||JSON.stringify(metadataWire(read()))!==stable)
    throw Error("Rust session or project metadata changed during Save.");
  return {text:encodeKernelSessionProject(receipt,{...metadata,savedAt:new Date().toISOString()}),
    current:()=>current()&&JSON.stringify(metadataWire(read()))===stable};
}
