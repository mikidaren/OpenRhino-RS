import {useEffect,useRef,useState} from "react";
import * as T from "three";
import {OrbitControls} from "three/examples/jsm/controls/OrbitControls.js";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";
import type {OpeningNativeDisplayRequestV2} from "../app/useOpeningNativeDisplayPreviewV2";

type BoundsRow={id:string;box:T.Box3};
function nextPaint(){return new Promise<void>(resolve=>{
  if(document.visibilityState==="hidden"){resolve();return;}
  const id=requestAnimationFrame(()=>{clearTimeout(timer);resolve();});
  const timer=setTimeout(()=>{cancelAnimationFrame(id);resolve();},100);
});}
function previewRows(request:OpeningNativeDisplayRequestV2){
  const graph=request.index.documentGraph;
  const hidden=new Set<string>();
  if(graph?.status==="ready"){
    const layers=new Map(graph.layers.map(l=>[l.id,l])),cache=new Map<string,boolean>();
    const visible=(id:string):boolean=>{const known=cache.get(id);if(known!==undefined)return known;
      const l=layers.get(id),v=!!l&&l.visible&&(l.parent===null||visible(l.parent));cache.set(id,v);return v;};
    for(const o of graph.objects)if(o.mode==="hidden"||!visible(o.layer))hidden.add(o.entityId);
  }
  const rows:BoundsRow[]=[];
  for(const r of request.index.roots)if(r.bounds&&!hidden.has(r.entityId)){
    const box=new T.Box3(new T.Vector3(...r.bounds.min),new T.Vector3(...r.bounds.max));
    const {min,max}=box,extent=Math.max(1,Math.abs(min.x),Math.abs(min.y),Math.abs(min.z),Math.abs(max.x),Math.abs(max.y),Math.abs(max.z));
    box.expandByScalar(extent*2**-21);rows.push({id:r.entityId,box});
  }
  return rows;
}

/** Detached canvas. There is no document binding, pick owner, or edit command.
 * The presented camera advances only when its required committed pages exist. */
export default function OpeningNativeDisplayPreviewV2({request,language}:{request:OpeningNativeDisplayRequestV2;language:string}){
  const zh=language==="zh-CN",dialog=useRef<HTMLDialogElement>(null),mount=useRef<HTMLDivElement>(null);
  const action=useRef<{fit:()=>void;fallback:()=>void}>(),[status,setStatus]=useState({loaded:0,visible:0,pending:true}),[cancelled,setCancelled]=useState(false);
  useEffect(()=>{
    const el=mount.current,modal=dialog.current;if(!el||!modal){request.resolve(undefined);return;}
    let renderer:T.WebGLRenderer|undefined,display:KernelReadDisplay|undefined,controls:OrbitControls|undefined,observer:ResizeObserver|undefined;
    let fallback=false,disposed=false;const close=()=>request.close();
    try{
      const rows=previewRows(request);if(!rows.length){request.resolve(undefined);close();return;}
      modal.showModal();renderer=new T.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});renderer.shadowMap.enabled=false;
      renderer.domElement.style.cssText="width:100%;height:100%;display:block;touch-action:none";el.appendChild(renderer.domElement);
      const scene=new T.Scene();scene.background=new T.Color(0xe8ebef);scene.add(new T.HemisphereLight(0xe9f2ff,0x6f6b65,1.4));
      const light=new T.DirectionalLight(0xffffff,1.6);light.position.set(1,-2,3);scene.add(light);
      display=new KernelReadDisplay();scene.add(display.group);
      const global=new T.Box3();for(const row of rows)global.union(row.box);
      const center=global.getCenter(new T.Vector3()),span=Math.max(.01,global.getSize(new T.Vector3()).length());
      if(!Number.isFinite(span)||!center.toArray().every(Number.isFinite))throw Error("Unbounded preview framing");
      const closest=rows.reduce((best,r)=>r.box.getCenter(new T.Vector3()).distanceToSquared(center)<best.box.getCenter(new T.Vector3()).distanceToSquared(center)?r:best);
      const camera=new T.PerspectiveCamera(45,1,Math.max(.0001,span*1e-7),Math.max(10,span*5));camera.up.set(0,0,1);
      controls=new OrbitControls(camera,renderer.domElement);controls.enableDamping=false;
      const direction=new T.Vector3(1,-1,.85).normalize();
      const place=(focus:T.Vector3,distance:number)=>{controls!.target.copy(focus);camera.position.copy(focus).addScaledVector(direction,distance);camera.lookAt(focus);controls!.update();};
      const detail=()=>place(closest.box.getCenter(new T.Vector3()),Math.min(span*1.4,Math.max(closest.box.getSize(new T.Vector3()).length()*4,span*.04)));
      const saved=request.metadata.namedViews?.find(v=>v.position?.length===3&&v.target?.length===3&&[...v.position,...v.target].every(Number.isFinite));
      if(saved&&new T.Vector3(...saved.position).distanceTo(new T.Vector3(...saved.target))>1e-9){camera.position.set(...saved.position);controls.target.set(...saved.target);controls.update();}else detail();
      let desired:{key:object;ids:readonly string[];camera:T.PerspectiveCamera;width:number;height:number};
      let painted:object|undefined;
      const update=()=>{
        const width=Math.max(1,el.clientWidth),height=Math.max(1,el.clientHeight);camera.aspect=width/height;camera.updateProjectionMatrix();camera.updateMatrixWorld(true);
        const frustum=new T.Frustum().setFromProjectionMatrix(new T.Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse));
        const ids=rows.filter(r=>frustum.intersectsBox(r.box)).map(r=>r.id);
        if(desired&&desired.width===width&&desired.height===height&&desired.camera.matrixWorld.equals(camera.matrixWorld)&&desired.camera.projectionMatrix.equals(camera.projectionMatrix))return;
        desired={key:{},ids,camera:camera.clone(),width,height};setStatus(s=>({...s,pending:true}));
      };
      update();if(!desired!.ids.length){detail();update();}
      controls.addEventListener("change",update);observer=new ResizeObserver(update);observer.observe(el);
      action.current={fit:()=>{place(center,span*1.4);update();},fallback:()=>{fallback=true;setStatus(s=>({...s,pending:true}));}};
      renderer.domElement.addEventListener("webglcontextlost",()=>{fallback=true;});
      request.resolve({desired:()=>desired!,cancelled:()=>request.cancelled,fullFallback:()=>fallback,close,
        progress:(loaded)=>setStatus(s=>({...s,loaded,pending:painted!==desired.key})),
        present:async(frame,key)=>{
          if(disposed||fallback||key!==desired.key)return;
          const view=desired;display!.sync(undefined,frame.projection);renderer!.setSize(view.width,view.height,false);
          display!.renderBodies(()=>renderer!.render(scene,view.camera),undefined,undefined,view.camera);
          painted=key;setStatus(s=>({...s,visible:frame.projection.caches.length+(frame.projection.curveCaches?.length??0)+(frame.projection.pointCaches?.length??0),pending:false}));
          await nextPaint();
        }});
    }catch{request.resolve(undefined);close();}
    return ()=>{disposed=true;observer?.disconnect();controls?.dispose();display?.dispose();renderer?.dispose();renderer?.domElement.remove();action.current=undefined;
      if(modal.open)modal.close();request.resolve(undefined);};
  },[request]);
  const cancel=()=>{request.cancelled=true;setCancelled(true);};
  return <dialog ref={dialog} aria-label={zh?"工程加载预览":"Opening model preview"} onCancel={e=>{e.preventDefault();cancel();}}
    style={{width:"min(92vw, 1060px)",maxWidth:"none",height:"min(86vh, 740px)",padding:14,border:"1px solid #7e8794",borderRadius:8,background:"#f4f5f7",color:"#17202a"}}>
    <div style={{height:"100%",display:"flex",flexDirection:"column",gap:9}}>
      <strong>{zh?"正在打开工程 · 只读预览":"Opening project · read-only preview"}</strong>
      <div role="status" aria-live="polite" style={{fontSize:13,whiteSpace:"nowrap",overflow:"hidden",textOverflow:"ellipsis"}}>{cancelled?(zh?"正在取消…":"Cancelling…"):
        `${status.loaded.toLocaleString()} / ${request.index.roots.length.toLocaleString()} ${zh?"个原生对象已加载":"native objects loaded"} · ${status.pending?(zh?"加载可见几何…":"Loading visible geometry…"):(zh?"继续加载其余对象，完成后自动进入编辑":"Loading remaining geometry; editing opens automatically")}`}</div>
      <div ref={mount} data-testid="native-opening-preview-canvas" data-visible-count={status.visible} data-loaded-count={status.loaded} data-pending={status.pending} style={{flex:1,minHeight:0,position:"relative",overflow:"hidden",background:"#e8ebef"}}/>
      <div style={{fontSize:12,display:"flex",gap:8,alignItems:"center",justifyContent:"space-between"}}><span>{zh?"旋转、平移、缩放预览；加载完成前不会编辑模型。":"Orbit, pan or zoom; model editing starts only after loading."}</span>
        <div style={{display:"flex",gap:8}}><button disabled={cancelled} onClick={()=>action.current?.fit()}>{zh?"全图":"Fit all"}</button>
          <button disabled={cancelled} onClick={()=>action.current?.fallback()}>{zh?"普通打开":"Normal open"}</button><button disabled={cancelled} onClick={cancel}>{zh?"取消":"Cancel"}</button></div></div>
    </div>
  </dialog>;
}
