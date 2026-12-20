import {describe,expect,it,vi} from "vitest";
import {Object3D,OrthographicCamera,Scene,Vector2,type Material,type WebGLRenderer} from "three";
import {RhinoGumball} from "./rhinoGumball";
import {createGumballShaderWarmup} from "./gumballShaderWarmup";

function harness() {
  const camera=new OrthographicCamera(-400,400,300,-300,0.1,2000);
  camera.position.z=1000;camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const scene=new Scene(), pivot=new Object3D();
  const g=new RhinoGumball({scene,pivot,domElement:new EventTarget() as HTMLElement,
    getCamera:()=>camera,toNdc:(x,y)=>new Vector2(x/400,-y/300),isCopy:()=>false});
  const compile=vi.fn< (this:void,...args:Parameters<WebGLRenderer["compile"]>)=>ReturnType<WebGLRenderer["compile"]> >(
    ()=>new Set<Material>(),
  );
  const renderer={compile,getRenderTarget:()=>null,getContext:()=>({isContextLost:()=>false}) as WebGL2RenderingContext};
  const tasks:Array<{job:()=>void;cancel:ReturnType<typeof vi.fn>}>=[];
  const warmup=createGumballShaderWarmup(renderer,g.root,scene,job=>{
    const cancel=vi.fn();tasks.push({job,cancel});return cancel;
  });
  return {g,scene,camera,renderer,compile,tasks,warmup};
}

describe("cold viewport Gumball shader scheduling",()=>{
  it("warms actual drawable materials once after draw without publishing handles or touching the live scene",()=>{
    const {g,scene,camera,compile,warmup,tasks}=harness();
    g.update(camera);
    const draws: Array<Object3D&{material?:Material}>=[];
    g.root.traverse(node=>{draws.push(node);});
    const liveChildren=[...scene.children],parents=draws.map(o=>o.parent),visible=draws.map(o=>o.visible);
    const visibleDraws=new Set<Object3D>();
    for(const child of g.root.children)child.traverseVisible(node=>{visibleDraws.add(node);});
    expect(draws.some(node=>node.material?.visible&&!visibleDraws.has(node))).toBe(true);
    expect(g.root.visible).toBe(false);
    expect(g.pick(74,0)).toBeNull();
    warmup.afterDraw(camera);warmup.afterDraw(camera);
    expect(compile).not.toHaveBeenCalled();expect(tasks).toHaveLength(1);
    tasks[0].job();warmup.afterDraw(camera);
    expect(compile).toHaveBeenCalledTimes(1);expect(tasks).toHaveLength(1);
    const [staged,usedCamera,target]=compile.mock.calls[0];
    expect(usedCamera).toBe(camera);expect(target).toBe(scene);expect(staged.parent).toBeNull();
    expect(staged.children.length).toBeGreaterThan(0);
    let dashed=false;
    for(const stageNode of staged.children){
      const drawable=stageNode as Object3D&{material:Material};
      expect(draws).not.toContain(drawable);
      expect(draws.some(node=>node.material===drawable.material&&visibleDraws.has(node))).toBe(true);
      expect(drawable.material.visible).toBe(true);
      dashed ||= drawable.material.type==="LineDashedMaterial";
    }
    expect(dashed).toBe(true);expect(scene.children).toEqual(liveChildren);
    expect(draws.map(o=>o.parent)).toEqual(parents);expect(draws.map(o=>o.visible)).toEqual(visible);
    expect(g.pick(74,0)).toBeNull();
    g.setEnabled(true);
    expect(g.pick(74,0)).toMatchObject({kind:"move",axisIndex:0});
  });

  it("cancels pending work on unmount and ignores a queued stale callback from a restored context",()=>{
    const {camera,compile,warmup,tasks}=harness();
    warmup.afterDraw(camera);warmup.reset();warmup.afterDraw(camera);
    expect(tasks[0].cancel).toHaveBeenCalledTimes(1);
    tasks[0].job();expect(compile).not.toHaveBeenCalled();
    warmup.dispose();expect(tasks[1].cancel).toHaveBeenCalledTimes(1);
    tasks[1].job();warmup.reset();warmup.afterDraw(camera);
    expect(tasks).toHaveLength(2);expect(compile).not.toHaveBeenCalled();
  });

  it("does not compile for a lost context and can schedule again after restoration",()=>{
    const {camera,compile,warmup,tasks,renderer}=harness();
    const lost=vi.spyOn(renderer,"getContext").mockReturnValueOnce({isContextLost:()=>true} as WebGL2RenderingContext);
    warmup.afterDraw(camera);tasks[0].job();
    expect(lost).toHaveBeenCalledTimes(1);expect(compile).not.toHaveBeenCalled();
    warmup.afterDraw(camera);tasks[1].job();
    expect(compile).toHaveBeenCalledTimes(1);
  });
});
