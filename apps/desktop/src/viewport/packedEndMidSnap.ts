/** Probe-only packed S6 End/Mid receiver; no UI, caller registration or worker setup. */
import type { CameraPreset } from "../types/blueprint";
import {
  computeInteractivePoint,findOsnapHit,OSNAP_ORDER,osnapFilterEnabled,
  type ComputeInteractivePointContext,type FindOsnapHitContext,type SnapCandidate,
} from "./osnap";
import { aperturePlanes } from "./snapPointIndex";

/** Same wire shape and kinds as osnap-cold-worker-budget.cjs. */
export interface PackedSnapWire {
  readonly xyz:Float64Array; readonly tags:Uint8Array;
  readonly bounds:Float64Array; readonly links:Uint32Array; readonly order:Uint32Array;
}
export interface PackedSnapLease {
  readonly session:object; readonly geometryRevision:number;
  readonly visibility:object; readonly visibilityRevision:number;
}
const NONE=0xffffffff,MAX_POINTS=2_000_000,MAX_CHUNK=8192;
const kindOf=(tag:number):"End"|"Mid"|undefined=>tag===0?"End":tag===2?"Mid":undefined;
const same=(a:any,b:any)=>!!a&&!!b&&typeof a==="object"&&typeof b==="object"&&
  a.session===b.session&&a.geometryRevision===b.geometryRevision&&
  a.visibility===b.visibility&&a.visibilityRevision===b.visibilityRevision;
function validLease(x:any){
  if(!x||typeof x!=="object")return false;
  return !!x.session&&typeof x.session==="object"&&!!x.visibility&&typeof x.visibility==="object"&&
    Number.isSafeInteger(x.geometryRevision)&&x.geometryRevision>=0&&Number.isSafeInteger(x.visibilityRevision)&&x.visibilityRevision>=0;
}
function full(w:PackedSnapWire):ArrayBuffer[]|null {
  if(!w||typeof w!=="object"||!(w.xyz instanceof Float64Array)||!(w.tags instanceof Uint8Array)||!(w.bounds instanceof Float64Array)||
      !(w.links instanceof Uint32Array)||!(w.order instanceof Uint32Array))return null;
  const count=w.tags.length,nodes=w.links.length/4;
  if(count<129||count>MAX_POINTS||w.xyz.length!==3*count||w.order.length!==count||
      !Number.isInteger(nodes)||nodes<1||nodes>2*count-1||w.bounds.length!==6*nodes)return null;
  const arrays=[w.xyz,w.tags,w.bounds,w.links,w.order], buffers: ArrayBuffer[] = [];
  for(const view of arrays){
    if(!(view.buffer instanceof ArrayBuffer)||view.byteOffset!==0||view.byteLength!==view.buffer.byteLength||
      buffers.includes(view.buffer))return null;
    buffers.push(view.buffer);
  }
  return buffers;
}

class PackedValidator {
  readonly seen:Uint8Array;
  readonly parent:Uint8Array;
  #phase=0;
  #i=0;
  #slot=-1;
  constructor(readonly wire:PackedSnapWire){
    this.seen=new Uint8Array(wire.tags.length);this.parent=new Uint8Array(wire.links.length/4);
  }
  /** One amortized unit per exact point, node, parent relation check or leaf point. */
  visit(): "progress"|"ready"|"invalid" {
    const w=this.wire,n=w.tags.length,count=this.parent.length,i=this.#i,k=i*4,b=i*6;
    if(this.#phase===0){
      if(i===n){this.#phase++;this.#i=0;return "progress";}
      const ordinal=w.order[i];
      const xyz=i*3;
      if(!Number.isInteger(ordinal)||ordinal<0||ordinal>=n||this.seen[ordinal]||w.tags[i]>4||!Number.isFinite(w.xyz[xyz])||
         !Number.isFinite(w.xyz[xyz+1])||!Number.isFinite(w.xyz[xyz+2]))return "invalid";
      this.seen[ordinal]=1;this.#i++;return "progress";
    }
    if(this.#phase===1){
      if(i===count){this.#phase++;this.#i=0;return "progress";}
      const from=w.links[k],to=w.links[k+1],l=w.links[k+2],r=w.links[k+3];
      if(!Number.isInteger(from)||!Number.isInteger(to)||from<0||from>=to||to>n||(i===0&&(from!==0||to!==n)))return "invalid";
      for(let j=0;j<3;j++)if(!Number.isFinite(w.bounds[b+j])||!Number.isFinite(w.bounds[b+3+j])||
         w.bounds[b+j]>w.bounds[b+3+j])return "invalid";
      if((l===NONE)!==(r===NONE))return "invalid";
      if(l!==NONE){
        if(l<=i||r<=i||l>=count||r>=count||l===r||this.parent[l]||this.parent[r]||
          w.links[l*4]!==from||w.links[l*4+1]!==w.links[r*4]||w.links[r*4+1]!==to)return "invalid";
        for(const child of [l,r])for(let j=0;j<3;j++){
          if(w.bounds[child*6+j]<w.bounds[b+j]||w.bounds[child*6+3+j]>w.bounds[b+3+j])return "invalid";
        }
        this.parent[l]=this.parent[r]=1;
      }
      this.#i++;return "progress";
    }
    if(this.#phase===2){
      if(i===count){this.#phase++;this.#i=0;return "progress";}
      if(this.parent[i]!==Number(i>0))return "invalid";
      this.#i++;return "progress";
    }
    if(i===count)return "ready";
    if(w.links[k+2]!==NONE){this.#i++;return "progress";}
    if(this.#slot<0)this.#slot=w.links[k];
    if(this.#slot===w.links[k+1]){this.#slot=-1;this.#i++;return "progress";}
    if(this.#slot<0||this.#slot>=n)return "invalid";
const point=w.order[this.#slot++]*3;
if(!Number.isInteger(point)||point<0||point+2>=w.xyz.length)return "invalid";
    for(let j=0;j<3;j++)if(w.xyz[point+j]<w.bounds[b+j]||w.xyz[point+j]>w.bounds[b+3+j])return "invalid";
    return "progress";
  }
}
type RawPick=ReturnType<typeof findOsnapHit>;
type Calculated=ReturnType<typeof computeInteractivePoint>;
export interface PackedPointEvidence {
  readonly raw:RawPick;
  readonly landed:Calculated;
  readonly nodes:number;
  readonly candidatesVisited:number;
  readonly pointsEmitted:number;
}
export type PackedSnapResult =
  | { state:"pending"|"stale"|"invalid"|"unsupported" }
  | { state:"ready";evidence:PackedPointEvidence };
type QueryContext=Omit<FindOsnapHitContext,"snapCandidates"|"snapSegments"|"certifyNear"|"experimentalPackedDiscrete">&
  Omit<ComputeInteractivePointContext,"findOsnapHit">;
type Session=ComputeInteractivePointContext["session"];
const EMPTY:SnapCandidate[]=[];

export class PackedEndMidSnap {
  #lease:PackedSnapLease|null=null;
  #request:object|null=null;
  #validator:PackedValidator|null=null;
  #wire:PackedSnapWire|null=null;
  #state:"pending"|"ready"|"invalid"="pending";
  readonly #issued=new WeakMap<PackedPointEvidence,{lease:PackedSnapLease;request:object;command:Session}>();
  constructor(private readonly readLiveLease:()=>PackedSnapLease|null,private readonly now=()=>performance.now()) {}
  #isLive(lease:PackedSnapLease) {
    const live=this.readLiveLease();
    return !!live&&validLease(live)&&same(lease,live);
  }
  #matchesLive(lease:PackedSnapLease) {
    if(this.#lease&&!this.#isLive(this.#lease)){
      this.#lease=null;this.#request=null;this.#validator=null;this.#wire=null;this.#state="pending";
      return false; // never revive old data after observing a changed scene
    }
    return !!this.#lease&&same(this.#lease,lease);
  }

  begin(lease:PackedSnapLease):object {
    this.#request={};
    this.#lease=validLease(lease)&&this.#isLive(lease)?Object.freeze({...lease}):null;
    this.#validator=null;this.#wire=null;this.#state=this.#lease?"pending":"invalid";
    return this.#request;
  }
  receive(request:object,lease:PackedSnapLease,wire:PackedSnapWire):"pending"|"stale"|"invalid" {
    if(!this.#matchesLive(lease)||this.#request!==request)return "stale";
    if(this.#validator||this.#state!=="pending")return "invalid";
    const buffers=full(wire);
    if(!buffers){this.#state="invalid";return "invalid";}
    // Take sole ownership and detach the caller's buffers without copying.
    try{
      this.#validator=new PackedValidator(structuredClone(wire,{transfer:buffers}));
      return "pending";
    }catch{
      this.#state="invalid";
      return "invalid";
    }
  }
  validate(lease:PackedSnapLease,units:number,milliseconds=2):{state:"pending"|"ready"|"invalid"|"stale";examined:number} {
    if(!this.#matchesLive(lease))return {state:"stale",examined:0};
    if(!this.#validator)return {state:this.#state,examined:0};
    const budget=Number.isSafeInteger(units)&&units>0 ? Math.min(units,MAX_CHUNK) : 0;
    const timeBudget=Number.isFinite(milliseconds)&&milliseconds>0?Math.min(milliseconds,8):0;
    if(!timeBudget)return {state:"pending",examined:0};
    const deadline=this.now()+timeBudget;
    for(let i=1;i<=budget;i++){
      // Cooperative budget, not a wall-clock guarantee if the process is
      // descheduled. Check often without taking a timer for every point.
      if(i>1&&(i-1)%16===0&&this.now()>=deadline)return {state:"pending",examined:i-1};
      const state=this.#validator.visit();
      if(state==="progress")continue;
      this.#wire=state==="ready"?this.#validator.wire:null;
      this.#validator=null;this.#state=state;
      return {state,examined:i};
    }
    return {state:"pending",examined:budget};
  }
  query(
    lease:PackedSnapLease,context:any,clientX:number,clientY:number,preset:CameraPreset,shift=false,
  ):PackedSnapResult {
    if(!this.#matchesLive(lease))return {state:"stale"};
    if(!context||typeof context!=="object")return {state:"invalid"};
    const wire=this.#wire,request=this.#request;
    if(this.#state!=="ready"||!wire||!request)return {state:this.#state==="invalid"?"invalid":"pending"};
    if(!Number.isFinite(clientX)||!Number.isFinite(clientY))return {state:"pending"};
    const enabled=OSNAP_ORDER.filter(kind=>osnapFilterEnabled(context?.aids?.osnapFilters,kind));
    if(!context.session||!context.aids?.osnap||!enabled.length||enabled.some(k=>k!=="End"&&k!=="Mid"))
      return {state:"unsupported"};
    let nodes=0,candidatesVisited=0,pointsEmitted=0;
    const visit:NonNullable<FindOsnapHitContext["experimentalPackedDiscrete"]>=(camera,pane,x,y,radius,emit)=>{
      const planes=aperturePlanes(camera,pane,x,y,radius),stack=[0];
      while(stack.length){
        const id=stack.pop()!; if(!Number.isInteger(id)||id<0||id*6+5>=wire.bounds.length)continue; const b=id*6,j=id*4;
        nodes++;
        let misses=false;
        for(const [a,d,c,w] of planes){
          const hx=a*wire.bounds[b+(a<0?0:3)],hy=d*wire.bounds[b+(d<0?1:4)],hz=c*wire.bounds[b+(c<0?2:5)];
          if(hx+hy+hz+w < -32*Number.EPSILON*(1+Math.abs(hx)+Math.abs(hy)+Math.abs(hz)+Math.abs(w))){
            misses=true;break;
          }
        }
        if(misses)continue;
        if(wire.links[j+2]!==NONE){stack.push(wire.links[j+3],wire.links[j+2]);continue;}
        for(let slot=wire.links[j];slot<wire.links[j+1];slot++){
          const ordinal=wire.order[slot],kind=kindOf(wire.tags[ordinal]);candidatesVisited++;
          if(!kind||!enabled.includes(kind))continue;
          const i=ordinal*3;pointsEmitted++;
          emit({kind,point:[wire.xyz[i],wire.xyz[i+1],wire.xyz[i+2]]});
        }
      }
    };
    const raw=findOsnapHit(clientX,clientY,preset,{...context,snapCandidates:EMPTY,experimentalPackedDiscrete:visit});
    const landed=computeInteractivePoint(clientX,clientY,preset,shift,{...context,findOsnapHit:()=>raw});
    if(!this.#matchesLive(lease)||this.#request!==request||!this.#lease)return {state:"stale"};
    // Read-only values for the HUD; authorizing at commit still requires the same live lease and command.
    const evidence=Object.freeze({raw:freezeHit(raw),landed:landed&&Object.freeze({
      point:Object.freeze(landed.point),snap:freezeHit(landed.snap),
    }),nodes,candidatesVisited,pointsEmitted}) as PackedPointEvidence;
    this.#issued.set(evidence,{lease:this.#lease,request,command:context.session});
    return {state:"ready",evidence};
  }
  authorize(evidence:PackedPointEvidence,current:PackedSnapLease,command:Session):Calculated|null {
    const receipt=this.#issued.get(evidence);
    if(!this.#matchesLive(current)||!receipt||receipt.request!==this.#request||this.#state!=="ready"||
      receipt.command!==command||!same(receipt.lease,current))return null;
    this.#issued.delete(evidence);
    return evidence.raw ? evidence.landed : null; // a proven miss isn't an authorized object snap
  }
}
function freezeHit(hit:RawPick):RawPick {
  if(!hit)return null;
  Object.freeze(hit.point);
  return Object.freeze(hit);
}
