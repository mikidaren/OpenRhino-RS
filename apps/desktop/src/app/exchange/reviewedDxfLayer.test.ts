import {expect,it,vi} from "vitest";
import type {KernelReadProjectionV2} from "../kernelReadProjectionV2";
import {bindReviewedDxfCurrentLayer} from "./reviewedDxfLayer";
const sourceId="9c8ac46d-5860-4b51-9777-2140e6b38726";
function make(){
  const row={name:"A-WALL",id:sourceId}, graph={status:"ready",layers:[row],objects:[{id:"dxf-object",layer:sourceId}]};
  const view=(rev:number,documentGraph:unknown,doc="original")=>({documentId:doc,revision:rev,documentGraph,caches:[],curveCaches:[],pointCaches:[]} as unknown as KernelReadProjectionV2);
  let current=view(1,graph),active="Default";const listeners=new Set<()=>void>();
  const store={getKernelReadProjectionV2:()=>current,subscribe:(cb:()=>void)=>{listeners.add(cb);return ()=>{listeners.delete(cb);};}};
  const choose=vi.fn((name:string)=>{active=name;});
  const bind=(revision=1,members=["A-WALL"])=>bindReviewedDxfCurrentLayer(store,{documentId:"original",revision},members,()=>active,choose);
  const change=(revision:number,g:unknown,doc="original")=>{current=view(revision,g,doc);[...listeners].forEach(cb=>cb());};
  return {bind,graph,choose,change,active:()=>active,listeners};
}
it("selects an actual imported layer only after committed publication, undoes and redoes the chooser without synthetic rows",()=>{
  const f=make();expect(f.bind(0)).toBe(false);expect(f.choose).not.toHaveBeenCalled();
  expect(f.bind()).toBe(true);expect(f.active()).toBe("A-WALL");
  f.change(2,undefined);expect(f.active()).toBe("Default");f.change(3,f.graph);expect(f.active()).toBe("A-WALL");
  f.change(0,undefined,"new-incarnation");expect(f.listeners.size).toBe(0);expect(f.active()).toBe("A-WALL");
});
it("never restores a same-name different-UUID layer after import Undo",()=>{
  const f=make();expect(f.bind()).toBe(true);f.change(2,undefined);
  f.change(3,{...f.graph,layers:[{name:"A-WALL",id:"75d353df-d59e-4edc-b5c1-df002b87e7bb"}]});
  expect(f.active()).toBe("Default");
});
it("does not reassign the chooser to an unreviewed layer",()=>{
 const f=make();expect(f.bind(1,["A-GRID"])).toBe(false);expect(f.choose).not.toHaveBeenCalled();
});
