import {boxFaceSupport} from "../../api/canonicalBoxSide";
import type {CanonicalPlane,CanonicalReply,CanonicalRequest} from "../../api/canonicalKernel";
import type {TriMeshData} from "../../types/blueprint";
import {WORLD_TOP_CPLANE,type CPlaneState} from "../../viewport/cplane";
import type {AuthoredRectangleTicket,DocumentStore} from "../documentStore";
import type {DocSnapshot} from "../types";
import {ExactDocumentRegistry} from "./exactDocument";

type Box=Extract<CanonicalRequest,{op:"createBox"}>&{placement:CanonicalPlane};
type Ok=Extract<CanonicalReply,{ok:true}>;
type PlaneWitness=Readonly<{frame:CPlaneState;epoch:object}>;
export type SketchRectangleExactScope=Readonly<{
  scene:ReturnType<DocumentStore<unknown>["getSnapshot"]>;
  session:object;revision:number;marker:number;
  ticket?:AuthoredRectangleTicket;plane:PlaneWitness;
  pick:object;normal:readonly number[];
  /** Existing scene families outside the Store-owned rectangle. */
  hasAuthoringExtras:boolean;
  /** Must be recomputed by the host from actual view/locks/relations. */
  writable:boolean;
}>;
type Preview=Readonly<{mesh:TriMeshData;distance:number}>;
const axes=[0,1,2] as const;
const xyz=["x","y","z"] as const;
const planeKeys=["origin","x_axis","y_axis","normal"] as const;
const samePoint=(a:readonly number[],b:readonly number[])=>a.length===3&&a.every((n,k)=>n===b[k]);
const worldTop=(p:CPlaneState)=>p.name===WORLD_TOP_CPLANE.name &&
  (["origin","xAxis","yAxis"] as const).every(k=>samePoint(p[k],WORLD_TOP_CPLANE[k]));

function exactBoxReceipt(q:Box,r:Ok) {
  const {body,localMesh:m,localTopology:t,triangleFaceIds:map}=r;
  const shell=q.shellId, [w,d,h]=q.dims;
  if(r.unit!=="m"||r.protocolVersion!==1||body.shell.id!==shell||m.id!==shell||t.shellId!==shell||
     body.format!=="tomo.brep/1"||body.shell.topFace!==t.topFaceId||
     !planeKeys.every(k=>xyz.every(axis=>q.placement[k][axis]===body.placement[k][axis])))return false;
  const [lo,hi]=[[-w/2,-d/2,0],[w/2,d/2,h]];
  if(body.vertices.length!==8||!body.vertices.every(v=>axes.every(k=>v.point[k]===lo[k]||v.point[k]===hi[k])))return false;
  const volume=w*d*h;
  if(!Number.isFinite(t.volume)||t.volume<=0||Math.abs(volume-t.volume)>volume*1e-12||
      map.length!==12||m.indices.length!==36||t.faces.length!==6)return false;
  const supports=new Map(body.shell.faces.map(id=>[id,boxFaceSupport(body,id)] as const));
  if(supports.size!==6||!supports.get(body.shell.topFace)?.upper||
      supports.get(body.shell.topFace)?.axis!==2||
      t.faces.some(f=>!supports.has(f.faceId)))return false;
  const min=lo.map(Math.fround),max=hi.map(Math.fround);
  if(!axes.every(k=>min[k]!<max[k]!)||!m.positions.every(p=>axes.every(k=>{
    const v=Math.fround(p[k]);return v===min[k]||v===max[k];
  }))) return false;
  return [...supports].every(([id,at])=>{
    const triangles=map.flatMap((owner,i)=>owner===id?[m.indices.slice(i*3,i*3+3)]:[]);
    if(!at||triangles.length!==2)return false;
    const points=triangles.map(tri=>tri.flatMap(j=>Number.isSafeInteger(j)&&m.positions[j]?[m.positions[j]!.map(Math.fround)]:[]));
    const onSide=(p:number[])=>p[at.axis]===(at.upper?max:min)[at.axis];
    if(!points.every(tri=>tri.every(onSide)&&new Set(tri.map(p=>p.join(","))).size===3))return false;
    const shared=points[0]!.filter(p=>points[1]!.some(q=>samePoint(p,q)));
    return shared.length===2&&axes.every(k=>k===at.axis||shared[0]![k]!==shared[1]![k]);
  });
}

function freeze<T>(value:T):T {
  if(value&&typeof value==="object"&&!Object.isFrozen(value)){
    for(const item of Object.values(value))freeze(item);
    Object.freeze(value);
  }
  return value;
}

/** Distance-independent support at P admission. Non-targets keep ordinary P;
 * stale authoring context is a separate fail-closed check for supported ones. */
export function describeSketchRectangleExactTarget(start:SketchRectangleExactScope,birth:PlaneWitness,
    source:TriMeshData) {
  const {scene,ticket}=start;
  if(start.hasAuthoringExtras||!ticket||ticket.source!==source||ticket.session!==start.session||
      ticket.owner.meshId!==source.id||ticket.owner.divider||ticket.owner.inset||ticket.owner.lift||
      !samePoint(start.normal,[0,0,1])||!worldTop(birth.frame)||
      !source.layer||source.bakeSource||scene.exactRegistry||scene.sketchRectangleOwners.length||
      scene.cadLineReferences.length||scene.sceneCurves.length||scene.sceneMeshes.length!==1||
      scene.sceneMeshes[0]!==source||scene.hiddenMeshIds.includes(source.id)||scene.deletedMeshIds.includes(source.id))return;
  return describeSketchRectangleBoxShape(ticket.owner.outer.boundary.corners);
}

export function describeSketchRectangleBoxShape(p:readonly (readonly [number,number,number])[]) {
  if(p.length!==4)return;
  const xmin=Math.min(...p.map(q=>q[0])),xmax=Math.max(...p.map(q=>q[0]));
  const ymin=Math.min(...p.map(q=>q[1])),ymax=Math.max(...p.map(q=>q[1]));
  const w=xmax-xmin,d=ymax-ymin,x=xmin+w/2,y=ymin+d/2;
  if(w<=1e-9||d<=1e-9||!Number.isFinite(w*d)||w*d<=0||
      x-w/2!==xmin||x+w/2!==xmax||y-d/2!==ymin||y+d/2!==ymax||
      new Set(p.map(q=>q.join(","))).size!==4||!p.every((q,i)=>{
        const next=p[(i+1)%4]!;
        return q[2]===0&&(q[0]===xmin||q[0]===xmax)&&(q[1]===ymin||q[1]===ymax)&&
          (q[0]===next[0])!==(q[1]===next[1]);
      }))return;
  return {w,d,x,y};
}

/** The host owns live authoring provenance, UI/selection permissions,
 * sample ordering and the one commit. */
export function planSketchRectangleExactPull(start:SketchRectangleExactScope,birth:PlaneWitness,
    source:TriMeshData,shellId:string,distance:number) {
  const {scene,ticket,plane}=start,shape=describeSketchRectangleExactTarget(start,birth,source),h=Math.abs(distance);
  if(!shape||!start.writable||plane.epoch!==birth.epoch||!worldTop(plane.frame)||
      !shellId||shellId===source.id||!Number.isFinite(distance)||h<=1e-9||h>=1e21)return;
  const {w,d,x,y}=shape;
  if(!Number.isFinite(w*d*h)||w*d*h<=0)return;
  const request=freeze<Box>({op:"createBox",shellId,protocolVersion:1,unit:"m",dims:[w,d,h],
    placement:{origin:{x,y,z:Math.min(0,distance)},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}});
  let closed=false,preview:Preview|undefined,rendered:Preview|undefined,staged:Partial<DocSnapshot>|undefined;
  const cancel=()=>{closed=true;preview=rendered=staged=undefined;};
  const current=(s:SketchRectangleExactScope)=>{
    if(!closed&&!s.hasAuthoringExtras&&s.writable&&s.scene===scene&&s.ticket===ticket&&s.pick===start.pick&&s.session===start.session&&
      s.revision===start.revision&&s.marker===start.marker&&s.plane.epoch===plane.epoch&&worldTop(s.plane.frame)&&
      samePoint(s.normal,[0,0,1]))return true;
    cancel();return false;
  };
  return Object.freeze({
    request,cancel,
    accept(s:SketchRectangleExactScope,r:CanonicalReply):Preview|undefined {
      preview=rendered=staged=undefined;
      if(!current(s)||!r.ok||!exactBoxReceipt(request,r))return;
      const copy=structuredClone(r);
      const offset=(p:TriMeshData["positions"][number]):TriMeshData["positions"][number]=>
        [p[0]+x,p[1]+y,p[2]+request.placement.origin.z];
      const m=copy.localMesh;
      const mesh=freeze({...m,name:source.name,layer:source.layer,color:[...source.color] as TriMeshData["color"],
        opacity:source.opacity,roughness:source.roughness,metalness:source.metalness,
        positions:m.positions.map(offset),edges:m.edges.map(offset)});
      const exactRegistry=ExactDocumentRegistry.fromMixed([{shellId,archive:{version:"canonical",body:copy.body},
        volume:copy.localTopology.volume,triangleFaceIds:copy.triangleFaceIds}]);
      staged={sceneMeshes:[mesh],exactRegistry,selectedMeshIds:[shellId],selectedCurveIds:[]};
      return preview=Object.freeze({mesh,distance});
    },
    markRendered(s:SketchRectangleExactScope,p:Preview) {
      if(!current(s)||!preview||preview!==p)return false;
      rendered=p;
      return true;
    },
    confirm(s:SketchRectangleExactScope,p:Preview|undefined) {
      if(!current(s)||!p||p!==rendered)return;
      const result=staged;
      cancel();
      return result;
    },
  });
}
