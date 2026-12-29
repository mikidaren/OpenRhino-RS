import type {createExactAppSessionV2} from "./exactAppSessionV2";

type Owner=ReturnType<typeof createExactAppSessionV2>;
type Report=(level:"result"|"info"|"error",message:string)=>void;
// The product JSON wire can spend 4 bytes per numeric file byte (255,).
// Keep room for the envelope and do not allocate for inadmissible files.
const MAX_FILE_BYTES=32*1024*1024;

export async function importExactNative3dmV2(
  op:Owner,file:File,eligible:()=>boolean,current:()=>boolean,report:Report,onPublished?:()=>void,
):Promise<void>{
  if(file.size===0){
    report("error","Exact Rhino .3dm: the selected file is empty.");return;
  }
  if(file.size<40){
    report("error","Exact Rhino .3dm: the selected file is too short to import (minimum 40 bytes).");return;
  }
  if(file.size>MAX_FILE_BYTES){
    report("error","Exact Rhino .3dm: the selected file exceeds the 32 MiB import limit.");return;
  }
  const original=op.active(),expected=op.current();
  if(original&&!expected||!original&&!eligible()){
    report("error","Exact Rhino .3dm: use a writable exact document or an empty scene.");return;
  }
  const fresh=()=>current()&&op.active()===original&&op.current()?.documentId===expected?.documentId&&
    op.current()?.revision===expected?.revision;
  let bytes:number[];
  try{ bytes=Array.from(new Uint8Array(await file.arrayBuffer())); }
  catch{ if(fresh())report("error","Exact Rhino .3dm: could not read the file.");return; }
  if(!fresh()||bytes.length!==file.size)return;
  const owner=original??await op.ensure(()=>current()&&eligible()),lease=op.current();
  if(!owner||!lease||!current()||op.active()!==owner||
    (expected&&(lease.documentId!==expected.documentId||lease.revision!==expected.revision)))return;
  const receipt=await owner.controller.execute(lease,{type:"import_3dm_document",bytes});
  if(receipt.kind==="published"){onPublished?.();report("result","Exact Rhino .3dm: document published to Rust history.");}
  else if(receipt.kind==="rejected")report("error","Exact Rhino .3dm: Rust refused the file ("+receipt.code+"). No geometry changed.");
  else report("error","Exact Rhino .3dm: could not confirm the import. No mesh fallback was used.");
}
