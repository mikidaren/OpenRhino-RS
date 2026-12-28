import {expect,it} from "vitest";
import {planExactLayerIsolationV2,planExactLayerReleaseV2} from "./exactNativeLayerIsolationV2";
import type {ExactDocumentGraphV2} from "./exactDocumentEditV2";
const layers=[{id:"building",parent:null,visible:true},{id:"walls",parent:"building",visible:true},
  {id:"slabs",parent:"building",visible:true},{id:"hidden",parent:"building",visible:false},{id:"other",parent:null,visible:true}];
const graph={layers,objects:[{entityId:"wall",layer:"walls",owner:{kind:"model"}},{entityId:"slab",layer:"slabs",owner:{kind:"model"}}],instances:[]} as unknown as ExactDocumentGraphV2;
it("isolates native selected layers and ancestors, restores only its own visibility changes",()=>{
  const plan=planExactLayerIsolationV2(graph,["wall"])!;
  expect(plan).toEqual({owned:["slabs","other"],changes:[{kind:"set_visibility",id:"slabs",visible:false},{kind:"set_visibility",id:"other",visible:false}]});
  const isolated={...graph,layers:graph.layers.map(l=>plan.owned.includes(l.id)?{...l,visible:false}:l)};
  expect(planExactLayerReleaseV2(isolated,plan.owned)).toEqual([{kind:"set_visibility",id:"slabs",visible:true},{kind:"set_visibility",id:"other",visible:true}]);
  expect(planExactLayerIsolationV2(isolated,["wall"],plan.owned)!.changes).toEqual([]);
});
it("retargets an active isolation without disclosing an independently hidden layer",()=>{
  const first=planExactLayerIsolationV2(graph,["wall"])!;
  const isolated={...graph,layers:graph.layers.map(l=>first.owned.includes(l.id)?{...l,visible:false}:l)};
  const next=planExactLayerIsolationV2(isolated,["slab"],first.owned)!;
  expect(next.owned).toEqual(["walls","other"]);
  expect(next.changes).toEqual([{kind:"set_visibility",id:"walls",visible:false},{kind:"set_visibility",id:"slabs",visible:true}]);
});
