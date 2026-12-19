import {expect,it} from "vitest";
import {parseGhxString} from "../core/blueprint/ghImport";
import {bv,sv,vecPin} from "../core/blueprint/catalog";
import {exactBlueprintPreviewRequestV2} from "../core/blueprint/exactBlueprintPreviewV2";

const id=(n:number)=>String(n).repeat(8)+"-2222-3333-4444-555555555555";
const item=(k:string,v:string)=>`<Item name="${k}">${v}</Item>`;
const obj=(n:number,name:string,body:string)=>`<Object><Container>${item("InstanceGuid",id(n))}${item("Name",name)}${body}</Container></Object>`;
const src=(name:string,n:number)=>`<Inputs><Param name="${name}">${item("Source",id(n))}</Param></Inputs>`;
const out=(name:string)=>`<Outputs><Param name="${name}"/></Outputs>`;
function fixture(body:string, viaMove=false){
  const mid=viaMove?obj(2,"Move",src("Geometry",1)+out("Geometry")):"";
  const end=obj(3,"Extrude",src("Curve",viaMove?2:1)+item("Height","3")+out("Geometry"));
  return parseGhxString(`<Archive><DefinitionObjects>${body}${mid}${end}</DefinitionObjects></Archive>`);
}

it("keeps missing Curve parameters empty instead of substituting a sample profile",()=>{
  for (const data of ["",item("ReferenceID",id(9))]){
    const {graph,warnings}=fixture(obj(1,"Curve",data));
    const profile=graph.nodes.find(n=>n.id===id(1));
    expect(profile?.kind).toBe("curve.polyline");
    expect(profile?.params.points_json).toEqual(sv("[]"));
    expect(graph.wires).toEqual(expect.arrayContaining([expect.objectContaining({
      from_node:id(1),from_pin:"curve",to_node:id(3),to_pin:"curve",
    })]));
    expect(warnings.some(w=>w.includes(id(1))&&w.includes("Rhino"))).toBe(true);
  }
});

it("keeps explicit 3D points and both real Curve → Move → Extrude wires",()=>{
  const points="[[0,0,7],[4,0,7],[4,2,7],[0,2,7]]";
  const {graph,warnings}=fixture(obj(1,"Curve",item("points_json",points)+item("Closed","true")),true);
  expect(warnings.some(w=>w.includes("incompatible pin types"))).toBe(false);
  expect(graph.wires).toEqual(expect.arrayContaining([
    expect.objectContaining({from_node:id(1),from_pin:"curve",to_node:id(2),to_pin:"geometry"}),
    expect.objectContaining({from_node:id(2),from_pin:"geometry",to_node:id(3),to_pin:"curve"}),
  ]));
  const curve=graph.nodes.find(n=>n.id===id(1))!;
  expect(curve.params.points_json).toEqual(sv(points));
  expect(curve.params.closed).toEqual(bv(true));
  expect(graph.nodes.find(n=>n.id===id(3))?.params.direction).toEqual(vecPin(0,0,3));
  // Retain the exact three-node replay fixture. The host, not this planner,
  // decides if a curve-valued Move can satisfy the Extrude profile input.
  const plan=exactBlueprintPreviewRequestV2(graph,kind=>kind==="solid.extrude"?["geometry"]:[],.001,kind=>kind==="output.viewport");
  expect(plan).toMatchObject({ok:true,value:{outputs:[{node:id(3),port:"geometry"}]}});
  if(!plan.ok) throw Error(plan.error.message);
  expect(plan.value.graph).toBe(graph);
});

it("does not admit a generic solid as an Extrude profile",()=>{
  const {warnings}=fixture(obj(1,"Box",out("Geometry")));
  expect(warnings.some(w=>w.includes("incompatible pin types"))).toBe(true);
});

it("places the synthetic BeginBuild left of source nodes, even near or beyond x=0",()=>{
  for (const bounds of ["",item("Bounds","-180,23,248,150")]){
    const {graph}=fixture(obj(1,"Curve",bounds));
    const event=graph.nodes.find(n=>n.kind==="event.on_build")!;
    const curve=graph.nodes.find(n=>n.id===id(1))!;
    expect(curve.position).toEqual(bounds?[-180,23]:[48,36]);
    expect(event.position[0]+248).toBeLessThan(curve.position[0]);
  }
});
