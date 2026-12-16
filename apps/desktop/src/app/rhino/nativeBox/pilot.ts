import {captureNativeBoxScope,makeNative3dmBoxStager,type BoxBounds,type NativeBoxScope} from "./stage";
import type { CanonicalReply, CanonicalRequest } from "../../../api/canonicalKernel";

export const pilotLabel="Rhino 原生 3DM · 试点 · 仅认证盒";
export type PilotScope=NativeBoxScope&{
  available:boolean;authorityUnit:"m"|"unsupported";
  controlsGeneration:number;
  openIntent:number;
};
type Read=Extract<CanonicalRequest,{op:"read"}>;
type DownloadState="expired"|"needs-gesture"|"download-requested"|"failed";
type Ready={kind:"ready";requestDownload(explicitGesture:boolean):DownloadState};
type Result=Ready|{kind:"blocked"|"expired"|"failed"};

export function createNativeBoxPilot(
  read:()=>PilotScope,
  readCanonical:(request:Read)=>Promise<CanonicalReply>,
  encode:(bounds:BoxBounds)=>Promise<Uint8Array>,
  requestTemporaryDownload:(bytes:Uint8Array)=>void,
){
  let stamp:object={};
  let signature:unknown[]=[];
  let active:object|null=null;
  const stage=makeNative3dmBoxStager(read,readCanonical,encode);
  function observe(){
    const now=read();
    // Capture monotonically from committed host updates (layout effect) and
    // re-read from synchronous refs at await / output boundaries.
    const next=[now.available,now.authorityUnit,now.controlsGeneration,now.openIntent,
      now.session,now.revision,now.registry,
      now.meshes,now.curves,now.selection,now.curveSelection,now.layers,now.archPropsMap,
      now.locked,now.hidden,now.deleted,now.face,now.busy,now.mixed,now.extras,
      now.authoredBox,now.clippingActive,now.hasFaceMaterialOverrides];
    if(signature.length!==next.length||signature.some((v,i)=>v!==next[i])){signature=next;stamp={};}
    return {now,stamp};
  }
  async function prepare():Promise<Result>{
    const token=active={};
    try{
      const {now,stamp:initial}=observe();
      if(!now.available||now.authorityUnit!=="m")return {kind:"blocked"};
      const lease=captureNativeBoxScope(read);
      if(!lease)return {kind:"blocked"};
      const current=()=>active===token&&observe().stamp===initial&&lease.live();
      const result=await stage();
      if(!current())return {kind:"expired"};
      if(result.kind!=="staged")return {kind:"blocked"};
      let used=false;
      return {kind:"ready",requestDownload(explicitGesture){
        if(used)return "expired";
        if(!explicitGesture)return "needs-gesture";
        used=true;
        try {
          if(!current())return "expired";
          const bytes=result.takeCurrent();
          if(!bytes||!current())return "expired";
          // Same synchronous handler as the trusted explicit gesture. There
          // is no write handle, live-project Save, or legacy 3DM routing.
          requestTemporaryDownload(bytes);
          return "download-requested";
        }catch{return "failed";}
        finally{if(active===token)active=null;}
      }};
    }catch{return {kind:"failed"};}
  }
  return {prepare,observe,invalidate(){active=null;}};
}
