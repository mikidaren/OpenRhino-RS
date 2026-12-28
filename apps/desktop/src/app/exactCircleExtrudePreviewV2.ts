import {layerCreationIdentityV2,type ExactLayerCreationV2} from "./exactLayerCreationV2";
import type {OutputDisplayScopeV2} from "../viewport/exactOutputsPreviewSceneV2";
import type {Camera, Material, Scene, WebGLRenderer} from "three";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {createExactAuthoringV2, ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelCurveRenderCacheV2, KernelDisplayPlacementV2, KernelReadProjectionV2, KernelRenderCacheV2} from "./kernelReadProjectionV2";
import {buildKernelViewportResidentV2} from "./kernelViewportV2";

type Authoring=ReturnType<typeof createExactAuthoringV2<KernelReadProjectionV2>>;
type Controller=Pick<Authoring,"prepareSurfaceFeature"|"previewOutputs"|"markPreviewOutputsRendered"|"commitPreviewOutputs"|"cancelPreviewOutputs"> & Partial<Pick<Authoring,"peekLayerBody"|"execute">>;
type XYZ=KernelDisplayPlacementV2["origin"];
type Input=Readonly<{
  lease:ExactAuthoringLeaseV2;pick:ExactCurvePickV2;frame:KernelDisplayPlacementV2;distance:number;bodyId:string;owner:string;
  bothSides:true;solid:true;creation?:ExactLayerCreationV2;published:KernelReadProjectionV2;controller:Controller;
  /** Re-resolve the branded live pick against the committed binding, not a string ID. */
  resolve(pick:ExactCurvePickV2):KernelCurveRenderCacheV2|undefined;
  /** Pin projection/controller identity, selection and workplane *versions*, height/hover epoch and options. */
  stillCurrent():boolean;
}>;
const denied=(code:string)=>({kind:"rejected",code} as const);
const same=(a:ExactAuthoringLeaseV2,b:ExactAuthoringLeaseV2)=>a.documentId===b.documentId&&a.revision===b.revision;
const axes=["origin","x_axis","y_axis","normal"] as const;
const vec=(a:unknown):a is XYZ=>!!a&&typeof a==="object"&&["x","y","z"].every(k=>Number.isFinite((a as Record<string,unknown>)[k]));
const eq=(a:XYZ,b:XYZ)=>a.x===b.x&&a.y===b.y&&a.z===b.z;
const dot=(a:XYZ,b:XYZ)=>a.x*b.x+a.y*b.y+a.z*b.z;
const minus=(a:XYZ,b:XYZ)=>({x:a.x-b.x,y:a.y-b.y,z:a.z-b.z});
const norm=(a:XYZ)=>Math.hypot(a.x,a.y,a.z);
const toWorld=(f:KernelDisplayPlacementV2,p:XYZ)=>({x:f.origin.x+dot(p,{x:f.x_axis.x,y:f.y_axis.x,z:f.normal.x}),
  y:f.origin.y+dot(p,{x:f.x_axis.y,y:f.y_axis.y,z:f.normal.y}),z:f.origin.z+dot(p,{x:f.x_axis.z,y:f.y_axis.z,z:f.normal.z})});
type Edge={id:string;curve:{kind:string;frame?:KernelDisplayPlacementV2;radius?:number;angles?:{min:number;max:number}}};

/** Inspect native analytical data and Rust-owned display; never derive a modeling curve from the display. */
function matches(command:Readonly<Record<string,unknown>>,cache:KernelRenderCacheV2,r:Input){
  if(command.type!=="import_brep"||typeof command.archive!=="string"||command.archive.length>2_000_000)return false;
  try{
    const b=JSON.parse(command.archive);
    if(b?.schema!=="tomo.brep/2"||b.id!==r.bodyId||cache.bodyId!==r.bodyId||!Array.isArray(b.edges)||b.edges.length!==6||
       !axes.every(k=>vec(b.placement?.[k])&&eq(b.placement[k],cache.placement[k]))||cache.edges.length!==2*cache.edgeSegmentIds.length||
       cache.edgeSegmentIds.length>16384)return false;
    const groups=new Map<string,number[]>(),caps=new Map<number,Set<number>>(),ids=new Set<string>();
    let arcs=0,radius:number|undefined,axisCenter:XYZ|undefined;
    const worlds=(p:XYZ)=>toWorld(cache.placement,p);
    const sourceOrigin=r.resolve(r.pick)?.placement.origin;
    if(!sourceOrigin)return false;
    const projected=(p:XYZ)=>dot(minus(worlds(p),sourceOrigin),r.frame.normal);
    cache.edgeSegmentIds.forEach((id,i)=>{const group=groups.get(id)??[];group.push(i);groups.set(id,group);});
    for(const edge of b.edges as Edge[]){
      const group=groups.get(edge.id);if(!group||ids.has(edge.id))return false;ids.add(edge.id);
      if(edge.curve.kind==="line"){
        if(group.length!==1)return false;
        const segment=cache.edges.slice(group[0]*2,group[0]*2+2).map(([x,y,z])=>projected({x,y,z})).sort((a,b)=>a-b);
        const h=Math.abs(r.distance),e=1e-5*h;
        if(Math.abs(segment[0]+h)>e||Math.abs(segment[1]-h)>e)return false;continue;
      }
      const {frame:f,angles:a,radius:rad}=edge.curve;
      if(edge.curve.kind!=="arc"||!f||!axes.every(k=>vec(f[k]))||!a||!Number.isFinite(rad)||!(rad!>0)||
         (radius!==undefined&&radius!==rad)||Math.abs(a.max-a.min-Math.PI)>1e-10||group.length<2)return false;
      radius=rad;arcs++;
      const center=f.origin,level=projected(center);
      const n=minus(worlds(f.normal),worlds({x:0,y:0,z:0}));
      if(Math.abs(Math.abs(dot(n,r.frame.normal))-1)>1e-10)return false;
      const c=worlds(center),onAxis={x:c.x-level*r.frame.normal.x,y:c.y-level*r.frame.normal.y,z:c.z-level*r.frame.normal.z};
      if(axisCenter&&norm(minus(onAxis,axisCenter))>1e-9)return false;axisCenter=onAxis;
      if(a.min!==0&&a.min!==Math.PI)return false;
      const h=Math.abs(r.distance),tol=Math.min(h*1e-6,Math.max(1e-9,h*1e-12));if(Math.abs(Math.abs(level)-h)>tol)return false;
      const side=Math.sign(level),phases=caps.get(side)??new Set<number>();
      if(phases.has(a.min))return false;phases.add(a.min);caps.set(side,phases);
      const pts=group.flatMap(i=>cache.edges.slice(2*i,2*i+2));
      const first=pts[0],last=pts[pts.length-1];
      const xyz=(p:readonly number[])=>({x:p[0],y:p[1],z:p[2]});
      // Float32 points cannot certify a real half-circle if their resolution is too coarse.
      const err=8*2**-23*Math.max(rad!,...Object.values(center).map(Math.abs),1);
      if(err>=rad!*0.1||!pts.every(p=>p.every(Number.isFinite)&&Math.abs(norm(minus(xyz(p),center))-rad!)<=err&&
        Math.abs(dot(minus(xyz(p),center),f.normal))<=err))return false;
      if(Math.abs(norm(minus(xyz(first),xyz(last)))-2*rad!)>2*err)return false;
      const phased=(p:readonly number[],a:number)=>{
        const v=minus(xyz(p),center);return Math.abs(dot(v,f.x_axis)-rad!*Math.cos(a))<=err&&Math.abs(dot(v,f.y_axis)-rad!*Math.sin(a))<=err;
      };
      if(!phased(first,a.min)||!phased(last,a.max))return false;
      if(!pts.every(p=>(a.min===0?1:-1)*dot(minus(xyz(p),center),f.y_axis)>=-err))return false;
      if(!group.slice(1).every((i,j)=>eq(xyz(cache.edges[2*i]),xyz(cache.edges[2*group[j]+1]))))return false;
      // A list of repeated chord endpoints is not an arc draw.
      if(!pts.some(p=>norm(minus(xyz(p),xyz(first)))>rad!*0.5&&norm(minus(xyz(p),xyz(last)))>rad!*0.5))return false;
    }
    return groups.size===6&&arcs===4&&caps.get(1)?.size===2&&caps.get(-1)?.size===2;
  }catch{return false;}
}

/** Ordinary two-sided circle height path: one held native lease, one actual surface AND wire paint,
 * then at most one explicit commit; there is deliberately no execute fallback. */
export async function stageCircleExtrudePreviewV2(r:Input){
  const {lease,controller,bodyId,owner}=r,source=r.resolve(r.pick);
  const current=()=>{try{return r.stillCurrent()&&r.creation?.current()!==false&&source!==undefined&&r.resolve(r.pick)===source;}catch{return false;}};
  if(r.bothSides!==true||r.solid!==true)return denied("unsupportedCircleOptions");
  if(!current()||!same(lease,r.pick)||!same(lease,r.published)||source?.representation!=="conic_polyline"||
     !r.published.curveCaches?.includes(source)||source.entityId!==r.pick.entityId||!bodyId||!owner||!Number.isFinite(r.distance)||
     !r.distance||r.published.caches.some(c=>c.bodyId===bodyId)||r.published.curveCaches.some(c=>c.entityId===bodyId)||
     r.published.pointCaches?.some(c=>c.entityId===bodyId)||r.published.unavailable.some(c=>c.entityId===bodyId))return denied("invalidCircleSource");
  const feature={type:"extrude_curve" as const,bodyId,profile:source.entityId,frame:r.frame,sourcePlane:true as const,distance:r.distance,bothSides:true as const,solid:true};
  const p=await controller.prepareSurfaceFeature(lease,feature);
  if(p.kind!=="prepared")return p;
  if(!current()||p.command.type!=="import_brep")return denied("invalidCirclePreparation");
  const outputs=Object.freeze([Object.freeze({id:bodyId,kind:"body" as const})]);
  const unchanged=async()=>({kind:"unchanged" as const,revision:lease.revision});
  let view:KernelReadProjectionV2,displayScope:OutputDisplayScopeV2;
  let cancelNative:()=>ReturnType<Authoring["cancelPreviewOutputs"]>;
  let commitNative:()=>ReturnType<Authoring["execute"]>,markNative:()=>boolean;
  if(r.creation?.authored){
    if(!controller.peekLayerBody||!controller.execute)return denied("layerPreviewUnavailable");
    const prepared=await controller.prepareSurfaceFeature(lease,{...feature,authored:true});
    if(prepared.kind!=="prepared")return prepared;
    if(!current()||prepared.command.type!=="extrude_profile_options"||prepared.command.id!==bodyId||
       prepared.command.distance!==r.distance||prepared.command.both_sides!==true)return denied("invalidLayerCirclePreparation");
    // Capture the one actual layer/object/geometry edit now. Never re-wrap,
    // remint the object UUID, or re-prepare in response to the final click.
    const wrapped=r.creation.wrap(prepared.command,lease);if(wrapped.kind==="rejected")return denied(wrapped.reason);
    const command=wrapped.command,identity=layerCreationIdentityV2(command);
    if(!identity||identity.entityId!==bodyId||identity.kind!=="extrude_profile_options")return denied("invalidLayerCircleIdentity");
    const result=await controller.peekLayerBody(lease,command);
    if(result.kind!=="projection")return result;
    view=result.projection;
    // The native command-specific peek already *cancelled* its real lease.
    // This is only a scoped display snapshot, NOT a fabricated commit token.
    displayScope={layerRead:{...lease,outputs}};
    cancelNative=unchanged;
    markNative=current;
    commitNative=()=>current()?controller.execute!(lease,command):Promise.resolve(denied("staleLayerCircleAuthority"));
  }else{
    if(r.published.documentGraph?.status==="ready")return denied("missingCircleLayerAuthority");
    const result=await controller.previewOutputs(lease,owner,outputs,p.command,current);
    if(result.kind!=="preview")return result;
    const token=result.lease;view=result.projection;
    displayScope={lease:token};
    cancelNative=()=>controller.cancelPreviewOutputs(lease,token);
    if(!same(lease,token)||token.owner!==owner||result.revision!==lease.revision||
       token.outputs.length!==1||token.outputs[0].kind!=="body"||token.outputs[0].id!==bodyId){
      const c=await cancelNative();return c.kind==="unchanged"?denied("invalidCircleLease"):c;
    }
    markNative=()=>controller.markPreviewOutputsRendered(lease,token,[bodyId],view);
    commitNative=()=>controller.commitPreviewOutputs(lease,token);
  }
  const cache=view.caches[0];
  if(!current()||!same(lease,view)||view.caches.length!==1||view.curveCaches?.length||view.pointCaches?.length||
     view.unavailable.length||view.documentGraph||!matches(p.command,cache,r)){
    const c=await cancelNative();return c.kind==="unchanged"?denied("invalidCircleProjection"):c;
  }
  let dispose:(()=>void)|undefined,canPaint:(()=>boolean)|undefined,closed=false,painted=false;
  const listeners=new Set<(ready:boolean)=>void>();
  function settle(ready:boolean){for(const l of listeners)l(ready);listeners.clear();}
  function unmount(){const f=dispose;dispose=undefined;painted=false;f?.();}
  return {kind:"circlePreview" as const,displayScope,projection:view,
    waitPaint(timeout=3000){return new Promise<boolean>(resolve=>{
      if(closed||!current()){resolve(false);return;}if(painted&&canPaint?.()){resolve(true);return;}
      const done=(ok:boolean)=>{clearTimeout(t);listeners.delete(done);resolve(ok);};
      const t=setTimeout(()=>done(false),timeout);listeners.add(done);
    })},unmount,
    mount(scene:Scene,camera:Camera|undefined,surface:Material,wire:Material,invalidate:()=>void){
      if(closed||dispose||!current())return false;
      const resident=buildKernelViewportResidentV2(cache,surface,wire);if(!resident)return false;
      scene.add(resident.root);
      // Never add detached preview objects to the selection or intersection targets.
      resident.surface.raycast=resident.wire.raycast=()=>{};
      canPaint=()=>resident.root.parent===scene&&resident.wire.parent===resident.root&&resident.surface.parent===resident.root&&
        resident.root.visible&&resident.wire.visible&&resident.surface.visible&&wire.visible&&surface.visible;
      let frame=-1,seen=0,frameCamera:Camera|undefined,frameRenderer:WebGLRenderer|undefined;
      for(const [target,bit] of [[resident.surface,1],[resident.wire,2]] as const)
        target.onAfterRender=(renderer:WebGLRenderer,actualScene,actualCamera)=>{
          if(closed||painted||!current()||!canPaint?.()||actualScene!==scene||(camera&&actualCamera!==camera)||
             renderer.getRenderTarget()||renderer.getContext().isContextLost())return;
          const now=renderer.info.render.frame;if(now!==frame||actualCamera!==frameCamera||renderer!==frameRenderer){seen=0;frame=now;frameCamera=actualCamera;frameRenderer=renderer;}seen|=bit;
          if(seen===3){painted=markNative();if(painted)settle(true); }
        };
      dispose=()=>{resident.surface.onAfterRender=resident.wire.onAfterRender=()=>{};resident.dispose();canPaint=undefined;invalidate();};
      invalidate();return true;
    },
    async confirm(){
      if(closed)return denied("stalePreview");
      if(!current()){closed=true;settle(false);unmount();const c=await cancelNative();return c.kind==="unchanged"?denied("stalePreviewAuthority"):c;}
      if(canPaint&&!canPaint()){
        closed=true;settle(false);unmount();const c=await cancelNative();return c.kind==="unchanged"?denied("circlePreviewDetached"):c;
      }
      if(!painted||!canPaint)return denied("circlePreviewNotRendered");
      closed=true;try{
        const c=await commitNative();
        // A definite pre-write refusal may leave a lease held. Never retry the write.
        if(c.kind==="rejected"){
          const retired=await cancelNative();if(retired.kind==="quarantined")return retired;
        }
        return c;
      }finally{settle(false);unmount();}
    },
    async cancel(){if(closed)return denied("stalePreview");closed=true;settle(false);unmount();return cancelNative();}
  };
}
