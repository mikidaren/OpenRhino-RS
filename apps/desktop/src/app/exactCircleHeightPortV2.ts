import {stageCircleExtrudePreviewV2} from "./exactCircleExtrudePreviewV2";
import type {ExactOutputPresentationV2} from "../viewport/exactOutputsPreviewSceneV2";
type Stage=Extract<Awaited<ReturnType<typeof stageCircleExtrudePreviewV2>>,{kind:"circlePreview"}>;
type Input=Parameters<typeof stageCircleExtrudePreviewV2>[0];
export type CircleHeightInput=Pick<Input,"lease"|"pick"|"frame"|"distance"|"creation">&{current():boolean};
export type CircleHeightPort={hover(r:CircleHeightInput):void;confirm(r:CircleHeightInput):Promise<boolean>;cancel():void;invalidate():void};
export function createCircleHeightPortV2(
  bind:(r:CircleHeightInput)=>Pick<Input,"published"|"controller"|"resolve"|"stillCurrent">|undefined,
  mint:()=>string,show:(v:ExactOutputPresentationV2)=>void,clear:(v:ExactOutputPresentationV2)=>void,
  report:(kind:"info"|"error"|"result",message:string)=>void,
):CircleHeightPort{
  type Ticket={r:CircleHeightInput;current():boolean;stage?:Stage;view?:ExactOutputPresentationV2;ready:Promise<void>;committing?:boolean;failure?:string};
  let active:Ticket|undefined,queue:Promise<void>=Promise.resolve();
  function serial(task:()=>Promise<void>){const work=queue.then(task);queue=work.catch(()=>{});return work;}
  async function retire(t:Ticket){
    if(t.view){clear(t.view);t.view=undefined;}
    const stage=t.stage;t.stage=undefined;
    if(stage&&(await stage.cancel()).kind!=="unchanged")report("error","ExtrudeCrv: native preview cancellation could not be verified.");
  }
  function cancel(){const t=active;if(!t||t.committing)return;active=undefined;
    if(t.view)clear(t.view);void serial(()=>retire(t)).catch(()=>report("error","ExtrudeCrv: preview cleanup failed."));}
  function obtain(r:CircleHeightInput){
    const prev=active;
    if(prev?.r.pick===r.pick&&prev.r.distance===r.distance&&prev.r.frame===r.frame&&prev.current())return prev;
    if(prev?.committing)return;
    cancel();
    const bound=bind(r);if(!bound||!bound.stillCurrent()||!r.current())return;
    const t:Ticket={r,ready:Promise.resolve(),current:()=>active===t&&bound.stillCurrent()&&r.current()};active=t;
    t.ready=serial(async()=>{
      if(!t.current())return;
      const result=await stageCircleExtrudePreviewV2({...r,...bound,stillCurrent:t.current,
        owner:mint(),bodyId:mint(),bothSides:true,solid:true});
      if(result.kind!=="circlePreview"){t.failure=result.kind==="rejected"?result.code:result.kind;return;}
      t.stage=result;if(!t.current()){await retire(t);return;}
      t.view={...result.displayScope,projection:result.projection,certifiedBody:result,rendered:()=>{}};
      show(t.view);
    }).catch(()=>{t.failure="native preview unavailable";});
    return t;
  }
  return {cancel,invalidate(){if(active&&!active.current())cancel();},hover(r){obtain(r);},async confirm(r){
    const t=obtain(r);if(!t){report("error","ExtrudeCrv: source or preview owner expired.");return false;}
    await t.ready;
    if(!t.current())return false;
    if(t.failure||!t.stage){report("error","ExtrudeCrv: "+(t.failure??"native preview unavailable")+". No geometry changed.");cancel();return false;}
    // A numeric Enter/click confirms this exact signed height, never the last hovered one.
    if(!await t.stage.waitPaint()||!t.current()){
      if(active===t){report("info","ExtrudeCrv: complete native circle preview was not drawn; no geometry changed.");cancel();}return false;
    }
    if(t.committing)return false;t.committing=true;
    try{
      const outcome=await t.stage.confirm();t.stage=undefined;
      if(outcome.kind!=="published"){report("error","ExtrudeCrv: "+(outcome.kind==="rejected"?outcome.code:outcome.kind)+". No fallback was used.");return false;}
      report("result","ExtrudeCrv: exact two-sided circular extrusion published.");return true;
    }finally{if(t.view)clear(t.view);if(active===t)active=undefined;}
  }};
}
