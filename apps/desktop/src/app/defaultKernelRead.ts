import {createKernelSessionTransport,type KernelSessionTransport,type KernelSessionCommand,type KernelSessionCheckpoint} from "../api/kernelSession";
import type {KernelSessionProjectArchive} from "../core/kernelSessionProject";
import {restoreSameKernelProject} from "./warmKernelProject";
import type {ColdKernelOpen} from "./kernelSessionProjectHost";
import type {DocumentStore} from "./documentStore";
import {uid} from "./sceneHelpers";

export type DefaultKernelCommand=Readonly<{
  ready:()=>boolean;
  ownsHistory:()=>boolean;
  checkpoint?:()=>Promise<KernelSessionCheckpoint>;
  warmRestore?:(archive:KernelSessionProjectArchive,current:()=>boolean,confirm:()=>boolean)=>
    ReturnType<typeof restoreSameKernelProject>;
  run:(command:Extract<KernelSessionCommand,{op:"apply"}>["command"]|"undo"|"redo",current?:()=>boolean)=>Promise<boolean>;
}>;

/** Default App transport. Only the narrow App terminal passes scoped commands.
 * Every effect instance owns a different Rust document ID even under StrictMode.
 * Cleanup can close only the session that this exact instance opened. */
export function startDefaultKernelRead<E>(store:DocumentStore<E>,failure:(message:string)=>void,
    create:(documentId:string)=>KernelSessionTransport=createKernelSessionTransport,
    attach?:(commands:DefaultKernelCommand|null)=>void, commandFailure=failure, prepared?:ColdKernelOpen) {
  if(store.getSnapshot().exactRegistry)return; // prior verified exact archives retain their existing carrier
  const documentId=prepared?.reply.documentId??uid("kernel"),binding=store.bindKernelReadProjection(documentId,prepared?.token);
  if(!binding)return;
  let transport=prepared?.carrier,alive=true,pending=false,uncertain=false,
      openedRevision=prepared?.reply.revision;
  const report=(detail:string)=>{
    if(alive&&binding.current())failure("Rust kernel unavailable. Exact authoring is closed. "+detail);
  };
  const closeOwn=()=>{
    const carrier=transport;
    transport=undefined;
    if(carrier)void carrier.retire().catch(()=>carrier.dispose());
  };
  const ready=()=>!!transport&&alive&&binding.current()&&!pending&&!uncertain&&openedRevision!==undefined;
  attach?.(Object.freeze<DefaultKernelCommand>({
    ready,ownsHistory:()=>alive&&binding.current()&&(pending||uncertain||(openedRevision??0)>0),
    async checkpoint() {
      if(!ready())throw Error("Rust checkpoint is unavailable or busy.");
      const carrier=transport!,revision=openedRevision!;
      pending=true;
      try {
        const reply=await carrier.request({op:"checkpoint"});
        if(!alive||!binding.current()||transport!==carrier||openedRevision!==revision||
            !reply.ok||reply.documentId!==documentId||reply.revision!==revision||
            reply.checkpoint?.documentId!==documentId||reply.checkpoint.revision!==revision)
          throw Error("Rust checkpoint no longer matches the active project.");
        return reply.checkpoint;
      } finally{pending=false;}
    },
    warmRestore(archive,current,confirm) {
      return restoreSameKernelProject(archive,requested=>{
        if(requested!==documentId||!ready()||!current()||!binding.holdAuthoring())return;
        const carrier=transport!,revision=openedRevision!;
        pending=true;
        return {documentId,revision,
          current:()=>alive&&binding.current()&&transport===carrier&&openedRevision===revision&&current(),
          preflight:(expectedRevision,checkpoint)=>carrier.request({op:"validateRestore",expectedRevision,checkpoint}),
          restore:(expectedRevision,checkpoint)=>carrier.request({op:"restore",expectedRevision,checkpoint}),
          publish:reply=>{
            if(!binding.accept(reply,revision))return false;
            openedRevision=reply.revision;
            return true;
          },
          quarantine:reason=>{uncertain=true;binding.dispose();commandFailure(reason+" The previous display is read-only.");},
          release:()=>{if(!uncertain)binding.releaseAuthoring();pending=false;},
        };
      },confirm);
    },
    async run(command,current=()=>true) {
      if(!ready()||!current()||!binding.holdAuthoring()){commandFailure("Rust command unavailable or expired. Nothing was sent.");return false;}
      const expectedRevision=openedRevision!,carrier=transport!;
      pending=true;
      try {
        const reply=await carrier.request(typeof command==="string"?{op:command,expectedRevision}:
          {op:"apply",expectedRevision,command});
        if(!alive||!binding.current()||transport!==carrier)return false;
        if(!reply.ok){
          if(reply.error.code==="staleRevision")uncertain=true;
          commandFailure("Rust refused the command: "+reply.error.message);
          return false;
        }
        if(reply.revision!==expectedRevision+1||!binding.accept(reply,expectedRevision)){
          uncertain=true;commandFailure("Rust state could not be verified. Commands are closed until a new document.");return false;
        }
        openedRevision=reply.revision;
        return true;
      } catch {
        if(alive&&binding.current()){
          uncertain=true;commandFailure("Rust did not acknowledge the command. Commands are closed until a new document.");
        }
        return false;
      } finally {if(!uncertain)binding.releaseAuthoring();pending=false;}
    },
  }));
  if(!prepared)try {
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
  // Retirement revokes local receipts and drains this unique carrier only.
  return ()=>{
    alive=false;binding.dispose();attach?.(null);closeOwn();
  };
}
