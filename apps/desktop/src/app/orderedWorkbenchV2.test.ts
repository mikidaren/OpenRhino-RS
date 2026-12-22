import {it,expect,vi} from "vitest";
import {orderedWorkbenchV2} from "./orderedWorkbenchV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

it("consumes the single-point wholeSelection payload as an existing Split cutter, with live point identity check",async()=>{
  const lease={documentId:"doc",revision:7};
  const frame={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const view:KernelReadProjectionV2={...lease,caches:[],curveCaches:[{entityId:"line",representation:"line",positions:[[0,0,0],[2,0,0]],placement:frame}],unavailable:[],undoDepth:7,redoDepth:0};
  const line={...lease,kind:"curve" as const,entityId:"line"},node={...lease,kind:"point" as const,entityId:"node"};
  const binding={...bindKernelViewportV2(view,()=>lease),ownsPoint:(p:typeof node)=>p===node};
  expect(binding.mintCurveAuthority(line,()=>true)).toBe(true);
  const execute=vi.fn(async()=>({kind:"published"}));
  const tool=orderedWorkbenchV2({selection:()=>({}),published:()=>view,current:()=>lease,binding:()=>binding,blocked:()=>false,
    mint:()=>"split",clear:vi.fn(),execute,session:()=>null,setSession:vi.fn(),paint:vi.fn(),peek:async()=>undefined,report:vi.fn()});
  tool.start("Split","","m",frame);tool.pickCurve(line);await tool.finish();
  // Pointer event and marquee are routed identically. Cloning a pick cannot forge its live ownership.
  tool.marquee({bodies:[],curves:[],points:[{...node}]},"replace");await tool.finish();expect(execute).not.toHaveBeenCalled();
  tool.marquee({bodies:[],curves:[],points:[node]},"replace");await tool.finish();
  expect(execute).toHaveBeenCalledWith(lease,expect.objectContaining({edit:expect.objectContaining({targets:["line"],cutters:["node"],points:[]})}));
});
