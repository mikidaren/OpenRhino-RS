/** Optional host contract, disabled unless a certified opt-in Viewport uses it. */
import type { CurveData } from "../types/blueprint";
import { PackedEndMidSnap,type PackedSnapLease } from "./packedEndMidSnap";
import type { PackedCadTransport } from "./packedCadBrowserTransport";
import { MAX_PACKED_CAD_LINES,MIN_PACKED_CAD_LINES,type PackedCadRequest } from "./packedCadWorkerCore";

export const PREPARING_PACKED_CAD_SNAP={
  en:"Preparing object snaps. You can still type coordinates. Turn off Object Snaps to pick a free point.",
  zh:"正在准备对象捕捉。仍可输入坐标；如要自由拾点，请先关闭对象捕捉。",
} as const;
export const WAITING_EXACT_LEGACY_SNAP={
  en:"Object snaps are not ready. You can type coordinates or turn off Object Snaps for free picking.",
  zh:"对象捕捉尚未就绪。可输入坐标，或关闭对象捕捉后自由拾点。",
} as const;

export interface PackedCadSnapScope {
  readonly enabled:boolean;
  readonly rhino:boolean;
  readonly layout:string;
  readonly preset:string;
  readonly knownUnclipped:boolean;
  readonly osnapEnabled:boolean;
  readonly filterKinds:readonly string[];
}
function canPilot(scope:PackedCadSnapScope) {
  return scope.enabled&&scope.rhino&&scope.layout==="single"&&scope.preset==="top"&&scope.knownUnclipped&&
    scope.filterKinds.length>0&&scope.filterKinds.every(kind=>kind==="End"||kind==="Mid");
}
const equal=(a:PackedSnapLease,b:PackedSnapLease)=>a.session===b.session&&a.geometryRevision===b.geometryRevision&&
  a.visibility===b.visibility&&a.visibilityRevision===b.visibilityRevision;

export interface PackedCadGeometryInput {
  /** Host certifies that this scene reference and visibility set belong to this exact lease. */
  readonly lease:PackedSnapLease;
  readonly curves:readonly CurveData[];
  readonly hiddenIds:ReadonlySet<string>;
  readonly editableLinesOnly:boolean;
}
export type PackedCadRoute =
  | { readonly route:"legacy"; readonly reason:"disabled"|"unsupported-view-or-filters"|"object-snaps-off"|"matching-legacy-cache" }
  | { readonly route:"packed";readonly receiver:PackedEndMidSnap;readonly refreshing:boolean }
  | {
      readonly route:"blocked"; readonly status:"preparing"|"waiting-exact-legacy";
      readonly message:typeof PREPARING_PACKED_CAD_SNAP|typeof WAITING_EXACT_LEGACY_SNAP;
      readonly canTypeCoordinates:true;readonly mayExplicitlyDisableObjectSnaps:true;
      readonly requestMatchingLegacy:boolean;
    };

type Snapshot = {lease:PackedSnapLease;receiver:PackedEndMidSnap};
type Pending = Snapshot & {
  source:PackedCadGeometryInput;
  stage:"pack"|"worker"|"validate";
  token:object;deadline:number;abort:AbortController;id:number;
  coords:Float64Array|null;read:number;written:number;
};
const boundedUnits=(n:number)=>Number.isSafeInteger(n)&&n>0?Math.min(n,4096):0;
const boundedMs=(n:number)=>Number.isFinite(n)&&n>0?Math.min(n,8):0;

/** Opt-in host may schedule a small step on each idle/task turn. */
export class PackedCadSnapLifecycle {
  #pending:Pending|null=null;
  #ready:Snapshot|null=null;
  #fallback:PackedSnapLease|null=null;
  #requestId=0;
  constructor(
    private readonly readLease:()=>PackedSnapLease|null,
    private readonly exactLegacyReady:(lease:PackedSnapLease)=>boolean,
    private readonly transport:Pick<PackedCadTransport,"request"|"dispose">,
    private readonly now=()=>performance.now(),
    private readonly timeoutMs=25_000,
  ) {}
  #cancelPending() {
    const old=this.#pending;
    this.#pending=null;
    old?.abort.abort();
  }
  #dropStale():PackedSnapLease|null {
    const live=this.readLease();
    if(this.#pending&&(!live||!equal(live,this.#pending.lease)))this.#cancelPending();
    if(this.#ready&&(!live||!equal(live,this.#ready.lease)))this.#ready=null;
    if(this.#fallback&&(!live||!equal(live,this.#fallback)))this.#fallback=null;
    return live;
  }
  #requestFallback(lease:PackedSnapLease){
    this.#cancelPending();
    this.#fallback=lease;
  }
  start(scope:PackedCadSnapScope,input:PackedCadGeometryInput,refresh=false):"queued"|"cached"|"legacy"|"stale" {
    const live=this.#dropStale();
    if(!scope.osnapEnabled||!canPilot(scope))return "legacy";
    if(!live||!equal(live,input.lease))return "stale";
    if(this.#pending)return "queued";
    if(this.#ready&&!refresh)return "cached";
    if(!input.editableLinesOnly||input.curves.length<MIN_PACKED_CAD_LINES||input.curves.length>MAX_PACKED_CAD_LINES){
      this.#fallback=live;
      return "legacy";
    }
    if(this.#fallback&&!refresh)return "legacy";
    const receiver=new PackedEndMidSnap(this.readLease,this.now);
    const lease=Object.freeze({...live});
    this.#fallback=null;
    this.#pending={
      source:input,lease,receiver,token:receiver.begin(lease),stage:"pack",deadline:this.now()+this.timeoutMs,
      abort:new AbortController(),id:++this.#requestId,coords:null,read:0,written:0,
    };
    return "queued";
  }
  #within(job:Pending,live:PackedSnapLease|null) {
    return this.#pending===job&&!!live&&equal(live,job.lease)&&!job.abort.signal.aborted;
  }
  #pumpWorker(job:Pending,coords:Float64Array) {
    job.stage="worker";
    job.coords=null;
    const request:PackedCadRequest={requestId:job.id,geometryRevision:job.lease.geometryRevision,
      visibilityRevision:job.lease.visibilityRevision,coords,lineCount:job.written};
    const onFailure=()=>{if(this.#within(job,this.#dropStale()))this.#requestFallback(job.lease);};
    let response:ReturnType<PackedCadTransport["request"]>;
    try{response=this.transport.request(request,job.abort.signal);}catch{onFailure();return;}
    void response.then(reply=>{
      if(!this.#within(job,this.#dropStale()))return;
      if(this.now()>=job.deadline||!reply||typeof reply!=="object"||reply.status!=="ready"||reply.requestId!==job.id||
        reply.geometryRevision!==job.lease.geometryRevision||reply.visibilityRevision!==job.lease.visibilityRevision||
        job.receiver.receive(job.token,job.lease,reply.packet)!=="pending"){
        this.#requestFallback(job.lease);return;
      }
      job.stage="validate";
    },onFailure);
  }
  step(units=4096,ms=2):{stage:"idle"|"worker"|"packing"|"validating"|"ready"|"legacy";worked:number} {
    const live=this.#dropStale(),job=this.#pending;
    if(!job||!live)return {stage:this.#ready?"ready":this.#fallback?"legacy":"idle",worked:0};
    if(this.now()>=job.deadline){
      this.#requestFallback(job.lease);return {stage:this.#ready?"ready":"legacy",worked:0};
    }
    if(job.stage==="worker")return {stage:"worker",worked:0};
    const limit=boundedUnits(units),budget=boundedMs(ms);
    if(!limit||!budget)return {stage:job.stage==="pack"?"packing":"validating",worked:0};
    if(job.stage==="validate"){
      const result=job.receiver.validate(live,limit,budget);
      if(result.state==="ready"){
        this.#ready={lease:job.lease,receiver:job.receiver};this.#pending=null;
        return {stage:"ready",worked:result.examined};
      }
      if(result.state==="invalid"||result.state==="stale"){
        this.#requestFallback(job.lease);return {stage:this.#ready?"ready":"legacy",worked:result.examined};
      }
      return {stage:"validating",worked:result.examined};
    }
    const deadline=this.now()+budget;
    const coords=job.coords??(job.coords=new Float64Array(job.source.curves.length*6));
    let worked=0;
    while(job.read<job.source.curves.length&&worked<limit){
      if(worked>0&&worked%16===0&&this.now()>=deadline)break;
      const curve=job.source.curves[job.read++];worked++;
      if(!curve.id){this.#requestFallback(job.lease);return {stage:this.#ready?"ready":"legacy",worked};}
      if(job.source.hiddenIds.has(curve.id))continue;
      if(curve.kind!=="Line"||curve.closed||curve.points.length!==2){
        this.#requestFallback(job.lease);return {stage:this.#ready?"ready":"legacy",worked};
      }
      const [a,b]=curve.points;
      if(!Number.isFinite(a.x)||!Number.isFinite(a.y)||!Number.isFinite(a.z)||
        !Number.isFinite(b.x)||!Number.isFinite(b.y)||!Number.isFinite(b.z)){
        this.#requestFallback(job.lease);return {stage:this.#ready?"ready":"legacy",worked};
      }
      const k=job.written++*6;
      coords[k]=a.x;coords[k+1]=a.y;coords[k+2]=a.z;coords[k+3]=b.x;coords[k+4]=b.y;coords[k+5]=b.z;
    }
    if(job.read<job.source.curves.length)return {stage:"packing",worked};
    if(job.written<MIN_PACKED_CAD_LINES){
      this.#requestFallback(job.lease);return {stage:this.#ready?"ready":"legacy",worked};
    }
    if(!this.#within(job,this.#dropStale()))return {stage:"idle",worked};
    this.#pumpWorker(job,coords);
    return {stage:"worker",worked};
  }
  route(scope:PackedCadSnapScope):PackedCadRoute {
    const live=this.#dropStale();
    if(!scope.enabled)return {route:"legacy",reason:"disabled"};
    if(!scope.osnapEnabled)return {route:"legacy",reason:"object-snaps-off"};
    if(!canPilot(scope))return {route:"legacy",reason:"unsupported-view-or-filters"};
    if(this.#ready&&live)return {route:"packed",receiver:this.#ready.receiver,refreshing:!!this.#pending};
    if(live&&this.exactLegacyReady(live))return {route:"legacy",reason:"matching-legacy-cache"};
    const requestMatchingLegacy=!this.#pending;
    return {route:"blocked",status:requestMatchingLegacy?"waiting-exact-legacy":"preparing",
      message:requestMatchingLegacy?WAITING_EXACT_LEGACY_SNAP:PREPARING_PACKED_CAD_SNAP,
      canTypeCoordinates:true,mayExplicitlyDisableObjectSnaps:true,requestMatchingLegacy};
  }
  close() {
    this.#cancelPending();this.#ready=null;this.#fallback=null;this.transport.dispose();
  }
}
