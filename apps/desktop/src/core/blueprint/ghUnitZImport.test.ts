import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";

const id = (n:number) => `26fed6ba-0938-47a8-8d1b-${n.toString(16).padStart(12,"0")}`;
const unitZ = "9103c240-a6a9-4223-9b42-dbd19bf38e2b";
const panel = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const slider = "57da07bd-ecab-415d-9d86-af36d7073abc";
const relay = "b6236720-8d88-4289-93c3-ac4c99f9b97b";
const item = (name:string,value:string|number) => `<item name="${name}">${value}</item>`;
const src = (number:number) => item("Source",id(number));
const port = (dir:"input"|"output",n:number,name:string,nick:string,rest="") =>
  `<chunk name="param_${dir}">${item("InstanceGuid",id(n))}${item("Name",name)}${item("NickName",nick)}${rest}</chunk>`;
const node = (n:number,guid:string,name:string,rest:string,nick=name) =>
  `<chunk name="Object">${item("GUID",guid)}<chunk name="Container">${item("InstanceGuid",id(n))}
    ${item("Name",name)}${item("NickName",nick)}${rest}</chunk></chunk>`;
const unit = (fields="",guid=unitZ) =>
  node(3,guid,"Unit Z",port("input",31,"Factor","F",fields)+port("output",32,"Unit vector","V"),"Z");
const radius = node(1,slider,"Number Slider",item("Value",1.25)+item("Minimum",0.5)+item("Maximum",3.5),"Radius");
const rise = node(2,slider,"Number Slider",item("Value",7)+item("Minimum",-12)+item("Maximum",20),"Rise");
const sphere = node(4,"dabc854d-f50e-408a-b001-d043c7de151d","Sphere",port("input",41,"Base","B")+port("input",42,"Radius","R",src(1))+port("output",43,"Sphere","S"));
const move = node(5,id(15),"Move",port("input",51,"Geometry","G",src(43))+port("input",52,"Motion","T",src(32))+port("output",53,"Geometry","G"));
const glob = (source:number,target:number) => `<Wire From="${id(source)}" To="${id(target)}" FromIndex="0" ToIndex="0"/>`;
const tree = (values:readonly (string|number)[]) => `<chunk name="PersistentData">${item("Count",1)}
  <chunk name="Branch">${item("Path","{2;3}")}${item("Count",values.length)}
  ${values.map(value => `<chunk name="Item">${item("number",value)}</chunk>`).join("")}</chunk></chunk>`;
const load = (body:string,wires="") => parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk>${wires}</Archive>`);
const obj = (r:ReturnType<typeof load>,n:number) => r.graph.nodes.find(spec => spec.id===id(n));
const wires = (r:ReturnType<typeof load>) => r.graph.wires.map(w=>[w.from_node,w.from_pin,w.to_node,w.to_pin]);

describe("stock Grasshopper Unit Z", () => {
  it.each([
    ["serialized default", "", 1],
    ["positive factor", tree([7]), 7],
    ["negative fraction", tree([-2.75]), -2.75],
    ["zero factor", tree([0]), 0],
    ["scientific number", tree(["+3.2e-1"]), 0.32],
  ])("keeps the %s on the genuine vector Z-axis, not its X socket", (_,input,value) => {
    const imported=load(radius+sphere+unit(input)+move);
    expect(obj(imported,3)?.kind).toBe("math.make_vec3");
    expect(obj(imported,3)?.params).toEqual({z:{kind:"Float",value}});
    expect(wires(imported)).toContainEqual([id(3),"vec",id(5),"offset"]);
    expect(imported.warnings).toEqual([]);
  });

  it.each(["native Source", "relayed Source", "explicit port GUID", "explicit component port"])
  ("wires the live Factor through %s without losing the authored fallback", shape => {
    const throughRelay=shape==="relayed Source";
    const routed = throughRelay ? node(6,relay,"Relay",src(2)+item("Bounds","300,30,24,18"),"Rise route") : "";
    const explicit=shape.startsWith("explicit");
    const imported=load(radius+rise+routed+sphere+unit((explicit?"":src(throughRelay?6:2))+tree([1]))+move,
      explicit ? glob(2,shape==="explicit port GUID"?31:3) : "");
    expect(wires(imported)).toContainEqual([id(2),"value",id(3),"z"]);
    expect(wires(imported)).toContainEqual([id(3),"vec",id(5),"offset"]);
    expect(obj(imported,3)?.params.z).toEqual({kind:"Float",value:1});
    expect(imported.commentGroups).toHaveLength(throughRelay?1:0);
    expect(imported.warnings).toEqual([]);
  });

  it("lets a genuine live factor supersede inactive multi-value defaults without losing their data", () => {
    const imported=load(rise+unit(src(2)+tree([2,9])));
    expect(obj(imported,3)?.kind).toBe("math.make_vec3");
    expect(wires(imported)).toContainEqual([id(2),"value",id(3),"z"]);
    expect(obj(imported,3)?.params.z).toBeUndefined();
    expect(obj(imported,3)?.params.gh_factor_persistent).toMatchObject({kind:"String",value:expect.stringContaining("{2;3}")});
    expect(imported.unmappedCount).toBe(0);
  });

  it("retains an active factor list instead of using its first item or a fake unit", () => {
    const imported=load(radius+sphere+unit(tree([2,9]))+move);
    const params=obj(imported,3)?.params;
    expect(obj(imported,3)?.kind).toBe("gh.unmapped");
    expect(params?.z).toBeUndefined();
    expect(params?.factor).toBeUndefined();
    expect(params?.gh_factor_persistent).toEqual({kind:"String",value:expect.stringContaining('"text":"9"')});
    expect(wires(imported)).toContainEqual([id(3),"unit_vector",id(5),"offset"]);
    expect(imported.warnings[0]).toContain("requires one numeric Factor");
  });

  it("preserves a foreign component with a matching display name", () => {
    const imported=load(unit(tree([7]),id(777)));
    expect(obj(imported,3)?.kind).toBe("gh.unmapped");
  });
});

describe.each([
  ["x", "79f9fbb3-8f1d-4d9a-88a9-f7961b1012cd"],
  ["y", "d3d195ea-2d59-4ffa-90b1-8b7ff3369f69"],
] as const)("stock Grasshopper Unit %s", (axis, component) => {
  const vector = (fields: string, guid: string = component) => node(3,guid,`Unit ${axis.toUpperCase()}`,
    port("input",31,"Factor","F",fields)+port("output",32,"Unit vector","V"),axis.toUpperCase());

  it.each([undefined, 0, -2.75, 7])("holds the authored scalar %s on the correct axis", value => {
    const r=load(radius+sphere+vector(value===undefined?"":tree([value]))+move);
    expect(obj(r,3)?.kind).toBe("math.make_vec3");
    expect(obj(r,3)?.params).toEqual({[axis]:{kind:"Float",value:value??1}});
    expect(wires(r)).toContainEqual([id(3),"vec",id(5),"offset"]);
    expect(r.warnings).toEqual([]);
  });

  it.each(["embedded Source", "external Factor port", "external vector component"])
  ("preserves a live factor from %s, the dormant scalar, and the output wire", layout => {
    const literal=tree([1]);
    const r=load(radius+rise+sphere+vector(layout==="embedded Source"?src(2)+literal:literal)+move,
      layout==="embedded Source"?"":glob(2,layout==="external Factor port"?31:3));
    expect(wires(r)).toContainEqual([id(2),"value",id(3),axis]);
    expect(wires(r)).toContainEqual([id(3),"vec",id(5),"offset"]);
    expect(obj(r,3)?.params).toEqual({[axis]:{kind:"Float",value:1}});
    expect(r.warnings).toEqual([]);
  });

  it("keeps an inactive authored factor tree behind a real live scalar", () => {
    const r=load(rise+vector(src(2)+tree([2,9])));
    expect(obj(r,3)?.kind).toBe("math.make_vec3");
    expect(obj(r,3)?.params[axis]).toBeUndefined();
    expect(wires(r)).toContainEqual([id(2),"value",id(3),axis]);
    expect(obj(r,3)?.params.gh_factor_persistent).toMatchObject({kind:"String",value:expect.stringContaining("{2;3}")});
  });

  it("does not fabricate a scalar from multiple active factors or a coincidental foreign display label", () => {
    const r=load(vector(tree([2,9])));
    expect(obj(r,3)?.kind).toBe("gh.unmapped");
    expect(obj(r,3)?.params[axis]).toBeUndefined();
    expect(obj(r,3)?.params.gh_factor_persistent).toMatchObject({kind:"String",value:expect.stringContaining('"text":"9"')});
    expect(obj(load(vector(tree([2]),id(1000))),3)?.kind).toBe("gh.unmapped");
  });
});

describe("stock Grasshopper Panel authored text", () => {
  it.each([
    ["007","+"],
    ["False\r\nTrue","÷"],
    ["Plain text "+("Do not truncate. ".repeat(22)),"Original Panel"],
  ])("preserves complete authoritative UserText (%#)", (text,nick) => {
    const imported=load(node(7,panel,"Panel",item("UserText",text),nick));
    expect(obj(imported,7)?.kind).toBe("gh.unmapped");
    expect(obj(imported,7)?.params.user_text).toEqual({kind:"String",value:text});
  });
});
