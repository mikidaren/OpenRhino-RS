import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../projectIO";
import { parseGhBytesSync, parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { buildCatalog } from "./catalog";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";
import stockNumberGh from "./fixtures/stock-number-parameter.gh.json";

const numberGuid = "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312";
const sliderGuid = "57da07bd-ecab-415d-9d86-af36d7073abc";
const relayGuid = "b6236720-8d88-4289-93c3-ac4c99f9b97b";
const id = (n: number) => `89bae874-1ffa-4e7a-bb94-${n.toString(16).padStart(12, "0")}`;
const field = (name: string, value: string | number) => `<item name="${name}">${value}</item>`;
const source = (n: number) => field("Source", id(n));
const object = (n: number, type: string, name: string, items: string) =>
  `<chunk name="Object">${field("GUID", type)}<chunk name="Container">${field("Name", name)}${field("InstanceGuid", id(n))}${items}</chunk></chunk>`;
const number = (n: number, items: string) => object(n, numberGuid, "Number", items);
const port = (dir: string, n: number, name: string, items = "") =>
  `<chunk name="param_${dir}">${field("InstanceGuid", id(n))}${field("Name", name)}${items}</chunk>`;
const tree = (branches: [string, number[]][]) =>
  `<chunk name="PersistentData">${field("Count", branches.length)}<chunks>${branches.map(([path, items], i) =>
    `<chunk name="Branch" index="${i}"><items>${field("Path", path)}${field("Count", items.length)}</items><chunks>${items.map((item, j) =>
      `<chunk name="Item" index="${j}">${field("number", item)}</chunk>`).join("")}</chunks></chunk>`).join("")}</chunks></chunk>`;
const wire = (from: number, to: number) =>
  `<Wire From="${id(from)}" To="${id(to)}" FromIndex="0" ToIndex="0"/>`;
// Validate the lossless baseline when typed literal nodes aren't offered.
const fallbackCatalog = buildCatalog().filter(spec => !["input.float_literal", "input.float_list", "input.float_tree"].includes(spec.kind));
const load = (objects: string, wires = "") =>
  parseGhxString(`<Archive><chunk name="DefinitionObjects">${objects}</chunk>${wires}</Archive>`, {catalog:fallbackCatalog});

const slider = object(7, sliderGuid, "Number Slider",
  field("Value", 6.75) + field("Minimum", -12) + field("Maximum", 20));
const unit = (n: number) => object(8, "9103c240-a6a9-4223-9b42-dbd19bf38e2b", "Unit Z",
  port("input", 81, "Factor", source(n)) + port("output", 82, "Unit vector"));
const get = (r: ReturnType<typeof load>, n: number) => r.graph.nodes.find(node => node.id === id(n));

interface ArchiveNode { tag: string; attrs: Record<string, string>; children: ArchiveNode[]; text: string }
function entries(node: ArchiveNode): ArchiveNode[] {
  return node.children.flatMap(c => ["items", "chunks"].includes(c.tag.toLowerCase()) ? entries(c) : [c]);
}
const label = (node: ArchiveNode) => (node.attrs.name ?? node.tag).toLowerCase();
function decodedTree(r: ReturnType<typeof load>, n: number) {
  const stored = get(r, n)?.params.gh_number_persistent;
  expect(stored?.kind).toBe("String");
  if (stored?.kind !== "String") throw Error("Missing original GH Number data");
  const parse: ArchiveNode = JSON.parse(stored.value);
  return entries(parse).filter(b => label(b) === "branch").map(branch => {
    const children = entries(branch);
    return [
      children.find(item => label(item) === "path")?.text,
      children.filter(item => label(item) === "item").map(i => Number(entries(i).find(v => label(v) === "number")?.text)),
    ];
  });
}

describe("typed native Number Tree import", () => {
  const branches: [string, number[]][] = [["{2;4}", [-2, 4, 4, 0, -2]], ["{3}", []], ["{7;1}", [12, 0, -1.125]]];
  it("maps GHX literal branches without losing empty paths or original archive data", () => {
    const r = parseGhxString(`<Archive><chunk name="DefinitionObjects">${number(4,tree(branches))}</chunk></Archive>`);
    expect(get(r,4)?.kind).toBe("input.float_tree");
    expect(get(r,4)?.params.values).toEqual({kind:"FloatTree",value:[
      {path:[2,4],items:[-2,4,4,0,-2]}, {path:[3],items:[]}, {path:[7,1],items:[12,0,-1.125]},
    ]});
    expect(decodedTree(r,4)).toEqual(branches);
    const ghxRoundtrip=parseGhxString(exportBlueprintToGhx(r.graph).xml);
    expect(ghxRoundtrip.graph.nodes.find(n=>n.kind==="input.float_tree")?.params.values).toEqual(get(r,4)?.params.values);
    const reopened=deserializeTomo3DProject(serializeStandaloneBlueprint(r.graph,r.commentGroups));
    if(!reopened.ok||!reopened.project.blueprint)throw Error("Cannot reopen typed tree");
    expect(get({...r,graph:reopened.project.blueprint},4)?.params.values).toEqual(get(r,4)?.params.values);
  });
  it.each([
    {name:"no branches", value:[]},
    {name:"one populated branch", value:[{path:[5,2],items:[-3,0,0]}]},
    {name:"one empty branch", value:[{path:[5,2],items:[]}]},
    {name:"zero segments alongside stock paths", value:[{path:[1],items:[7]}, {path:[],items:[0,7,7]}, {path:[0],items:[]}]},
  ])("reopens a TOMO3D-authored Number Tree with $name", ({value}) => {
    const imported = parseGhxString(`<Archive><chunk name="DefinitionObjects">${number(4,tree(branches))}</chunk></Archive>`);
    const authored = get(imported,4)!;
    authored.params.values = {kind:"FloatTree",value};
    const exported = exportBlueprintToGhx(imported.graph);
    const reopened = parseGhxString(exported.xml);
    const typed = reopened.graph.nodes.find(n => n.kind === "input.float_tree");
    expect(typed?.params.values).toEqual({kind:"FloatTree",value});
    if (value.some(b => b.path.length === 0)) {
      expect(exported.xml).toContain("2:[[[1]],[[2],[]],[[0]]]");
      expect(exported.xml).toContain(">{2}</item>");
      expect(exported.xml).not.toContain(">{}</item>");
    }
  });
  it("projects signed and zero-segment paths without collisions, and restores order independently of stock branch indices", () => {
    const r = parseGhxString(`<Archive><chunk name="DefinitionObjects">${number(4,tree(branches))}</chunk></Archive>`);
    const authored = get(r,4)!;
    const value = [
      {path:[2,4],items:[-2,4,4,0,-2]}, {path:[0],items:[5]},
      {path:[-2147483648,-7,0],items:[-2,0,0]}, {path:[],items:[]},
      {path:[1],items:[8]}, {path:[-7],items:[]},
    ];
    authored.params.values = {kind:"FloatTree",value};
    const {xml} = exportBlueprintToGhx(r.graph);
    const stock = Array.from(xml.matchAll(/name="Path"[^>]*>\{([^}]*)\}<\/item>/g), m => m[1]);
    expect(stock).toEqual(["2;4","0","2","3","1","4"]);
    const reindexed = xml.replace(/(<chunk name="Branch" index=")(\d+)"/g, (_, prefix, index) =>
      `${prefix}${value.length-1-Number(index)}"`);
    const reopened = parseGhxString(reindexed).graph.nodes.find(n => n.kind==="input.float_tree");
    expect(reopened?.params.values).toEqual({kind:"FloatTree",value});
  });
  it("preserves nonsorted authored order even when every path is already legal in Grasshopper", () => {
    const r = parseGhxString(`<Archive><chunk name="DefinitionObjects">${number(4,tree(branches))}</chunk></Archive>`);
    const value = [
      {path:[7],items:[4,4]}, {path:[0,1],items:[]}, {path:[0],items:[-2,0]}, {path:[5,9],items:[1]},
    ];
    get(r,4)!.params.values = {kind:"FloatTree",value};
    const {xml} = exportBlueprintToGhx(r.graph);
    const newIndex = [3,1,0,2];
    const reindexed = xml.replace(/(<chunk name="Branch" index=")(\d+)"/g, (_, prefix, index) =>
      `${prefix}${newIndex[Number(index)]}"`);
    expect(reindexed).not.toBe(xml);
    const reopened = parseGhxString(reindexed).graph.nodes.find(n => n.kind==="input.float_tree");
    expect(reopened?.params.values).toEqual({kind:"FloatTree",value});
  });
  it("still reopens a version-one projected empty path", () => {
    const body = number(4,field("TOMO3D_NumberTree","1:1")+tree([["{1}",[7]],["{2}",[0,7,7]],["{0}",[]]]));
    const reopened = parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk></Archive>`);
    expect(get(reopened,4)?.params.values).toEqual({kind:"FloatTree",value:[
      {path:[1],items:[7]},{path:[],items:[0,7,7]},{path:[0],items:[]},
    ]});
  });
  it("uses GH_IO chunk indices rather than textual branch order and keeps incompatible flat wires", () => {
    const archive = tree(branches).replace(/(<chunk name="Branch" index="0"[\s\S]*?<\/chunks><\/chunk>)(<chunk name="Branch" index="1"[\s\S]*?<\/chunks><\/chunk>)/, "$2$1");
    expect(archive.indexOf('index="1"')).toBeLessThan(archive.indexOf('index="0"'));
    const r = parseGhxString(`<Archive><chunk name="DefinitionObjects">${number(4,archive)}${unit(4)}</chunk></Archive>`);
    expect(get(r,4)?.params.values).toEqual({kind:"FloatTree",value:[
      {path:[2,4],items:[-2,4,4,0,-2]}, {path:[3],items:[]}, {path:[7,1],items:[12,0,-1.125]},
    ]});
    expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(4),from_pin:"values",to_node:id(8),to_pin:"z"}));
    expect(r.warnings.join("\n")).toMatch(/Preserved Grasshopper wire.*FloatTree.*incompatible pin types/);
  });
  it("preserves a conflicting tree marker as raw data instead of lowering to a scalar or list", () => {
    const data = field("TOMO3D_NumberTree","1:1") + tree([["{5}",[7]]]);
    const r = parseGhxString(`<Archive><chunk name="DefinitionObjects">${number(4,data)}${unit(4)}</chunk></Archive>`);
    expect(get(r,4)?.kind).toBe("gh.unmapped");
    expect(get(r,4)?.params.values).toBeUndefined();
    expect(decodedTree(r,4)).toEqual([["{5}",[7]]]);
  });
  it("maps the intact authored binary Number branches in their original order", () => {
    const r = parseGhBytesSync(Uint8Array.from(atob(stockNumberGh.base64), char => char.charCodeAt(0)));
    expect(get(r,4)?.params.values).toEqual({kind:"FloatTree",value:[
      {path:[2,4],items:[8.75,-1.125]}, {path:[7,1],items:[12,12]},
    ]});
    expect(decodedTree(r,4)).toEqual([["{2;4}",[8.75,-1.125]],["{7;1}",[12,12]]]);
  });
  it("retains an ambiguous path or an incompatible live source without creating literal zeros", () => {
    for(const body of [number(4,tree([["{2}",[0]],["{2}",[7]]])),slider+number(4,source(7)+tree(branches))]){
      const r=parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk></Archive>`);
      expect(get(r,4)?.kind).toBe("gh.unmapped");
      expect(get(r,4)?.params.values).toBeUndefined();
      expect(get(r,4)?.params.gh_number_persistent.kind).toBe("String");
    }
  });
});

describe("stock GH Number keeps its archive and graph topology, not a fake slider", () => {
  // Independently generated GH_IO native Root/ArchiveVersion + type-6 f64,
  // raw DEFLATE; not XML in a .gh suffix and not a redistributed tutorial.
  const binaryFixture = () => parseGhBytesSync(Uint8Array.from(atob(stockNumberGh.base64), char => char.charCodeAt(0)), {catalog:fallbackCatalog});
  const cases: [string, number, [string, number[]][]][] = [
    ["single out-of-range scalar", 1, [["{0}", [-7.25]]]],
    ["ordered values with duplicates and negatives", 2, [["{0}", [-2, 4, 4, 0, -2]]]],
    ["two authored branches with distinct paths", 4, [["{2;4}", [8.75, -1.125]], ["{7;1}", [12, 12]]]],
    ["an authored empty branch", 5, [["{3}", []]]],
    ["inactive authored data behind a live source", 6, [["{8}", [99.25, -32.5]]]],
  ];

  describe.each(["native binary", "GHX"] as const)("%s serialization", encoding => {
    it.each(cases)("preserves %s through ordinary Blueprint serialization", (_, n, branches) => {
      const r = encoding === "native binary" ? binaryFixture()
        : load(slider + number(n, (n === 6 ? source(7) : "") + tree(branches)));
      const node = get(r, n);
      expect(node?.kind).toBe("gh.unmapped");
      for (const key of ["value", "number", "min", "max"]) expect(node?.params[key]).toBeUndefined();
      expect(decodedTree(r, n)).toEqual(branches);
      const reopened = deserializeTomo3DProject(serializeStandaloneBlueprint(r.graph, r.commentGroups));
      if (!reopened.ok || !reopened.project.blueprint) throw Error("Cannot reopen the imported graph");
      expect(decodedTree({ ...r, graph: reopened.project.blueprint }, n)).toEqual(branches);
      expect(r.warnings.find(w => w.includes(id(n)))).toContain("Native Number parameter evaluation is not yet supported");
    });
  });

  it("keeps the original trees and exact wire topology through a saved TOMO3D project", () => {
    const r = binaryFixture();
    const reopened = deserializeTomo3DProject(serializeTomo3DProjectStrict({
      blueprint: r.graph, commentGroups: r.commentGroups,
    }));
    if (!reopened.ok || !reopened.project.blueprint) throw Error("Cannot reopen the TOMO3D project");
    expect(reopened.project.blueprint.wires).toEqual(r.graph.wires);
    for (const [,n,branches] of cases) {
      expect(decodedTree({ ...r, graph: reopened.project.blueprint }, n)).toEqual(branches);
    }
  });

  it("keeps an explicit archive-level wire into Number and onward to a native Factor", () => {
    const r = load(slider + number(6, tree([["{8}", [99.25, -32.5]]])) + unit(6), wire(7, 6));
    expect(r.graph.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({ from_node: id(7), from_pin: "value", to_node: id(6), to_pin: "number" }),
      expect.objectContaining({ from_node: id(6), from_pin: "number", to_node: id(8), to_pin: "z" }),
    ]));
    expect(decodedTree(r, 6)).toEqual([["{8}", [99.25, -32.5]]]);
  });

  it("keeps ordinary Number input/output wires from native binary Source records", () => {
    const r = binaryFixture();
    expect(r.graph.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({ from_node: id(7), to_node: id(6), to_pin: "number" }),
      expect.objectContaining({ from_node: id(1), to_node: id(8), to_pin: "z" }),
      expect.objectContaining({ from_node: id(2), to_node: id(9), to_pin: "x" }),
      expect.objectContaining({ from_node: id(3), to_node: id(9), to_pin: "y" }),
    ]));
  });

  it("does not drop existing Number → Range Steps and silently use the old Steps literal", () => {
    const range = object(9, "9445ca40-cc73-4861-a455-146308676855", "Range",
      port("input", 92, "Domain", field("Value", "3,8")) + port("input", 93, "Steps", source(6)) +
      port("output", 94, "Range"));
    const r = load(number(6, tree([["{0}", [5]]])) + range);
    expect(r.graph.wires).toContainEqual(expect.objectContaining({ from_node: id(6), from_pin: "number", to_node: id(9), to_pin: "count" }));
  });

  it.each(["Source item", "archive Wire"])("keeps a Number connected to Twist.Start via %s instead of using its first 0 as the default", format => {
    const twist = object(11, id(710), "Twist", port("input", 111, "Geometry") +
      port("input", 112, "Angle", field("Value", 0.25)) +
      port("input", 113, "Start", format === "Source item" ? source(6) : "") +
      port("input", 114, "End", field("Value", 1)) + port("output", 115, "Geometry"));
    const r = load(number(6, tree([["{0}", [0, 0.5]]])) + twist, format === "archive Wire" ? wire(6, 113) : "");
    expect(get(r, 11)?.kind).toBe("gh.unmapped");
    expect(r.graph.wires).toContainEqual(expect.objectContaining({ from_node: id(6), to_node: id(11), to_pin: "start" }));
  });

  it("still collapses duplicate Relay records from the same stock Number output", () => {
    const relay = object(4, relayGuid, "Relay", source(6) + field("Bounds", "250,95,24,18"));
    const r = load(number(6, tree([["{0}", [6.75]]])) + relay + unit(4), wire(6, 4));
    expect(get(r, 4)).toBeUndefined();
    expect(r.commentGroups).toContainEqual(expect.objectContaining({ id: `gh_relay_${id(4)}` }));
    expect(r.graph.wires).toContainEqual(expect.objectContaining({ from_node: id(6), from_pin: "number", to_node: id(8), to_pin: "z" }));
  });

  it("keeps the genuinely authored stock Slider and existing live Relay path operational", () => {
    const sphere = object(10, "dabc854d-f50e-408a-b001-d043c7de151d", "Sphere",
      port("input", 101, "Base", source(82)) + port("output", 102, "Sphere"));
    const r = load(slider + object(4, relayGuid, "Relay", source(7)) + unit(4) + sphere, wire(7, 4));
    expect(get(r, 7)).toMatchObject({ kind: "input.float_slider", params: {
      value: { kind: "Float", value: 6.75 }, min: { kind: "Float", value: -12 }, max: { kind: "Float", value: 20 },
    } });
    expect(r.graph.wires).toContainEqual(expect.objectContaining({ from_node: id(7), from_pin: "value", to_node: id(8), to_pin: "z" }));
    expect(r.graph.wires).toContainEqual(expect.objectContaining({ from_node: id(8), from_pin: "vec", to_node: id(10), to_pin: "center" }));
    expect(r.warnings).toEqual([]);
  });

  it("does not reclassify an unrelated compatibility node by its display name", () => {
    const r = load(object(6, id(177), "Number", field("Value", 4.25) + field("Minimum", -5) + field("Maximum", 10)));
    expect(get(r, 6)).toMatchObject({ kind: "input.float_slider", params: { value: { kind: "Float", value: 4.25 } } });
  });
});
