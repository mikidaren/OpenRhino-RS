import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { resolveGhRelaySources } from "./ghRelayResolution";

const relayGuid = "b6236720-8d88-4289-93c3-ac4c99f9b97b";
const sphereGuid = "dabc854d-f50e-408a-b001-d043c7de151d";
const pointGuid = "3581f42a-9592-4549-bd6b-1c0fc39d067b";
const sliderGuid = "57da07bd-ecab-415d-9d86-af36d7073abc";
const id = (n: number) => `3cece80d-3803-4330-9463-${n.toString(16).padStart(12,"0")}`;
const item = (name: string, value: string | number, index?: number) =>
  `<item name="${name}"${index === undefined ? "" : ` index="${index}"`}>${value}</item>`;
const source = (n: number, index = 0) => item("Source", id(n), index);
const port = (direction: "input" | "output", name: string, nick: string, n: number, fields = "") =>
  `<chunk name="param_${direction}">${item("Name",name)}${item("NickName",nick)}${item("InstanceGuid",id(n))}${fields}</chunk>`;
const obj = (guid: string, name: string, n: number, fields: string, nick = name) =>
  `<chunk name="Object" index="${n}">${item("GUID",guid)}<chunk name="Container">${item("Name",name)}
  ${item("NickName",nick)}${item("InstanceGuid",id(n))}${fields}</chunk></chunk>`;
const relay = (n: number, upstream: number, nick: string, x: number, y: number, extra = "", guid = relayGuid) =>
  obj(guid, "Relay", n, source(upstream)+item("Bounds",`${x},${y},24,19`)+extra, nick);
const point = obj(pointGuid, "Construct Point", 1,
  item("X",3)+item("Y",-2)+item("Z",5)+port("output","Point","Pt",11));
const slider = obj(sliderGuid, "Number Slider", 2, item("Value",1.25)+item("Minimum",0.5)+item("Maximum",3.5), "Pearl radius");
const sphere = (base: string, radius: string, n = 6) =>
  obj(sphereGuid,"Sphere",n,port("input","Base","B",100+n,base)+port("input","Radius","R",110+n,radius)+
    port("output","Sphere","S",120+n));
const load = (body: string, wires = "") =>
  parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk>${wires}</Archive>`);
const wireXml = (from: number, to: number, fromIndex = 0, toIndex = 0) =>
  `<Wire From="${id(from)}" To="${id(to)}" FromIndex="${fromIndex}" ToIndex="${toIndex}"/>`;
const datum = (value: string, i: number) => `<chunk name="Item" index="${i}">${item("plane",value)}</chunk>`;
const branch = (path: string, values: string[], explicitCount = true) =>
  `<chunk name="Branch"><items>${item("Path",path)}${explicitCount ? item("Count",values.length) : ""}</items>
     <chunks>${values.map(datum).join("")}</chunks></chunk>`;
const baseTree = (...branches: string[]) =>
  `<chunk name="PersistentData">${item("Count",branches.length)}${branches.join("")}</chunk>`;
const obliquePlane = "3,-2,5,0,1,0,0,0,1";
const otherPlane = "-4,7,10,1,0,0,0,1,0";
const bsp = (imported: ReturnType<typeof load>) => imported.graph.nodes.find(n => n.id === id(6));
const routes = (spec: ReturnType<typeof load>, n: number) => spec.graph.wires
  .filter(w => w.to_node === id(n)).map(w => [w.from_node,w.from_pin,w.to_pin]);

describe("stock Grasshopper Relay and Sphere import", () => {
  it("resolves relay chains and fan-out to the exact Sphere ports, saving compact provenance notes", () => {
    const imported = load(point + slider + relay(3,11,"Midpoints",310,80) +
      relay(4,3,"Base route",470,96) + relay(5,2,"Radii",470,220) +
      sphere(source(4),source(5)) + sphere(source(4),source(5),7));
    expect(imported.unmappedCount).toBe(0);
    for (const n of [6,7]) expect(routes(imported,n)).toEqual([[id(1),"vec","center"],[id(2),"value","radius"]]);
    expect(imported.graph.nodes.some(n=>[id(3),id(4),id(5)].includes(n.id))).toBe(false);
    expect(imported.commentGroups).toEqual([
      expect.objectContaining({id:`gh_relay_${id(3)}`,label:"Midpoints",x:310,y:80,nodeIds:[],height:24}),
      expect.objectContaining({id:`gh_relay_${id(4)}`,label:"Base route",x:470,y:96,nodeIds:[],height:24}),
      expect.objectContaining({id:`gh_relay_${id(5)}`,label:"Radii",x:470,y:220,nodeIds:[],height:24}),
    ]);
  });

  it.each([
    ["grafted", item("DataMapping",2), relayGuid],
    ["flattened", item("DataMapping",1), relayGuid],
    ["reversed", item("Reverse","True"), relayGuid],
    ["simplified", item("Simplify","True"), relayGuid],
    ["multiple authored sources", source(11,1), relayGuid],
    ["a foreign class with the same name", "", id(900)],
  ])("preserves an authored %s relay rather than guessing its data", (_,extra,guid) => {
    const imported=load(point+slider+relay(5,2,"Radii",450,220,extra,guid)+sphere(source(11),source(5)));
    expect(imported.graph.nodes.find(n=>n.id===id(5))?.kind).toBe("gh.unmapped");
    expect(routes(imported,6)).toContainEqual([id(5),"relay","radius"]);
    expect(imported.commentGroups).toEqual([]);
  });

  it.each([
    ["slider instance", 2, 5, "radius", [id(2),"value","radius"]],
    ["named point output", 11, 4, "center", [id(1),"vec","center"]],
  ] as const)("resolves a redundant Source and explicit output zero on a known %s", (_, from, to, pin, route) => {
    const imported = load(point + slider + relay(4,11,"Base",0,0) + relay(5,2,"Radii",450,220) +
      sphere(source(4),source(5)), wireXml(from,to));
    expect(imported.unmappedCount).toBe(0);
    expect(routes(imported,6).find(r => r[2] === pin)).toEqual(route);
    expect(imported.commentGroups.map(group => group.id)).toEqual([`gh_relay_${id(4)}`,`gh_relay_${id(5)}`]);
    expect(imported.warnings).toEqual([]);
  });

  it("propagates a single deduplicated source through another relay", () => {
    const imported = load(point + slider + relay(5,2,"Radii",450,220) +
      relay(7,5,"Radius onward",675,220) + sphere(source(11),source(7)), wireXml(2,5)+wireXml(2,5));
    expect(routes(imported,6)).toEqual([[id(1),"vec","center"],[id(2),"value","radius"]]);
    expect(imported.commentGroups).toHaveLength(2);
  });

  it("keeps a nonzero explicit source index distinct from the Source default", () => {
    const imported = load(point + slider + relay(5,2,"Radii",450,220) +
      sphere(source(11),source(5)), wireXml(2,5,1));
    expect(imported.graph.nodes.find(n => n.id === id(5))?.kind).toBe("gh.unmapped");
    expect(imported.commentGroups).toHaveLength(0);
  });

  it.each([
    ["single oblique Plane", baseTree(branch("{0}",[obliquePlane]))],
    ["one populated branch after an empty branch", baseTree(branch("{1;0}",[]),branch("{1;1}",[obliquePlane]))],
  ])("evaluates the authored center for %s", (_, base) => {
    const imported = load(slider+sphere(base,source(2)));
    expect(bsp(imported)?.kind).toBe("solid.sphere");
    expect(bsp(imported)?.params.center).toEqual({kind:"Vec3",value:{x:3,y:-2,z:5}});
    expect(imported.warnings).toEqual([]);
  });

  it("leaves a normal unconnected Sphere eligible for native default Base", () => {
    const imported = load(slider+sphere("",source(2)), wireXml(2,116,0,1));
    expect(bsp(imported)?.kind).toBe("solid.sphere");
    expect(bsp(imported)?.params.gh_base_persistent).toBeUndefined();
    expect(routes(imported,6)).toEqual([[id(2),"value","radius"]]);
    expect(imported.warnings).toEqual([]);
  });

  it("uses an authored Plane even when the branch has no Count field", () => {
    const base = `<chunk name="PersistentData"><chunk name="Branch">
        ${item("Path","{2;9}")}<chunk name="Item">${item("plane",otherPlane)}</chunk>
      </chunk></chunk>`;
    const imported = load(slider+sphere(base,source(2)));
    expect(bsp(imported)?.params.center).toEqual({kind:"Vec3",value:{x:-4,y:7,z:10}});
    expect(imported.warnings).toEqual([]);
  });

  it.each(["param Source", "explicit param GUID", "explicit component port"])
  ("keeps the live %s Base over two inactive authored values without losing their data", layout => {
    const base = baseTree(branch("{2;7}",[obliquePlane,otherPlane]));
    const embedded = layout === "param Source";
    const imported = load(point+slider+sphere((embedded ? source(11) : "")+base,source(2)),
      embedded ? "" : wireXml(11,layout === "explicit param GUID" ? 106 : 6));
    expect(bsp(imported)?.kind).toBe("solid.sphere");
    expect(routes(imported,6)).toContainEqual([id(1),"vec","center"]);
    expect(bsp(imported)?.params.center).toBeUndefined();
    expect(bsp(imported)?.params.gh_base_persistent).toEqual({kind:"String",value:expect.stringContaining(otherPlane)});
    expect(imported.warnings).toEqual([]);
  });

  it.each([
    ["two items in one branch with no Count field", baseTree(branch("{4;0}",[obliquePlane,otherPlane],false)), ["{4;0}"]],
    ["one item in each of two native branches", baseTree(branch("{4;0}",[obliquePlane]),branch("{4;3}",[otherPlane])), ["{4;0}","{4;3}"]],
  ])("keeps %s intact and does not preview a false singleton", (_, base, paths) => {
    const imported = load(slider+sphere(base,source(2)));
    const node = bsp(imported);
    expect(node?.kind).toBe("gh.unmapped");
    expect(node?.params.base).toBeUndefined();
    expect(node?.params.center).toBeUndefined();
    expect(imported.graph.nodes.some(node => node.kind === "output.viewport")).toBe(false);
    expect(imported.warnings[0]).toContain("Multiple Grasshopper Sphere Base values are not yet supported for exact preview or Bake");
    expect(routes(imported,6)).toContainEqual([id(2),"value","radius"]);
    const tree = node?.params.gh_base_persistent;
    expect(tree?.kind).toBe("String");
    if (tree?.kind !== "String") throw Error("Missing original Base data");
    for (const path of paths) expect(tree.value).toContain(path);
    expect(tree.value.indexOf(obliquePlane)).toBeGreaterThan(0);
    expect(tree.value.indexOf(otherPlane)).toBeGreaterThan(tree.value.indexOf(obliquePlane));
  });

  it("keeps the native Loft's serialized section slots across relays", () => {
    const line = (n: number, y: number) => obj(id(902),"Line2Pt",n,
      item("Start",`0,${y},0`)+item("End",`4,${y},0`)+port("output","Line","L",n+100));
    const loft=obj("a7a41d0a-2188-4f7a-82cc-1a2c4e4ec850","Loft",40,
      port("input","Curves","C",140,source(31,1)+source(30,0))+port("output","Loft","L",141));
    const imported=load(line(20,0)+line(21,6)+relay(30,120,"Section 1",330,0)+
      relay(31,121,"Section 2",330,100)+loft);
    expect(imported.graph.nodes.find(n=>n.id===id(40))?.kind).toBe("nurbs.loft");
    const list=imported.graph.nodes.find(n=>n.kind==="list.collect_curves");
    expect(list).toBeDefined();
    expect(imported.graph.wires.filter(w=>w.to_node===list?.id).map(w=>[w.from_node,w.to_pin])).toEqual([
      [id(20),"c0"],[id(21),"c1"],
    ]);
  });

  it("does not silently deduplicate distinct authored sources through different relays", () => {
    const imported=load(point+slider+relay(4,2,"A",470,96)+relay(5,2,"B",470,220)+
      sphere(source(11),source(4)+source(5,1)));
    expect(routes(imported,6)).toEqual([[id(1),"vec","center"],[id(2),"value","radius"],[id(2),"value","radius"]]);
  });

  it("uses the authored unconnected Base plane origin, not the sphere default", () => {
    const literal = `<chunk name="PersistentData"><chunk name="Branch"><chunk name="Item">${item("plane","7,8,9,1,0,0,0,1,0")}</chunk></chunk></chunk>`;
    const imported=load(slider+sphere(literal,source(2)));
    expect(imported.graph.nodes.find(n=>n.id===id(6))?.params.center).toEqual({
      kind:"Vec3",value:{x:7,y:8,z:9},
    });
  });

  it("keeps a live Base that still needs a conversion; never disconnect it and use the default origin", () => {
    const plane = obj(id(901),"Plane",9,item("Plane","3,4,5,1,0,0,0,1,0"));
    const imported=load(plane+slider+sphere(source(9),source(2)));
    expect(routes(imported,6)).toEqual([[id(9),"plane","center"],[id(2),"value","radius"]]);
    expect(imported.graph.nodes.find(n=>n.id===id(6))?.params.center).toBeUndefined();
    const nonPoint = load(slider+sphere(source(2),source(2)));
    expect(routes(nonPoint,6)).toEqual([[id(2),"value","center"],[id(2),"value","radius"]]);
    expect(nonPoint.warnings.some(x=>x.includes("Preserved Grasshopper wire")&&x.includes("(Float)"))).toBe(true);
  });
});

describe("transparent relay source resolution", () => {
  const wire = (sourceGuid: string, targetGuid: string, sourceIndex?: number) =>
    ({sourceGuid,targetGuid,sourceIndex});
  it("resolves long chains with their terminal source port index", () => {
    const ids = Array.from({length:2048},(_,i)=>`r${i}`);
    const first = wire("source",ids[0],2);
    const found=resolveGhRelaySources([first,...ids.slice(1).map((r,i)=>wire(ids[i],r))],new Set(ids),new Set(["source",...ids]));
    expect(found.size).toBe(ids.length);
    expect(found.get(ids[ids.length - 1])).toEqual(first);
  });

  it("does not flatten multiple sources or rewrite a cycle or unresolved endpoint", () => {
    expect(resolveGhRelaySources([wire("b","a"),wire("a","b"),wire("a","multi"),
      wire("known","multi"),wire("missing","orphan")],new Set(["a","b","multi","orphan"]),new Set(["a","b","multi","orphan","known"])).size).toBe(0);
  });
});
