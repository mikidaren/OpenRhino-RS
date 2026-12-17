import {createKernelSessionTransport,type KernelSessionTransport} from "../api/kernelSession";
import type {DocumentStore} from "./documentStore";
import {uid} from "./sceneHelpers";

/** Default App startup transport, not an authoring or file migration route.
 * Every effect instance owns a different Rust document ID even under StrictMode.
 * Cleanup can close only the session that this exact instance opened. */
export function startDefaultKernelRead<E>(store:DocumentStore<E>,failure:(message:string)=>void,
    create:(documentId:string)=>KernelSessionTransport=createKernelSessionTransport) {
  if(store.getSnapshot().exactRegistry)return; // prior verified exact archives retain their existing carrier
  const documentId=uid("kernel"),binding=store.bindKernelReadProjection(documentId);
  if(!binding)return;
  let transport:KernelSessionTransport|undefined,alive=true,openedRevision:number|undefined;
  const report=(detail:string)=>{
    if(alive&&binding.current())failure("Rust kernel unavailable. Exact authoring is closed. "+detail);
  };
  const closeOwn=()=>{
    const carrier=transport,revision=openedRevision;
    if(!carrier)return;
    transport=undefined;
    if(revision===undefined){carrier.dispose();return;}
    void carrier.request({op:"close",expectedRevision:revision}).catch(()=>{}).finally(()=>carrier.dispose());
  };
  try {
    const carrier=transport=create(documentId);
    void carrier.request({op:"open"}).then(reply=>{
      if(reply.ok)openedRevision=reply.revision;
      if(!alive||!binding.current()){closeOwn();return;}
      if(!reply.ok){report(reply.error.message);closeOwn();return;}
      if(!binding.accept(reply,undefined)){report("The initial document projection was refused.");closeOwn();}
    }).catch(error=>{
      report(error instanceof Error?error.message:"The default session did not open.");
      closeOwn();
    });
  } catch(error) {
    report(error instanceof Error?error.message:"The default transport did not start.");
    closeOwn();
  }
  // An outstanding native Open may complete after cleanup. In that case the
  // old promise can close only its own unique id, without publishing anything.
  return ()=>{
    alive=false;binding.dispose();
    if(openedRevision!==undefined)closeOwn();
  };
}
