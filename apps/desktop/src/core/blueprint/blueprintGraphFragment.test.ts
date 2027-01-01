import { describe, expect, it } from "vitest";
import type { BlueprintGraph, BlueprintTopologyRef, NodeInstance } from "../../types/blueprint";
import type { BlueprintCommentGroup } from "./documentHistory";
import { copyBlueprintFragment, duplicateBlueprintFragment, pasteBlueprintFragment } from "./blueprintGraphFragment";

const node=(id:string,position:[number,number]):NodeInstance=>({
  id,kind:"input.float_literal",position,label:id,params:{value:{kind:"Float",value:-0}},preview:false,
});
const ref=(source_node:string):BlueprintTopologyRef=>({source_node,source_port:"geometry",item:0,topology_id:"edge-1"});
const source:BlueprintGraph={
  version:"1",name:"Source",description:"",
  nodes:[node("a",[8,15]),node("b",[9,42]),{...node("selected",[120,33]),params:{
    edges:{kind:"EdgeRefs",value:[ref("a"),ref("outside")]},
    list:{kind:"FloatList",value:[-0,2.5]},
  }},node("outside",[300,72])],
  wires:[
    {id:"first",from_node:"b",from_pin:"value",to_node:"selected",to_pin:"values"},
    {id:"second",from_node:"a",from_pin:"value",to_node:"selected",to_pin:"values"},
    {id:"outside",from_node:"outside",from_pin:"value",to_node:"selected",to_pin:"values"},
  ],
  nativeWallControls:[{definition:"source-only",object:"object1",body:"body1",negative_face:"f1",positive_face:"f2",axis:"x",center_local_mm:10}],
};
const group=(id:string,nodeIds:string[]):BlueprintCommentGroup=>({id,label:"建筑："+id,nodeIds,x:-8,y:4,width:420,height:200,color:"#27685c"});
const groups=[group("whole",["a","b","selected"]),group("partial",["selected","outside"])];
const mint=()=>{let i=0;return (kind:"node"|"wire"|"group")=>`${kind}-${++i}`;};

describe("Blueprint graph fragment copying",()=>{
  it("duplicates only complete authored groups and remaps members and internal ordered wires",()=>{
    const result=duplicateBlueprintFragment(source,groups,["selected","a","b"],mint());
    expect(result.graph.nodes.slice(4).map(n=>[n.id,n.position,n.label,n.preview])).toEqual([
      ["node-1",[36,43],"a",false],["node-2",[37,70],"b",false],["node-3",[148,61],"selected",false],
    ]);
    expect(result.graph.wires.slice(3).map(w=>[w.from_node,w.to_node])).toEqual([["node-2","node-3"],["node-1","node-3"]]);
    expect(result.groups.slice(2)).toEqual([{...groups[0],id:"group-6",nodeIds:["node-1","node-2","node-3"],x:20,y:32}]);
    expect(result.graph.nodes[result.graph.nodes.length - 1]?.params.edges).toEqual({kind:"EdgeRefs",value:[ref("node-1"),ref("outside")]});
    expect(result.omittedReferences).toBe(0);
    expect(result.graph.nativeWallControls).toBe(source.nativeWallControls);
  });
  it("does not forge a group for partial selection",()=>{
    const result=duplicateBlueprintFragment(source,groups,["b","selected"],mint());
    expect(result.groups).toBe(groups);
    expect(result.graph.nodes).toHaveLength(6);
    expect(result.graph.wires).toHaveLength(4);
  });
  it("captures an independent typed snapshot; cross-document paste remaps internal refs and omits external same-ID references",()=>{
    const mutable=structuredClone(source);
    const fragment=copyBlueprintFragment(mutable,groups,["a","b","selected"]);
    (mutable.nodes[2].params.list as {value:number[]}).value.push(999);
    const sentinel=node("outside",[12,18]);
    const destination:BlueprintGraph={version:"1",name:"Destination",description:"",nodes:[sentinel],wires:[]};
    const result=pasteBlueprintFragment(destination,[],fragment,mint(),[100,200],false);
    expect(result.graph.name).toBe("Destination");expect(result.graph.nodes[0]).toBe(sentinel);
    expect(result.graph.nativeWallControls).toBeUndefined();
    const copied=result.graph.nodes[result.graph.nodes.length - 1]!;
    expect(copied.params.edges).toEqual({kind:"EdgeRefs",value:[ref("node-1")]});
    expect(result.omittedReferences).toBe(1);
    expect(copied.params.list).toEqual({kind:"FloatList",value:[-0,2.5]});
    expect(Object.is((copied.params.list as {value:number[]}).value[0],-0)).toBe(true);
    expect(result.groups[0].nodeIds).toEqual(["node-1","node-2","node-3"]);
    expect(result.groups[0]).toMatchObject({x:92,y:204,label:"建筑：whole",color:"#27685c"});
  });
  it("retains a same-document external reference only if the authored source is still live",()=>{
    const clip=copyBlueprintFragment(source,groups,["a","selected"]);
    const current={...source,nodes:source.nodes.filter(n=>n.id!=="outside")};
    const missing=pasteBlueprintFragment(current,groups,clip,mint(),[28,28],true);
    expect(missing.graph.nodes[missing.graph.nodes.length - 1]?.params.edges).toEqual({kind:"EdgeRefs",value:[ref("node-1")]});
    expect(missing.omittedReferences).toBe(1);
    const present=pasteBlueprintFragment(source,groups,clip,mint(),[28,28],true);
    expect(present.graph.nodes[present.graph.nodes.length - 1]?.params.edges).toEqual({kind:"EdgeRefs",value:[ref("node-1"),ref("outside")]});
  });
  it("allows repeated independent pastes and preserves existing destination relations",()=>{
    const ids=mint(),clip=copyBlueprintFragment(source,groups,["a","b","selected"]);
    const one=pasteBlueprintFragment(source,groups,clip,ids,[28,28],false);
    const two=pasteBlueprintFragment(one.graph,one.groups,clip,ids,[56,56],false);
    expect(new Set(two.graph.nodes.map(n=>n.id)).size).toBe(two.graph.nodes.length);
    expect(new Set(two.groups.map(g=>g.id)).size).toBe(two.groups.length);
    expect(two.graph.nativeWallControls).toBe(source.nativeWallControls);
    expect(two.groups[two.groups.length - 1]?.nodeIds).toEqual(two.graph.nodes.slice(-3).map(n=>n.id));
  });
  it("does not retain stale group members in a newly copied otherwise complete group",()=>{
    const old=group("legacy",["a","missing"]);
    const result=duplicateBlueprintFragment(source,[old],["a"],mint());
    expect(result.groups).toEqual([old,{...old,id:"group-2",nodeIds:["node-1"],x:20,y:32}]);
  });
});
