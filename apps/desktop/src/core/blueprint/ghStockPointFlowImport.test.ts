import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";

const guid = (n: number) => `3663d7a0-9720-4d03-9f6d-${n.toString(16).padStart(12, "0")}`;
const item = (k: string, v: string | number) => `<item name="${k}">${v}</item>`;
const source = (n: number) => item("Source",guid(n));
const obj = (n: number, guidType: string, name: string, content: string) =>
  `<chunk name="Object">${item("GUID",guidType)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",guid(n))}${content}</chunk></chunk>`;
const port = (d: "Input"|"Output", i: number, n: number, name: string, body = "") =>
  `<chunk name="${d}Param" index="${i}">${item("Name",name)}${item("InstanceGuid",guid(n))}${body}</chunk>`;
const datum = (kind: string,code: number,value: string|number,i: number) =>
  `<chunk name="Item" index="${i}"><item name="${kind}" type_code="${code}">${value}</item></chunk>`;
const tree = (rows: string[], path="{0}") =>
  `<chunk name="PersistentData">${item("Count",1)}<chunk name="Branch">${item("Count",rows.length)}${item("Path",path)}${rows.join("")}</chunk></chunk>`;
const cull = obj(1,"008e9a6f-478a-4813-8c8a-546273bc3a6b","Cull Pattern",
  port("Input",0,11,"List")+port("Input",1,12,"Cull Pattern",tree([datum("boolean",1,"True",0)]))+
  port("Output",0,13,"List"));
const offset = tree([datum("vector",51,"0,0,7",0)]);
const move = obj(2,"e9eb1dcf-92f6-4d4d-84ae-96222d60f56b","Move",
  port("Input",0,21,"Geometry",source(13))+port("Input",1,22,"Motion",offset)+
  port("Output",0,23,"Geometry")+port("Output",1,24,"Transform"));
const solidMove = obj(7,"e9eb1dcf-92f6-4d4d-84ae-96222d60f56b","Move",
  port("Input",0,71,"Geometry")+port("Input",1,72,"Motion",offset)+port("Output",0,73,"Geometry"));
const stockWeave = (pattern = tree([datum("number",3,1,1),datum("number",3,0,0)]),
                    a = source(13), b = source(23), nullGaps = "False", extra = "") =>
  obj(3,"50faccbd-9c92-4175-a5fa-d65e36013db6","Weave",item("NullGaps",nullGaps)+
    port("Input",0,31,"Pattern",pattern)+port("Input",1,32,"Stream 0",a)+
    port("Input",2,33,"Stream 1",b)+extra+port("Output",0,34,"Weave"));
const open = (objects: string) => parseGhxString(`<Archive><chunk name="DefinitionObjects">${objects}</chunk></Archive>`);
const node = (g:ReturnType<typeof open>, n:number) => g.graph.nodes.find(x=>x.id===guid(n))!;
const logical = (g:ReturnType<typeof open>) => g.graph.wires.map(w=>[w.from_node,w.from_pin,w.to_node,w.to_pin]);

describe("stock positional Cull -> typed Move -> Weave", () => {
  it("retypes only the stock flat point-list Move and addresses the Weave sockets by authored slot", () => {
    const g = open(cull+move+solidMove+stockWeave());
    expect(node(g,2)).toMatchObject({kind:"list.move_points",params:{offset:{kind:"Vec3",value:{x:0,y:0,z:7}}}});
    expect(node(g,7).kind).toBe("transform.move");
    expect(node(g,3)).toMatchObject({kind:"list.weave",params:{pattern:{kind:"String",value:"0,1"},gh_stock_weave:{kind:"Bool",value:true}}});
    expect(logical(g)).toEqual(expect.arrayContaining([
      [guid(1),"points",guid(2),"points"],[guid(1),"points",guid(3),"list_a"],[guid(2),"points",guid(3),"list_b"],
    ]));
    const raw = node(g,3).params.gh_point_flow_original;
    expect(JSON.parse(raw.kind === "String" ? raw.value : "{}").sources.map((w:{targetGuid:string})=>w.targetGuid))
      .toEqual([guid(32),guid(33)]);
  });

  it.each([
    ["an active unknown pattern", source(99)+tree([datum("number",3,0,0),datum("number",3,1,1)])],
    ["an explicit null", tree([datum("number",3,0,0),'<chunk name="Item" index="1"/>'])],
    ["a different branch scope", `<chunk name="PersistentData">${item("Count",2)}
      <chunk name="Branch">${item("Path","{0}")}${datum("number",3,0,0)}</chunk>
      <chunk name="Branch">${item("Path","{1}")}${datum("number",3,1,0)}</chunk></chunk>`],
    ["a non-I32 row", tree([datum("number",6,0,0),datum("number",6,1,1)])],
  ])("keeps %s instead of guessing the pattern", (_name, pattern) => {
    const g=open(cull+move+stockWeave(pattern));
    expect(node(g,3).kind).toBe("gh.unmapped");
    expect(node(g,3).params.gh_point_flow_original.kind).toBe("String");
    expect(node(g,3).params.gh_stock_weave).toBeUndefined();
  });

  it("does not relabel a transform matrix output as moved points or rename an extra stream", () => {
    const wrongOutlet = open(cull+move+stockWeave(undefined,source(13),source(24)));
    expect(node(wrongOutlet,3).kind).toBe("gh.unmapped");
    const extraStream=open(cull+move+stockWeave(undefined,undefined,undefined,"False",port("Input",3,35,"Stream 2",source(13))));
    expect(node(extraStream,3).kind).toBe("gh.unmapped");
    expect(node(extraStream,3).params.gh_point_flow_original.kind).toBe("String");
  });

  it("records a live Curve parameter without inventing empty editable control points", () => {
    const curve = obj(4,"d5967b9f-e8ee-436b-a8ad-29fdcecf32d5","Curve", source(73));
    const g=open(solidMove+curve);
    expect(node(g,4).kind).toBe("gh.unmapped");
    expect(node(g,4).params.points_json).toBeUndefined();
    expect(logical(g)).toContainEqual([guid(7),"geometry",guid(4),"curve"]);
  });
});

it("does not publish a dormant mask when the Cull Pattern source vanished", () => {
  const damaged = obj(1,"008e9a6f-478a-4813-8c8a-546273bc3a6b","Cull Pattern",
    port("Input",0,11,"List")+port("Input",1,12,"Cull Pattern",source(99)+tree([datum("boolean",1,"True",0)]))+
    port("Output",0,13,"List"));
  const g=open(damaged+move+stockWeave());
  expect(node(g,1).kind).toBe("gh.unmapped");
  expect(node(g,1).params.pattern).toBeUndefined();
  expect(node(g,1).params.gh_cull_original).toEqual({kind:"String",value:expect.stringContaining(guid(99))});
  expect(node(g,1).params.gh_cull_pattern_persistent.kind).toBe("String");
});
