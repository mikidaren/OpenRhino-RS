import {describe,expect,it,vi} from "vitest";
import {createSphereDiameterV2} from "./m2SphereDiameterV2";
import {m2PreviewIds,m2PreviewPlan,m2PreviewRows} from "./m2PreviewV2";
import {createM2SelectionToolV2} from "./m2SelectionToolV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {EditHit} from "./orderedExactEditV2";
import type {M2ToolPorts} from "./m2ToolPortsV2";
const xyz=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:xyz(0,1,2),x_axis:xyz(1,0,0),y_axis:xyz(0,1,0),normal:xyz(0,0,1)};
const tick=()=>new Promise(r=>setTimeout(r,0));
const lease={documentId:"d",revision:3};
const hit=(id:string):EditHit=>({id,kind:"curve",owns:()=>true});
function setup(){
  let s:InteractiveSessionState|null=null,current:typeof lease|undefined=lease;
  const ghost={lease,bodies:[],points:[],curves:[]};
  const p={current:()=>current,session:()=>s,setSession:(v:InteractiveSessionState|null)=>{s=v;},selected:()=>[],clear:vi.fn(),mint:()=>"sphere",
    report:vi.fn(),paint:vi.fn(),execute:vi.fn<M2ToolPorts["execute"]>(async()=>({kind:"published"})),peek:vi.fn<M2ToolPorts["peek"]>(async()=>ghost)};
  return {p,ghost,session:()=>s,expire:()=>{current=undefined;}};
}
describe("certified architect tools",()=>{
  it("sends an authored midpoint and half 3D distance to native preview and native commit; center-radius is never claimed",async()=>{
    const h=setup(),t=createSphereDiameterV2(h.p);expect(t.start("Sphere","","mm",frame)).toBe(false);
    expect(t.start("Sphere","_Diameter","mm",frame)).toBe(true);
    h.session()!.exactCurveConstruction!.point([-1,2,3]);
    const diamPreview=h.session()!.exactCurveConstruction!.preview([5,10,3]);
    expect(diamPreview?.guideLines.length).toBeGreaterThan(100);
    expect(diamPreview?.dimensionLabel).toContain("D ");
    h.session()!.exactCurveConstruction!.hover!([5,10,3]);
    await tick();
    const cmd={type:"sphere",id:"sphere",placement:{...frame,origin:xyz(2,6,3)},radius:5};
    expect(h.p.peek).toHaveBeenCalledWith(lease,cmd);expect(h.p.paint).toHaveBeenCalledWith(h.ghost);
    expect(h.p.execute).not.toHaveBeenCalled();
    h.session()!.exactCurveConstruction!.point([5,10,3]);await tick();
    expect(h.p.execute).toHaveBeenCalledTimes(1);expect(h.p.execute).toHaveBeenCalledWith(lease,cmd);expect(h.session()).toBeNull();
  });
  it("rejects a zero diameter, and Escape invalidates an outstanding native hover without publishing a stale ghost",async()=>{
    const h=setup(),t=createSphereDiameterV2(h.p);let resolve!:(g:typeof h.ghost)=>void;
    h.p.peek.mockImplementation(()=>new Promise(r=>{resolve=r;}));
    t.start("Sphere","Diameter","mm",frame);h.session()!.exactCurveConstruction!.text("1m,2m,3m");
    h.session()!.exactCurveConstruction!.point([1,2,3]);expect(h.p.execute).not.toHaveBeenCalled();
    h.session()!.exactCurveConstruction!.hover!([4,2,3]);t.cancel();resolve(h.ghost);await tick();
    expect(h.p.paint).not.toHaveBeenCalledWith(h.ghost);expect(h.p.execute).not.toHaveBeenCalled();expect(t.active()).toBe(false);
  });
  it("keeps source selection staged until confirmation and cancels commits when authority expires",async()=>{
    const h=setup(),prep=vi.fn((_n:string,id:string,hs:EditHit[])=>hs.length>=2?{type:"edge_srf",id,boundaries:hs.map(h=>h.id)}:undefined);
    const t=createM2SelectionToolV2(h.p,prep);t.start("EdgeSrf","","m",frame);t.pick(hit("a"));t.pick(hit("b"));await tick();
    expect(h.p.peek).toHaveBeenCalledWith(lease,{type:"edge_srf",id:"sphere",boundaries:["a","b"]});
    expect(h.p.execute).not.toHaveBeenCalled();h.expire();await t.finish();expect(h.p.execute).not.toHaveBeenCalled();
  });
  it("rejects unexpected survivor ids, omissions, stale display kinds, mixed or duplicate previews",()=>{
    const plan=m2PreviewPlan({type:"divide_curve",sources:["a"],output_prefix:"x"})!;
    expect(m2PreviewIds(plan,{upserted:["x:2","x:1"],removed:[]})).toEqual(["x:2","x:1"]);
    for(const bad of [["x:2"],["x:1","x:1"],["other:1"],["x:1","x:3"]])expect(m2PreviewIds(plan,{upserted:bad,removed:[]})).toBeUndefined();
    expect(m2PreviewIds(plan,{upserted:["x:1"],removed:["a"]})).toBeUndefined();
    const row=(id:string,kind="point")=>({entityId:id,display:{status:"ready",kind}});
    expect(m2PreviewRows(plan,["x:1","x:2"],[row("x:2"),row("x:1")])).toBe(true);
    expect(m2PreviewRows(plan,["x:1","x:2"],[row("x:1"),row("x:1")])).toBe(false);
    expect(m2PreviewRows(plan,["x:1"],[row("x:1","body")])).toBe(false);
    const replace=m2PreviewPlan({type:"replace_exact",edit:{operation:"fillet_corners",sources:["A","B"],output_prefix:"f"}})!;
    expect(m2PreviewIds(replace,{upserted:["f:1","f:2"],removed:["A"]})).toBeUndefined();
    const split=m2PreviewPlan({type:"replace_exact",edit:{operation:"split_batch",targets:["a","b"],output_prefix:"s"}},["body","curve"])!;
    const sids=["s:1:0","s:0:0","s:1:1","s:0:1"];
    expect(m2PreviewIds(split,{upserted:sids,removed:["a","b"]})).toEqual(sids);
    expect(m2PreviewIds(split,{upserted:[...sids,"s:0:2"],removed:["a","b"]})).toEqual([...sids,"s:0:2"]);
    expect(m2PreviewIds(split,{upserted:sids.slice(1),removed:["a","b"]})).toBeUndefined();
    expect(m2PreviewRows(split,sids,sids.map(i=>row(i,i.startsWith("s:1:")?"curve":"body")))).toBe(true);
    expect(m2PreviewRows(split,sids,sids.map(i=>row(i,"body")))).toBe(false);
    const cut=m2PreviewPlan({type:"replace_exact",edit:{operation:"wire_cut",targets:["A"],keep_all:true,output_prefix:"w"}})!;
    expect(m2PreviewIds(cut,{upserted:["w:0:0","w:0:1"],removed:["A"]})).toEqual(["w:0:0","w:0:1"]);
    expect(m2PreviewIds(cut,{upserted:["w:any"],removed:["A"]})).toBeUndefined();
  });
});


describe("ordinary native Split product receipts",()=>{
  const plan=m2PreviewPlan({type:"replace_exact",edit:{operation:"split_batch",targets:["wall","line"],output_prefix:"split-7"}},["body","curve"])!;
  const products=["split-7:0:2","split-7:1:1","split-7:0:0","split-7:1:0","split-7:0:1"];
  const row=(entityId:string,kind:string)=>({entityId,display:{status:"ready",kind}});
  const changed=(upserted:string[],removed=["wall","line"])=>m2PreviewIds(plan,{upserted,removed});
  it("accepts three native wall fragments and two curves in their actual receipt order, including all real product kinds",()=>{
    expect(changed(products)).toEqual(products);
    expect(changed([...products,"split-7:1:2"],["line","wall"])).toEqual([...products,"split-7:1:2"]);
    expect(m2PreviewRows(plan,products,products.map(id=>row(id,id.startsWith("split-7:0:")?"body":"curve")))).toBe(true);
    expect(m2PreviewRows(plan,products,[...products.slice(0,4).map(id=>row(id,id.startsWith("split-7:0:")?"body":"curve")),row(products[4],"curve")])).toBe(false);
  });
  it("keeps the whole native receipt bound to contiguous product indices and exact consumed targets",()=>{
    for(const invalid of [
      products.filter(id=>id!=="split-7:0:1"), // middle hole: 0 and 2 remain
      products.filter(id=>id!=="split-7:1:1"), // one unsplit target
      [...products,products[0]], // duplicate
      [...products,"split-7:2:0"], // nonexistent target index
      [...products,"foreign:0:3"], // foreign output prefix
      [...products,"split-7:0:03"], // ambiguous noncanonical index
    ])expect(changed(invalid)).toBeUndefined();
    expect(changed(products,["wall"])).toBeUndefined();
    expect(changed(products,["wall","other"])).toBeUndefined();
    expect(changed(products,["wall","line","other"])).toBeUndefined();
  });
  it("accepts a contiguous bounded native product list but not a receipt beyond the transport limit",()=>{
    const bodyParts=Array.from({length:254},(_,i)=>"split-7:0:"+i);
    const max=[...bodyParts,"split-7:1:0","split-7:1:1"];
    expect(changed(max)).toEqual(max);
    expect(changed([...max,"split-7:0:254"])).toBeUndefined();
  });
});
