import {applyExactLayerPanelActionV2,type ExactLayerPanelActionV2,type ExactDocumentEditHostV2} from "./exactDocumentEditV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

type Pending=Extract<ExactLayerPanelActionV2,{kind:"add"|"color"}>;
type Owner={documentId:string;controller:NonNullable<ReturnType<ExactDocumentEditHostV2["owner"]>>};
type Gate<T extends Owner>={
  session():object;workspaceRevision():number;eligibleBlank():boolean;active():T|undefined;epoch():object|undefined;
  ensure(allowed:()=>boolean,fresh:{epoch:object;claim(o:T):boolean}):Promise<T|undefined>;
  view():KernelReadProjectionV2|undefined;
  log(kind:"info"|"result"|"error",text:string):void;select(name:string):void;
};
type Batch<T extends Owner>={session:object;pending:Pending[];owner?:T;done:Promise<void>};
/** A first layer on a truly blank Rhino canvas is a real modeling intent.
 * Return false before taking ownership for existing exact/legacy projects:
 * their regular layer routing stays unchanged. Never manufacture shell layers. */
export function createBlankNativeLayerV2<T extends Owner>(){
  let job:Batch<T>|undefined;
  return {tryAdd(p:Gate<T>,action:ExactLayerPanelActionV2){
    if(action.kind!=="add"&&(action.kind!=="color"||(action.name.trim().toLowerCase()!=="default"&&!action.shell)||
      action.color.length!==3||action.color.some(value=>!Number.isInteger(value)||value<0||value>255)))return false;
    const session=p.session();
    if(job?.session===session){job.pending.push(action);return true;}
    if(p.view())return false;
    if(p.active()){p.log("info","Layer: wait for the current native document before editing a layer.");return true;}
    if(!p.eligibleBlank())return false;
    const epoch=p.epoch();if(!epoch)return false;
    const revision=p.workspaceRevision(),b:Batch<T>={session,pending:[action],done:Promise.resolve()};job=b;
    const same=()=>job===b&&p.session()===session;
    const allowed=()=>same()&&(b.owner?p.active()===b.owner:!p.active()&&p.workspaceRevision()===revision&&p.eligibleBlank()&&p.epoch()===epoch);
    b.done=(async()=>{
      const o=await p.ensure(allowed,{epoch,claim(o){if(!allowed())return false;b.owner=o;return true;}});
      const first=p.view();
      if(!o||o!==b.owner||!same()||p.active()!==o||first?.documentId!==o.documentId||first.revision!==0||
          first.undoDepth!==0||first.redoDepth!==0||first.documentGraph||first.caches.length||first.curveCaches?.length||first.pointCaches?.length||first.unavailable.length){
        if(same())p.log("error","Layer: blank native document changed before editing the layer. No shell layer was created.");return;
      }
      const current=()=>same()&&p.active()===o;
      const host:ExactDocumentEditHostV2={view:()=>current()?p.view():undefined,owner:()=>current()?o.controller:undefined,session:p.session};
      // Serial additions through the existing native initialize/layer/readback
      // path; a quick second Add must not fall through to the shell or race r0.
      while(current()&&b.pending.length){
        const next=b.pending.shift()!,prior=host.view();if(!prior||prior.documentId!==o.documentId)return;
        const applied=await new Promise<boolean>(resolve=>{
          let confirmed=false;
          const verify=()=>{
            const v=host.view(),g=v?.documentGraph;
            if(v?.documentId!==o.documentId||v.revision<=prior.revision||g?.status!=="ready")return false;
            const layers=g.layers.filter(l=>l.name.trim().toLowerCase()===next.name.trim().toLowerCase());
            return layers.length===1&&!!layers[0].id&&next.color.every((value,i)=>layers[0].color[i]===value);
          };
          const handled=applyExactLayerPanelActionV2(host,next,(kind,text)=>{
            if(kind==="result"&&next.kind==="color")confirmed=verify();
            if(current())p.log(kind==="result"&&!confirmed?"error":kind,kind==="result"&&!confirmed?"Layer: native creation was not verified.":text);
            resolve(confirmed);
          },name=>{
            if(next.kind!=="add"||!verify())return;
            confirmed=true;p.select(name);
          });
          if(!handled)resolve(false);
        });
        if(!applied)return;
      }
    })().catch(()=>{if(same())p.log("error","Layer: native creation could not be verified. No shell fallback was used.");})
      .finally(()=>{if(job===b)job=undefined;});
    return true;
  },settled:()=>job?.done??Promise.resolve()};
}
