import {readKernelSessionReplyV2,type KernelSessionReplyInputV2} from "../api/kernelSessionReplyV2";
import type {Tomo3DProjectFile} from "../core/projectIO";
import {createNativeDisplayPagesV2,projectNativeDisplayIndexV2,type NativeDisplayIndexV2,type NativeDisplayPreviewFrameV2,type KernelReadLeaseV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";

const PAGE=256; // display scheduling size, never a geometry/admission limit
export type NativeOpeningPreviewDriverV2=Readonly<{
  desired:()=>{key:object;ids:readonly string[]};
  present:(frame:NativeDisplayPreviewFrameV2,key:object)=>Promise<void>;
  progress:(loaded:number,total:number)=>void;
  cancelled:()=>boolean;fullFallback:()=>boolean;close:()=>void;
}>;
export type NativeOpeningPreviewV2=(index:NativeDisplayIndexV2,metadata:Tomo3DProjectFile)=>Promise<NativeOpeningPreviewDriverV2|undefined>;

/** Prefetch missing visible geometry before background pages. The detached
 * driver never receives an editable candidate; only a complete verified root
 * list at the same revision returns the full projection to the ordinary host. */
export async function runNativeDisplayOpenV2(port:(input:string)=>Promise<KernelSessionReplyInputV2>,lease:KernelReadLeaseV2,chordTolerance:number,
  current:()=>boolean,metadata:Tomo3DProjectFile,presenter:NativeOpeningPreviewV2):Promise<KernelReadProjectionV2|undefined>{
  if(metadata.displayMode!==undefined&&metadata.displayMode!=="shaded"&&metadata.displayMode!=="concept")return;
  const send=async(op:string,fields:object={})=>readKernelSessionReplyV2(await port(JSON.stringify({protocolVersion:2,documentId:lease.documentId,
    expectedRevision:lease.revision,op,...fields})));
  let index:NativeDisplayIndexV2|undefined;
  try{index=projectNativeDisplayIndexV2(await send("read_display_index"),lease);}catch{/* Older kernel: ordinary full read. */}
  if(!current())throw Error("Rust project open was superseded.");
  if(!index||index.roots.length<=PAGE||!index.roots.some(row=>row.bounds))return;
  let driver:NativeOpeningPreviewDriverV2|undefined;try{driver=await presenter(index,metadata);}catch{if(!current())throw Error("Rust project open was superseded.");return;}
  if(!driver)return;
  const pages=createNativeDisplayPagesV2(index);let presented:object|undefined;
  const check=()=>{if(!current()||driver.cancelled())throw Error("Rust project open was superseded or cancelled.");};
  try{
    while(true){
      check();if(driver.fullFallback())return;
      if(presented){const complete=pages.complete();if(complete)return complete;}
      const desired=driver.desired(),wanted=pages.wanted(desired.ids);if(!wanted)return;
      const missing=pages.missing(wanted);
      if(!missing.length&&presented!==desired.key){
        const frame=pages.preview(wanted);if(!frame)return;
        try{await driver.present(frame,desired.key);}catch{check();return;}check();presented=desired.key;continue;
      }
      const complete=pages.complete();if(complete)return complete;
      const entityIds=(missing.length?missing:pages.remaining()).slice(0,PAGE);
      if(!entityIds.length)return;
      let raw:unknown;try{raw=await send("read_display_page",{chordTolerance,entityIds,definitionObjectIds:[]});}catch{check();return;}
      check();if(!pages.accept(raw,entityIds))return;
      driver.progress(pages.loaded(),index.roots.length);
    }
  }finally{driver.close();}
}
