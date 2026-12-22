import {describe,expect,it,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import {createExactRevolveToolV2} from "./exactRevolveToolV2";

const lease={documentId:"rev-doc",revision:4};
const frame:KernelDisplayPlacementV2={
  origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
};
const pick=(entityId:string,revision=lease.revision):ExactCurvePickV2=>
  ({kind:"curve",entityId,documentId:lease.documentId,revision});
const cache=(entityId:string):KernelCurveRenderCacheV2=>
  ({entityId,representation:"line",placement:frame,positions:[[2,0,0],[2,0,3]]} as KernelCurveRenderCacheV2);

function fixture(preselected?:ExactCurvePickV2){
  let active:typeof lease|undefined=lease;
  let session:InteractiveSessionState|null=null;
  const prepared={type:"revolve",id:"rev-body"} as const;
  const prepare=vi.fn(async()=>({kind:"prepared" as const,command:prepared}));
  const execute=vi.fn(async()=>({kind:"published"}));
  const report=vi.fn();
  const tool=createExactRevolveToolV2({
    current:()=>active,
    selected:()=>preselected,
    resolve:hit=>cache(hit.entityId),
    session:()=>session,
    setSession:next=>{session=next;},
    prepare,execute,mintId:()=>"rev-body",report,
  });
  return {tool,prepare,execute,report,prepared,session:()=>session,setLease:(next:typeof active)=>{active=next;}};
}

describe("exact interactive Revolve",()=>{
  it("reuses a pre-selected curve, takes 2-point axis and explicit 90-degree angle",async()=>{
    const f=fixture(pick("prof"));
    expect(f.tool.start("","m",frame)).toBe(true);
    expect(f.session()?.prompt).toBe("Start of revolve axis:");
    f.session()!.exactCurveConstruction!.point([0,0,0]);
    expect(f.session()?.prompt).toBe("End of revolve axis (Enter for CPlane Z):");
    expect(f.session()!.exactCurveConstruction!.preview([0,5,0])?.guideLines).toEqual([
      {from:[0,0,0],to:[0,5,0],dashed:true},
    ]);
    f.session()!.exactCurveConstruction!.point([0,5,0]);
    expect(f.session()?.prompt).toBe("Revolution angle in degrees (Enter for 360):");
    f.session()!.exactCurveConstruction!.text("90");
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledTimes(1));
    expect(f.prepare).toHaveBeenCalledWith(lease,{
      type:"revolve",bodyId:"rev-body",profile:"prof",
      origin:{x:0,y:0,z:0},axis:{x:0,y:1,z:0},radians:Math.PI/2,
    });
    expect(f.execute).toHaveBeenCalledWith(lease,f.prepared);
    expect(f.session()).toBeNull();
  });

  it("supports post-select curve, Enter for CPlane Z axis, and Enter for 360 degrees",async()=>{
    const f=fixture();
    expect(f.tool.start("","m",frame)).toBe(true);
    expect(f.session()).toBeNull();
    expect(f.tool.pick(pick("prof"))).toBe(true);
    expect(f.tool.finish()).toBe(true);
    expect(f.session()?.prompt).toBe("Start of revolve axis:");
    f.session()!.exactCurveConstruction!.text("w1,2,0");
    expect(f.session()?.prompt).toBe("End of revolve axis (Enter for CPlane Z):");
    f.session()!.exactCurveConstruction!.finish!();
    expect(f.session()?.prompt).toBe("Revolution angle in degrees (Enter for 360):");
    f.session()!.exactCurveConstruction!.finish!();
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledTimes(1));
    expect(f.prepare).toHaveBeenCalledWith(lease,{
      type:"revolve",bodyId:"rev-body",profile:"prof",
      origin:{x:1,y:2,z:0},axis:{x:0,y:0,z:1},radians:2*Math.PI,
    });
  });

  it("returns false for explicit axis arguments so the explicit Revolve route runs",()=>{
    const f=fixture();
    expect(f.tool.start("Origin=0,0,0 Axis=0,0,1 Angle=90","m",frame)).toBe(false);
    expect(f.prepare).not.toHaveBeenCalled();
  });

  it("rejects duplicate axis points, invalid angles, Escape cancel, and stale leases",async()=>{
    const f=fixture(pick("prof"));
    f.tool.start("","m",frame);
    f.session()!.exactCurveConstruction!.point([1,0,0]);
    f.session()!.exactCurveConstruction!.point([1,0,0]);
    expect(f.session()?.prompt).toBe("End of revolve axis (Enter for CPlane Z):");
    f.session()!.exactCurveConstruction!.point([1,0,3]);
    f.session()!.exactCurveConstruction!.text("0");
    f.session()!.exactCurveConstruction!.text("400");
    expect(f.prepare).not.toHaveBeenCalled();

    let finishPrepare!:()=>void;
    f.prepare.mockImplementationOnce(()=>new Promise(resolve=>{
      finishPrepare=()=>resolve({kind:"prepared",command:f.prepared});
    }));
    f.session()!.exactCurveConstruction!.text("180");
    f.setLease({...lease,revision:5});
    finishPrepare();
    await Promise.resolve();
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.tool.cancel()).toBe(true);
    expect(f.session()).toBeNull();
  });
});
