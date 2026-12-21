import {describe,expect,it,vi} from "vitest";
import {createExactCornerToolV2} from "./exactCornerToolV2";
import type {KernelLineRenderCacheV2} from "./kernelReadProjectionV2";

const xyz=(x:number,y:number,z=0)=>({x,y,z});
const frame={origin:xyz(0,0),x_axis:xyz(1,0),y_axis:xyz(0,1),normal:xyz(0,0,1)};
const lease={documentId:"exact",revision:8};
const line=(id:string,start:ReturnType<typeof xyz>,dx:number,dy:number):KernelLineRenderCacheV2=>
  ({entityId:id,representation:"line",placement:{...frame,origin:start},positions:[[0,0,0],[dx,dy,0]]});
const horizontal=line("left",xyz(-8,0),10,0), vertical=line("up",xyz(0,-2),0,10);
const hit=(cache:KernelLineRenderCacheV2,x:number,y:number)=>({pick:{...lease,kind:"curve" as const,entityId:cache.entityId},point:xyz(x,y)});
const left=hit(horizontal,-4,0),up=hit(vertical,0,5);
const fixture=(a=horizontal,b=vertical)=>{
  const caches=new Map([[a.entityId,a],[b.entityId,b]]);
  type Ports=Parameters<typeof createExactCornerToolV2>[0];
  const execute=vi.fn<Ports["execute"]>(async()=>({kind:"published"})), peek=vi.fn<Ports["peek"]>(async()=>({cache:a})), paint=vi.fn(),report=vi.fn();
  const f=createExactCornerToolV2({current:()=>lease,resolve:p=>caches.get(p.entityId),mintId:()=>"connector",execute,peek,paint,report});
  return {...f,execute,peek,paint,report};
};

describe("exact picked corner",()=>{
  it.each([
    ["crossing",horizontal,vertical],
    ["shared endpoint",line("left",xyz(-8,0),8,0),line("up",xyz(0,0),0,8)],
    ["extended",line("left",xyz(-8,0),6,0),line("up",xyz(0,2),0,6)],
  ])("uses an atomic native edit for %s only on the second click", async (_,a,b)=>{
    const f=fixture(a,b);
    expect(f.start("Fillet","","m",frame)).toBe(true);
    expect(f.text("1.5")).toBe(true);
    expect(await f.pick(left)).toBe(true);
    expect(f.text("Radius=50cm")).toBe(true);
    expect(await f.finish()).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
    await f.hover(up);
    const cmd={type:"curve_edit",edits:[{operation:"fillet_2d_directed",chart:frame,incoming:"left",outgoing:"up",
      connector:"connector",radius:.5,extend:true}]};
    expect(f.peek).toHaveBeenCalledWith(lease,"connector",cmd);
    expect(f.paint).toHaveBeenLastCalledWith({lease,cache:a});
    expect(f.execute).not.toHaveBeenCalled();
    expect(await f.pick(up)).toBe(true);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(lease,cmd);
    expect(f.finish()).toBe(false);
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
  });

  it("actually changes retained direction by exchanging the native inputs only when valid",async()=>{
    const first=line("left",xyz(-8,0),10,0), second=line("up",xyz(0,-8),0,10);
    const f=fixture(first,second);
    f.start("Chamfer","Distances=30cm,1m","m",frame);
    await f.pick(hit(first,1,0));
    await f.pick(hit(second,0,-5));
    expect(f.execute.mock.calls[0]?.[1]).toMatchObject({edits:[{operation:"chamfer_2d_directed",incoming:"up",outgoing:"left",
      first_setback:1,second_setback:.3}]});
  });
  it("refuses unsupported Join=Yes or Trim=No without substituting another result",async()=>{
    const f=fixture();
    f.start("Fillet","Radius=.5","m",frame);
    await f.pick(left);
    f.text("Join=Yes");
    await f.hover(up);await f.pick(up);
    f.text("Join=No Trim=No");await f.pick(up);
    expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    f.text("Trim=Yes");await f.pick(up);
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("does not accept a new radius after the second click while a hover lease retires",async()=>{
    const f=fixture();
    let release=()=>{};
    f.peek.mockImplementationOnce(()=>new Promise(done=>{release=()=>done({cache:horizontal});}));
    f.start("Fillet","Radius=.5","m",frame);
    await f.pick(left);
    const hover=f.hover(up);
    const click=f.pick(up);
    expect(f.text("Radius=2")).toBe(true);
    expect(f.report).toHaveBeenLastCalledWith("info","Fillet: finishing the current corner.");
    expect(f.execute).not.toHaveBeenCalled();
    release();await hover;await click;
    expect(f.execute.mock.calls[0]?.[1]).toMatchObject({edits:[{radius:.5}]});
  });

  it("never edits an opposite side, stale hit, or canceled preview",async()=>{
    const f=fixture();
    f.start("Fillet","Radius=.5","m",frame);
    await f.pick(left);
    await f.pick(hit(vertical,0,-1));
    await f.pick({...up,pick:{...up.pick,revision:7}});
    expect(f.execute).not.toHaveBeenCalled();
    f.start("Fillet","Radius=.5","m",frame);await f.pick(left);
    const preview=f.hover(up);f.cancel(false);await preview;
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.execute).not.toHaveBeenCalled();
  });
});
