import {expect,it,vi} from "vitest";
import type { BlueprintGraph, EvaluationResult } from "../../types/blueprint";
import {workerBackend} from "./workerBackend";
const graph:BlueprintGraph={version:"1",name:"test",description:"",nodes:[],wires:[]};
const output={node:"selected",port:"geometry"};
const result:EvaluationResult={meshes:[],curves:[],diagnostics:[],timings:[],total_duration_ms:0,freecad_sync_requested:false};
it("preserves a selected native output through the worker and its transport fallback",async()=>{
  const port={postMessage:vi.fn(),terminate:vi.fn(),onmessage:null as any,onerror:null as any,onmessageerror:null as any};
  const fallback=vi.fn(async()=>result);const backend=workerBackend(fallback,()=>port as unknown as Worker);
  const work=backend.evaluate(graph,output);expect(port.postMessage).toHaveBeenCalledWith({graph,output});
  port.onerror();expect(await work).toBe(result);expect(fallback).toHaveBeenCalledWith(graph,output);
  await backend.evaluate(graph);expect(fallback).toHaveBeenLastCalledWith(graph);
});

it("does not replace the normal delta basis with a focused draft reply",async()=>{
  const port={postMessage:vi.fn(),terminate:vi.fn(),onmessage:null as any,onerror:null as any,onmessageerror:null as any};
  const fallback=vi.fn(async()=>result);
  const backend=workerBackend(fallback,()=>port as unknown as Worker);
  const mesh=(id:string)=>({id,name:id,layer:"Default",color:[1,2,3] as [number,number,number],
    positions:[[0,0,0]] as [number,number,number][],normals:[[0,0,1]] as [number,number,number][],indices:[],edges:[]});
  const a=mesh("a"),b=mesh("b");
  const full=(meshes:EvaluationResult["meshes"]):EvaluationResult=>({...result,meshes,
    exactBlueprint:{complete:true,pins:[],visuals:meshes.map(m=>({entityId:m.id,node:m.id,port:"geometry"}))}});
  const first=backend.evaluate(graph);
  port.onmessage({data:{result:full([a,b]),generation:1}});
  expect((await first).meshes).toEqual([a,b]);
  const focused=backend.evaluate(graph,output);
  port.onmessage({data:{result:full([mesh("draft")])}});
  expect((await focused).meshes.map(m=>m.id)).toEqual(["draft"]);
  const second=backend.evaluate(graph);
  const changed=mesh("b");
  port.onmessage({data:{delta:{baseGeneration:1,generation:2,result:{...full([a,changed]),meshes:[changed]},order:["a","b"]}}});
  expect((await second).meshes).toEqual([a,changed]);
  expect(fallback).not.toHaveBeenCalled();
  expect(port.postMessage.mock.calls).toEqual([[graph],[{graph,output}],[graph]]);
});
