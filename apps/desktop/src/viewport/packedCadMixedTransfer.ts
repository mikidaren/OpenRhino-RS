/** Isolated prototype. No Viewport, import, file or Web Worker host calls this. */
import type { CurveData } from "../types/blueprint";
import type { PackedSnapLease, PackedSnapWire } from "./packedEndMidSnap";
import { MAX_PACKED_CAD_LINES, MIN_PACKED_CAD_LINES } from "./packedCadWorkerCore";
import { buildSnapCandidates, type SnapCandidate } from "./osnap";
import { takePackedSnapIndex } from "./snapPointIndex";

const NONE=0xffff_ffff,MAX_ESTIMATE=1_900_000;
let nextIssue=0;
const kinds=["End","Point","Mid","Cen","Quad"] as const;
type SourceKind="Line"|"Arc";
type Point=SnapCandidate["point"];
type Stamp={readonly requestId:number;readonly issue:number;readonly geometryRevision:number;readonly visibilityRevision:number};
export interface MixedCadCanonicalInput {
  readonly curves:readonly CurveData[];
  readonly hiddenIds:ReadonlySet<string>;
  /** Single canonical ordinary import. Unknown source or geometry fails closed. */
  readonly source:{readonly format:"editable-dxf"; readonly counts:Readonly<Record<string,number>>;
    readonly meshCount:number;readonly lockedCount:number;readonly retainedCount:number;
    readonly annotationKinds:readonly string[]};
}
export interface MixedCadJob extends Stamp {
  readonly sourceCount:number;
  readonly offsets:Uint32Array;
  readonly sourceOrdinals:Uint32Array;
  readonly curveKinds:Uint8Array;
  readonly xyz:Float64Array;
}
export type MixedCadReply=Stamp & (
  {readonly status:"unsupported"} |
  {readonly status:"ready";readonly packet:PackedSnapWire; readonly origins:Uint32Array}
);
const positiveInt=(x:number)=>Number.isSafeInteger(x)&&x>=0;
const sameLease=(a:PackedSnapLease,b:PackedSnapLease)=>a.session===b.session&&a.geometryRevision===b.geometryRevision&&
  a.visibility===b.visibility&&a.visibilityRevision===b.visibilityRevision;
const pointKey=([x,y,z]:Point)=>x+","+y+","+z;
const from=(p:{x:number;y:number;z:number}):Point=>[p.x,p.y,p.z];
const avg=(a:Point,b:Point):Point=>[(a[0]+b[0])/2,(a[1]+b[1])/2,(a[2]+b[2])/2];

function certifiedSourceShape(input:MixedCadCanonicalInput) {
  const {source,curves}=input,counts=source.counts;
  return source.format==="editable-dxf"&&source.meshCount===0&&source.lockedCount===0&&source.retainedCount===0&&
    Object.entries(counts).every(([kind,n])=>positiveInt(n)&&(n===0||kind==="LINE"||kind==="ARC"||kind==="TEXT"))&&
    (counts.TEXT??0)===source.annotationKinds.length&&(counts.LINE??0)+(counts.ARC??0)===curves.length;
}

export interface MixedCadIssue {
  readonly job:MixedCadJob;
  readSource: (candidateOrdinal:number,reply:MixedCadReply)=>MixedCadSnapSource|null;
  /** Shadow measurements may validate a real packet, but cannot acquire a pick route. */
  observes: (reply:MixedCadReply)=>boolean;
  /** Gates validation, not publication. Packet still needs cooperative PackedEndMidSnap validation. */
  adoption: (reply:MixedCadReply,exactLegacyReady:(live:PackedSnapLease)=>boolean)=>
    "validate-packed"|"exact-legacy"|"waiting"|"stale";
}
export interface MixedCadSnapSource {
  readonly sourceId:string;readonly sourceOrdinal:number;readonly curveKind:SourceKind;
  readonly kind:"End"|"Mid";readonly sampleOrdinal:number;
  readonly endpoint?: "start"|"end";
}

/** Pack the canonical post-import geometry in original order. Annotations
 * remain outside the job: no glyph, control point or fake line is encoded. */
export function issueMixedCadJob(
  requestId:number,lease:PackedSnapLease,input:MixedCadCanonicalInput,readLease:()=>PackedSnapLease|null,
):MixedCadIssue|null {
  const live=readLease(),curves=input.curves;
  if(!live||!sameLease(live,lease)||!positiveInt(requestId)||!positiveInt(lease.geometryRevision)||
      !positiveInt(lease.visibilityRevision)||curves.length<MIN_PACKED_CAD_LINES||curves.length>MAX_PACKED_CAD_LINES||
      !certifiedSourceShape(input)||!input.source.annotationKinds.every(kind=>kind==="text"))return null;
  const ids=new Set<string>(),rows:number[]=[];
  let samples=0,estimated=0,lines=0,arcs=0;
  for(let ordinal=0;ordinal<curves.length;ordinal++){
    const c=curves[ordinal],count=c.points.length;
    if(!c.id||ids.has(c.id)||c.closed||!(c.kind==="Line"?count===2:c.kind==="Arc"&&count>=3))return null;
    ids.add(c.id);
    if(c.kind==="Line")lines++;else arcs++;
    if(input.hiddenIds.has(c.id))continue;
    samples+=count;estimated+=2*count+(c.kind==="Line"?1:8);
    if(estimated>MAX_ESTIMATE)return null;
    rows.push(ordinal);
  }
  if(rows.length<MIN_PACKED_CAD_LINES||lines!==(input.source.counts.LINE??0)||arcs!==(input.source.counts.ARC??0))return null;
  const offsets=new Uint32Array(rows.length+1),sourceOrdinals=Uint32Array.from(rows),
    curveKinds=new Uint8Array(rows.length),xyz=new Float64Array(samples*3);
  let write=0;
  for(let row=0;row<rows.length;row++){
    const c=curves[rows[row]];
    curveKinds[row]=c.kind==="Arc"?1:0;
    for(const {x,y,z} of c.points){
      if(!Number.isFinite(x)||!Number.isFinite(y)||!Number.isFinite(z))return null;
      xyz[write++]=x;xyz[write++]=y;xyz[write++]=z;
    }
    offsets[row+1]=write/3;
  }
  return sealMixedCadJob(requestId,lease,input,readLease,{offsets,sourceOrdinals,curveKinds,xyz});
}

type MixedCadBuffers=Pick<MixedCadJob,"offsets"|"sourceOrdinals"|"curveKinds"|"xyz">;
function sealMixedCadJob(
  requestId:number,lease:PackedSnapLease,input:MixedCadCanonicalInput,readLease:()=>PackedSnapLease|null,
  buffers:MixedCadBuffers,
):MixedCadIssue|null {
  const curves=input.curves;
  if(nextIssue>=Number.MAX_SAFE_INTEGER)return null;
  const stamp=Object.freeze({requestId,issue:++nextIssue,geometryRevision:lease.geometryRevision,visibilityRevision:lease.visibilityRevision});
  const captured=Object.freeze({...lease});
  const atIssue=readLease();
  if(!atIssue||!sameLease(atIssue,captured))return null;
  const current=()=>{const now=readLease();return now&&sameLease(now,captured)?now:null;};
  const matches=(reply:MixedCadReply)=>!!reply&&typeof reply==="object"&&
    reply.requestId===stamp.requestId&&reply.issue===stamp.issue&&
    reply.geometryRevision===stamp.geometryRevision&&reply.visibilityRevision===stamp.visibilityRevision;
  const validReady=(reply:MixedCadReply):reply is Extract<MixedCadReply,{status:"ready"}>=>
    reply.status==="ready"&&!!reply.packet&&typeof reply.packet==="object"&&
    reply.packet.xyz instanceof Float64Array&&reply.packet.tags instanceof Uint8Array&&
    reply.packet.bounds instanceof Float64Array&&reply.packet.links instanceof Uint32Array&&
    reply.packet.order instanceof Uint32Array&&reply.origins instanceof Uint32Array&&reply.packet.tags.length>0&&
    reply.packet.tags.length*3===reply.packet.xyz.length&&
    reply.origins.length===reply.packet.tags.length*2;
  return {
    job:{...stamp,sourceCount:curves.length,...buffers},
    observes(reply){return !!current()&&matches(reply)&&validReady(reply);},
    readSource(candidateOrdinal,reply){
      if(!current()||!matches(reply)||!validReady(reply)||!positiveInt(candidateOrdinal)||
          candidateOrdinal>=reply.packet.tags.length)return null;
      const kind=kinds[reply.packet.tags[candidateOrdinal]];
      if(kind!=="End"&&kind!=="Mid")return null;
      const sourceOrdinal=reply.origins[2*candidateOrdinal],sampleOrdinal=reply.origins[2*candidateOrdinal+1];
      const curve=curves[sourceOrdinal];
      if(!curve||!curve.id||input.hiddenIds.has(curve.id)||(curve.kind!=="Line"&&curve.kind!=="Arc"))return null;
      const n=curve.points.length;
      if(kind==="End"?(sampleOrdinal!==0&&sampleOrdinal!==n-1):sampleOrdinal>=n-1)return null;
      const point=kind==="End"?from(curve.points[sampleOrdinal]):
        avg(from(curve.points[sampleOrdinal]),from(curve.points[sampleOrdinal+1]));
      const at=candidateOrdinal*3;
      if(!point.every((value,i)=>value===reply.packet.xyz[at+i]))return null;
      return {sourceId:curve.id,sourceOrdinal,curveKind:curve.kind,kind,sampleOrdinal,
        ...(kind==="End"?{endpoint:sampleOrdinal===0?"start":"end"}:{})};
    },
    adoption(reply,exactLegacyReady){
      const now=current();
      if(!now||!matches(reply))return "stale";
      if(validReady(reply))return "validate-packed";
      return exactLegacyReady(now)?"exact-legacy":"waiting";
    },
  };
}

export type MixedCadPackPhase="annotations"|"scan"|"emit"|"awaiting-transfer"|"awaiting-worker"|"unsupported"|"stale"|"cancelled";
type RunningPhase="allocate-rows"|"annotations"|"scan"|"allocate-offsets"|"allocate-kinds"|"allocate-xyz"|"emit";
type State=RunningPhase|Exclude<MixedCadPackPhase,"annotations"|"scan"|"emit">;
export interface MixedCadPackStep {
  readonly phase:MixedCadPackPhase;
  readonly operations:number;
  readonly examinedAnnotations:number;
  readonly examinedCurves:number;
  readonly copiedSamples:number;
}
type PackProgress=()=>number;

/** This owns only asynchronous-friendly host packing. A completed job still
 * has not been processed, validated or authorized by the Worker or receiver. */
export class MixedCadPackTask {
  #state:State="allocate-rows";
  #taskStamp:PackedSnapLease;
  #rows:Uint32Array|null=null;
  #offsets:Uint32Array|null=null;
  #tags:Uint8Array|null=null;
  #coords:Float64Array|null=null;
  #issue:MixedCadIssue|null=null;
  #identities=new Set<string>();
  #labels=0;
  #examined=0;
  #visibleRows=0;
  #sampleCount=0;
  #estimated=0;
  #lineCount=0;
  #arcCount=0;
  #writeRow=0;
  #writePoint=0;
  #written=0;
  constructor(
    private readonly requestId:number,
    lease:PackedSnapLease,
    readonly input:MixedCadCanonicalInput,
    private readonly readLease:()=>PackedSnapLease|null,
    private readonly now:PackProgress=()=>performance.now(),
  ){
    this.#taskStamp=Object.freeze({...lease});
    if(!this.#live())this.#state="stale";
    else if(![requestId,lease.geometryRevision,lease.visibilityRevision].every(positiveInt)||
      input.curves.length<MIN_PACKED_CAD_LINES||input.curves.length>MAX_PACKED_CAD_LINES||
      !certifiedSourceShape(input))this.#state="unsupported";
  }
  sameInput(lease:PackedSnapLease,input:MixedCadCanonicalInput) {
    return this.#stampMatches(lease)&&this.input.curves===input.curves&&this.input.hiddenIds===input.hiddenIds;
  }
  matchesLease(lease:PackedSnapLease){return this.#stampMatches(lease);}
  #stampMatches(lease:PackedSnapLease){return sameLease(this.#taskStamp,lease);}
  #live(){const receipt=this.readLease();return receipt&&this.#stampMatches(receipt)?receipt:null;}
  #finish(state:"unsupported"|"stale"|"cancelled"){
    this.#state=state;
    this.#release();
    this.#issue=null;
  }
  #release(){
    this.#rows=null;this.#offsets=null;this.#tags=null;this.#coords=null;
    // Drop the entire identity index. Never walk/clear it synchronously.
    this.#identities=new Set();
  }
  cancel(){this.#finish("cancelled");}
  #phase():MixedCadPackPhase {
    if(this.#state==="allocate-rows")return "annotations";
    if(this.#state==="allocate-offsets"||this.#state==="allocate-kinds"||this.#state==="allocate-xyz")return "emit";
    return this.#state;
  }
  #stats(operations:number):MixedCadPackStep {
    return {phase:this.#phase(),operations,examinedAnnotations:this.#labels,examinedCurves:this.#examined,copiedSamples:this.#written};
  }
  #refresh(){
    if(this.#state!=="cancelled"&&this.#state!=="stale"&&!this.#live())this.#finish("stale");
  }
  step(maxOperations=512,ms=2):MixedCadPackStep {
    this.#refresh();
    let worked=0;
    const budget=Number.isFinite(ms)&&ms>0?Math.min(ms,4):0;
    const units=Number.isSafeInteger(maxOperations)&&maxOperations>0?Math.min(maxOperations,4096):0;
    // Allocate at most one typed buffer per turn, separately from filling it.
    // This avoids bulk .set/concat; the VM can still pause on allocation/GC.
    const limit=this.now()+budget,input=this.input;
    while(budget>0&&worked<units&&this.now()<limit){
      let yieldAfter=false;
      switch(this.#state){
        case "allocate-rows":
          this.#rows=new Uint32Array(input.curves.length);
          this.#state="annotations";yieldAfter=true;break;
        case "annotations":
          if(this.#labels<input.source.annotationKinds.length){
            if(input.source.annotationKinds[this.#labels++]!=="text")this.#finish("unsupported");
          }else this.#state="scan";
          break;
        case "scan":{
          const ordinal=this.#examined,curve=input.curves[ordinal];
          if(!curve){
            if(this.#visibleRows<MIN_PACKED_CAD_LINES||this.#lineCount!==(input.source.counts.LINE??0)||
              this.#arcCount!==(input.source.counts.ARC??0))this.#finish("unsupported");
            else this.#state="allocate-offsets";
            break;
          }
          this.#examined++;
          const count=curve.points.length;
          if(!curve.id||this.#identities.has(curve.id)||curve.closed||
            !(curve.kind==="Line"?count===2:curve.kind==="Arc"&&count>=3)){
            this.#finish("unsupported");break;
          }
          this.#identities.add(curve.id);
          if(curve.kind==="Line")this.#lineCount++;else this.#arcCount++;
          if(!input.hiddenIds.has(curve.id)){
            this.#estimated+=2*count+(curve.kind==="Line"?1:8);
            if(this.#estimated>MAX_ESTIMATE){this.#finish("unsupported");break;}
            this.#sampleCount+=count;
            this.#rows![this.#visibleRows++]=ordinal;
          }
          break;
        }
        case "allocate-offsets":
          this.#offsets=new Uint32Array(this.#visibleRows+1);
          this.#state="allocate-kinds";yieldAfter=true;break;
        case "allocate-kinds":
          this.#tags=new Uint8Array(this.#visibleRows);
          this.#state="allocate-xyz";yieldAfter=true;break;
        case "allocate-xyz":
          this.#coords=new Float64Array(this.#sampleCount*3);
          this.#state="emit";yieldAfter=true;break;
        case "emit":{
          if(this.#writeRow===this.#visibleRows){
            // subarray is a view, not another N-element copy.
            const stillOwned=()=>this.#state==="cancelled"||this.#state==="stale"?null:this.#live();
            const issue=sealMixedCadJob(this.requestId,this.#taskStamp,input,stillOwned,{
              offsets:this.#offsets!,sourceOrdinals:this.#rows!.subarray(0,this.#visibleRows),
              curveKinds:this.#tags!,xyz:this.#coords!,
            });
            if(!issue){this.#finish("stale");break;}
            this.#issue=issue;
            this.#state="awaiting-transfer";
            this.#release();
            break;
          }
          const c=input.curves[this.#rows![this.#writeRow]];
          if(this.#writePoint===0)this.#tags![this.#writeRow]=c.kind==="Arc"?1:0;
          const p=c.points[this.#writePoint++];
          if(!p||!Number.isFinite(p.x)||!Number.isFinite(p.y)||!Number.isFinite(p.z)){
            this.#finish("unsupported");break;
          }
          const k=3*this.#written++;
          this.#coords![k]=p.x;
          this.#coords![k+1]=p.y;
          this.#coords![k+2]=p.z;
          if(this.#writePoint===c.points.length){
            this.#writePoint=0;
            this.#offsets![++this.#writeRow]=this.#written;
          }
          break;
        }
        default:this.#refresh();return this.#stats(worked);
      }
      worked++;
      if(yieldAfter)break;
    }
    this.#refresh();
    return this.#stats(worked);
  }
  take():MixedCadIssue|null {
    this.#refresh();
    if(!this.#issue||this.#state!=="awaiting-transfer")return null;
    const issue=this.#issue;
    this.#issue=null;
    this.#state="awaiting-worker";
    return issue;
  }
  /** A built input is not a validated index. No new snap route is granted
   * here, regardless of whether the transport has already dequeued the job. */
  pickWhilePending(exactLegacyReady:(lease:PackedSnapLease)=>boolean):"exact-legacy"|"waiting"|"stale" {
    this.#refresh();
    const current=this.#live();
    if(!current||this.#state==="cancelled"||this.#state==="stale")return "stale";
    return exactLegacyReady(current)?"exact-legacy":"waiting";
  }
}

/** Camera and selection own no source stamp; call again on their updates and
 * the same exact task is reused, including after its input was transferred. */
export class MixedCadPackQueue {
  #active:MixedCadPackTask|null=null;
  constructor(private readonly read:()=>PackedSnapLease|null,private readonly clock:PackProgress=()=>performance.now()){}
  schedule(requestId:number,lease:PackedSnapLease,input:MixedCadCanonicalInput):MixedCadPackTask|null {
    const current=this.read();
    if(!current||!sameLease(current,lease))return null;
    if(this.#active?.sameInput(lease,input))return this.#active;
    // A new geometry/hidden collection with the same authoritative lease is
    // a bad provider boundary, not permission to replace exact current work.
    if(this.#active?.matchesLease(lease))return null;
    this.#active?.cancel();
    return this.#active=new MixedCadPackTask(requestId,lease,input,this.read,this.clock);
  }
  cancel(){this.#active?.cancel();this.#active=null;}
}

export function mixedCadJobBuffers(job:MixedCadJob):ArrayBuffer[] {
  return [job.offsets.buffer,job.sourceOrdinals.buffer,job.curveKinds.buffer,job.xyz.buffer] as ArrayBuffer[];
}

/** Worker-only construction; use the exact #573 candidate generator and
 * tree to keep the historical arc sample, kind, aperture and order contract. */
export function buildMixedCadIndex(job:MixedCadJob):MixedCadReply {
  const {requestId,issue,geometryRevision,visibilityRevision,sourceCount,offsets,sourceOrdinals,curveKinds,xyz}=job;
  const key={requestId,issue,geometryRevision,visibilityRevision};
  const no={...key,status:"unsupported"} as const;
  if(![requestId,issue,geometryRevision,visibilityRevision,sourceCount].every(positiveInt)||issue===0||
      sourceCount>MAX_PACKED_CAD_LINES||!(offsets instanceof Uint32Array)||!(sourceOrdinals instanceof Uint32Array)||
      !(curveKinds instanceof Uint8Array)||!(xyz instanceof Float64Array))return no;
  const n=curveKinds.length;
  if(n<MIN_PACKED_CAD_LINES||n>sourceCount||offsets.length!==n+1||sourceOrdinals.length!==n||
      offsets[0]!==0||3*offsets[n]!==xyz.length||xyz.length>MAX_ESTIMATE*3)return no;
  const curves:CurveData[]=[],endOrigins=new Map<string,[number,number]>(),midOrigins=new Map<string,[number,number]>();
  const record=(map:Map<string,[number,number]>,point:Point,source:number,sample:number)=>{
    if(point.every(Number.isFinite)){
      const k=pointKey(point);
      if(!map.has(k))map.set(k,[source,sample]); // canonical first seen wins after same-kind/coordinate dedupe
    }
  };
  let estimate=0,prev=-1;
  for(let i=0;i<n;i++){
    const start=offsets[i],end=offsets[i+1],length=end-start,tag=curveKinds[i],source=sourceOrdinals[i];
    if(source<=prev||source>=sourceCount||end*3>xyz.length||
        (tag===0?length!==2:tag!==1||length<3))return no;
    prev=source;estimate+=2*length+(tag===0?1:8);
    if(estimate>MAX_ESTIMATE)return no;
    const points:CurveData["points"]=[];
    let first:Point|null=null,prior:Point|null=null;
    for(let j=start;j<end;j++){
      const p:Point=[xyz[3*j],xyz[3*j+1],xyz[3*j+2]];
      if(!p.every(Number.isFinite))return no;
      points.push({x:p[0],y:p[1],z:p[2]});
      if(!first)first=p;
      if(prior)record(midOrigins,avg(prior,p),source,j-start-1);
      prior=p;
    }
    if(!first||!prior)return no;
    record(endOrigins,first,source,0);
    record(endOrigins,prior,source,length-1);
    curves.push({id:String(source),kind:tag===0?"Line":"Arc",closed:false,points});
  }
  const candidates=buildSnapCandidates([],curves,new Set());
  const tree=takePackedSnapIndex(candidates);
  if(!tree||candidates.length>MAX_ESTIMATE)return no;
  const origins=new Uint32Array(candidates.length*2).fill(NONE),
    pointWire=new Float64Array(candidates.length*3),tags=new Uint8Array(candidates.length);
  for(let i=0;i<candidates.length;i++){
    const hit=candidates[i],tag=kinds.indexOf(hit.kind as typeof kinds[number]);
    if(tag<0)return no;
    tags[i]=tag;pointWire.set(hit.point,3*i);
    if(hit.kind==="End"||hit.kind==="Mid"){
      const info=(hit.kind==="End"?endOrigins:midOrigins).get(pointKey(hit.point));
      if(!info)return no;
      origins.set(info,2*i);
    }
  }
  return {...key,status:"ready",packet:{...tree,xyz:pointWire,tags},origins};
}
export function mixedCadReplyBuffers(reply:MixedCadReply):ArrayBuffer[] {
  if(reply.status!=="ready")return [];
  const {bounds,links,order,xyz,tags}=reply.packet;
  return [bounds.buffer,links.buffer,order.buffer,xyz.buffer,tags.buffer,reply.origins.buffer] as ArrayBuffer[];
}
