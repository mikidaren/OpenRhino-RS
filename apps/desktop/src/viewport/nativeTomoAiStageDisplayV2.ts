import * as THREE from "three";
import {nativeDocumentDisplayV2} from "./nativeDocumentDisplayV2";
import {mountNativeBatchGhostV2} from "./nativeBatchGhostV2";
import {stageTint,type StageFragment,type StageGhost} from "../app/nativeTomoAiStageProjectionV2";

type Slice={fragment:StageFragment;refresh(next:StageFragment):boolean;dispose():void};
const noPick=()=>{};

/** A render-only group outside the registered native pick/bounds path. Do not
 * ask the camera to fit it or register any of its IDs as model selection. */
export function createNativeTomoAiStageDisplayV2(parent:THREE.Group,invalidate:()=>void,
  schedule:(next:FrameRequestCallback)=>number=requestAnimationFrame,cancel:(handle:number)=>void=cancelAnimationFrame){
  const root=new THREE.Group(),mounted=new Map<string,Slice>();
  root.name="exact-native-agent-progress";
  parent.add(root);
  let current:StageGhost|undefined,frame: number|undefined,epoch=0,paintedEpoch=-1;
  function clear(){
    epoch++;
    if(frame!==undefined)cancel(frame);
    frame=undefined;current=undefined;
    for(const row of mounted.values())row.dispose();
    mounted.clear();invalidate();
  }
  const painted=()=>{
    if(frame!==undefined||!current||paintedEpoch===epoch)return;
    const stage=current,token=epoch;paintedEpoch=epoch;
    queueMicrotask(()=>{if(current===stage&&epoch===token)stage.rendered?.();});
  };
  function sync(stage:StageGhost){
    if(stage===current)return;
    if(current&&(current.nativeStage.runId!==stage.nativeStage.runId||current.lease.documentId!==stage.lease.documentId||
        current.lease.revision!==stage.lease.revision))clear();
    current=stage;
    const token=++epoch,expected=stage.nativeStage.fragments,queue=[...expected.values()].filter(row=>mounted.get(row.key)?.fragment!==row);
    if(frame!==undefined)cancel(frame);
    for(const [key,row] of mounted)if(!expected.has(key)){row.dispose();mounted.delete(key);}
    function draw(){
      if(token!==epoch)return;
      frame=undefined;
      const start=performance.now();
      // Do not construct a whole replacement model in one UI-frame task.
      do{
        const row=queue.shift();if(!row)break;
        const previous=mounted.get(row.key);
        if(previous?.refresh(row))continue;
        previous?.dispose();
        mounted.set(row.key,mountSlice(root,row,stage.lease,painted));
      }while(queue.length&&performance.now()-start<5);
      invalidate();
      if(queue.length)frame=schedule(draw);
    }
    frame=schedule(draw);
  }
  function dispose(){clear();root.removeFromParent();}
  return {sync,dispose};
}
function mountSlice(root:THREE.Group,fragment:StageFragment,lease:StageGhost["lease"],painted:()=>void):Slice {
  const slice=new THREE.Group(),{tint}=fragment;
  slice.name="agent-stage:"+fragment.key;
  const rgb=stageTint[tint],color=new THREE.Color().setRGB(rgb[0]/255,rgb[1]/255,rgb[2]/255,THREE.SRGBColorSpace);
  const surface=new THREE.MeshStandardMaterial({color,polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1,
    roughness:.8,side:THREE.DoubleSide});
  const edge=new THREE.LineBasicMaterial({color});
  const blocks=fragment.graph?nativeDocumentDisplayV2(fragment.graph,surface,edge,tint==="before"?"wireframe":"shaded"):undefined;
  const loose=mountNativeBatchGhostV2(slice,{lease,bodies:fragment.bodies,curves:fragment.curves,points:fragment.points},null);
  if(blocks?.complete)slice.add(blocks.root);
  function wirePaint(){
    slice.traverse(o=>{
      o.raycast=noPick;
      if(!(o instanceof THREE.Mesh||o instanceof THREE.Line||o instanceof THREE.Points))return;
      if(loose&&(!blocks||!isDescendant(o,blocks.root))){
        const materials=Array.isArray(o.material)?o.material:[o.material];
        for(const mat of materials){
          if("color" in mat&&mat.color instanceof THREE.Color)mat.color.copy(color);
          if(tint==="before"&&o instanceof THREE.Mesh)mat.colorWrite=false;
        }
      }
      o.onAfterRender=renderer=>{if(!renderer.getRenderTarget())painted();};
    });
  }
  wirePaint();
  root.add(slice);
  const mounted:Slice={fragment,refresh(next){
    if(!blocks||loose||!next.graph||next.tint!==tint||next.bodies.length+next.curves.length+next.points.length)return false;
    // Shared block geometry and the unchanged instance slots stay resident.
    blocks.sync(next.graph);blocks.pruneMaterials([]);
    if(blocks.complete)slice.add(blocks.root);else blocks.root.removeFromParent();
    wirePaint();mounted.fragment=next;return true;
  },dispose(){loose?.dispose();blocks?.dispose();slice.removeFromParent();slice.clear();surface.dispose();edge.dispose();}};
  return mounted;
}
function isDescendant(o:THREE.Object3D,root:THREE.Object3D){
  for(let x:THREE.Object3D|null=o;x;x=x.parent)if(x===root)return true;
  return false;
}
