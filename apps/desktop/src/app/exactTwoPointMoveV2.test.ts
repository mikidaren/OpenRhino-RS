import {describe,expect,it,vi} from "vitest";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {beginExactTwoPointMoveV2,type ExactMoveFrameV2} from "./exactTwoPointMoveV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

function fixtures(){
  const read:KernelReadProjectionV2={documentId:"doc",revision:2,undoDepth:1,redoDepth:0,unavailable:[],
    caches:[{bodyId:"body",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
      positions:[],normals:[],indices:[],edges:[],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}]};
  let frame:ExactMoveFrameV2={owner:{},documentId:read.documentId,revision:2,viewportGeneration:1,cplane:structuredClone(WORLD_TOP_CPLANE)};
  const binding=bindKernelViewportV2(read,()=>frame);
  const pick=binding.resolve(read.caches[0],"face",0)!;
  let selection:{pick:typeof pick;intent:"body"|"subObject"}={pick,intent:"body"};
  const submit=vi.fn(async()=>({kind:"published",revision:3} as const));
  return {get frame(){return frame;},get selection(){return selection;},binding,submit,
    setFrame(next:ExactMoveFrameV2){frame=next;},setSelection(next:typeof selection){selection=next;},
    begin:()=>beginExactTwoPointMoveV2(binding,()=>({frame,selection}),submit)};
}

describe("exact two point Move lease",()=>{
  it("only submits a complete world-space displacement once; never projects object snaps back to CPlane",async()=>{
    const f=fixtures(),gesture=f.begin()!,base:[number,number,number]=[1,2,3];
    expect(await gesture.pick(f.frame,base)).toEqual({kind:"base",point:[1,2,3]});
    base[0]=999;
    expect(f.submit).not.toHaveBeenCalled();
    expect(await gesture.pick(f.frame,[1,2,3])).toEqual({kind:"invalid"});
    const [first,second]=await Promise.all([gesture.pick(f.frame,[4,-1,3.5]),gesture.pick(f.frame,[5,6,7])]);
    expect(first).toEqual({kind:"published",revision:3});
    expect(second).toEqual({kind:"pending"});
    expect(f.submit).toHaveBeenCalledTimes(1);
    expect(f.submit).toHaveBeenCalledWith({documentId:"doc",revision:2},{type:"move",body:"body",world_displacement:{x:3,y:-3,z:.5}});
    expect(await gesture.pick(f.frame,[4,4,4])).toEqual({kind:"closed"});
  });
  it("rejects forged or subobject selection and invalid point input",async()=>{
    const f=fixtures();
    f.setSelection({pick:{...f.selection.pick},intent:"body"});
    expect(f.begin()).toBeUndefined();
    f.setSelection({pick:f.binding.resolve(f.binding.view.caches[0],"face",0)!,intent:"subObject"});
    expect(f.begin()).toBeUndefined();
    f.setSelection({...f.selection,intent:"body"});
    const gesture=f.begin()!;
    expect(await gesture.pick(f.frame,[1,NaN,2])).toEqual({kind:"invalid"});
    expect(await gesture.pick({...f.frame,viewportGeneration:7},[1,2,3])).toEqual({kind:"invalid"});
    expect(f.submit).not.toHaveBeenCalled();
  });
  it("revokes on document, revision, owner, viewport, CPlane or selection changes",async()=>{
    const changes=[
      (f:ReturnType<typeof fixtures>)=>f.setFrame({...f.frame,documentId:"other"}),
      (f:ReturnType<typeof fixtures>)=>f.setFrame({...f.frame,revision:3}),
      (f:ReturnType<typeof fixtures>)=>f.setFrame({...f.frame,owner:{}}),
      (f:ReturnType<typeof fixtures>)=>f.setFrame({...f.frame,viewportGeneration:2}),
      (f:ReturnType<typeof fixtures>)=>{f.frame.cplane.origin[1]=10;},
      (f:ReturnType<typeof fixtures>)=>f.setSelection({...f.selection}),
    ];
    for(const change of changes){
      const f=fixtures(), gesture=f.begin()!;
      await gesture.pick(f.frame,[0,0,0]);
      change(f);
      expect(await gesture.pick(f.frame,[1,2,3])).toEqual({kind:"revoked"});
      expect(f.submit).not.toHaveBeenCalled();
    }
  });
  it("Escape revokes before write and cannot pretend to cancel a submitted mutation",async()=>{
    const f=fixtures(),a=f.begin()!;
    expect(a.escape()).toBe("closed");
    expect(await a.pick(f.frame,[1,2,3])).toEqual({kind:"closed"});
    const b=f.begin()!;
    await b.pick(f.frame,[0,0,0]);
    const result=b.pick(f.frame,[1,2,3]);
    expect(b.escape()).toBe("pending");
    expect(await result).toEqual({kind:"published",revision:3});
    expect(f.submit).toHaveBeenCalledTimes(1);
  });
});
