import {describe,expect,it,vi} from "vitest";
import {Object3D,OrthographicCamera,Scene,Vector2} from "three";
import {beginExactGumballSnapshot,exactPointerScaleFactorV2} from "./exactInteractionV2";
import {buildGumballTransformDelta,buildGumballSnapshot,type GumballSnapshot} from "./gumball";
import {RhinoGumball} from "./rhinoGumball";
import type {GumballTransformDelta} from "../types/blueprint";

const badFactor = 1.745123456789345;
function pointer(type:string,x:number,shiftKey=false) {
  return Object.assign(new Event(type,{cancelable:true}),{clientX:x,clientY:0,pointerId:1,button:0,buttons:type==="pointerup"?0:1,
    shiftKey,ctrlKey:false,altKey:false,metaKey:false});
}

function drag(quantized:boolean, uniform=false, movement=43.137, cancel=false) {
  const target=Object.assign(new EventTarget(),{style:{cursor:""}}), win=new EventTarget(), pivot=new Object3D();
  const camera=new OrthographicCamera(-400,400,300,-300,0.1,5000);
  camera.position.z=1000;camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const commit=vi.fn((_delta:GumballTransformDelta)=>true);
  let snap:GumballSnapshot|undefined,finish:((delta:GumballTransformDelta)=>boolean)|undefined,raw:number|undefined;
  const g=new RhinoGumball({scene:new Scene(),domElement:target as unknown as HTMLElement,pivot,
    getCamera:()=>camera,toNdc:(x,y)=>new Vector2(x/400,-y/300),isCopy:()=>false,
    onDragStart:handle=>{
      const exact=quantized&&beginExactGumballSnapshot("box",handle.kind,pivot,()=>commit,()=>true);
      snap=exact?exact.snapshot:buildGumballSnapshot({mode:"scale",pivot,pickedMeshes:[],pickedCurves:[]});
      finish=exact?exact.finish:commit;
    },
    mapPointerScale:quantized?(factor,axis,shift)=>{
      expect(axis).toBe(0);expect(shift).toBe(uniform);raw=factor;return exactPointerScaleFactorV2(factor);
    }:undefined,
    onCommit:()=>{
      const delta=snap&&buildGumballTransformDelta(snap,pivot,false);
      if(delta)finish?.(delta);
    },
  });
  vi.stubGlobal("window",win);
  try {
    g.setEnabled(true);g.update(camera);
    const x=Array.from({length:160},(_,i)=>-i).find(x=>g.pick(x,0)?.kind==="scale")!;
    expect(x).toBeLessThan(0);
    target.dispatchEvent(pointer("pointerdown",x,uniform));expect(g.dragging).toBe(true);
    win.dispatchEvent(pointer("pointermove",x-movement,uniform));
    const preview=pivot.scale.toArray();expect(commit).not.toHaveBeenCalled();
    if(cancel)g.cancelDrag();
    win.dispatchEvent(pointer("pointerup",x-movement,uniform));
    return {raw,preview,commit,after:pivot.scale.toArray()};
  } finally {g.dispose();vi.unstubAllGlobals();}
}

describe("exact Gumball pointer scale",()=>{
  it("snaps to a bounded dyadic factor and neutral scale is a no-op",()=>{
    expect(exactPointerScaleFactorV2(badFactor)).toBe(1.7451171875);
    expect(exactPointerScaleFactorV2(0.01)).toBeGreaterThanOrEqual(0.01);
    expect(exactPointerScaleFactorV2(100)).toBe(100);
    const pivot=new Object3D();
    const snap=buildGumballSnapshot({mode:"scale",pivot,pickedMeshes:[],pickedCurves:[]});
    pivot.scale.x=exactPointerScaleFactorV2(1.0003);
    expect(buildGumballTransformDelta(snap,pivot,false)).toBeNull();
  });
  it("drags an exact scale square and commits precisely the factor applied to the preview, including Shift",()=>{
    for(const uniform of [false,true]){
      const {raw,preview,commit}=drag(true,uniform);
      const factor=exactPointerScaleFactorV2(raw!);
      expect(factor).not.toBe(raw);
      expect(preview).toEqual(uniform?[factor,factor,factor]:[factor,1,1]);
      expect(commit).toHaveBeenCalledTimes(1);
      expect(commit.mock.calls[0][0]).toMatchObject({mode:"scale",scale:preview});
    }
  });
  it("keeps ordinary pointer scale continuous and cancels an exact drag without a commit",()=>{
    const exact=drag(true), ordinary=drag(false), canceled=drag(true,false,43.137,true);
    expect(ordinary.preview[0]).toBe(exact.raw);
    expect(ordinary.commit.mock.calls[0][0].scale).toEqual(ordinary.preview);
    expect(canceled.commit).not.toHaveBeenCalled();
    expect(canceled.after).toEqual([1,1,1]);
  });
});
