import type {Camera,Scene,WebGLRenderer} from "three";

type Scheduler=(run:()=>void)=>()=>void;
const idle:Scheduler=run=>{
  if(typeof requestIdleCallback==="function"&&typeof cancelIdleCallback==="function"){
    const id=requestIdleCallback(run); // no timeout: never force a cold compile into input
    return ()=>cancelIdleCallback(id);
  }
  const id=setTimeout(run,60);return ()=>clearTimeout(id);
};

/** A renderer-generation-only hint; the real native draw remains authoritative.
 * Never warm before first viewport draw, while a pointer operation is active,
 * after retirement, or inside another render target. */
export function createFirstCadShaderWarmup(renderer:Pick<WebGLRenderer,"getContext"|"getRenderTarget">,
    scene:Scene,prime:(camera:Camera,scene:Scene)=>void,schedule:Scheduler=idle){
  let state:"idle"|"queued"|"done"|"disposed"="idle",generation=0;
  let cancel:(()=>void)|undefined;
  return {
    afterDraw(camera:Camera,current:()=>boolean){
      if(state!=="idle"||!current())return;
      state="queued";const ticket=++generation;
      cancel=schedule(()=>{
        if(ticket!==generation||state!=="queued")return;
        cancel=undefined;
        if(!current()||renderer.getContext().isContextLost()||renderer.getRenderTarget()!==null){state="idle";return;}
        state="done";
        try{prime(camera,scene);}catch{/* optional driver hint; real rendering still owns errors */}
      });
    },
    reset(){if(state==="disposed")return;cancel?.();cancel=undefined;generation++;state="idle";},
    dispose(){cancel?.();cancel=undefined;generation++;state="disposed";},
  };
}
