import {expect,it,vi} from "vitest";
import {exactCommand} from "./prismPilot";
import {runCanonical} from "../../api/canonicalKernel";
import {runPrismCommand} from "../../api/prismKernel";
import type {CurveData} from "../../types/blueprint";

vi.mock("../../api/canonicalKernel",()=>({
  isCanonicalKernelEnabled:()=>true,
  runCanonical:vi.fn(async()=>({ok:false,error:"kernelUnavailable"})),
}));
vi.mock("../../api/prismKernel",()=>({runPrismCommand:vi.fn()}));

const run=(cmd:string,curves:CurveData[]=[])=>exactCommand(cmd,"Default","s",null,null,()=>true,curves);
it("uses constructors directly, without a legacy write, migration, or fallback",async()=>{
  const outer=[[0,0],[6,0],[6,4],[0,4]],inner=[[2,1],[4,1],[4,2],[2,2]];
  const curve=(ring:number[][],id:string):CurveData=>({id,kind:"Polyline",closed:true,points:ring.map(([x,y])=>({x,y,z:0}))});
  const slab=curve(outer,"slab"), hole=curve(inner,"opening");
  for(const [cmd,curves] of [
    ["ExactBox 4 3 2",[]],["ExactBox 4 3 2 Origin=15,0,0 Yaw=90",[]],
    ["ExactExtrude .2",[slab]],["ExactExtrude .2 Hole",[hole,slab]],
  ] as const)await expect(run(cmd,[...curves])).rejects.toThrow(/kernelUnavailable/);
  expect(runPrismCommand).not.toHaveBeenCalled();
  const common={protocolVersion:1,unit:"m",shellId:"s"};
  const box={...common,op:"createBox",dims:[4,3,2]};
  const profile={...common,op:"createProfile",outer,height:.2};
  expect(vi.mocked(runCanonical).mock.calls.map(([r])=>r)).toEqual([
    box,{...box,placement:expect.objectContaining({origin:{x:15,y:0,z:0},
      x_axis:expect.objectContaining({y:1}),y_axis:expect.objectContaining({x:-1})})},profile,{...profile,inner},
  ]);
});
