import {describe,expect,it} from "vitest";
import type { BlueprintGraph,NodeSpec,Wire } from "../../types/blueprint";
import {serializeStandaloneBlueprint} from "./standaloneBlueprintFile";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../projectIO";
import {createBlueprintEditorHistory,pushEditorSnapshot,stepEditorHistory,removeDeletedGroupMembers} from "./documentHistory";
import {duplicateBlueprintEditorSelection} from "./duplicateBlueprintSelection";
import {addBlueprintClusterMembers,duplicateBlueprintCluster,expandBlueprintClusterSelection,
  packBlueprintCluster,projectBlueprintClusters,pruneBlueprintClusters,readBlueprintClusters,
  resolveBlueprintClusterPort,unpackBlueprintCluster} from "./blueprintClusters";

const pin=(id:string,direction:"Input"|"Output")=>({id,name:id,pin_type:"Float" as const,direction});
const catalog:NodeSpec[]=[
  {kind:"source",title:"Source",category:"Input",is_pure:true,description:"",inputs:[],outputs:[pin("v","Output")]},
  {kind:"operation",title:"Operation",category:"Math",is_pure:true,description:"",inputs:[pin("a","Input"),pin("b","Input")],outputs:[pin("v","Output")]},
];
const wire=(id:string,from:string,to:string,pin="a"):Wire=>({id,from_node:from,from_pin:"v",to_node:to,to_pin:pin});
const graph:BlueprintGraph={version:"1",name:"Cluster fixture",description:"",nodes:[
  {id:"source",kind:"source",position:[0,0],params:{value:{kind:"Float",value:7}}},
  {id:"a",kind:"operation",position:[300,0],params:{}},
  {id:"b",kind:"operation",position:[600,0],params:{}},
  {id:"out1",kind:"operation",position:[900,0],params:{}},
  {id:"out2",kind:"operation",position:[900,300],params:{}},
],wires:[wire("in1","source","a"),wire("in2","source","b","b"),wire("internal","a","b"),
  wire("fan1","b","out1"),wire("fan2","b","out2")]};
const pack=()=>packBlueprintCluster(graph,["a","b"],catalog,"cluster","Module");

describe("Blueprint Cluster – authoritative flat graph",()=>{
  it("keeps exact native graph nodes/wires byte-for-byte and projects typed crossing wires in source order",()=>{
    const g=pack(),cluster=g.clusters![0]!;
    expect(g.nodes).toBe(graph.nodes);expect(g.wires).toBe(graph.wires);
    expect(cluster.ports.map(p=>[p.direction,p.pinType,p.nodeId,p.pinId])).toEqual([
      ["Input","Float","a","a"],["Input","Float","b","b"],["Output","Float","b","v"],
    ]);
    const view=projectBlueprintClusters(g,null);
    expect(view.nodes.map(n=>n.id)).toEqual(["source","out1","out2","cluster"]);
    expect(view.wires.map(w=>w.id)).toEqual(["in1","in2","fan1","fan2"]);
    expect(view.wires[2].from_pin).toBe(view.wires[3].from_pin);
    expect(view.specs[0].inputs).toHaveLength(2);expect(view.specs[0].outputs).toHaveLength(1);
    expect(resolveBlueprintClusterPort(g,"cluster",view.wires[0].to_pin,"Input")).toEqual({nodeId:"a",pinId:"a"});
    expect(resolveBlueprintClusterPort(g,"cluster",view.wires[2].from_pin,"Output")).toEqual({nodeId:"b",pinId:"v"});
    expect(resolveBlueprintClusterPort(g,"cluster",view.wires[0].to_pin,"Output")).toBeNull();
    expect(unpackBlueprintCluster(g,"cluster")).toEqual(graph);
  });
  it("inner edit view retains typed boundary wires and the original member nodes, without exposing other nodes",()=>{
    const g=pack(),view=projectBlueprintClusters(g,"cluster");
    expect(view.nodes.filter(n=>!view.boundaryIds.has(n.id)).map(n=>n.id)).toEqual(["a","b"]);
    expect(view.wires.map(w=>w.id)).toEqual(graph.wires.map(w=>w.id));
    for(const wire of view.wires) expect(view.nodes.some(n=>n.id===wire.from_node)&&view.nodes.some(n=>n.id===wire.to_node)).toBe(true);
    expect(view.wires.find(w=>w.id==="internal")).toBe(graph.wires[2]);
    expect(view.boundaryIds.size).toBe(2);
    expect(resolveBlueprintClusterPort(g,view.wires[0].from_node,view.wires[0].from_pin,"Output")).toBeNull();
  });
  it("cold opens both standalone and project archives with unchanged native nodes, wires and typed interfaces",()=>{
    const g=pack();
    for(const saved of [serializeStandaloneBlueprint(g,[]),serializeTomo3DProjectStrict({blueprint:g})]){
      const opened=deserializeTomo3DProject(saved);
      expect(opened.ok).toBe(true);if(!opened.ok)throw Error(opened.error);
      expect(opened.project.blueprint.clusters).toEqual(g.clusters);
      expect(opened.project.blueprint.nodes).toEqual(graph.nodes);
      expect(opened.project.blueprint.wires).toEqual(graph.wires);
    }
  });
  it("rejects malformed memberships, missing boundary ports and nested packing rather than hiding original edges",()=>{
    const g=pack();expect(()=>packBlueprintCluster(g,["a"],catalog,"other","Other")).toThrow();
    expect(()=>readBlueprintClusters([{...g.clusters![0],nodeIds:["missing"]}],g.nodes,g.wires)).toThrow();
    expect(()=>readBlueprintClusters([{...g.clusters![0],ports:[]}],g.nodes,g.wires)).toThrow("crossing");
    expect(()=>packBlueprintCluster(graph,["a","b"],[],"cluster","Unknown")).toThrow("unknown typed");
  });
  it("duplicates an encapsulated reusable component with independent remapped members, internal wires and ports",()=>{
    const g=pack();let n=0;
    const dup=duplicateBlueprintCluster(g,"cluster",k=>`${k}-new-${n++}`)!;
    const copy=dup.graph.clusters![1]!;
    expect(copy.id).toBe(dup.clusterId);expect(copy.nodeIds).not.toEqual(g.clusters![0].nodeIds);
    expect(copy.ports.map(p=>p.pinType)).toEqual(g.clusters![0].ports.map(p=>p.pinType));
    expect(dup.graph.wires.slice(0,graph.wires.length)).toEqual(graph.wires);
    expect(dup.graph.wires).toHaveLength(graph.wires.length+1);
    expect(readBlueprintClusters(dup.graph.clusters,dup.graph.nodes,dup.graph.wires)).toEqual(dup.graph.clusters);
    expect(expandBlueprintClusterSelection(dup.graph,["cluster",dup.clusterId,"source"])).toEqual(["a","b",...copy.nodeIds,"source"]);
  });
  it("new inner members join the same cluster, deleting an inner member removes only its interface entries",()=>{
    const g=pack(),node={...graph.nodes[0],id:"new-member"};
    const added=addBlueprintClusterMembers({...g,nodes:[...g.nodes,node]},"cluster",["new-member"]);
    expect(added.clusters![0].nodeIds).toEqual(["a","b","new-member"]);
    const pruned=pruneBlueprintClusters({...added,nodes:added.nodes.filter(n=>n.id!=="a"),
      wires:added.wires.filter(w=>w.from_node!=="a"&&w.to_node!=="a")});
    expect(pruned.clusters![0].nodeIds).toEqual(["b","new-member"]);
    expect(pruned.clusters![0].ports.every(p=>p.nodeId!=="a")).toBe(true);
  });
  it("interleaves comment frames and packing in one history; deletes expanded members atomically",()=>{
    const packed=pack(),group={id:"room",label:"Room",nodeIds:["a","b"],x:0,y:0,width:600,height:200,color:"#27865c"};
    let history=pushEditorSnapshot(createBlueprintEditorHistory(),graph,[],"groups");
    history=pushEditorSnapshot(history,graph,[group],"graph");
    const undoPack=stepEditorHistory(history,packed,[group],"undo");
    expect(undoPack.state).toEqual({graph,groups:[group]});
    const undoGroup=stepEditorHistory(undoPack.history,graph,[group],"undo");
    expect(undoGroup.state).toEqual({graph:null,groups:[]});
    const redoGroup=stepEditorHistory(undoGroup.history,graph,[],"redo");
    expect(redoGroup.state).toEqual({graph:null,groups:[group]});
    const redoPack=stepEditorHistory(redoGroup.history,graph,[group],"redo");
    expect(redoPack.state).toEqual({graph:packed,groups:[group]});
    const deleted=new Set(expandBlueprintClusterSelection(packed,["cluster"]));
    const removed=pruneBlueprintClusters({...packed,nodes:packed.nodes.filter(n=>!deleted.has(n.id)),wires:packed.wires.filter(w=>!deleted.has(w.from_node)&&!deleted.has(w.to_node))});
    const afterGroups=removeDeletedGroupMembers([group],deleted);
    expect(removed.clusters).toBeUndefined();expect(afterGroups).toEqual([]);
    const undoDelete=stepEditorHistory(pushEditorSnapshot(redoPack.history,packed,[group],"graph"),removed,afterGroups,"undo");
    expect(undoDelete.state).toEqual({graph:packed,groups:[group]});
  });

});


describe("duplicate Blueprint editor selection across module boundaries",()=>{
  const complete=()=>packBlueprintCluster({
    ...graph, wires:[
      graph.wires[0]!, wire("ordinary", "source", "out1", "b"),
      graph.wires[2]!, graph.wires[1]!, graph.wires[3]!, graph.wires[4]!,
    ],
  },["a","b"],catalog,"cluster","Module");
  it.each(["mixed", "two modules"] as const)("copies the whole %s selection graph in original order", mode=>{
    const g=mode==="mixed"?complete():packBlueprintCluster(complete(),["source","out1"],catalog,"upstream","Other module");
    const mint={node:0,cluster:0,wire:0};
    const selection=mode==="mixed"?["cluster","source","out1"]:["cluster","upstream"];
    const {graph:copy,copiedIds}=duplicateBlueprintEditorSelection(g,selection,null,k=>`new-${k}-${++mint[k]}`);
    expect(copiedIds).toEqual(mode==="mixed"?["new-cluster-1","new-node-3","new-node-4"]:["new-cluster-1","new-cluster-2"]);
    expect(mint).toEqual({node:4,cluster:mode==="mixed"?1:2,wire:5});
    expect(copy.nodes.slice(0,g.nodes.length)).toEqual(g.nodes);
    expect(copy.clusters?.slice(0,g.clusters?.length)).toEqual(g.clusters);
    expect(copy.clusters?.find(c=>c.id==="new-cluster-1")?.nodeIds).toEqual(["new-node-1","new-node-2"]);
    expect(copy.clusters?.find(c=>c.id==="new-cluster-2")?.nodeIds).toEqual(mode==="mixed"?undefined:["new-node-3","new-node-4"]);
    expect(copy.wires).toEqual([
      ...g.wires,
      wire("new-wire-1","new-node-3","new-node-1"),
      wire("new-wire-2","new-node-3","new-node-4","b"),
      wire("new-wire-3","new-node-1","new-node-2"),
      wire("new-wire-4","new-node-3","new-node-2","b"),
      wire("new-wire-5","new-node-2","new-node-4"),
    ]);
    expect(projectBlueprintClusters(copy,null).wires.filter(w=>w.id.startsWith("new-wire")).map(w=>w.id)).toEqual(
      mode==="mixed"?["new-wire-1","new-wire-2","new-wire-4","new-wire-5"]:["new-wire-1","new-wire-4","new-wire-5"],
    );
    for(const saved of [serializeStandaloneBlueprint(copy,[]),serializeTomo3DProjectStrict({blueprint:copy})]){
      const opened=deserializeTomo3DProject(saved);
      expect(opened.ok).toBe(true);
      if(opened.ok) expect(opened.project.blueprint).toEqual(copy);
    }
  });

  it("keeps current module membership and single-copy behavior without restoring outside links", ()=>{
    const g=complete();
    let counter=0;
    const mint=(k:string)=>`copy-${k}-${++counter}`;
    const inner=duplicateBlueprintEditorSelection(g,["a","b"],"cluster",mint);
    expect(inner.graph.clusters?.[0]?.nodeIds).toEqual(["a","b",...inner.copiedIds]);
    expect(inner.graph.wires.slice(g.wires.length)).toEqual([wire("copy-wire-3","copy-node-1","copy-node-2")]);
    const single=duplicateBlueprintEditorSelection(g,["source"],null,mint);
    expect(single.copiedIds).toEqual(["copy-node-4"]);
    expect(single.graph.wires).toBe(g.wires);
    expect(single.graph.clusters).toBe(g.clusters);
    const module=duplicateBlueprintEditorSelection(g,["cluster"],null,mint);
    expect(module.graph.wires.slice(g.wires.length)).toEqual([wire("copy-wire-8","copy-node-5","copy-node-6")]);
    const clusters=module.graph.clusters??[];
    expect(clusters[clusters.length-1]?.ports.map(({direction,pinId})=>[direction,pinId])).toEqual(
      g.clusters?.[0]?.ports.map(({direction,pinId})=>[direction,pinId]),
    );
  });
});
