import type {createExactAuthoringV2,ExactAuthoringLeaseV2,ExactPreviewLeaseV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import {sameExactPreviewAuthorityV2,type ExactPreviewAuthorityV2} from "./exactPreviewAuthorityV2";

type Authoring=ReturnType<typeof createExactAuthoringV2<KernelReadProjectionV2>>;
type PreviewController=Pick<Authoring,"previewEdit"|"markPreviewRendered"|"commitPreview"|"cancelPreview">;
export type ExactSolidOperationV2="FilletEdge"|"ChamferEdge"|"Shell"|"OffsetSolid";
export type ExactSolidTargetV2=Readonly<{lease:ExactAuthoringLeaseV2;bodyId:string}&(
  {kind:"body"}|{kind:"edge";id:string}|{kind:"face";ids:readonly string[]}
)>;
export type ExactSolidPreviewCommandV2=
  | {type:"fillet_edge";target:{body:string;edge:string};radius:number;new_face:string}
  | {type:"chamfer_edge";target:{body:string;edge:string};distance:number;new_face:string}
  | {type:"shell_solid";body:string;inward_thickness:number;boundary:
      {kind:"sealed";void_shell:string}|{kind:"open";opening_faces:readonly string[]}}
  | {type:"offset_solid";body:string;signed_distance:number};

type Context=Readonly<{controller:PreviewController;binding:object;lease:ExactAuthoringLeaseV2}>&ExactPreviewAuthorityV2;
export type ExactSolidPreviewPortsV2={
  current():Context|undefined;
  /** Must query the active committed viewport's minting proof, never match a string ID alone. */
  resolve(brandedPick:object):ExactSolidTargetV2|undefined;
  prepare(name:ExactSolidOperationV2,raw:string,target:ExactSolidTargetV2):ExactSolidPreviewCommandV2|undefined;
};
export type ExactSolidPreviewReceiptV2=Readonly<{cache:KernelRenderCacheV2}>;

const sameLease=(a:ExactAuthoringLeaseV2,b:ExactAuthoringLeaseV2)=>
  a.documentId===b.documentId&&a.revision===b.revision;
const validId=(id:string)=>!!id&&id.trim()===id;
const positive=(v:number)=>Number.isFinite(v)&&v>0;
function matchesType(name:ExactSolidOperationV2,target:ExactSolidTargetV2){
  return name==="FilletEdge"||name==="ChamferEdge" ? target.kind==="edge"
    : name==="OffsetSolid" ? target.kind==="body" : target.kind!=="edge";
}
function sameTarget(a:ExactSolidTargetV2,b:ExactSolidTargetV2){
  return a.kind===b.kind&&a.bodyId===b.bodyId&&sameLease(a.lease,b.lease)&&
    (a.kind!=="edge"||(b.kind==="edge"&&a.id===b.id))&&
    (a.kind!=="face"||(b.kind==="face"&&a.ids.length===b.ids.length&&a.ids.every((id,i)=>id===b.ids[i])));
}
function matchesCommand(name:ExactSolidOperationV2,t:ExactSolidTargetV2,cmd:ExactSolidPreviewCommandV2){
  switch(cmd.type){
    case "fillet_edge":return name==="FilletEdge"&&t.kind==="edge"&&cmd.target.body===t.bodyId&&
      cmd.target.edge===t.id&&positive(cmd.radius)&&validId(cmd.new_face);
    case "chamfer_edge":return name==="ChamferEdge"&&t.kind==="edge"&&cmd.target.body===t.bodyId&&
      cmd.target.edge===t.id&&positive(cmd.distance)&&validId(cmd.new_face);
    case "offset_solid":return name==="OffsetSolid"&&t.kind==="body"&&cmd.body===t.bodyId&&
      Number.isFinite(cmd.signed_distance)&&cmd.signed_distance!==0;
    case "shell_solid":return name==="Shell"&&cmd.body===t.bodyId&&positive(cmd.inward_thickness)&&
      (cmd.boundary.kind==="sealed" ? t.kind==="body"&&validId(cmd.boundary.void_shell)
        : t.kind==="face"&&cmd.boundary.opening_faces.length===t.ids.length&&t.ids.every(
          id=>cmd.boundary.kind==="open"&&cmd.boundary.opening_faces.includes(id)));
  }
}

/** One gesture at a time across the underlying authoring controller. No
 * fallback edit exists; a current painted receipt can issue one commit only. */
export function createExactSolidPreviewToolV2(ports:ExactSolidPreviewPortsV2){
  let queue:Promise<void>=Promise.resolve();
  let activeCancel:(()=>void)|undefined;
  function serial<T>(task:()=>Promise<T>):Promise<T>{
    const next=queue.then(task);
    queue=next.then(()=>{},()=>{});
    return next;
  }
  return {
    arm(name:ExactSolidOperationV2,brandedPick:object,previewOwner:string){
      const live=ports.current(),picked=ports.resolve(brandedPick);
      if(!live||!picked||!sameLease(live.lease,picked.lease)||!matchesType(name,picked)||!validId(previewOwner)||
         !validId(picked.bodyId)||(picked.kind==="edge"&&!validId(picked.id))||
         (picked.kind==="face"&&(!picked.ids.length||new Set(picked.ids).size!==picked.ids.length||!picked.ids.every(validId))))
        return;
      const expected=Object.freeze({...live.lease}),{controller,binding}=live,bodyId=picked.bodyId;
      const authority={selectionVersion:live.selectionVersion,planeVersion:live.planeVersion};
      const target:ExactSolidTargetV2=Object.freeze({...picked,lease:expected,
        ...(picked.kind==="face"?{ids:Object.freeze([...picked.ids])}:{})});
      activeCancel?.();
      let closed=false,committing=false,version=0,pending:AbortController|undefined;
      let refusal:Readonly<{code:string;message?:string}>|undefined;
      let draft:{version:number;lease:ExactPreviewLeaseV2;receipt:ExactSolidPreviewReceiptV2;painted:boolean}|undefined;
      const valid=()=>{
        const context=ports.current(),source=ports.resolve(brandedPick);
        return !closed&&context?.controller===controller&&context.binding===binding&&sameLease(context.lease,expected)&&
          sameExactPreviewAuthorityV2(authority,context)&&!!source&&sameTarget(target,source);
      };
      async function retire(){
        const previous=draft;draft=undefined;
        if(previous)await controller.cancelPreview(expected,previous.lease);
      }
      function close(){
        if(closed)return;
        closed=true;version++;refusal=undefined;pending?.abort();
        if(activeCancel===close)activeCancel=undefined;
        void serial(retire).catch(()=>{});
      }
      activeCancel=close;
      return {
        get closed(){return closed;},
        get refusal(){return refusal;},
        preview(raw:string){
          if(closed||committing)return Promise.resolve(undefined);
          const requested=++version;refusal=undefined;
          pending?.abort();
          return serial(async()=>{
            if(requested!==version)return undefined;
            if(!valid()){close();await retire();return undefined;}
            const command=ports.prepare(name,raw,target);
            if(!command||!matchesCommand(name,target,command)){await retire();return undefined;}
            if(!valid()){close();await retire();return undefined;}
            const token=new AbortController();pending=token;
            try{
              const result=await controller.previewEdit(expected,previewOwner,bodyId,command,token.signal);
              if(result.kind!=="preview"){
                await retire();
                if(result.kind==="rejected"&&!token.signal.aborted&&requested===version&&valid())
                  refusal={code:result.code,...(result.message?{message:result.message}:{})};
                return undefined;
              }
              const {lease,projection}=result;
              const cache=projection.caches.find(c=>c.bodyId===bodyId);
              if(token.signal.aborted||requested!==version||!valid()||!cache||
                 !sameLease(lease,expected)||lease.owner!==previewOwner||lease.bodyId!==bodyId||
                 result.revision!==expected.revision){
                draft=undefined;
                await controller.cancelPreview(expected,lease);
                return undefined;
              }
              const receipt=Object.freeze({cache});
              draft={version:requested,lease,receipt,painted:false};
              return receipt;
            }catch{
              await retire();
              return undefined;
            }finally{
              if(pending===token)pending=undefined;
            }
          });
        },
        markRendered(receipt:ExactSolidPreviewReceiptV2){
          if(!valid()){close();return false;}
          if(committing||draft?.receipt!==receipt||draft.version!==version||
             !controller.markPreviewRendered(expected,draft.lease))return false;
          draft.painted=true;
          return true;
        },
        confirm(receipt:ExactSolidPreviewReceiptV2){
          if(!valid()){close();return Promise.resolve(false);}
          if(committing||!draft?.painted||draft.receipt!==receipt||draft.version!==version)
            return Promise.resolve(false);
          const ready=draft;committing=true;
          return serial(async()=>{
            if(!valid()||draft!==ready){close();await retire();return false;}
            try{
              const result=await controller.commitPreview(expected,ready.lease);
              if(result.kind!=="published"){
                const detail=result.kind==="rejected"&&valid()?{code:result.code,...(result.message?{message:result.message}:{})}:undefined;
                close();await retire();refusal=detail;return false;
              }
              draft=undefined;close();
              return true;
            }catch{close();await retire();return false;}
          });
        },
        cancel:close,
      };
    },
    cancel(){activeCancel?.();},
  };
}
