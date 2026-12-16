import { matchesResize } from "../../api/canonicalResize";
import { CanonicalHandles, type HandleDisplay, type HandleDocument, type HandleHost } from "../../api/canonicalHandles";
import type { CanonicalPlane } from "../../api/canonicalKernel";
import type { TriMeshData } from "../../types/blueprint";
import type { Host } from "./exactRequest";
import type { Pt } from "../types";
import { exactResizeTarget, replaceExactMesh } from "./exactTargets";
import { pickedFaceId, worldView } from "./prismPilot";

type Client = Pick<CanonicalHandles,"preview"|"commit"|"close">;
type Plane = CanonicalPlane;
function samePlane(a:Plane,b:Plane) {
  return (["origin","x_axis","y_axis","normal"] as const).every(k=>
    (["x","y","z"] as const).every(c=>Number.isFinite(a[k][c]) && a[k][c]===b[k][c]));
}

function sameDisplay(a:HandleDisplay,b:HandleDisplay) {
  return a.volume===b.volume && samePlane(a.placement,b.placement) &&
    a.triangleFaceIds.length===b.triangleFaceIds.length && a.triangleFaceIds.every((id,i)=>b.triangleFaceIds[i]===id) &&
    (["positions","normals","indices","edges"] as const).every(k=>{
      const x=a.mesh[k],y=b.mesh[k];
      return x.length===y.length && x.every((n,i)=>n===y[i]);
    });
}

function projection(source:TriMeshData,display:HandleDisplay) {
  const {mesh,placement}=display;
  const triples=(values:Float32Array)=>{
    if (values.length%3 || !values.every(Number.isFinite)) throw Error("Invalid display coordinates.");
    const result:Pt[]=[];
    for(let i=0;i<values.length;i+=3) result.push([values[i]!,values[i+1]!,values[i+2]!]);
    return result;
  };
  const positions=triples(mesh.positions);
  if (!mesh.indices.every(i=>i<positions.length)) throw Error("Invalid display indices.");
  const v=({x,y,z}:Plane["origin"]):Pt=>[x,y,z];
  return worldView({...source,positions,normals:triples(mesh.normals),edges:triples(mesh.edges),
    indices:Array.from(mesh.indices)},{
    origin:v(placement.origin),xAxis:v(placement.x_axis),yAxis:v(placement.y_axis),zAxis:v(placement.normal),
  });
}

// The client owns runtime handles, not the document. Rebind only an idle,
// acknowledged client to a new intent at the exact same committed revision.
type Channel={client:Client; bridge:HandleHost};
type Idle=Channel & {base:HandleDocument; valid:(read?:Host["read"])=>boolean};

// Keep no previous candidate or pick alive in the idle transport. Check the
// next intent's read port too: a new host could still share an old revision.
function park(channel:Channel,base:HandleDocument,read:Host["read"]):Idle {
  const {session,registry,meshes}=read();
  channel.bridge.current=()=>base;
  channel.bridge.compareAndSwap=()=>false;
  return {...channel,base,valid:(inspect=read)=>{
    const s=inspect();
    return s.session===session && s.revision===base.revision && s.registry===registry && s.meshes===meshes;
  }};
}

export class ResizeRuntime {
  private idle?:Idle;
  constructor(private create:(host:HandleHost)=>Client=h=>new CanonicalHandles(h)) {}
  dispose(){ this.idle?.client.close(); this.idle=undefined; }
  invalidate(){ if(this.idle && !this.idle.valid()) this.dispose(); }

  start(command:string,host:Host,live:()=>boolean){
    this.invalidate();
    if(this.idle && !this.idle.valid(host.read)) this.dispose();
    const idle=this.idle;
    this.idle=undefined;
    try {
      return resizeLease(command,host,live,this.create,idle,next=>{this.idle=next;});
    } catch(error) { idle?.client.close(); throw error; }
  }
}

function resizeLease(command:string,host:Host,live:()=>boolean,
  create:(host:HandleHost)=>Client, idle:Idle|undefined, keep:(idle:Idle)=>void) {
  const match=/^ExactResize\s+([+-]?(?:\d+(?:\.\d*)?|\.\d+))$/i.exec(command.trim());
  const distance=Number(match?.[1]);
  const {registry,revision,session,face,pick,meshes,mode}=host.read();
  const target=exactResizeTarget(registry,meshes,face?.meshId);
  const {owner,source}=target;
  const graphs=registry?.projectBodies().canonicalBodies;
  const faceId=owner && pickedFaceId(owner,face);
  if(!graphs || !target.eligible || !source || !faceId || owner?.archive.version!=="canonical" ||
      !distance || !Number.isFinite(distance)) throw Error("Pick an exact face → ExactResize 1 Preview (m)");
  const {shellId}=owner, graph=owner.archive.body;
  // This protocol holds the exact subset, not the storage schema or the ordinary scene.
  const base:HandleDocument=idle?.base ?? Object.freeze({documentId:"resize",revision,schemaVersion:5,canonicalBodies:Object.freeze(graphs)});
  let closed=false, confirming=false, writing=false;
  let published:HandleDocument|undefined;
  let receipt:{display:Awaited<ReturnType<Client["preview"]>>;distance:number}|undefined;
  function current() {
    const s=host.read();
    return !closed && !published && live() && session===s.session && revision===s.revision &&
      registry===s.registry && meshes===s.meshes && s.mode===mode && face===s.face && pick===s.pick &&
      !!pick?.current() && !s.busy && !s.mixed && !s.selection.length && !s.curveSelection.length &&
      !s.hidden.includes(shellId) && !s.locked.includes(shellId) && !s.deleted.includes(shellId) &&
      s.layers.some(l=>l.name===source!.layer && !l.layerLocked && !l.layerHidden) &&
      pickedFaceId(owner!,s.face)===faceId;
  }
  const callbacks:HandleHost={
    current(){
      if (published) return published;
      if (!current()) throw Error("staleDocument");
      return base;
    },
    compareAndSwap(expected,id,patch) {
      if(!confirming || !receipt || expected!==base || id!==shellId || !current() ||
          !sameDisplay(receipt.display,patch) || !samePlane(patch.placement,patch.body.placement) ||
          !matchesResize(graph,patch.body,faceId,receipt.distance) ||
          !patch.triangleFaceIds.every(f=>patch.body.shell.faces.includes(f))) return false;
      const staged=target.stage({mesh:projection(source,patch),owner:{archive:{version:"canonical",body:patch.body},
        shellId,volume:patch.volume,triangleFaceIds:patch.triangleFaceIds}},"workerAck");
      writing=true;
      try { host.commit({...staged,selectedMeshIds:[],selectedCurveIds:[]}); }
      finally { writing=false; }
      const now=host.read();
      if(now.session!==session || now.revision!==revision+1 ||
         now.registry!==staged.exactRegistry || now.meshes!==staged.sceneMeshes) return false;
      const bodies=now.registry.projectBodies().canonicalBodies!;
      published=Object.freeze({documentId:base.documentId,revision:now.revision,schemaVersion:5,
        canonicalBodies:Object.freeze(bodies)});
      return true;
    },
  };
  const bridge=idle ? Object.assign(idle.bridge,callbacks) : callbacks;
  const client=idle?.client ?? create(bridge);
  return {
    close(){ if(!published && !writing) { closed=true; client.close(); } },
    async preview(next=distance){
      if(!current() || confirming || !next || !Number.isFinite(next)) throw Error("staleDocument");
      // KernelSession.preview replaces the pending lease on the same
      // committed body. Never allow confirmation while it is superseded.
      receipt=undefined;
      const display=await client.preview(shellId,faceId,next);
      if(!current() || !samePlane(display.placement,graph.placement) ||
          !display.triangleFaceIds.every(f=>graph.shell.faces.includes(f))) throw Error("Invalid resize display.");
      receipt={display,distance:next};
      return {message:"Rust B-Rep · "+display.volume+" m³ · "+faceId,
        patch:{sceneMeshes:replaceExactMesh(meshes,projection(source,display))}};
    },
    async confirm(){
      if(!receipt || confirming || !current()) throw Error("staleTicket");
      confirming=true;
      await client.commit(receipt.display.ticket);
      if (!published) throw Error("missingCommit");
      const cached=park({client,bridge},published,host.read);
      if(cached.valid()) keep(cached); else client.close();
    },
  };
}
