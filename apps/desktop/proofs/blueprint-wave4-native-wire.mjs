// Run against actual matching wasm-bindgen files, not a substitute evaluator.
// Usage: node ... <prism.js> <prism_bg.wasm> [receipts.json]
import fs from "node:fs";
import path from "node:path";
import {pathToFileURL} from "node:url";
import assert from "node:assert/strict";
const [, , glue, wasm, output]=process.argv;
if(!glue||!wasm)throw Error("Provide matching native WASM glue and binary.");
const kernel=await import(pathToFileURL(path.resolve(glue)).href);
kernel.initSync({module:fs.readFileSync(wasm)});
const catalogue=JSON.parse(kernel.exact_blueprint_body_ports_v2());
assert(catalogue["list.array_2d"].includes("list"));
const f=value=>({kind:"Float",value}),i=value=>({kind:"Int",value}),b=value=>({kind:"Bool",value});
const p=(x,y,z)=>({kind:"Vec3",value:{x,y,z}});
const n=(id,kind,params={})=>({id,kind,params,position:[0,0]});
const w=(from_node,from_pin,to_node,to_pin)=>({id:from_node+to_node+to_pin,from_node,from_pin,to_node,to_pin});
const g=(nodes,wires)=>({version:"1.0",name:"Native Wave4 wire witness",description:"Synthetic geometry only",nodes,wires});
const cases=[];
function run(name,graph,pins){
  const outputs=pins.map(([node,port],i)=>({node,port,body:"blueprint-preview:"+(i+1)}));
  const reply=JSON.parse(kernel.evaluate_exact_blueprint_v2(JSON.stringify({graph,outputs,chordTolerance:.001})));
  cases.push({name,graph,outputs,reply});
  console.log(JSON.stringify({name,ok:reply.ok,partial:reply.partial??false,
    views:reply.views?.map(r=>({id:r.entityId,kind:r.display.kind,status:r.display.status,positions:r.display.positions?.length})),
    groups:reply.groups,diagnostics:reply.diagnostics,error:reply.error}));
  return reply;
}
function check(r,viewKinds,diagnostics){
  assert.equal(r.ok,true);
  assert.deepEqual(r.views.map(v=>v.display.kind).sort(),[...viewKinds].sort());
  assert.deepEqual((r.diagnostics??[]).map(d=>d.node).sort(),[...diagnostics].sort());
}
// Preserve actual old saved Rotate/Scale graph topology. The reports capture
// the changed native receipts before historical TS expectations are revised.
function profile(kind,params){
  return g([n("event","event.on_build"),n("rect","curve.rectangle",{width:f(4),depth:f(2),center:p(0,0,0)}),
    n("rot",kind,params),n("wall","solid.extrude",{direction:p(0,0,3),cap:b(true)}),
    n("vp","output.viewport",{name:{kind:"String",value:"Result"}}),n("cp","output.curve_preview")],
    [["event","exec","vp","exec"],["event","exec","cp","exec"],["rect","curve","rot","geometry"],
     ["rot","geometry","wall","curve"],["rot","geometry","cp","curve"],["wall","geometry","vp","geometry"]].map(q=>w(...q)));
}
for(const mode of ["axis","z","mesh"]){
  const graph=profile(mode==="z"?"transform.rotate_z":"transform.rotate_axis",mode==="z"?
    {center:p(1,2,0),angle_deg:f(90)}:{origin:p(1,2,0),axis:p(0,0,2),angle_deg:f(90)});
  if(mode==="mesh"){graph.nodes[1].kind="solid.box";graph.wires[2].from_pin="geometry";}
  const r=run("rotate-"+mode,graph,[["rot","geometry"],["wall","geometry"]]);
  if(mode==="mesh")check(r,["body"],["wall"]);else check(r,["body","curve"],[]);
}
for(const [mode,factor,kind] of [
  ["uniform vector",p(2,2,2),"transform.scale"],["uniform scalar",f(2),"transform.scale"],
  ["non-uniform rectangle",p(2,2,1),"transform.scale"],["collapsed",p(0,0,0),"transform.scale"],
  ["twisted",p(1,1,1),"transform.twist"],["elevated polyline",p(2,3,1),"transform.scale"],
  ["collapsed elevated polyline",p(2,0,1),"transform.scale"],["non-uniform circle",p(2,3,1),"transform.scale"],
]){
  const graph=profile(kind,{center:p(1,2,0),factor});
  graph.nodes[2].id="s";
  for(const wire of graph.wires){if(wire.from_node==="rot")wire.from_node="s";if(wire.to_node==="rot")wire.to_node="s";}
  if(mode.includes("polyline")){graph.nodes[1].kind="curve.polyline";graph.nodes[1].params={
    points_json:{kind:"String",value:"[[-2,-1,7],[2,-1,7],[2,1,7],[-2,1,7]]"},closed:b(true),
  };}
  if(mode.includes("circle")){graph.nodes[1].kind="curve.circle";graph.nodes[1].params={radius:f(2)};}
  const r=run("scale-"+mode,graph,[["s","geometry"],["wall","geometry"]]);
  if(mode.startsWith("collapsed")||mode==="twisted")check(r,[],["s","wall"]);
  else if(mode==="non-uniform circle")check(r,["curve"],["wall"]);
  else check(r,["body","curve"],[]);
}
for(const merge of [false,true]){
 for(const [nx,ny,step] of [[2,1,[3.6,.15,3.2]],[6,2,[3.6,.15,3.2]],[6,4,[3.6,.15,3.2]],[0,4,[3.6,.15,3.2]],[2,3,[0,0,0]]]){
  const graph=g([n("box","solid.box",{width:f(2),depth:f(1),height:f(3),center:p(.15,.23,.75)}),
    n("toggle","input.bool_toggle",{value:b(merge)}),n("array","list.array_2d",{count_x:i(nx),count_y:i(ny),
      step_x:f(step[0]),step_y:f(step[1]),step_z:f(step[2]),merge:b(!merge)}),n("line","curve.line")],
    [w("box","geometry","array","geometry"),w("toggle","value","array","merge")]);
  const r=run(`array-${merge}-${nx}x${ny}-${step[0]}`,graph,[["array","geometry"],["array","list"],["line","curve"]]);
  check(r,[...Array(nx*ny).fill("body"),"curve"],[]);
  const [a,l]=r.groups;
  if(merge){assert.deepEqual(a.aliases,["geometry","list"]);assert.equal(l.aliasOf,a.body);assert.equal(a.members.length,nx*ny);}
  else {assert.equal(a.members.length,0);assert.equal(l.members.length,nx*ny);assert(l.aliases===undefined);}
 }
}
if(output)fs.writeFileSync(output,JSON.stringify(cases,null,2));
console.log(JSON.stringify({cases:cases.length,allVerified:true}));
