import {describe,expect,it,vi} from "vitest";
import {createExactEdgeFeatureToolV2} from "./exactEdgeFeatureToolV2";
import type {ExactEdgeFeatureBatchV2} from "./exactSolidFeatureV2";
import type {KernelDisplayPickV2} from "./kernelReadProjectionV2";
const lease={documentId:"real",revision:4};
const edge=(id:string,bodyId="stock"):KernelDisplayPickV2=>({...lease,kind:"edge",bodyId,id});
function fixture(pre:KernelDisplayPickV2[]=[]){
 let selected=pre,current:typeof lease|undefined=lease;
 const stage=vi.fn((_name:string,_command:ExactEdgeFeatureBatchV2,_picks:readonly KernelDisplayPickV2[],_live:()=>boolean,_done:()=>void)=>true);
 const mode=vi.fn(),cancelPreview=vi.fn(),publish=vi.fn((hits:readonly KernelDisplayPickV2[])=>{selected=[...hits];return true;});
 const valid=new Set(pre);
 let next=0;
 const tool=createExactEdgeFeatureToolV2({current:()=>current,selected:()=>selected,owns:p=>valid.has(p),
   prepare(name,value,picks){const members=picks.map(p=>({target:{body:p.bodyId,edge:p.id},new_face:"face-"+(++next)}));
     return name==="FilletEdge"?{type:"fillet_edges",members:members.map(m=>({...m,radius:value}))}:
       {type:"chamfer_edges",members:members.map(m=>({...m,distance:value}))};},
   publish,stage,cancelPreview,mode,report:vi.fn()});
 return {tool,stage,mode,cancelPreview,publish,ids:()=>selected.map(p=>p.id),mint:(name:string,body?:string)=>{const p=edge(name,body);valid.add(p);return p;},expire:()=>{current=undefined;}};
}
describe("native edge feature workflow",()=>{
 it("begins bare command, sets 200mm, accumulates four ordered valid picks and stages once after Enter",()=>{
   const h=fixture();h.tool.start("FilletEdge","","m");
   expect(h.tool.active()).toBe(true);expect(h.mode).toHaveBeenLastCalledWith("edge");
   expect(h.tool.text("200mm")).toBe(true);
   for(const id of ["e1","e2","e3","e4"])h.tool.pick([h.mint(id)],"add");
   expect(h.ids()).toEqual(["e1","e2","e3","e4"]);expect(h.stage).not.toHaveBeenCalled();
   expect(h.tool.finish()).toBe(true);expect(h.stage).toHaveBeenCalledOnce();
   expect(h.stage.mock.calls[0][1]).toMatchObject({type:"fillet_edges",members:["e1","e2","e3","e4"].map(edge=>({target:{body:"stock",edge},radius:.2}))});
   expect(h.mode).toHaveBeenLastCalledWith("adjust");
 });
 it("preselected edges on multiple bodies immediately review when bare length is typed and revise latest radius without write",()=>{
   const a=edge("e1","a"),b=edge("e1","b"),h=fixture([a,b]);
   h.tool.start("ChamferEdge","","m"); // explicit suffix is authority for value
   expect(h.tool.text("Distance=200mm")).toBe(true);expect(h.stage).toHaveBeenCalledOnce();
   expect(h.stage.mock.calls[0][1]).toMatchObject({type:"chamfer_edges",members:[{target:{body:"a",edge:"e1"},distance:.2},{target:{body:"b",edge:"e1"},distance:.2}]});
   const old=h.stage.mock.calls[0][3];
   expect(h.tool.text("Distance=300mm")).toBe(true);expect(h.stage).toHaveBeenCalledTimes(2);
   expect(old()).toBe(false);
   expect(h.stage.mock.calls[1][1]).toMatchObject({type:"chamfer_edges",members:[{distance:.3},{distance:.3}]});
   h.stage.mock.calls[1][4]();expect(h.tool.active()).toBe(false);
 });
 it("sets the radius after postselection, Ctrl removes only exact authenticated edge and Shift adds",()=>{
   const h=fixture();h.tool.start("FilletEdge","","m");const a=h.mint("a"),b=h.mint("b"),c=h.mint("c");
   h.tool.pick([a,b],"add");h.tool.pick([{...b}],"remove");expect(h.ids()).toEqual(["a","b"]);
   h.tool.pick([b],"remove");h.tool.pick([c],"add");expect(h.ids()).toEqual(["a","c"]);
   h.tool.finish();expect(h.stage).not.toHaveBeenCalled();
   h.tool.text("0.2");expect(h.stage.mock.calls[0][1]).toMatchObject({members:[{target:{edge:"a"},radius:.2},{target:{edge:"c"},radius:.2}]});
 });
 it("leaves unrelated commands unconsumed, rejects zero values, and invalidates expired native lease",()=>{
   const h=fixture();h.tool.start("ChamferEdge","","m");expect(h.tool.text("Box")).toBe(false);expect(h.tool.text("0")).toBe(true);
   h.tool.pick([h.mint("a")],"add");h.expire();h.tool.finish();expect(h.stage).not.toHaveBeenCalled();expect(h.tool.active()).toBe(false);
 });
 it("cancels outstanding edge preview and stale confirmation callback",()=>{
   const h=fixture([edge("a")]);h.tool.start("FilletEdge","Radius=0.2","m");expect(h.stage).toHaveBeenCalledOnce();
   expect(h.tool.cancel()).toBe(true);expect(h.cancelPreview).toHaveBeenCalled();expect(h.stage.mock.calls[0][3]()).toBe(false);
   expect(h.tool.active()).toBe(false);
 });
});
