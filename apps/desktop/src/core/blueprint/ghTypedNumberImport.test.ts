import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../projectIO";
import fixture from "./fixtures/stock-number-parameter.gh.json";
import { parseGhBytesSync, parseGhxString } from "./ghImport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

const id = (n: number) => `89bae874-1ffa-4e7a-bb94-${n.toString(16).padStart(12, "0")}`;
const item = (k: string, v: string | number) => `<item name="${k}">${v}</item>`;
const source = (n: number) => item("Source", id(n));
const obj = (n: number, type: string, name: string, body: string) =>
  `<chunk name="Object">${item("GUID",type)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",id(n))}${body}</chunk></chunk>`;
const port = (dir: string, n: number, name: string, nick: string, fields = "") =>
  `<chunk name="param_${dir}">${item("InstanceGuid",id(n))}${item("Name",name)}${item("NickName",nick)}${fields}</chunk>`;
const datum = (value: number | string, index: number, type = 6) =>
  `<chunk name="Item" index="${index}"><item name="number" type_code="${type}">${value}</item></chunk>`;
const branch = (path: string, values: string, count: number) =>
  `<chunk name="Branch"><items>${item("Path",path)}${item("Count",count)}</items><chunks>${values}</chunks></chunk>`;
const tree = (branches: string[], count = branches.length) =>
  `<chunk name="PersistentData">${item("Count",count)}<chunks>${branches.join("")}</chunks></chunk>`;
const num = (values: string, extra = "", type="3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312") =>
  obj(1,type,"Number",extra+values);
const length = obj(12,"1817fd29-20ae-4503-b542-f0fb651e67d7","List Length",port("input",121,"List","L",source(1)));
const sphere = obj(13,"dabc854d-f50e-408a-b001-d043c7de151d","Sphere",port("input",131,"Radius","R",source(1)));
const panel = obj(14,"59e0b89a-e487-49f8-bab8-b5bab16be14c","Panel",source(1));
const proof = parseGhBytesSync(Uint8Array.from(atob(fixture.base64),c=>c.charCodeAt(0)));
const load = (body: string, wires = "") => parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk>${wires}</Archive>`);
const node = (r: ReturnType<typeof load>, n: number) => r.graph.nodes.find(v=>v.id===id(n));
const routes = (r: ReturnType<typeof load>) => r.graph.wires.map(w=>[w.from_node,w.from_pin,w.to_node,w.to_pin]);

describe("real typed stock GH_Number literals", () => {
  it("loads the exact authored binary scalar without bounds, preserving its real Unit Z wire", () => {
    expect(node(proof,1)).toMatchObject({kind:"input.float_literal",params:{value:{kind:"Float",value:-7.25}}});
    expect(node(proof,1)?.params.min).toBeUndefined();
    expect(node(proof,1)?.params.max).toBeUndefined();
    expect(routes(proof)).toContainEqual([id(1),"value",id(8),"z"]);
  });

  it.each([
    ["x","79f9fbb3-8f1d-4d9a-88a9-f7961b1012cd",-7.25],
    ["y","d3d195ea-2d59-4ffa-90b1-8b7ff3369f69",2.25],
  ] as const)("promotes an authored singleton Number into the stock Unit %s factor", (axis, guid, value) => {
    const factor = port("input",81,"Factor","F",source(1));
    const vector = obj(8,guid,`Unit ${axis.toUpperCase()}`,factor+port("output",82,"Unit vector","V"));
    const body = obj(13,"dabc854d-f50e-408a-b001-d043c7de151d","Sphere",
      port("input",131,"Base","B",source(82))+port("output",132,"Sphere","S"));
    const r=load(num(tree([branch("{2;8}",datum(value,0),1)]))+vector+body);
    expect(node(r,1)).toMatchObject({kind:"input.float_literal",params:{
      value:{kind:"Float",value},gh_number_persistent:{kind:"String",value:expect.stringContaining("{2;8}")},
    }});
    expect(node(r,8)).toMatchObject({kind:"math.make_vec3"});
    expect(routes(r)).toContainEqual([id(1),"value",id(8),axis]);
    expect(routes(r)).toContainEqual([id(8),"vec",id(13),"center"]);
    expect(r.warnings).toEqual([]);
  });

  it("feeds the intact editable native lists to Construct Point’s matched input ports", () => {
    expect(node(proof,2)).toMatchObject({kind:"input.float_list",params:{values:{kind:"FloatList",value:[-2,4,4,0,-2]}}});
    expect(node(proof,3)).toMatchObject({kind:"input.float_list",params:{values:{kind:"FloatList",value:[0,0,2,3,1]}}});
    expect(routes(proof)).toEqual(expect.arrayContaining([[id(2),"values",id(9),"x"],[id(3),"values",id(9),"y"]]));
    expect(node(proof,9)?.kind).toBe("math.make_vec3");
    expect(proof.warnings.some(w=>w.includes(id(2))&&w.includes("cannot consume the authored list"))).toBe(false);
  });

  it("keeps a genuinely empty authored binary branch as an empty editable list", () => {
    expect(node(proof,5)).toMatchObject({kind:"input.float_list",params:{values:{kind:"FloatList",value:[]},
      gh_number_persistent:{kind:"String",value:expect.stringContaining("{3}")}}});
  });

  it("keeps authored multiple branches as a typed tree and the inactive data of a sourced GH_Number raw", () => {
    expect(node(proof,4)).toMatchObject({kind:"input.float_tree",params:{
      values:{kind:"FloatTree",value:[{path:[2,4],items:[8.75,-1.125]},{path:[7,1],items:[12,12]}]},
      gh_number_persistent:{kind:"String",value:expect.stringContaining("{7;1}")},
    }});
    expect(node(proof,6)).toMatchObject({kind:"gh.unmapped",params:{gh_number_persistent:{kind:"String",value:expect.stringContaining("-32.5")}}});
    expect(routes(proof)).toContainEqual([id(7),"value",id(6),"number"]);
  });

  it("keeps a singleton consumed as a list as FloatList([x]), not an unrelated scalar zero count", () => {
    const r=load(num(tree([branch("{0}",datum(2,0),1)]))+length);
    expect(node(r,1)).toMatchObject({kind:"input.float_list",params:{values:{kind:"FloatList",value:[2]}}});
    expect(routes(r)).toContainEqual([id(1),"values",id(12),"values"]);
  });

  it("uses a Float literal for a definitely scalar authored consumer, even when numerically integral", () => {
    const r=load(num(tree([branch("{0}",datum(4,0),1)]))+sphere);
    expect(node(r,1)).toMatchObject({kind:"input.float_literal",params:{value:{kind:"Float",value:4}}});
    expect(routes(r)).toContainEqual([id(1),"value",id(13),"radius"]);
    expect(r.warnings).toEqual([]);
  });

  it.each([
    ["mixed scalar and list sinks", sphere+length, ""],
    ["one unresolved authored consumer in addition to a real radius",sphere,`<Wire From="${id(1)}" To="${id(75)}" FromIndex="0" ToIndex="0"/>`],
    ["an explicitly unmapped text sink in addition to radius",sphere+panel,""],
  ])("keeps a singleton raw when it has %s", (_, consumers, wires) => {
    const r=load(num(tree([branch("{2;8}",datum(3.5,0),1)]))+consumers,wires);
    expect(node(r,1)).toMatchObject({kind:"gh.unmapped",params:{gh_number_persistent:{kind:"String",value:expect.stringContaining("{2;8}")}}});
    expect(routes(r)).toContainEqual([id(1),"number",id(13),"radius"]);
  });

  it("uses authoritative archive indices and retains the whole original path and its storage order", () => {
    const r=load(num(tree([branch("{2;8}",datum(9,1)+datum(-4.25,0),2)]))+length+panel);
    expect(node(r,1)).toMatchObject({kind:"input.float_list",params:{values:{kind:"FloatList",value:[-4.25,9]},
      gh_number_persistent:{kind:"String",value:expect.stringContaining("{2;8}")}}});
    expect(routes(r)).toContainEqual([id(1),"values",id(14),"panel"]);
  });

  it.each([
    ["a typed but non-finite item",tree([branch("{0}",datum("NaN",0)+datum(1,1),2)]),""],
    ["incomplete declared items",tree([branch("{0}",datum(1,0),2)]),""],
    ["an authored Reverse modifier",tree([branch("{0}",datum(1,0)+datum(2,1),2)]),item("Reverse","True")],
    ["a declared source whose actual record is unavailable",tree([branch("{0}",datum(1,0)+datum(2,1),2)]),item("SourceCount",1)],
  ])("does not manufacture a literal subset from %s",(_, value, extra)=>{
    const r=load(num(value,extra)+length);
    expect(node(r,1)?.kind).toBe("gh.unmapped");
    expect(node(r,1)?.params.gh_number_persistent?.kind).toBe("String");
    expect(node(r,1)?.params.value).toBeUndefined();
    expect(node(r,1)?.params.values).toBeUndefined();
  });

  it("keeps typed values, original branch provenance, and the authored edges through both project codecs", () => {
    for(const raw of [
      serializeStandaloneBlueprint(proof.graph,proof.commentGroups),
      serializeTomo3DProjectStrict({blueprint:proof.graph,commentGroups:proof.commentGroups}),
    ]) {
      const result=deserializeTomo3DProject(raw);
      if (!result.ok || !result.project.blueprint) throw Error("Cannot read saved GH Number values");
      for(const id of [1,2,3,4,5,6]) {
        expect(result.project.blueprint.nodes.find(n=>n.id===node(proof,id)?.id)?.params).toEqual(node(proof,id)?.params);
      }
      expect(result.project.blueprint.wires).toEqual(proof.graph.wires);
    }
  });
});
