import type { BlueprintGraph, PinValue } from "../../types/blueprint";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { describe, expect, it } from "vitest";
import { archiveEntries, archiveLabel, type ArchiveNode } from "./ghListItemArchive";
import {
  GH_ROTATE3D_GUID, ROTATE3D_MISSING_SOURCE, readStockRotate3DArchive, inspectStockRotate3D,
  rotate3dPin, rotate3dDegrees, stockRotate3DXml,
} from "./ghStockRotate3DArchive";
const i=(name:string,text:string,type="10"):ArchiveNode=>({tag:"Item",attrs:{name,type},children:[],text});
const c=(name:string,children:ArchiveNode[],index?:number):ArchiveNode=>(
  {tag:"chunk",attrs:{name,...(index===undefined?{}:{index:String(index)})},children,text:""});
const branch=(path:string,index:number,values:ArchiveNode[])=>c("Branch",[i("Count",String(values.length),"3"),i("Path",path),
  ...values.map((p,j)=>c("Item",[p],j))],index);
const data=(...branches:ArchiveNode[])=>c("PersistentData",[i("Count",String(branches.length),"3"),...branches]);
const one=(n:ArchiveNode)=>data(branch("{0}",0,[n]));
const labelsIn=["Geometry","Angle","Center","Axis"], labelsOut=["Geometry","Transform"];
const source="e1471f01-69b2-42d6-8c78-9f0d969c0f1e";
const replacement="5a3bfd80-af55-4808-9d16-7cd707e5cace";
const original="b0fe264a-1f62-4f99-a342-13be6f909637";
const fields=(name:string,nick:string)=>[i("Name",name),i("NickName",nick),i("InstanceGuid","original-"+nick,"9")];
const stock=(angle:ArchiveNode[],center:ArchiveNode[],axis:ArchiveNode[],nested=false)=>{
  const ports=[...labelsIn.map((name,slot)=>c(nested?"InputParam":"param_input",
    [...fields(name,"GACX"[slot]),...[[],angle,center,axis][slot]],slot)),
    ...labelsOut.map((name,slot)=>c(nested?"OutputParam":"param_output",fields(name,"GX"[slot]),slot))];
  return c("Object",[i("GUID",GH_ROTATE3D_GUID,"9"),i("Name","Rotate 3D"),c("Container",[
    i("InstanceGuid",original,"9"),i("Name","Rotate 3D"),i("NickName","Rotate"),
    ...(nested?[c("ParameterData",ports)]:ports),
  ])]);
};
const label=(node:ArchiveNode,key:string)=>archiveEntries(node).find(x=>archiveLabel(x)===key)?.text;

describe("stock Rotate 3D archive and angle units",()=>{
  it("distinguishes real signed radians, explicit degrees, and signed zero without double conversion",()=>{
    const build=(raw:string,degrees:string)=>inspectStockRotate3D(stock([i("UseDegrees",degrees,"1"),
      one(i("number",raw,"6"))],[],[]))!;
    const quarter=build(String(Math.PI/2),"False");
    expect(quarter.angle).toEqual({unit:"radians",value:Math.PI/2});
    expect(rotate3dDegrees(quarter.angle!.value,quarter.angle!.unit)).toBe(90);
    const degree=build("-60","True");
    expect(degree.angle).toEqual({unit:"degrees",value:-60});
    expect(rotate3dDegrees(degree.angle!.value,degree.angle!.unit)).toBe(-60);
    expect(rotate3dDegrees(-Math.PI/3,"radians")).toBe(-59.99999999999999);
    expect(rotate3dDegrees(-0,"radians")).toBe(-0);
    expect(rotate3dDegrees(Infinity,"degrees")).toBeUndefined();
  });

  it("reads non-origin Center as Point and oblique Axis as Vector, never swapping type names",()=>{
    const arc=inspectStockRotate3D(stock([],[one(i("Coordinate","3,-4,2","51"))],[one(i("vector","1,2,3","51"))],true))!;
    expect(arc.canonical).toBe(true);
    expect(arc.center).toEqual({x:3,y:-4,z:2});
    expect(arc.axis).toEqual({x:1,y:2,z:3});
    const wrong=inspectStockRotate3D(stock([],[one(i("vector","3,-4,2","51"))],[one(i("Coordinate","1,2,3","51"))]))!;
    expect(wrong.center).toBeUndefined();
    expect(wrong.axis).toBeUndefined();
    expect(wrong.angle).toBeUndefined();
  });

  it("retains original separate G Geometry and X Transform addresses and only current live input joints",()=>{
    const arc=inspectStockRotate3D(stock([i("UseDegrees","False","1"),i("Source",source,"9"),i("Mapping","2","3"),
      one(i("number",String(Math.PI/2),"6"))],[i("Mapping","2","3"),one(i("Coordinate","0,0,0","51"))],
      [one(i("vector","0,0,1","51"))]))!;
    expect(arc.canonical).toBe(true);
    expect(label(arc.outputs.get("geometry")!,"Name")).toBe("Geometry");
    expect(label(arc.outputs.get("transform")!,"Name")).toBe("Transform");
    expect(rotate3dPin(1,"out")).toBe("transform");
    const xml=stockRotate3DXml(arc,0,original,[3,7],(pin,dir)=>`${dir}-${pin}`,
      pin=>pin==="angle"?[replacement]:[],new Set(["center"]));
    expect(xml).not.toContain(source);
    expect(xml).toContain(replacement);
    expect(xml).toContain(">out-geometry<");
    expect(xml).toContain(">out-transform<");
    expect(xml.match(/name="Mapping"[^>]*>2</g)).toHaveLength(2);
    expect(xml).toContain("1.5707963267948966");
    expect(xml).toContain(ROTATE3D_MISSING_SOURCE);
  });

  it("honors stale-missing context only while the same current source set is still visible",()=>{
    const raw=stock([i("UseDegrees","False","1"),i("Source",source,"9")],[],[]);
    const container=archiveEntries(raw).find(n=>archiveLabel(n)==="Container")!;
    container.children.push(i(ROTATE3D_MISSING_SOURCE,JSON.stringify({angle:[source],center:[]})));
    const open=inspectStockRotate3D(raw)!;
    expect([...open.missing]).toEqual(["angle","center"]);
    const angle=open.inputs.get("angle")!;
    angle.children.find(n=>archiveLabel(n)==="Source")!.text=replacement;
    expect([...inspectStockRotate3D(raw)!.missing]).toEqual(["center"]);
  });

  it("does not coerce authored angle tree to its first number or inject a default origin/axis",()=>{
    const raw=stock([i("UseDegrees","False","1"),data(branch("{2;4}",0,[i("number","1","6"),i("number","2","6")]),
      branch("{3}",1,[]),branch("{7;1}",2,[i("number","4","6"),i("number","4","6")]))],[],[]);
    const arc=readStockRotate3DArchive({kind:"String",value:JSON.stringify(raw)})!;
    expect(arc.angleUnit).toBe("radians");
    expect(arc.angle).toBeUndefined();
    expect(arc.center).toBeUndefined();
    expect(arc.axis).toBeUndefined();
    const xml=stockRotate3DXml(arc,2,original,[0,0],(pin,dir)=>`${dir}-${pin}`,()=>[],new Set());
    for(const path of ["{2;4}","{3}","{7;1}"])expect(xml).toContain(path);
    expect(xml.match(/name="number"[^>]*>4</g)).toHaveLength(2);
    expect(xml).not.toContain('name="Coordinate"');
    expect(xml).not.toContain('name="vector"');
  });
});

const F=(value:number):PinValue=>({kind:"Float",value});
const V=([x,y,z]:number[]):PinValue=>({kind:"Vec3",value:{x,y,z}});
function demo(rad:boolean, transform=false, list=false):BlueprintGraph {
  const archive=stock([i("UseDegrees",rad?"False":"True","1"),one(i("number",rad?String(Math.PI/2):"90","6"))],
    [one(i("Coordinate","3,-4,2","51"))],[one(i("vector","1,2,3","51"))]);
  const graph:BlueprintGraph={version:"1",name:"Rotate 3D",description:"",nodes:[
    {id:"raw",kind:"gh.unmapped",params:{gh_stock_rotate3d_original:{kind:"String",value:JSON.stringify(archive)}},position:[0,0]},
    {id:"ball",kind:"solid.sphere",params:{center:V([1.5,3,-2.5]),radius:F(.375)},position:[0,0]},
    {id:"angle",kind:list?"input.float_list":"input.float_literal",
      params:list?{values:{kind:"FloatList",value:[-1,0,1,1]}}:{value:F(rad?Math.PI/2:90)},position:[0,0]},
  ],wires:[
    {id:"g",from_node:"ball",from_pin:"geometry",to_node:"raw",to_pin:"geometry"},
    {id:"a",from_node:"angle",from_pin:list?"values":"value",to_node:"raw",to_pin:"angle"},
  ]};
  if(transform){
    graph.nodes.push({id:"sink",kind:"gh.unmapped",params:{},position:[0,0]});
    graph.wires.push({id:"t",from_node:"raw",from_pin:"transform",to_node:"sink",to_pin:"matrix"});
  }
  return graph;
}
const cold=(g:BlueprintGraph)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
const rotateOwner=(g:BlueprintGraph)=>g.nodes.find(n=>n.params.gh_stock_rotate3d_original)!;

describe("registered stock Rotate 3D",()=>{
  it("proves live radians and degrees, keeping exact oblique axis and non-origin center through two cycles",()=>{
    for(const radians of [true,false]){
      const g=cold(cold(demo(radians)));
      const owner=rotateOwner(g);
      expect(owner.kind).toBe("transform.rotate_axis");
      expect(owner.params.origin).toEqual(V([3,-4,2]));
      expect(owner.params.axis).toEqual(V([1,2,3]));
      expect(g.nodes.filter(n=>n.kind==="math.mul")).toHaveLength(radians?1:0);
      const angle=g.wires.find(w=>w.to_node===owner.id&&w.to_pin==="angle_deg")!;
      expect(g.nodes.find(n=>n.id===angle.from_node)?.kind).toBe(radians?"math.mul":"input.float_literal");
      expect(exportBlueprintToGhx(g).xml).toContain(GH_ROTATE3D_GUID);
    }
  });

  it("does not fold a user-edited conversion helper back into a false stock radians entry",()=>{
    const g=cold(demo(true)), scale=g.nodes.find(n=>n.kind==="math.mul")!;
    scale.params.b=F(10);
    expect(exportBlueprintToGhx(g).xml).not.toContain(GH_ROTATE3D_GUID);
  });

  it("keeps an unresolved angle missing during unrelated geometry edits, but accepts a real repaired angle",()=>{
    const base=demo(true);
    const raw=rotateOwner(base);
    const stored=raw.params.gh_stock_rotate3d_original;
    if(stored.kind!=="String")throw new Error("fixture");
    const archive=inspectStockRotate3D(JSON.parse(stored.value))!;
    const angle=archive.inputs.get("angle")!;
    angle.children.push(i("Source",source,"9"),i("SourceCount","1","3"));
    // Start from authored archive-level import so the absent GUID is a genuine
    // missing reference, not a user-deleted current edge.
    const fixture=stockRotate3DXml(archive,0,original,[0,0],addr=>addr,
      pin=>pin==="angle"?[source]:[],new Set());
    const p=parseGhxString(`<Archive><chunk name="DefinitionObjects">${fixture}</chunk></Archive>`).graph;
    const missing=rotateOwner(p);
    p.nodes.push({id:"replacement-ball",kind:"solid.sphere",params:{radius:F(1)},position:[0,0]});
    p.wires.push({id:"g",from_node:"replacement-ball",from_pin:"geometry",to_node:missing.id,to_pin:"geometry"});
    const old=cold(cold(p)), stillMissing=rotateOwner(old);
    expect(stillMissing.kind).toBe("gh.unmapped");
    expect(readStockRotate3DArchive(stillMissing.params.gh_stock_rotate3d_original)?.missing.has("angle")).toBe(true);
    old.nodes.push({id:"new-angle",kind:"input.float_literal",params:{value:F(-1)},position:[0,0]});
    old.wires.push({id:"fix",from_node:"new-angle",from_pin:"value",to_node:stillMissing.id,to_pin:"angle"});
    expect(rotateOwner(cold(cold(old))).kind).toBe("transform.rotate_axis");
  });

  it("preserves an explicitly used Transform output and list input, and recovers on actual repairs",()=>{
    const blocked=cold(cold(demo(true,true,true)));
    const owner=rotateOwner(blocked);
    expect(owner.kind).toBe("gh.unmapped");
    expect(blocked.wires.find(w=>w.from_node===owner.id)?.from_pin).toBe("transform");
    const list=blocked.nodes.find(n=>n.kind==="input.float_list")!;
    expect(list.params.values).toEqual({kind:"FloatList",value:[-1,0,1,1]});
    blocked.nodes.push({id:"new-angle",kind:"input.float_literal",params:{value:F(-Math.PI/3)},position:[0,0]});
    blocked.wires=blocked.wires.filter(w=>w.from_node!==owner.id&&w.from_node!==list.id);
    blocked.wires.push({id:"repaired",from_node:"new-angle",from_pin:"value",to_node:owner.id,to_pin:"angle"});
    expect(rotateOwner(cold(cold(blocked))).kind).toBe("transform.rotate_axis");
  });
});
