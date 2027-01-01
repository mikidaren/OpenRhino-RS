import {expect,it} from "vitest";
import {parseGhxString} from "./ghImport";
const id=(n:number)=>`75c3ef5a-6b7d-4f44-9ad0-${String(n).padStart(12,"0")}`;
const item=(name:string,value:string)=>`<Item name="${name}">${value}</Item>`;
const object=(n:number,name:string,inputs:string,outputs:string,component?:string)=>`<Object type="${name}">${item("InstanceGuid",id(n))}${item("Name",name)}${component?item("GUID",component):""}<Inputs>${inputs}</Inputs><Outputs>${outputs}</Outputs></Object>`;
const port=(n:number,name:string,nick:string,source?:number)=>`<Param name="${name}" NickName="${nick}" InstanceGuid="${id(n)}">${source===undefined?"":item("Source",id(source))}</Param>`;
const archive=(body:string)=>`<Archive><DefinitionObjects>${body}</DefinitionObjects></Archive>`;
it("maps serialized Curve/C Length without confusing an existing list length",()=>{
  const r=parseGhxString(archive(
    object(1,"Line",port(11,"Start","A")+port(12,"End","B"),port(13,"Line","L"))+
    object(2,"Length",port(21,"Curve","C",13),port(22,"Length","L"))+
    object(3,"Length",port(31,"List","L"),port(32,"Length","L"))+
    object(4,"List Length",port(41,"List","L"),port(42,"Length","L"),"1817fd29-20ae-4503-b542-f0fb651e67d7")+
    object(5,"Addition",port(51,"A","A",22)+port(52,"B","B"),port(53,"Result","R"))
  ));
  const kind=(n:number)=>r.graph.nodes.find(x=>x.id===id(n))?.kind;
  expect(kind(2)).toBe("curve.length");expect(kind(3)).toBe("list.length");expect(kind(4)).toBe("list.length");
  expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(1),from_pin:"curve",to_node:id(2),to_pin:"curve"}));
  expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(2),from_pin:"length",to_node:id(5),to_pin:"a"}));
});
it("keeps the established Area node and its A/C output identities",()=>{
 const r=parseGhxString(archive(
   object(1,"Rectangle",port(11,"Width","W")+port(12,"Depth","D"),port(13,"Rectangle","R"))+
   object(2,"Area",port(21,"Curve","C",13),port(22,"A","A")+port(23,"C","C"))+
   object(3,"Addition",port(31,"A","A",22)+port(32,"B","B"),port(33,"Result","R"))+
   object(4,"Box",port(41,"Center","C",23)+port(42,"Width","W"),port(43,"Box","B"))
 ));
 expect(r.graph.nodes.find(x=>x.id===id(2))?.kind).toBe("math.section_props_2d");
 expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(1),from_pin:"curve",to_node:id(2),to_pin:"curve"}));
 expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(2),from_pin:"area",to_node:id(3),to_pin:"a"}));
 expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(2),from_pin:"centroid",to_node:id(4),to_pin:"center"}));
});
