import {Group,type Camera,type Object3D,type Material,type Scene,type WebGLRenderer} from "three";

type Scheduler = (job:()=>void)=>()=>void;
type ShaderRenderer = Pick<WebGLRenderer,"compile"|"getContext"|"getRenderTarget">;
const afterPaint:Scheduler = job=>{
  if(typeof requestIdleCallback==="function"&&typeof cancelIdleCallback==="function"){
    const ticket=requestIdleCallback(()=>job(),{timeout:500});
    return ()=>cancelIdleCallback(ticket);
  }
  const ticket=setTimeout(job,24);
  return ()=>clearTimeout(ticket);
};

/** Compile only the real drawable gizmo materials on the viewport renderer.
 * Keep the Gumball hidden/pick-inert; no render, fake geometry or scene edits. */
export function createGumballShaderWarmup(renderer:ShaderRenderer,root:Object3D,targetScene:Scene,
    schedule:Scheduler=afterPaint) {
  let state:"idle"|"queued"|"done"|"disposed"="idle";
  let cancel:(()=>void)|undefined, version=0;
  return {
    afterDraw(camera:Camera) {
      if(state!=="idle")return;
      state="queued";
      const ticket=++version;
      cancel=schedule(()=>{
        if(state!=="queued"||ticket!==version)return;
        cancel=undefined;
        if(renderer.getContext().isContextLost()||renderer.getRenderTarget()!==null){state="idle";return;}
        state="done";
        const warm=new Group();
        // The root is kept hidden until selection; individual children
        // still decide which visual variants actually belong to the aid.
        for(const child of root.children)child.traverseVisible(node=>{
          const draw=node as Object3D&{isMesh?:boolean;isLine?:boolean;material?:Material|Material[]};
          if((draw.isMesh||draw.isLine)&&draw.material&&
            (Array.isArray(draw.material)?draw.material.some(m=>m.visible):draw.material.visible)){
            warm.add(draw.clone(false)); // share original geometry/material, never reparent a live handle
          }
        });
        // r170 compileAsync starts with the same compile call and adds a
        // non-cancellable timer that may outlive disposed material programs.
        // Compile once after the first draw instead, off the selection path.
        try {renderer.compile(warm,camera,targetScene);}
        catch {/* Prewarming is optional; the ordinary draw still owns rendering. */}
      });
    },
    reset() {
      if(state==="disposed")return;
      cancel?.();cancel=undefined;state="idle";
    },
    dispose() {
      cancel?.();cancel=undefined;state="disposed";
    },
  };
}
