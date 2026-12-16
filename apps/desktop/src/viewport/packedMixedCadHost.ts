/** Private mixed Host; only the separately gated Desktop candidate may call it. */
import {isPackedMixedDxfReceipt,type PackedMixedDxfReceipt} from "../cad/packedMixedDxfReceipt";
import type {CurveData} from "../types/blueprint";
import type {PackedCadSnapScope} from "./packedCadSnapLifecycle";
import {PackedEndMidSnap,type PackedSnapLease} from "./packedEndMidSnap";
import {MixedCadPackQueue,type MixedCadJob,type MixedCadPackTask,type MixedCadReply} from "./packedCadMixedTransfer";

export interface MixedCadHostAuthority {
  readonly lease:PackedSnapLease;
  readonly curves:readonly CurveData[];
  readonly hiddenIds:ReadonlySet<string>;
}
export interface MixedCadHostTransport {
  request(job:MixedCadJob,signal:AbortSignal):Promise<MixedCadReply>;
  dispose():void;
}
type Scope=PackedCadSnapScope&{readonly command:"Line"|null;readonly gridSnap:boolean};
type Route={route:"legacy"|"matching-legacy"|"waiting"}|{route:"packed";receiver:PackedEndMidSnap};
type Entry={
  receipt:PackedMixedDxfReceipt;
  authority:MixedCadHostAuthority;
  task:MixedCadPackTask;
  stage:"packing"|"worker"|"validate"|"ready"|"failed";
  receiver:PackedEndMidSnap;
  abort:AbortController;
  deadline:number;
};
const equal=(a:PackedSnapLease,b:PackedSnapLease)=>a.session===b.session&&a.geometryRevision===b.geometryRevision&&
  a.visibility===b.visibility&&a.visibilityRevision===b.visibilityRevision;
const supports=(flag:unknown,s:Scope)=>flag==="1"&&s.enabled&&s.rhino&&s.layout==="single"&&s.preset==="top"&&
  s.knownUnclipped&&s.osnapEnabled&&!s.gridSnap&&s.filterKinds.length>0&&s.filterKinds.every(kind=>kind==="End"||kind==="Mid")&&
  (s.command==="Line"||s.command===null);

export class PackedMixedCadHost {
  #entry:Entry|null=null;
  #transport:MixedCadHostTransport|null=null;
  #sequence=0;
  #queue:MixedCadPackQueue;
  constructor(
    private readonly read:()=>MixedCadHostAuthority|null,
    private readonly exactLegacyReady:(lease:PackedSnapLease)=>boolean,
    private readonly makeTransport:()=>MixedCadHostTransport,
    private readonly now=()=>performance.now(),
    private readonly timeout=25_000,
  ){
    this.#queue=new MixedCadPackQueue(()=>this.read()?.lease??null,this.now);
  }
  #matches(entry:Entry){
    const live=this.read();
    return live&&equal(live.lease,entry.authority.lease)&&live.curves===entry.authority.curves&&
      live.hiddenIds===entry.authority.hiddenIds&&live.curves===entry.receipt.curves?live:null;
  }
  #stay(entry:Entry){return this.#entry===entry&&!entry.abort.signal.aborted&&this.#matches(entry);}
  #refresh(){
    const current=this.#entry;
    if(current&&!this.#matches(current))this.cancel();
    return this.#entry;
  }
  prepare(flag:unknown,scope:Scope,receipt:PackedMixedDxfReceipt|null):boolean {
    const old=this.#refresh(),live=this.read();
    if(!supports(flag,scope)||!live||!receipt||!isPackedMixedDxfReceipt(receipt)||live.curves!==receipt.curves){
      if(old)this.cancel();
      return false;
    }
    if(old?.receipt===receipt)return old.stage!=="failed";
    if(old)this.cancel();
    const task=this.#queue.schedule(++this.#sequence,live.lease,{
      curves:live.curves,hiddenIds:live.hiddenIds,source:receipt.scope,
    });
    if(!task)return false;
    // Receiver closure is tied to the exact prepared entry, not merely its
    // numeric revisions. Explicit Cancel revokes same-document receipts too.
    let entry:Entry;
    const receiver=new PackedEndMidSnap(()=>this.#stay(entry)?entry.authority.lease:null,this.now);
    entry={receipt,authority:live,task,receiver,stage:"packing",abort:new AbortController(),deadline:this.now()+this.timeout};
    this.#entry=entry;
    return true;
  }
  #fail(entry:Entry){
    entry.stage="failed";entry.abort.abort();entry.task.cancel();
    this.#transport?.dispose();this.#transport=null;
  }
  step(){
    const entry=this.#refresh();
    if(!entry||entry.stage==="ready"||entry.stage==="failed")return;
    if(this.now()>=entry.deadline){this.#fail(entry);return;}
    const {lease}=entry.authority;
    if(entry.stage==="validate"){
      const result=entry.receiver.validate(lease,1024,2);
      if(result.state==="ready")entry.stage="ready";
      else if(result.state!=="pending")this.#fail(entry);
      return;
    }
    if(entry.stage!=="packing")return;
    const packed=entry.task.step(512,2);
    if(packed.phase==="unsupported"||packed.phase==="stale"||packed.phase==="cancelled"){this.#fail(entry);return;}
    if(packed.phase!=="awaiting-transfer")return;
    const issue=entry.task.take();
    if(!issue||!this.#stay(entry)){this.#fail(entry);return;}
    const token=entry.receiver.begin(lease);
    entry.stage="worker";
    try{
      this.#transport??=this.makeTransport();
      void this.#transport.request(issue.job,entry.abort.signal).then(reply=>{
        if(!this.#stay(entry))return;
        if(this.now()>=entry.deadline||issue.adoption(reply,this.exactLegacyReady)!=="validate-packed"||reply.status!=="ready"||
          entry.receiver.receive(token,lease,reply.packet)!=="pending"){this.#fail(entry);return;}
        entry.stage="validate";
      },()=>{if(this.#stay(entry))this.#fail(entry);});
    }catch{this.#fail(entry);}
  }
  route(flag:unknown,scope:Scope):Route {
    const entry=this.#refresh();
    if(!supports(flag,scope)||scope.command!=="Line"||!entry)return {route:"legacy"};
    if(entry.stage==="ready")return {route:"packed",receiver:entry.receiver};
    return {route:this.exactLegacyReady(entry.authority.lease)?"matching-legacy":"waiting"};
  }
  needsExactLegacy(){return this.#refresh()?.stage==="failed";}
  workStage(){return this.#refresh()?.stage??null;}
  cancel(){
    const old=this.#entry;this.#entry=null;old?.abort.abort();this.#queue.cancel();
    this.#transport?.dispose();this.#transport=null;
  }
}
