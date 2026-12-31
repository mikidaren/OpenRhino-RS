import * as T from "three";
import {afterEach,expect,it,vi} from "vitest";
import {createNativeDisplayOcclusionV2,withOccludedNativeDrawsV2,type NativeOcclusionViewV2,type NativeOcclusionPairV2} from "./nativeDisplayOcclusionV2";

afterEach(()=>vi.useRealTimers());
function fixture(){
  const scene=new T.Scene(),camera=new T.OrthographicCamera(-12,12,12,-12,.1,100);
  camera.position.set(0,0,40);camera.lookAt(0,0,0);camera.updateProjectionMatrix();camera.updateMatrixWorld(true);
  const pairs:NativeOcclusionPairV2[]=Array.from({length:3},(_,i)=>{
    const geometry=new T.BoxGeometry(i===0?12:2,i===0?12:2,1);
    geometry.clearGroups();const surface=new T.Mesh(geometry,new T.MeshStandardMaterial({side:T.DoubleSide}));
    const wire=new T.LineSegments(new T.EdgesGeometry(geometry),new T.LineBasicMaterial());
    surface.position.z=wire.position.z=-i*8;scene.add(surface,wire);
    return {surface,wire};
  });
  const objects=pairs.flatMap(p=>[p.surface,p.wire]),list={opaque:objects.map(object=>({object})),transmissive:[] as unknown[]};
  const shadowCounts:number[]=[];
  const shadow={enabled:true,render:vi.fn(()=>{shadowCounts.push(list.opaque.length);})};
  let current:object|null=null,available=false,target:T.WebGLRenderTarget|null=null;
  const gl={ANY_SAMPLES_PASSED_CONSERVATIVE:1,ANY_SAMPLES_PASSED:2,CURRENT_QUERY:3,QUERY_RESULT_AVAILABLE:4,QUERY_RESULT:5,SAMPLES:6,DEPTH_BITS:7,
    isContextLost:()=>false,getQuery:()=>current,createQuery:vi.fn(()=>({})),beginQuery:vi.fn((_target:number,q:object)=>{current=q;}),
    endQuery:vi.fn(()=>{current=null;}),getParameter:(p:number)=>p===6?0:24,flush:vi.fn(),deleteQuery:vi.fn(),
    getQueryParameter:vi.fn((_query:object,p:number)=>p===4?available:false)};
  const renderer={shadowMap:shadow,renderLists:{get:()=>list},getContext:()=>gl,getRenderTarget:()=>target,
    setRenderTarget:(v:T.WebGLRenderTarget|null)=>{target=v;},xr:{enabled:false},clippingPlanes:[],
    capabilities:{maxTextureSize:4096,maxSamples:4,reverseDepthBuffer:false},
    domElement:{isConnected:true,width:800,height:600},getCurrentViewport:(v:T.Vector4)=>v.set(0,0,800,600),
    autoClear:true,getScissorTest:()=>false,getViewport:(v:T.Vector4)=>v.set(0,0,800,600),
    getScissor:(v:T.Vector4)=>v.set(0,0,800,600),setViewport:vi.fn(),setScissor:vi.fn(),setScissorTest:vi.fn(),clear:vi.fn(),
    render:(s:T.Scene,c:T.Camera)=>{
      for(const o of s.children)if(o instanceof T.Mesh){
        o.onBeforeRender(renderer as unknown as T.WebGLRenderer,s,c,o.geometry,o.material as T.Material,null as never);
        o.onAfterRender(renderer as unknown as T.WebGLRenderer,s,c,o.geometry,o.material as T.Material,null as never);
      }
    }};
  const view:NativeOcclusionViewV2={renderer:renderer as unknown as T.WebGLRenderer,scene,camera,enabled:true};
  const draw=(v=view)=>{v.renderer.shadowMap.render([],v.scene,v.camera);return list.opaque.length;};
  return {view,pairs,objects,list,shadow,shadowCounts,renderer,gl,draw,available:()=>{available=true;},dispose:()=>pairs.forEach(({surface,wire})=>{
    surface.geometry.dispose();wire.geometry.dispose();(surface.material as T.Material).dispose();(wire.material as T.Material).dispose();
  })};
}
it("filters only camera opaque render items after all shadow casters, restores state on success and exception",()=>{
  const f=fixture(),before=f.list.opaque,shadow=f.shadow.render;
  const hidden=new Set<T.Object3D>([f.pairs[1].surface,f.pairs[1].wire]);
  try{
    expect(withOccludedNativeDrawsV2(f.view,hidden,()=>f.draw())).toBe(4);
    expect(f.shadowCounts).toEqual([6]);expect(f.list.opaque).toBe(before);
    expect(f.shadow.render).toBe(shadow);
    expect(()=>withOccludedNativeDrawsV2(f.view,hidden,()=>{f.draw();throw Error("draw failed");})).toThrow("draw failed");
    expect(f.list.opaque).toBe(before);expect(f.shadow.render).toBe(shadow);
    f.list.transmissive.push({});expect(withOccludedNativeDrawsV2(f.view,hidden,()=>f.draw())).toBe(6);
    expect(f.objects.every(o=>o.visible&&o.layers.mask===1)).toBe(true);
  }finally{f.dispose();}
});
it("does not read unavailable GPU results, culls only a current pane, reveals first frame on movement, mode or material change",()=>{
  vi.useFakeTimers();const f=fixture(),request=vi.fn(),gate=createNativeDisplayOcclusionV2(request);
  try{
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(6);
    expect(f.gl.beginQuery).not.toHaveBeenCalled();
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(6);
    expect(f.gl.beginQuery).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(1);
    expect(f.gl.getQueryParameter.mock.calls.some(([,p])=>p===f.gl.QUERY_RESULT)).toBe(false);
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(6);
    f.available();vi.advanceTimersByTime(30);
    expect(request).toHaveBeenCalledTimes(2);
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(2);
    const second=f.view.camera.clone();second.position.x=12;second.updateMatrixWorld(true);
    const other={...f.view,camera:second};expect(gate.render(other,f.pairs,()=>f.draw(other))).toBe(6);
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(2); // independent pane
    f.view.camera.position.x+=1e-12;f.view.camera.updateMatrixWorld(true);
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(2); // only numerical damping noise
    f.view.camera.position.x=1;f.view.camera.updateMatrixWorld(true);
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(6);
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(6);
    vi.advanceTimersByTime(1);
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(2);
    (f.pairs[0].surface.material as T.Material).transparent=true;
    expect(gate.render(f.view,f.pairs,()=>f.draw())).toBe(6);
    expect(gate.render({...f.view,enabled:false},f.pairs,()=>f.draw())).toBe(6);
    expect(f.objects.every(o=>o.visible&&o.layers.mask===1)).toBe(true);
  }finally{gate.dispose();f.dispose();}
});
