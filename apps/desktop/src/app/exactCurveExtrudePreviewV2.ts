import {Frustum,Matrix4,type Camera,type Scene,type WebGLRenderer} from "three";
import type {ExactOutputPresentationV2,OutputDisplayScopeV2} from "../viewport/exactOutputsPreviewSceneV2";
import {buildKernelViewportResidentV2} from "./kernelViewportV2";
import type {createExactAuthoringV2,ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {layerCreationIdentityV2,layerCreationDisplayKindV2} from "./exactLayerCreationV2";

type Authoring=ReturnType<typeof createExactAuthoringV2<KernelReadProjectionV2>>;
type Controller=Pick<Authoring,"peekLayerBody"|"previewOutputs"|"cancelPreviewOutputs"|"markPreviewOutputsRendered"|"commitPreviewOutputs"|"execute">;
type Outcome={kind:string;code?:string;message?:string};
const refused=(code:string)=>({kind:"rejected",code});
type Input={lease:ExactAuthoringLeaseV2;id:string;command:Readonly<Record<string,unknown>>;current():boolean};
export type ExactCurveExtrudePreviewV2={confirm(r:Input):Promise<Outcome>;show(r:Input):void;retire():Promise<void>;cancel():void;invalidate():void};

/** One exact prepared extrusion is presented before its unique native write.
 * Authored outputs peek the already-bound packet; loose outputs commit their real lease. */
export function createExactCurveExtrudePreviewV2(
  bind:()=>{controller:Controller;current():boolean}|undefined,
  mint:()=>string,present:(v:ExactOutputPresentationV2)=>void,clear:(v:ExactOutputPresentationV2)=>void,
):ExactCurveExtrudePreviewV2{
  type Ticket={view?:ExactOutputPresentationV2;current():boolean;settle(ok:boolean):void;
    retire?():Promise<unknown>;commit?():Promise<Outcome>;writing?:boolean};
  let active:Ticket|undefined,queue=Promise.resolve();
  async function retire(t:Ticket){const release=t.retire;t.retire=undefined;await release?.();}
  function cancel(){
    const t=active;if(!t||t.writing)return;active=undefined;t.settle(false);
    if(t.view)clear(t.view);
    queue=queue.then(()=>retire(t)).catch(()=>{});
  }
  function stage(r:Input){
    cancel();const source=bind();if(!source||!source.current()||!r.current())return;
    let settle!:(v:boolean)=>void;
    const painted=new Promise<boolean>(resolve=>{settle=resolve;});
    const t:Ticket={settle,current:()=>active===t&&source.current()&&r.current()};active=t;
    const staged=queue.then(async()=>{
      if(!t.current())return false;
      const {controller}=source,{lease,id,command}=r,outputs=[{id,kind:"body" as const}];
      let projection:KernelReadProjectionV2,scope:OutputDisplayScopeV2;
      if(command.type==="document_edit"){
        const identity=layerCreationIdentityV2(command);
        if(!identity||identity.entityId!==id||layerCreationDisplayKindV2(identity.kind)!=="body")return false;
        const read=await controller.peekLayerBody(lease,command);
        if(read.kind!=="projection")return false;
        projection=read.projection;scope={layerRead:{...lease,outputs}};
        t.commit=()=>controller.execute(lease,command);
      }else{
        const read=await controller.previewOutputs(lease,mint(),outputs,command,t.current);
        if(read.kind!=="preview")return false;
        const token=read.lease;
        t.retire=()=>controller.cancelPreviewOutputs(lease,token);
        projection=read.projection;scope={lease:token};
        t.commit=async()=>{
          if(!controller.markPreviewOutputsRendered(lease,token,[id],projection))return refused("expired extrusion preview lease");
          const result=await controller.commitPreviewOutputs(lease,token);
          if(result.kind==="published")t.retire=undefined;
          return result;
        };
      }
      const cache=projection.caches[0];
      if(!t.current()||projection.documentId!==lease.documentId||projection.revision!==lease.revision||
         projection.caches.length!==1||cache.bodyId!==id||projection.unavailable.length||
         projection.documentGraph||projection.curveCaches?.length||projection.pointCaches?.length)return false;
      let dispose:(()=>void)|undefined;
      t.view={...scope,projection,rendered(){},certifiedBody:{
        mount(scene,_camera,surface,wire,invalidate){
          if(!t.current()||dispose)return false;
          const resident=buildKernelViewportResidentV2(cache,surface,wire);
          if(!resident)return false;
          const prior=scene.onAfterRender,frustum=new Frustum(),matrix=new Matrix4();
          let rendererSeen:WebGLRenderer|undefined,cameraSeen:Camera|undefined;
          const frame:typeof scene.onAfterRender=function(this:Scene,renderer,actualScene,camera,...rest){
            prior.call(this,renderer,actualScene,camera,...rest);
            if(actualScene!==scene||renderer.getRenderTarget())return;
            const drawn=rendererSeen===renderer&&cameraSeen===camera;rendererSeen=undefined;cameraSeen=undefined;
            const canvas=renderer.domElement,gl=renderer.getContext();
            if(!t.current()||!canvas.isConnected||!canvas.width||!canvas.height||
               gl.isContextLost()||canvas.ownerDocument.visibilityState==="hidden"){t.settle(false);return;}
            frustum.setFromProjectionMatrix(matrix.multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse),camera.coordinateSystem);
            if(drawn||!frustum.intersectsObject(resident.surface))queueMicrotask(()=>{
              if(t.current()&&resident.root.parent===scene&&scene.onAfterRender===frame&&!gl.isContextLost())t.settle(true);
            });
          };
          resident.surface.raycast=resident.wire.raycast=()=>{};
          resident.surface.onAfterRender=(renderer,actualScene,camera)=>{
            if(!renderer.getRenderTarget()&&actualScene===scene){rendererSeen=renderer;cameraSeen=camera;}
          };
          scene.add(resident.root);scene.onAfterRender=frame;
          dispose=()=>{if(scene.onAfterRender===frame)scene.onAfterRender=prior;
            resident.surface.onAfterRender=()=>{};resident.dispose();invalidate();};
          invalidate();return true;
        },
        unmount(){const prev=dispose;dispose=undefined;prev?.();},
      }};
      present(t.view);return true;
    });
    queue=staged.then(()=>{},()=>{});
    return {t,staged:staged.catch(()=>false),painted};
  }
  return {cancel,retire(){cancel();return queue;},invalidate(){if(active&&!active.current())cancel();},
  show(r){
    const pending=stage(r);
    if(pending)void pending.staged.then(ok=>ok&&pending.painted).then(painted=>{
      if(!painted&&active===pending.t)cancel();
    });
  },confirm(r){
    const pending=stage(r);
    if(!pending)return Promise.resolve(refused("expired extrusion preview"));
    const {t,staged,painted}=pending;
    return staged.then(async ok=>{
      if(!ok||!t.current()||!await painted||!t.current()||!t.commit){
        if(active===t)cancel();return refused("native extrusion preview unavailable");
      }
      t.writing=true;
      try{return await t.commit();}
      finally{
        if(active===t)active=undefined;
        t.settle(false);if(t.view)clear(t.view);
        await retire(t);
      }
    });
  }};
}
