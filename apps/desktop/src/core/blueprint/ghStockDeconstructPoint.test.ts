import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { describe, expect, it } from "vitest";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";
import {
  GH_DECONSTRUCT_POINT_GUID, DECONSTRUCT_POINT_MISSING, inspectStockDeconstructPoint,
  readStockDeconstructPoint, deconstructPointPin, stockDeconstructPointXml,
} from "./ghStockDeconstructPoint";
const item=(name:string,text:string,type="10"):ArchiveNode=>({tag:"item",attrs:{name,type},text,children:[]});
const chunk=(name:string,children:ArchiveNode[],index?:number):ArchiveNode=>({tag:"chunk",attrs:{name,...(index===undefined?{}:{index:String(index)})},text:"",children});
const instance="275cc2ef-5fc6-4bb1-8d9c-ffa1039ca66f";
const input="8a998ba8-a7f3-4b98-9ea0-d4b9778f221a";
const editedSource="d102fc37-1353-4f32-9f7e-43daff3ecf82";
const fields=(name:string,kind:string,nickname:string)=>[item("Name",name),item("NickName",nickname),item("InstanceGuid",kind,"9")];
const portNames=["X component","Y component","Z component"];
const pGuid=(pin:string,direction:string)=>`${direction}-${pin}`;
const branch=(path:string,n:number,values:string[])=>chunk("Branch",[item("Count",String(values.length),"3"),item("Path",path),...values.map((v,j)=>chunk("Item",[item("Coordinate",v,"51")],j))],n);
const data=(...branches:ArchiveNode[])=>chunk("PersistentData",[item("Count",String(branches.length),"3"),...branches]);
const stock=(point:ArchiveNode[],nested=false)=>{
  const ports=[chunk(nested?"InputParam":"param_input",[...fields("Point","point","P"),...point],0),
    ...portNames.map((name,i)=>chunk(nested?"OutputParam":"param_output",fields(name,`original-${i}`,"XYZ"[i]),i))];
  return chunk("Object",[item("GUID",GH_DECONSTRUCT_POINT_GUID,"9"),item("Name","Deconstruct Point"),
    chunk("Container",[item("InstanceGuid",instance,"9"),item("Name","Deconstruct Point"),item("NickName","DePt"),...(nested?[chunk("ParameterData",ports)]:ports)])]);
};
const get=(node:ArchiveNode,k:string)=>archiveEntries(node).find(child=>archiveLabel(child)===k)?.text;

describe("stock Deconstruct Point helper",()=>{
  it("keeps one complete editable Point and three distinct ordered output ports",()=>{
    const raw=stock([data(branch("{7;1}",0,["3.5,-4.25,2.75"]))]);
    const a=inspectStockDeconstructPoint(raw)!;
    expect(a.canonical).toBe(true);
    expect(a.literal).toEqual({x:3.5,y:-4.25,z:2.75});
    expect(a.outputs.map(n=>get(n,"Name"))).toEqual(portNames);
    const xml=stockDeconstructPointXml(a,0,instance,[4,5],pGuid,()=>[],false,{x:-6,y:-0,z:0.25});
    expect(xml).toContain(GH_DECONSTRUCT_POINT_GUID);
    expect(xml).toContain("{7;1}");
    expect(xml).toContain("<X>-6</X><Y>-0</Y><Z>0.25</Z>");
    for(const id of ["in-vec","out-x","out-y","out-z"]) expect(xml).toContain(`>${id}<`);
    expect(deconstructPointPin(3,"out")).toBe("out_3");
    expect(a.literal?.y).toBe(-4.25);
  });

  it("keeps genuine unknown live relations, rewrites current P only and never resurrects a removed Source",()=>{
    const raw=stock([item("SourceCount","1","3"),item("Source",input,"9")],true);
    const a=readStockDeconstructPoint({kind:"String",value:JSON.stringify(raw)})!;
    expect(a.canonical).toBe(true);
    expect(a.literal).toBeUndefined();
    expect(a.sources).toEqual([input]);
    const withWire=stockDeconstructPointXml(a,1,instance,[0,0],pGuid,pin=>pin==="vec"?[editedSource]:[],false);
    expect(withWire).toContain(editedSource);
    expect(withWire).not.toContain(input);
    expect(withWire).not.toContain("Coordinate");
    const deleted=stockDeconstructPointXml(a,1,instance,[0,0],pGuid,()=>[],false);
    expect(deleted).not.toContain(input);
    expect(deleted).not.toContain(editedSource);
    expect(deleted).not.toContain(DECONSTRUCT_POINT_MISSING);
    expect(stockDeconstructPointXml(a,1,instance,[0,0],pGuid,()=>[],true)).toContain(DECONSTRUCT_POINT_MISSING);
  });

  it("keeps branches, exact typed coordinates, duplicate values and empty branch without projecting the first point",()=>{
    const raw=stock([data(branch("{2;4}",0,["3.5,-4.25,2.75","-6,0,0"]),branch("{3}",1,[]),branch("{7;1}",2,["0,-0.25,9","0,-0.25,9"]))]);
    const a=inspectStockDeconstructPoint(raw)!;
    expect(a.literal).toBeUndefined();
    const xml=stockDeconstructPointXml(a,3,instance,[0,0],pGuid,()=>[],false);
    expect(xml.match(/type_code="51"/g)).toHaveLength(4);
    expect(xml.match(/<X>0<\/X><Y>-0.25<\/Y><Z>9<\/Z>/g)).toHaveLength(2);
    for(const path of ["{2;4}","{3}","{7;1}"]) expect(xml).toContain(path);
  });
});

const pt="5c094f76-8dfc-4fca-a178-7b2c6d9dd9bc";
const pt2="0a3d158a-e5c5-4085-a36b-1f2fbe3d114e";
const ptStock=(id:string,...content:ArchiveNode[])=>chunk("Object",[
  item("GUID","fbac3e32-f100-4292-8692-77240a42fd1a","9"),item("Name","Point"),
  chunk("Container",[item("InstanceGuid",id,"9"),item("Name","Point"),...content]),
]);
const parse=(...records:ArchiveNode[])=>parseGhxString(
  `<Archive><chunk name="DefinitionObjects">${records.map(xmlChunk).join("")}</chunk></Archive>`).graph;
const cold=(graph:ReturnType<typeof parse>)=>parseGhxString(exportBlueprintToGhx(graph).xml).graph;
const find=(g:ReturnType<typeof parse>)=>g.nodes.find(n=>n.params.gh_stock_deconstruct_point_original)!;
const v=(x:number,y:number,z:number)=>({kind:"Vec3" as const,value:{x,y,z}});

describe("registered stock Deconstruct Point exchange",()=>{
  it("executes an authored literal and an ordinary live singleton Stock Point through cold export",()=>{
    const literal=parse(stock([data(branch("{7;1}",0,["3.5,-4.25,2.75"]))]));
    const label=find(literal);
    expect(label.kind).toBe("math.break_vec3");
    expect(label.params.vec).toEqual(v(3.5,-4.25,2.75));
    label.params.vec=v(-6,-0,.25);
    const round=cold(cold(literal));
    expect(find(round).params.vec).toEqual(v(-6,-0,.25));
    expect(exportBlueprintToGhx(round).xml).toContain("{7;1}");
    const linked=parse(ptStock(pt,data(branch("{0}",0,["-2,4.5,6"]))),
      stock([item("SourceCount","1","3"),item("Source",pt,"9")]));
    const opened=cold(cold(linked));
    const owner=find(opened);
    expect(owner.kind).toBe("math.break_vec3");
    expect(owner.params.vec).toBeUndefined();
    expect(opened.wires).toContainEqual(expect.objectContaining({from_pin:"vec",to_node:owner.id,to_pin:"vec"}));
  });

  it("keeps tree and multi-source inputs and lets an actual rewire reactivate the scalar path",()=>{
    const a=ptStock(pt,data(branch("{2;4}",0,["3.5,-4.25,2.75","0,0,0"]),branch("{3}",1,[]),branch("{7;1}",2,["1,2,3","1,2,3"])));
    const b=ptStock(pt2,data(branch("{0}",0,["3.5,-4.25,2.75"])));
    const g=parse(a,b,stock([item("SourceCount","2","3"),item("Source",pt,"9"),item("Source",pt2,"9"),
      data(branch("{0}",0,["8,9,10"]))]));
    const r=cold(cold(g)), opaque=find(r);
    expect(opaque.kind).toBe("gh.unmapped");
    expect(opaque.params.vec).toBeUndefined();
    expect(r.wires.filter(w=>w.to_node===opaque.id)).toHaveLength(2);
    expect(exportBlueprintToGhx(r).xml).toContain("{7;1}");
    r.wires=r.wires.filter(w=>w.from_node===r.nodes.find(n=>n.kind==="input.vec3")?.id);
    const recovered=cold(r);
    expect(find(recovered).kind).toBe("math.break_vec3");
    expect(recovered.wires).toHaveLength(1);
    recovered.wires=[];
    const unlinked=cold(recovered);
    expect(find(unlinked).params.vec).toEqual(v(8,9,10));
    expect(unlinked.wires).toHaveLength(0);
  });

  it("allows a real scalar wire to supersede dormant branched data without erasing the archive",()=>{
    const original=data(branch("{2;4}",0,["1,2,3","4,5,6"]),branch("{3}",1,[]));
    const g=parse(ptStock(pt,data(branch("{0}",0,["1.75,2.25,3.5"]))),
      stock([item("SourceCount","1","3"),item("Source",pt,"9"),original]));
    const r=cold(cold(g));
    expect(find(r).kind).toBe("math.break_vec3");
    expect(find(r).params.vec).toBeUndefined();
    expect(exportBlueprintToGhx(r).xml).toContain("{2;4}");
    r.wires=[];
    const detached=cold(r);
    expect(find(detached).kind).toBe("gh.unmapped");
    expect(find(detached).params.vec).toBeUndefined();
  });

  it("uses Construct Point with genuinely scalar axes but does not mistake its vectorized output for one point",()=>{
    const build = (list:boolean) => {
      const g=parse(stock([]));
      g.nodes.push({id:"point-maker",kind:"math.make_vec3",params:{
        x:{kind:"Float",value:2},y:{kind:"Float",value:3},z:{kind:"Float",value:4},
      },position:[0,0]});
      g.nodes.push(list ? {id:"xs",kind:"input.float_list",params:{values:{kind:"FloatList",value:[-4,-4,1]}},position:[0,0]}
        : {id:"xs",kind:"input.float_literal",params:{value:{kind:"Float",value:-4}},position:[0,0]});
      g.wires.push({id:"x",from_node:"xs",from_pin:list?"values":"value",to_node:"point-maker",to_pin:"x"},
        {id:"p",from_node:"point-maker",from_pin:"vec",to_node:find(g).id,to_pin:"vec"});
      return cold(cold(g));
    };
    const scalar=build(false);
    expect(find(scalar).kind).toBe("math.break_vec3");
    expect(scalar.wires).toHaveLength(2);
    const list=build(true);
    expect(find(list).kind).toBe("gh.unmapped");
    expect(list.wires).toHaveLength(2);
    expect(list.nodes.find(n=>n.kind==="input.float_list")?.params.values).toEqual({kind:"FloatList",value:[-4,-4,1]});
  });

  it("preserves actual missing vs a deleted live reference and never fabricates a Point",()=>{
    const bad=parse(stock([item("SourceCount","1","3"),item("Source",input,"9"),data(branch("{0}",0,["2,3,4"]))]));
    const reopened=cold(cold(bad)), n=find(reopened);
    expect(n.kind).toBe("gh.unmapped");
    expect(n.params.vec).toBeUndefined();
    expect(n.params.gh_stock_deconstruct_point_missing?.kind).toBe("String");
    expect(exportBlueprintToGhx(reopened).xml).not.toContain(input);
    const standalone=cold(cold(parse(stock([]))));
    expect(find(standalone).kind).toBe("gh.unmapped");
    expect(find(standalone).params.vec).toBeUndefined();
  });
});
