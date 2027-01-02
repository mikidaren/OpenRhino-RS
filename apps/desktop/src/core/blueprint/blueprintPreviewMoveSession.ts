import type {BlueprintGraph,EvaluationResult,NodeSpec,Vec3} from "../../types/blueprint";
import {planPreviewMove,type ExactBodyMoveReceipt} from "./blueprintPreviewMove";

type Live = Readonly<{graph:BlueprintGraph;publication:object;documentId?:string;revision:number;layerVersion:number}>;
type Address = Readonly<{node:string;port:string}>;
type Candidate = Readonly<{graph:BlueprintGraph;result:EvaluationResult;output:Address}>;
type Ports = {
  read():Live|undefined;
  catalog?():ReadonlyMap<string,NodeSpec>;
  evaluate(graph:BlueprintGraph,output:Address):Promise<EvaluationResult>;
  // The host presents exact native display and resolves after its real frame
  // (or a frame opportunity for an offscreen candidate), not a model write.
  show(result:EvaluationResult|null,output:Address|undefined,owner:object):Promise<boolean|void>|boolean|void;
  linked(base:Live,graph:BlueprintGraph,output:Address):Promise<boolean>|boolean;
  independent(base:Live,candidate:Candidate):Promise<boolean>|boolean;
};
const same = (a:Live,b:Live|undefined) => !!b&&a.graph===b.graph&&a.publication===b.publication&&
  a.documentId===b.documentId&&a.revision===b.revision&&a.layerVersion===b.layerVersion;
function exactSingleBody(result:EvaluationResult,output:Address):boolean {
  const exact=result.exactBlueprint;
  if(!exact?.complete)return false;
  const pin=exact.pins.find(p=>p.node===output.node&&p.port===output.port);
  if(!pin||pin.status!=="ready"||pin.memberCount!==undefined)return false;
  const members=exact.visuals?.filter(v=>v.node===output.node&&v.port===output.port)??[];
  return members.length===1&&result.meshes.filter(m=>m.id===members[0]!.entityId).length===1;
}

/** A gesture stages only an immutable graph. Linked edits have one graph
 * history owner; independent edits have one native Bake owner. Neither
 * writes before confirmation. */
export class BlueprintPreviewMoveSession {
  private readonly displayOwner={};
  private sequence=0;
  private active=true;
  private confirming=false;
  private candidate?:Candidate;
  private pending?:Promise<boolean>;
  private lastOffset?:Vec3;
  private flight:Promise<unknown>=Promise.resolve();
  constructor(private readonly ports:Ports,private readonly base:Live,
    private readonly receipt:ExactBodyMoveReceipt,private readonly mode:"linked"|"independent",
    private readonly ids:Readonly<{node:string;wire:string}>){ }
  private current(){return this.active&&same(this.base,this.ports.read());}
  private async clear(){try{await this.ports.show(null,undefined,this.displayOwner);}catch{/* No geometry authority belongs to a retired display. */}}
  update(offset:Vec3):Promise<boolean> {
    if(this.confirming||!this.current())return Promise.resolve(false);
    const last=this.lastOffset;
    if(last&&this.pending&&last.x===offset.x&&last.y===offset.y&&last.z===offset.z)return this.pending;
    this.lastOffset={...offset};
    const sequence=++this.sequence;
    this.candidate=undefined;
    const plan=planPreviewMove({graph:this.base.graph,publication:this.base.publication,
      receipt:this.receipt,mode:this.mode,ids:this.ids,offset,catalog:this.ports.catalog?.()});
    if(plan.kind==="unchanged"||plan.kind==="unavailable"){
      void this.clear();this.pending=undefined;return Promise.resolve(false);
    }
    const graph=plan.kind==="linked"?plan.draft:plan.temporary;
    // Serialize native worker evaluations, not frame acknowledgments. A
    // new mouse sample can replace and retire an unpainted earlier ghost.
    const evaluated=this.flight.then(()=>this.current()&&sequence===this.sequence?this.ports.evaluate(graph,plan.output):undefined);
    this.flight=evaluated.catch(()=>undefined);
    const pending=(async()=>{
      try{
        const result=await evaluated;
        if(!this.current()||sequence!==this.sequence)return false;
        if(!result||!exactSingleBody(result,plan.output)){await this.clear();return false;}
        if(await this.ports.show(result,plan.output,this.displayOwner)===false)return false;
        if(!this.current()||sequence!==this.sequence)return false;
        this.candidate={graph,result,output:plan.output};return true;
      }catch{
        if(this.current()&&sequence===this.sequence)await this.clear();
        return false;
      }
    })();
    this.pending=pending;
    void pending.then(ok=>{if(!ok&&sequence===this.sequence)this.lastOffset=undefined;});
    return pending;
  }
  cancel(){if(!this.active)return;this.active=false;++this.sequence;this.candidate=undefined;void this.clear();}
  async confirm():Promise<boolean>{
    if(this.confirming||!this.current())return false;
    this.confirming=true;
    try{
      if(!await this.pending||!this.current()||!this.candidate)return false;
      const candidate=this.candidate;
      // After dispatch this gesture cannot dispatch again, even while its
      // single host transaction is being acknowledged.
      this.active=false;++this.sequence;this.candidate=undefined;
      return await(this.mode==="linked"?this.ports.linked(this.base,candidate.graph,candidate.output):this.ports.independent(this.base,candidate));
    }finally{this.confirming=false;await this.clear();}
  }
}
