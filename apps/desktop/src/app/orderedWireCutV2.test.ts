import {it,expect,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import type {EditHit} from "./orderedExactEditV2";
import {createOrderedWireCutV2} from "./orderedWireCutV2";
const v=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:v(0,0,0),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};
const hit=(id:string,kind:EditHit["kind"],owns=()=>true):EditHit=>({id,kind,owns});
function fixture(){
 let mode:InteractiveSessionState|null=null,rev=0;
 const execute=vi.fn(async()=>({kind:"published"})),peek=vi.fn(async()=>undefined),report=vi.fn();
 const tool=createOrderedWireCutV2({current:()=>({documentId:"d",revision:rev}),selected:()=>[],clear:vi.fn(),mint:()=>"output",
 session:()=>mode,setSession:s=>{mode=s;},report,execute,peek,paint:vi.fn()});
 tool.start("WireCut","","mm",frame);return {tool,execute,peek,report,mode:()=>mode,bump:()=>{rev++;}};
}
it("takes a curve before bodies, keeps grouped choices and sends only one signed-depth edit after Enter",async()=>{
 const f=fixture(),t=f.tool;t.pick(hit("not-wire","body"));t.pick(hit("w","curve"));t.pickGroup!([hit("a","body"),hit("b","body")],"replace");await t.finish();
 t.text("Direction=-Z");t.text("BothSides=Yes");t.text("KeepAll=No");t.text("Depth=-250");
 const op={type:"replace_exact",edit:{operation:"wire_cut",wire:"w",targets:["a","b"],direction:v(0,0,-1),depth:-.25,keep_all:false,both_sides:true,output_prefix:"output"}};
 expect(f.peek).toHaveBeenCalledWith({documentId:"d",revision:0},op);expect(f.execute).not.toHaveBeenCalled();
 await t.finish();expect(f.execute).toHaveBeenCalledTimes(1);expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:0},op);expect(f.mode()).toBeNull();
});
it("captures two world direction points, ignores a retired callback and invalidation prevents publication",async()=>{
 const f=fixture(),t=f.tool;t.pick(hit("w","curve"));t.pick(hit("a","body"));await t.finish();
 const old=f.mode()!.exactCurveConstruction!;old.point([0,2,3]);old.point([1,2,3]); // retired after first point
 expect(f.mode()!.stepIndex).toBe(2);
 f.mode()!.exactCurveConstruction!.point([0,5,3]);expect(f.mode()!.stepIndex).toBe(3);
 t.text("0");expect(f.peek).not.toHaveBeenCalled();t.text("1m");f.bump();await t.finish();expect(f.execute).not.toHaveBeenCalled();expect(t.active()).toBe(false);
});
it("rejects diagonal directions without silently projecting, and escape leaves no pending edit",async()=>{
 const f=fixture(),t=f.tool;t.pick(hit("w","curve"));t.pick(hit("a","body"));await t.finish();
 t.text("1,1,0");expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("world-axis"));expect(f.mode()!.stepIndex).toBe(2);
 t.text("X");t.text("2cm");t.cancel();await t.finish();expect(f.execute).not.toHaveBeenCalled();
});
