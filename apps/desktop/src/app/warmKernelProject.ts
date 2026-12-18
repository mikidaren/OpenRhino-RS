import type {KernelSessionCheckpoint} from "../api/kernelSession";
import type {KernelSessionProjectArchive} from "../core/kernelSessionProject";
import type {Tomo3DProjectFile} from "../core/projectIO";
import type {KernelReadReply} from "./kernelReadProjection";

export type WarmRestoreReply=Readonly<
  {ok:false;error:{code:string;message:string}}|
  (KernelReadReply&{
    restoreValidation?:{checkpointRevision:number;nextRevision:number};
    preview?:unknown;checkpoint?:unknown;
  })>;
export type WarmKernelLease=Readonly<{
  documentId:string;revision:number;
  /** Store session, stamp incl metadata, viewport/current file intent, and same live binding. */
  current():boolean;
  preflight(expectedRevision:number,checkpoint:KernelSessionCheckpoint):Promise<WarmRestoreReply>;
  restore(expectedRevision:number,checkpoint:KernelSessionCheckpoint):Promise<WarmRestoreReply>;
  publish(reply:KernelReadReply,metadata:Readonly<Tomo3DProjectFile>):boolean;
  quarantine(reason:string):void;
  release():void;
}>;
type Result=Readonly<{kind:"restored"|"stale"|"cancelled"}|{kind:"refused"|"quarantined";reason:string}>;
const refused=(reason:string):Result=>({kind:"refused",reason});

function freeze<T>(value:T):T {
  if(value&&typeof value==="object"){
    for(const item of Object.values(value))freeze(item);
    Object.freeze(value);
  }
  return value;
}
const certifiedRefusals=new Set(["invalidCheckpoint","invalidRequest","revisionOverflow"]);
const isolated=(v:Extract<WarmRestoreReply,{ok:true}>,doc:string)=>
  v.protocolVersion===1&&v.documentId===doc&&Array.isArray(v.bodies)&&v.preview===undefined&&v.checkpoint===undefined;

/** Staging and authorization are not publication. The sole write is a
 * same-document CAS; preview or preflight display never becomes live. */
export async function restoreSameKernelProject(archive:KernelSessionProjectArchive,
    acquire:(documentId:string)=>WarmKernelLease|undefined,
    confirm:()=>boolean|Promise<boolean>):Promise<Result> {
  // Decoder already bounds the nesting of an archive. Detach once so both
  // protocol calls get identical immutable inputs even if caller refs change.
  const held=freeze(structuredClone(archive));
  const checkpoint=held.kernelCheckpoint,documentId=checkpoint.documentId;
  const lease=acquire(documentId);
  if(!lease)return refused("No exclusive live Rust replacement lease.");
  const quarantine=(reason:string):Result=>{
    lease.quarantine(reason);
    return {kind:"quarantined",reason};
  };
  try {
    if(lease.documentId!==documentId)return refused("The checkpoint is not the live Rust document.");
    if(!lease.current())return {kind:"stale"};
    const revision=lease.revision,next=Math.max(revision,checkpoint.revision)+1;
    if(!Number.isSafeInteger(next))return refused("The Rust revision cannot advance.");
    let prepared:WarmRestoreReply;
    try {prepared=await lease.preflight(revision,checkpoint);}
    catch {return refused("Rust restore was not validated. Nothing was sent to replace the model.");}
    if(!lease.current())return {kind:"stale"};
    if(!prepared.ok)return refused(prepared.error.message);
    if(!isolated(prepared,documentId)||prepared.revision!==revision||
        prepared.restoreValidation?.checkpointRevision!==checkpoint.revision||
        prepared.restoreValidation.nextRevision!==next)
      return refused("Rust restore preflight did not match the active project.");
    let approved:boolean;
    try {approved=await confirm();}
    catch {return {kind:"cancelled"};}
    if(!lease.current())return {kind:"stale"};
    if(!approved)return {kind:"cancelled"};

    try {
      const applied=await lease.restore(revision,checkpoint);
      if(!applied.ok)return certifiedRefusals.has(applied.error.code)?refused(applied.error.message):
        quarantine("The active Rust revision could not be verified after Restore.");
      if(!lease.current()||!isolated(applied,documentId)||applied.revision!==next||
          applied.restoreValidation!==undefined||!lease.publish(applied,held.projectMetadata))
        return quarantine("Rust Restore could not be published at the verified host cut.");
      return {kind:"restored"};
    } catch {
      return quarantine("Rust Restore acknowledgment was not verified. No automatic retry.");
    }
  } finally {lease.release();}
}
