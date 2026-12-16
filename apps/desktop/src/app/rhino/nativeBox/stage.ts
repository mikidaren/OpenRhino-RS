// Read-only opt-in staging. Never reads or updates a project file.
import type { CanonicalReply, CanonicalRequest } from "../../../api/canonicalKernel";
import { ExactDocumentRegistry } from "../exactDocument";
import type { ExactScope } from "../exactRequest";
import { exactTargets } from "../exactTargets";

type Pt=[number,number,number];
type Read=Extract<CanonicalRequest,{op:"read"}>;
export type BoxBounds=Readonly<{min:readonly number[];max:readonly number[]}>;
export type NativeBoxScope=ExactScope & {
  clippingActive:boolean;
  hasFaceMaterialOverrides:boolean;
  // Kernel-created current Box receipt, not inferred from the selected shape.
  authoredBox:BoxBirth|null;
};
type Create=Extract<CanonicalRequest,{op:"createBox"}>;
export type BoxBirth=Readonly<{registry:ExactDocumentRegistry;id:string;session:object}>;
export type CreatedBoxReceipt=Readonly<{request:Create;reply:CanonicalReply}>;
const issuedBirths=new WeakSet<BoxBirth>();
type StageResult={kind:"blocked";reason:string}|{
  kind:"staged"; boundsM:BoxBounds; takeCurrent():Uint8Array|null;
};
const reject=(reason:string):StageResult=>({kind:"blocked",reason});
const roles=["x-","x+","y-","y+","z-","z+"] as const;
const axes=[[1,0,0],[0,1,0],[0,0,1]];

function stableJson(v:unknown):string{
  if(Array.isArray(v))return "["+v.map(stableJson).join(",")+"]";
  if(v&&typeof v==="object"){
    const r=v as Record<string,unknown>;
    return "{"+Object.keys(r).filter(k=>r[k]!==undefined).sort().map(k=>JSON.stringify(k)+":"+stableJson(r[k])).join(",")+"}";
  }
  return JSON.stringify(v)??"null";
}
function same<T>(a:readonly T[]|undefined,b:readonly T[]|undefined):boolean{
  return !!a&&!!b&&a.length===b.length&&a.every((v,i)=>v===b[i]);
}

/** Trusted internal post-create handoff; never called for Open, an imported
 * mesh or an arbitrary selection. The actual kernel re-read is still mandatory. */
export function bindNativeBoxCreation(state:ExactScope,request:Create,created:CanonicalReply):BoxBirth|null{
  if(request.op!=="createBox"||request.protocolVersion!==1||request.unit!=="m"||
      !created.ok||created.protocolVersion!==1||created.unit!=="m"||
      created.body.shell.id!==request.shellId||!(state.registry instanceof ExactDocumentRegistry)||
      state.registry.size!==1||state.meshes.length!==1||state.meshes[0]?.id!==request.shellId)return null;
  const owner=state.registry.get(request.shellId);
  if(owner?.archive.version!=="canonical"||stableJson(owner.archive.body)!==stableJson(created.body)||
      !same(owner.triangleFaceIds,created.triangleFaceIds)||owner.volume!==created.localTopology.volume)return null;
  const birth=Object.freeze({registry:state.registry,id:request.shellId,session:state.session});
  issuedBirths.add(birth);
  return birth;
}

function eligible(scope:NativeBoxScope){
  const registry=scope.registry,id=scope.selection[0],birth=scope.authoredBox;
  if(!(registry instanceof ExactDocumentRegistry)||registry.size!==1||
      scope.selection.length!==1||!id||scope.meshes.length!==1||
      scope.curves.length||scope.curveSelection.length||scope.face||scope.busy||scope.mixed||scope.extras||
      scope.clippingActive!==false||scope.hasFaceMaterialOverrides!==false||
      !birth||!issuedBirths.has(birth)||birth.id!==id||birth.registry!==registry||
      birth.session!==scope.session||
      scope.hidden.includes(id)||scope.locked.includes(id)||scope.deleted.includes(id)||
      !scope.archPropsMap||Object.prototype.hasOwnProperty.call(scope.archPropsMap,id))return null;
  const {eligible,source,owner}=exactTargets(registry,scope.meshes,id);
  if(!eligible||!source||owner?.archive.version!=="canonical"||
      source.vertexColors||source.heatmapMeta||source.bakeSource||source.opacity!==1)return null;
  const matchingLayer=scope.layers.filter(l=>l.name===source.layer);
  if(matchingLayer.length!==1||matchingLayer[0]!.layerHidden||matchingLayer[0]!.layerLocked)return null;
  return {owner,source,birth};
}

function boxBounds(reply:Extract<CanonicalReply,{ok:true}>,input:NonNullable<ReturnType<typeof eligible>>):BoxBounds|null{
  const {owner,source}=input;
  if(owner.archive.version!=="canonical")return null;
  const id=owner.shellId, graph=owner.archive.body;
  const {body,localTopology:topology,localMesh:mesh,triangleFaceIds:faces}=reply;
  if(reply.protocolVersion!==1||reply.unit!=="m"||
      stableJson(body)!==stableJson(graph)||topology.shellId!==id||mesh.id!==id||
      owner.volume!==topology.volume||!same(faces,owner.triangleFaceIds)||faces.length*3!==mesh.indices.length||
      body.format!=="tomo.brep/1"||body.shell.id!==id||topology.topFaceId!==body.shell.topFace||
      body.vertices.length!==8||body.edges.length!==12||body.coedges.length!==24||
      body.faces.length!==6||body.loops.length!==6||topology.faces.length!==6||faces.length!==12)return null;

  const p=body.placement;
  const vector=({x,y,z}:{x:number;y:number;z:number}):Pt=>[x,y,z];
  if(![p.x_axis,p.y_axis,p.normal].every((a,i)=>same(vector(a),axes[i])))return null;
  const origin=vector(p.origin);
  if(!origin.every(n=>Number.isFinite(n)&&Math.abs(n)<=1e8))return null;
  const wanted=new Set(roles.map(role=>id+"/face/"+role));
  const isExactSet=(xs:readonly string[],set:ReadonlySet<string>)=>xs.length===set.size&&
    new Set(xs).size===set.size&&xs.every(x=>set.has(x));
  if(!isExactSet(body.shell.faces,wanted)||!wanted.has(body.shell.topFace)||
     !isExactSet(body.faces.map(f=>f.id),wanted)||!isExactSet(topology.faces.map(f=>f.faceId),wanted)||
     [...wanted].some(f=>faces.filter(k=>k===f).length!==2))return null;
  const pts=body.vertices.map(v=>v.point);
  if(!pts.every(p=>p.length===3&&p.every(Number.isFinite)))return null;
  const low=axes.map((_,i)=>Math.min(...pts.map(p=>p[i]!))),high=axes.map((_,i)=>Math.max(...pts.map(p=>p[i]!)));
  if(low.some((n,i)=>!(high[i]!-n>1e-8))||
      pts.some(p=>p.some((n,i)=>n!==low[i]&&n!==high[i])))return null;
  const keys=new Set(pts.map(p=>p.join(",")));
  if(keys.size!==8||new Set(body.vertices.map(v=>v.id)).size!==8)return null;
  const edgeIds=new Set(body.edges.map(e=>e.id));
  if(edgeIds.size!==12)return null;
  const vertices=new Map(body.vertices.map(v=>[v.id,v.point]));
  const edgeUses=new Map<string,number>();
  for(const face of topology.faces){
    const role=face.faceId.slice(-(2));
    const k="xyz".indexOf(role[0]!),n=(role[1]==="-"?low:high)[k];
    if(k<0||face.loops.length!==1)return null;
    const loop=face.loops[0]!;
    const ownerFace=body.faces.find(v=>v.id===face.faceId);
    if(loop.inner||!ownerFace||ownerFace.loops.length!==1||ownerFace.loops[0]!==loop.loopId||
        loop.corners.length!==4||loop.edgeIds.length!==4||
        new Set(loop.corners.map(p=>p.join(","))).size!==4||
        loop.corners.some(p=>!keys.has(p.join(","))||p[k]!==n))return null;
    for(let i=0;i<4;i++){
      const edge=body.edges.find(e=>e.id===loop.edgeIds[i]);
      if(!edge)return null;
      const a=vertices.get(edge.start),b=vertices.get(edge.end);
      if(!a||!b||a.filter((x,j)=>x!==b[j]).length!==1)return null;
      const l=loop.corners[i]!,r=loop.corners[(i+1)%4]!;
      if(!(same(a,l)&&same(b,r)||same(a,r)&&same(b,l)))return null;
      edgeUses.set(edge.id,(edgeUses.get(edge.id)??0)+1);
    }
  }
  if([...edgeIds].some(e=>edgeUses.get(e)!==2))return null;
  const volume=high.reduce((v,x,i)=>v*(x-low[i]!),1);
  if(!Number.isFinite(volume)||Math.abs(topology.volume-volume)>volume*1e-10)return null;

  // Render cache is only checked for binding/appearance. Never derive the
  // exported coordinates from this cache or allow edit/PBR data to vanish.
  const world=(p:Pt)=>p.map((v,i)=>v+origin[i]!) as Pt;
  const matches=(a:Pt[],b:Pt[])=>a.length===b.length&&a.every((p,i)=>same(p,b[i]));
  if(!matches(source.positions,mesh.positions.map(world))||!matches(source.edges,mesh.edges.map(world))||
      !matches(source.normals,mesh.normals)||!same(source.indices,mesh.indices)||
      !same(source.color,mesh.color)||source.opacity!==mesh.opacity||
      source.roughness!==mesh.roughness||source.metalness!==mesh.metalness)return null;
  const min=low.map((v,i)=>v+origin[i]!),max=high.map((v,i)=>v+origin[i]!);
  if(min.some((v,i)=>!Number.isFinite(v)||!Number.isFinite(max[i])||!(max[i]!>v)||Math.abs(v)>1e8||Math.abs(max[i]!)>1e8))return null;
  return Object.freeze({min:Object.freeze(min),max:Object.freeze(max)});
}

/** Shared proof-only read lease for both staging and a later Host operation. */
export function captureNativeBoxScope(read:()=>NativeBoxScope){
  const initial=read(),start=eligible(initial);
  if(!start)return null;
  const {owner,source,birth}=start;
  return {start,live(){
    const now=read(),check=eligible(now);
    return !!check&&now.session===initial.session&&now.revision===initial.revision&&
      now.registry===initial.registry&&now.meshes===initial.meshes&&now.selection===initial.selection&&
      now.layers===initial.layers&&now.archPropsMap===initial.archPropsMap&&
      check.owner===owner&&check.source===source&&check.birth===birth;
  }};
}

export function makeNative3dmBoxStager(
  read:()=>NativeBoxScope,
  readCanonical:(input:Read)=>Promise<CanonicalReply>,
  encode:(boundsM:BoxBounds)=>Promise<Uint8Array>,
){
  let active:object|null=null;
  return async function stage():Promise<StageResult>{
    const token=active={};
    try {
      const scope=captureNativeBoxScope(read);
      if(!scope)return reject("Select one current unpainted authored canonical Box in a standalone visible layer.");
      const {start}=scope,{owner}=start;
      if(owner.archive.version!=="canonical")return reject("Unsupported canonical authority.");
      const current=()=>active===token&&scope.live();
      const result=await readCanonical({protocolVersion:1,unit:"m",op:"read",body:owner.archive.body});
      if(!current())return reject("Canonical export lease changed before native encoding.");
      if(!result.ok)return reject("Canonical Box readback failed.");
      const boundsM=boxBounds(result,start);
      if(!boundsM)return reject("Unsupported or uncorrelated Box topology, placement, or appearance.");
      const bytes=await encode(boundsM);
      if(!current())return reject("Canonical export lease changed during native encoding.");
      if(!(bytes instanceof Uint8Array)||bytes.byteLength<100||bytes.byteLength>4*1024*1024)
        return reject("No verified native archive bytes.");
      const safe=Uint8Array.from(bytes);
      let consumed=false;
      return Object.freeze({kind:"staged",boundsM,takeCurrent(){
        if(consumed)return null;
        consumed=true;
        try{
          if(!current())return null;
          active=null;
          return safe.slice();
        }catch{return null;}
      }});
    }catch{return reject("Native box staging failed closed.");}
  };
}
