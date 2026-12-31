import * as T from "three";
import {captureRenderedCameraPoseV2} from "./settledCamera";

/** Read-only presentation pair: the actual opaque native merged tile and its
 * strokes. Never pass proxy bounding geometry as an occluder. */
export type NativeOcclusionPairV2=Readonly<{surface:T.Mesh;wire:T.LineSegments}>;
export type NativeOcclusionViewV2=Readonly<{renderer:T.WebGLRenderer;scene:T.Scene;camera:T.Camera;enabled:boolean}>;
type GL=WebGL2RenderingContext;
type Source={pair:NativeOcclusionPairV2;stamp:string};
type Candidate=Source&{bounds:T.Box3;depth:number;area:number;triangles:number};
type Query={q:WebGLQuery;candidate:Candidate};
type State={key:string;poseCurrent:()=>boolean;gl:GL;hidden:Set<T.Object3D>;pending:Query[];timer?:ReturnType<typeof setTimeout>;attempt:number;issued:boolean};
const MAX_OCCLUDERS=24, MAX_QUERIES=64, MAX_QUERY_TARGET_BYTES=256*1024*1024;
const finite=(n:number)=>Number.isFinite(n);
const basicOpaque=(m:T.Material)=>m.visible&&!m.transparent&&m.opacity===1&&m.depthWrite&&m.depthTest&&m.colorWrite&&
  m.depthFunc===T.LessEqualDepth&&(m.blending===T.NormalBlending||m.blending===T.NoBlending)&&!m.alphaTest&&!m.alphaHash&&!m.alphaToCoverage&&(!m.polygonOffset||m.polygonOffsetFactor===1&&m.polygonOffsetUnits===2)&&!m.clippingPlanes?.length&&
  m.onBeforeCompile===T.Material.prototype.onBeforeCompile;
function trustedSurface(o:T.Mesh):o is T.Mesh<T.BufferGeometry,T.MeshStandardMaterial>{
  const m=o.material,g=o.geometry;
  return !(o instanceof T.InstancedMesh||o instanceof T.BatchedMesh||o instanceof T.SkinnedMesh)&&
    m instanceof T.MeshStandardMaterial&&basicOpaque(m)&&!m.wireframe&&!m.map&&!m.alphaMap&&!m.displacementMap&&
    !m.vertexColors&&!g.morphAttributes.position?.length&&!g.groups.length&&g.drawRange.start===0&&g.drawRange.count===Infinity&&
    !!g.index&&g.getAttribute("position") instanceof T.BufferAttribute;
}
function trustedWire(o:T.LineSegments):boolean{
  const m=o.material,g=o.geometry;
  return !(g instanceof T.InstancedBufferGeometry)&&m instanceof T.LineBasicMaterial&&basicOpaque(m)&&m.linewidth<=1&&!m.map&&!m.polygonOffset&&
    !g.morphAttributes.position?.length&&!g.groups.length&&g.drawRange.start===0&&g.drawRange.count===Infinity;
}
function visible(o:T.Object3D){for(let p:T.Object3D|null=o;p;p=p.parent)if(!p.visible)return false;return true;}
const boxCache=new WeakMap<T.BufferGeometry,{version:number;position:T.BufferAttribute;bounds:T.Box3}>();
function localBox(g:T.BufferGeometry){
  const p=g.getAttribute("position");if(!(p instanceof T.BufferAttribute)||p.itemSize!==3||!p.count)return;
  const old=boxCache.get(g);if(old?.version===p.version&&old.position===p)return old.bounds;
  const bounds=new T.Box3().setFromBufferAttribute(p);
  if(bounds.isEmpty()||![...bounds.min,...bounds.max].every(finite))return;
  boxCache.set(g,{version:p.version,position:p,bounds});return bounds;
}
const objectKeys=new WeakMap<object,number>();let nextObjectKey=0;
function objectKey(o:object|null){if(!o)return 0;let id=objectKeys.get(o);if(!id){id=++nextObjectKey;objectKeys.set(o,id);}return id;}
function stampMesh(o:T.Mesh|T.LineSegments){
  const g=o.geometry,p=g.getAttribute("position") as T.BufferAttribute,m=o.material as T.Material;
  return [o.uuid,g.uuid,objectKey(p),p.version,objectKey(g.index),g.index?.version??-1,m.uuid,m.version,m.side,o.layers.mask,...o.matrixWorld.elements].join(":");
}
function corners(box:T.Box3){
  const {min:a,max:b}=box;
  return [a.x,b.x].flatMap(x=>[a.y,b.y].flatMap(y=>[a.z,b.z].map(z=>new T.Vector3(x,y,z))));
}
function clipCorners(box:T.Box3,m:T.Matrix4){return corners(box).map(p=>new T.Vector4(p.x,p.y,p.z,1).applyMatrix4(m));}
/** Raster a padded volume so a source edge or MSAA boundary cannot disappear
 * behind a same-depth surface. Mid/near-plane crossing volumes remain visible. */
function projectBounds(bounds:T.Box3,camera:T.Camera,width:number,height:number){
  const vp=camera.projectionMatrix.clone().multiply(camera.matrixWorldInverse);
  const clips=clipCorners(bounds,vp);
  if(clips.some(p=>!p.toArray().every(finite)||p.w<=0||p.z<=-p.w||p.z>=p.w))return;
  const maxW=Math.max(...clips.map(p=>p.w)),sx=Math.abs(camera.projectionMatrix.elements[0]),sy=Math.abs(camera.projectionMatrix.elements[5]);
  if(!(sx>0&&sy>0))return;
  const magnitude=Math.max(...bounds.min.toArray().map(Math.abs),...bounds.max.toArray().map(Math.abs),1);
  // >2 raster pixels, plus Float32 world/model-view roundoff margin.
  const pad=Math.max(5*maxW/(width*sx),5*maxW/(height*sy),magnitude*2**-20);
  const expanded=bounds.clone().expandByScalar(pad);
  if(expanded.containsPoint(new T.Vector3().setFromMatrixPosition(camera.matrixWorld)))return;
  const projected=clipCorners(expanded,vp);
  if(projected.some(p=>!p.toArray().every(finite)||p.w<=0||p.z<=-p.w||p.z>=p.w))return;
  const xs=projected.map(p=>p.x/p.w),ys=projected.map(p=>p.y/p.w),zs=projected.map(p=>p.z/p.w);
  const w=Math.min(1,Math.max(...xs))-Math.max(-1,Math.min(...xs));
  const h=Math.min(1,Math.max(...ys))-Math.max(-1,Math.min(...ys));
  if(!(w>0&&h>0))return;
  return {bounds:expanded,depth:Math.min(...zs),area:w*h};
}
function source(pair:NativeOcclusionPairV2,camera:T.Camera):Source|undefined{
  const {surface,wire}=pair;
  if(!visible(surface)||!surface.layers.test(camera.layers)||!trustedSurface(surface)||!trustedWire(wire))return;
  surface.updateWorldMatrix(true,false);wire.updateWorldMatrix(true,false);
  return {pair,stamp:stampMesh(surface)+"|"+stampMesh(wire)};
}
function candidate(row:Source,camera:T.Camera,w:number,h:number):Candidate|undefined{
  const {surface,wire}=row.pair;
  const a=localBox(surface.geometry),b=localBox(wire.geometry);if(!a||!b)return;
  const world=a.clone().applyMatrix4(surface.matrixWorld).union(b.clone().applyMatrix4(wire.matrixWorld));
  const projected=projectBounds(world,camera,w,h);if(!projected)return;
  return {...row,...projected,triangles:surface.geometry.index!.count/3};
}

/** The pinned Three WebGLRenderer builds the camera render list before
 * invoking shadowMap.render. Filter only that list afterwards; all shadow
 * casters, geometry, object layers and pick residents stay untouched.
 * Restore even on exceptions; nonopaque/transmissive pipelines stay ordinary. */
export function withOccludedNativeDrawsV2<TOut>(view:NativeOcclusionViewV2,hidden:ReadonlySet<T.Object3D>,draw:()=>TOut):TOut{
  if(!hidden.size)return draw();
  const {renderer,scene,camera}=view,shadow=renderer.shadowMap,original=shadow.render;
  let restore:(()=>void)|undefined;
  shadow.render=function(lights,actualScene,actualCamera){
    original.call(this,lights,actualScene,actualCamera);
    if(actualScene!==scene||actualCamera!==camera||renderer.getRenderTarget()||restore)return;
    const list=renderer.renderLists.get(scene,0);
    if(list.transmissive.length)return;
    const before=list.opaque,after=before.filter(item=>!hidden.has(item.object));
    if(after.length!==before.length){list.opaque=after;restore=()=>{list.opaque=before;};}
  };
  try{return draw();}finally{restore?.();shadow.render=original;}
}

/** GPU answers have no authority beyond one exact viewport + native presentation
 * stamp. Unknown or stale samples remain visible; no synchronous readback. */
export function createNativeDisplayOcclusionV2(requestFrame:()=>void){
  const states=new Map<T.Camera,State>();
  const depthMaterials=new Map<T.Side,T.MeshBasicMaterial>();
  const boxGeometry=new T.BoxGeometry(1,1,1);
  const queryMaterial=new T.MeshBasicMaterial({side:T.DoubleSide,colorWrite:false,depthWrite:false,depthTest:true,
    depthFunc:T.LessEqualDepth,polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-2});
  let target:T.WebGLRenderTarget|undefined,targetRenderer:T.WebGLRenderer|undefined;
  let disposed=false;
  function retire(camera:T.Camera){
    const state=states.get(camera);if(!state)return;
    if(state.timer!==undefined)clearTimeout(state.timer);
    if(!state.gl.isContextLost())for(const {q} of state.pending)state.gl.deleteQuery(q);
    states.delete(camera);
  }
  function invalidate(){for(const camera of states.keys())retire(camera);}
  function dispose(){
    if(disposed)return;disposed=true;invalidate();target?.dispose();boxGeometry.dispose();queryMaterial.dispose();
    for(const material of depthMaterials.values())material.dispose();
  }
  function poll(camera:T.Camera,state:State){
    if(disposed||states.get(camera)!==state)return;
    if(state.gl.isContextLost()){retire(camera);requestFrame();return;}
    const pending:Query[]=[];let changed=false;
    try{
      for(const query of state.pending){
        const {gl}=state;
        if(!gl.getQueryParameter(query.q,gl.QUERY_RESULT_AVAILABLE)){pending.push(query);continue;}
        const visible=!!gl.getQueryParameter(query.q,gl.QUERY_RESULT);gl.deleteQuery(query.q);
        if(!visible){state.hidden.add(query.candidate.pair.surface);state.hidden.add(query.candidate.pair.wire);changed=true;}
      }
    }catch{retire(camera);requestFrame();return;}
    state.pending=pending;
    if(changed)requestFrame();
    if(pending.length&&++state.attempt<32)state.timer=setTimeout(()=>poll(camera,state),Math.min(160,16+8*state.attempt));
    else {for(const {q} of pending)state.gl.deleteQuery(q);state.pending=[];}
  }
  function depthMaterial(side:T.Side){
    let m=depthMaterials.get(side);
    if(!m){m=new T.MeshBasicMaterial({side,colorWrite:false,depthWrite:true,depthTest:true,depthFunc:T.LessEqualDepth,
      polygonOffset:true,polygonOffsetFactor:2,polygonOffsetUnits:4});depthMaterials.set(side,m);}
    return m;
  }
  function issue(view:NativeOcclusionViewV2,rows:Candidate[],w:number,h:number,state:State){
    const {renderer,camera}=view,gl=state.gl;
    const targetEnum=gl.ANY_SAMPLES_PASSED_CONSERVATIVE;
    if(gl.getQuery(targetEnum,gl.CURRENT_QUERY)||gl.getQuery(gl.ANY_SAMPLES_PASSED,gl.CURRENT_QUERY))return;
    // Prefer broad near surfaces as the retained occluders. They are never
    // queried or removed in this capture, so no cull can depend on another cull.
    const near=[...rows].sort((a,b)=>(b.area-a.area)||a.depth-b.depth);
    const n=Math.min(MAX_OCCLUDERS,Math.max(1,Math.ceil(rows.length/8)));
    const occluders=near.slice(0,n),tests=near.slice(n).sort((a,b)=>b.triangles-a.triangles||b.depth-a.depth).slice(0,MAX_QUERIES);
    if(!tests.length)return;
    const samples=gl.getParameter(gl.SAMPLES) as number,depthBits=gl.getParameter(gl.DEPTH_BITS) as number;
    if(!Number.isInteger(samples)||samples<0||samples>renderer.capabilities.maxSamples||
       w*h*8*(samples+1)>MAX_QUERY_TARGET_BYTES)return; // optional proof target only; draw everything if too large
    if(targetRenderer!==renderer||target?.width!==w||target?.height!==h||target.samples!==samples){
      target?.dispose();target=new T.WebGLRenderTarget(w,h,{depthBuffer:true,stencilBuffer:false,samples});
      targetRenderer=renderer;
    }
    const depth=new T.Scene(),queries=new T.Scene();
    for(const row of occluders){
      const source=row.pair.surface,copy=new T.Mesh(source.geometry,depthMaterial((source.material as T.Material).side));
      copy.matrixAutoUpdate=false;copy.matrix.copy(source.matrixWorld);copy.layers.mask=source.layers.mask;depth.add(copy);
    }
    let open:Query|undefined;
    const created=new Set<WebGLQuery>();
    for(const row of tests){
      const q=gl.createQuery();if(!q)continue;created.add(q);
      const item={q,candidate:row},box=new T.Mesh(boxGeometry,queryMaterial);
      box.position.copy(row.bounds.getCenter(new T.Vector3()));box.scale.copy(row.bounds.getSize(new T.Vector3()));
      box.layers.mask=camera.layers.mask;box.frustumCulled=false;
      box.onBeforeRender=()=>{
        if(open||gl.isContextLost()||gl.getQuery(targetEnum,gl.CURRENT_QUERY))return;
        gl.beginQuery(targetEnum,q);if(gl.getQuery(targetEnum,gl.CURRENT_QUERY)===q)open=item;
      };
      box.onAfterRender=()=>{
        if(open!==item)return;
        open=undefined;
        if(gl.isContextLost()||gl.getQuery(targetEnum,gl.CURRENT_QUERY)!==q)return;
        gl.endQuery(targetEnum);created.delete(q);state.pending.push(item);
      };
      queries.add(box);
    }
    // All camera-space rasterization happens in an independent exact-sized
    // depth target, never altering the real pane or its shadow maps.
    const autoClear=renderer.autoClear,shadows=renderer.shadowMap.enabled,scissor=renderer.getScissorTest();
    const viewport=renderer.getViewport(new T.Vector4()),scissorRect=renderer.getScissor(new T.Vector4());
    try{
      renderer.autoClear=false;renderer.shadowMap.enabled=false;renderer.setScissorTest(false);
      renderer.setRenderTarget(target);
      if(gl.getParameter(gl.SAMPLES)!==samples||gl.getParameter(gl.DEPTH_BITS)!==depthBits)return;
      renderer.clear(true,true,false);
      renderer.render(depth,camera);renderer.render(queries,camera);gl.flush();
    }finally{
      if(!gl.isContextLost()){
        if(open&&gl.getQuery(targetEnum,gl.CURRENT_QUERY)===open.q)gl.endQuery(targetEnum);
        for(const q of created)gl.deleteQuery(q);
      }
      renderer.setRenderTarget(null);renderer.setViewport(viewport);renderer.setScissor(scissorRect);
      renderer.setScissorTest(scissor);renderer.autoClear=autoClear;renderer.shadowMap.enabled=shadows;
      for(const o of queries.children){o.onBeforeRender=T.Object3D.prototype.onBeforeRender;o.onAfterRender=T.Object3D.prototype.onAfterRender;}
    }
    if(state.pending.length)state.timer=setTimeout(()=>poll(camera,state),0);
  }
  function render<TOut>(view:NativeOcclusionViewV2,pairs:readonly NativeOcclusionPairV2[],draw:()=>TOut):TOut{
    const {renderer,camera,scene}=view;
    if(disposed||!view.enabled||pairs.length<2||!renderer.getContext||!renderer.getRenderTarget||
       renderer.getRenderTarget()||renderer.xr?.enabled||renderer.clippingPlanes?.length||renderer.capabilities?.reverseDepthBuffer||
       scene.onBeforeRender!==T.Object3D.prototype.onBeforeRender||scene.onAfterRender!==T.Object3D.prototype.onAfterRender){
      retire(camera);return draw();
    }
    const gl=renderer.getContext() as GL;
    if(!gl?.createQuery||!gl.getQueryParameter||gl.isContextLost()||!renderer.domElement?.isConnected){retire(camera);return draw();}
    camera.updateWorldMatrix(true,false);
    const vp=renderer.getCurrentViewport(new T.Vector4()),w=Math.round(vp.z),h=Math.round(vp.w);
    if(!(w>0&&h>0&&w<=renderer.capabilities.maxTextureSize&&h<=renderer.capabilities.maxTextureSize)){retire(camera);return draw();}
    const sources=pairs.map(pair=>source(pair,camera)).filter((row):row is Source=>!!row);
    if(sources.length<2){retire(camera);return draw();}
    const key=[scene.uuid,camera.layers.mask,
      ...vp.toArray(),renderer.domElement.width,renderer.domElement.height,...sources.map(r=>r.stamp)].join("|");
    let state=states.get(camera);
    // First draw after any pose, model, material or pane change must be fully
    // visible. No delayed sample can survive a changed stamp.
    if(!state||state.key!==key||state.gl!==gl||!state.poseCurrent()){
      retire(camera);
      if(states.size>=4){const oldest=states.keys().next().value;if(oldest)retire(oldest);}
      state={key,poseCurrent:captureRenderedCameraPoseV2(camera),gl,hidden:new Set(),pending:[],attempt:0,issued:false};states.set(camera,state);
      // First paint is full and fast. Only a subsequent identical pane may
      // pay for the private depth capture; moving views never wait for it.
      requestFrame();return draw();
    }
    if(!state.issued){
      state.issued=true;
      try{
        const rows=sources.map(row=>candidate(row,camera,w,h)).filter((row):row is Candidate=>!!row);
        if(rows.length>=2)issue(view,rows,w,h,state);
      }catch{retire(camera);}
      return draw();
    }
    return withOccludedNativeDrawsV2(view,state.hidden,draw);
  }
  return {render,invalidate,dispose};
}
