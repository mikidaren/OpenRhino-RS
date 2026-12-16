import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import type { SketchExactPullLease, RectangleRegionReceipt } from "../../viewport/sketchPullInput";
import type { Host, ExactScope } from "./exactRequest";
import { exactResizeTarget } from "./exactTargets";
import { classifyExactFaceSupport } from "./exactFaceSupport";
import { pickedFaceId } from "./prismPilot";
import type { ResizeRuntime } from "./resizeLease";

/** Canonical Box caps are limited to +Z. Mixed documents may additionally
 * pick a certified lateral Box support, never geometry from the tessellation. */
export function sketchExactBoxTarget(s:ExactScope,face:SubObjectSelection,source:TriMeshData) {
  const {owner,source:bound,eligible}=exactResizeTarget(s.registry,s.meshes,face.meshId);
  if(!eligible||bound!==source||owner?.archive.version!=="canonical"||s.busy||s.mixed||s.extras||
      (s.registry?.scope!=="mixed"&&s.curves.length)||s.hidden.includes(source.id)||s.locked.includes(source.id)||s.deleted.includes(source.id)||
      !s.layers.some(l=>l.name===source.layer&&!l.layerLocked&&!l.layerHidden))return;
  const graph=owner.archive.body,faceId=pickedFaceId(owner,face);
  if(!faceId)return;
  if(faceId!==graph.shell.topFace) {
    if(s.registry?.scope!=="mixed")return;
    const support=classifyExactFaceSupport(owner,face);
    if(!support||support.faceId!==faceId||support.axis===2)return;
    return {owner,faceId};
  }
  const n=graph.placement.normal;
  if(graph.faces.length!==6||graph.vertices.length!==8||
      graph.edges.length!==12||graph.loops.length!==6||graph.faces.some(f=>f.loops.length!==1)||
      graph.loops.some(l=>l.inner)||
      !(Math.hypot(face.normal[0]-n.x,face.normal[1]-n.y,face.normal[2]-n.z)<1e-6))return;
  const axes=[0,1,2].map(i=>new Set(graph.vertices.map(v=>v.point[i]!)));
  if(!graph.vertices.every(v=>v.point.every(Number.isFinite))||
      axes.some(x=>x.size!==2)||!axes[2]!.has(0)||![...axes[2]!].some(z=>z>0)||
      new Set(graph.vertices.map(v=>v.point.join(","))).size!==8) return;
  return {owner,faceId};
}

type Runtime=Pick<ResizeRuntime,"start"|"dispose">;
const loadRuntime=async()=>new (await import("./resizeLease")).ResizeRuntime();

/** Serialize samples through the existing exact worker lease. A superseded
 * or unpainted preview is not a commit receipt. */
export function armSketchExactBoxPull(host:Host,face:SubObjectSelection,source:TriMeshData,
    viewCurrent:()=>boolean,load:()=>Promise<Runtime>=loadRuntime):SketchExactPullLease|undefined {
  const start=host.read(),target=sketchExactBoxTarget(start,face,source);
  if(!target||start.face!==face||!start.pick?.current())return;
  let closed=false,confirming=false,serial=0,runtime:Runtime|undefined,lease:ReturnType<Runtime["start"]>|undefined;
  let preview:RectangleRegionReceipt|undefined,painted:RectangleRegionReceipt|undefined;
  let queue:Promise<unknown>=Promise.resolve();
  function current() {
    if(closed||!viewCurrent())return false;
    const s=host.read();
    return s.session===start.session&&s.revision===start.revision&&s.registry===start.registry&&s.meshes===start.meshes&&
      s.mode===start.mode&&s.face===face&&s.pick===start.pick&&!!s.pick?.current()&&
      !s.selection.length&&!s.curveSelection.length&&!s.busy&&!s.mixed&&!s.extras&&s.curves===start.curves&&
      (s.registry?.scope==="mixed"||!s.curves.length)&&
      s.registry?.get(source.id)===target!.owner&&!s.hidden.includes(source.id)&&
      !s.locked.includes(source.id)&&!s.deleted.includes(source.id)&&
      s.layers.some(l=>l.name===source.layer&&!l.layerLocked&&!l.layerHidden);
  }
  function cancel() {
    closed=true;serial++;preview=painted=undefined;
    lease?.close();runtime?.dispose();
  }
  return {
    get closed(){return !current();},
    preview(distance){
      const id=++serial;preview=painted=undefined;
      if(distance===null||!Number.isFinite(distance)||Math.abs(distance)<1e-9||Math.abs(distance)>=1e21||confirming)
        return Promise.resolve(undefined);
      const amount=Number(distance.toFixed(12));
      const next=queue.then(async()=>{
        if(id!==serial||!current())return;
        try{
          if(!runtime)runtime=await load();
          if(!current()){runtime.dispose();return;}
          if(id!==serial)return;
          lease??=runtime.start("ExactResize "+amount.toFixed(12),host,current);
          const result=await lease.preview(amount);
          const mesh=result.patch.sceneMeshes.find(m=>m.id===source.id);
          if(mesh&&id===serial&&current())return preview=Object.freeze({mesh,distance:amount});
        }catch(error){
          if(id===serial&&current())host.log("error","PushPull: "+String(error));
        }
      });
      queue=next;
      return next;
    },
    markRendered(receipt){
      if(!current()||receipt!==preview)return false;
      painted=receipt;return true;
    },
    async confirm(receipt){
      if(confirming||!current()||receipt!==painted||!lease)return false;
      confirming=true;
      try {await lease.confirm();host.log("result","PushPull: resized exact face "+target.faceId+".");return true;}
      catch(error) {if(!closed)host.log("error","PushPull: "+String(error));return false;}
      finally {cancel();}
    },
    cancel,
  };
}
