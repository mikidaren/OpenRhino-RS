import { expect, it } from "vitest";
import { deserializeTomo3DProject } from "../projectIO";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

const guid = (i: number) => "00000000-0000-4000-8000-" + String(i).padStart(12, "0");
const f = (key: string, v: string | number, code = "10", type = "gh_string") =>
  `<item name="${key}" type_name="${type}" type_code="${code}">${v}</item>`;
const g = (key: string, i: number) => f(key, guid(i), "9", "gh_guid");
const port = (tag: string, i: number, name: string, uid: number, source?: number, datum = "") =>
  `<chunk name="${tag}" index="${i}"><items>${g("InstanceGuid",uid)}${f("Name",name)}${source === undefined ? "" : g("Source",source)}</items>${datum ? `<chunks><chunk name="PersistentData"><chunks><chunk name="Branch" index="0"><chunks><chunk name="Item" index="0"><items>${datum}</items></chunk></chunks></chunk></chunks></chunk></chunks>` : ""}</chunk>`;
const stock = "59daf374-bc21-4a5e-8282-5504fb7ae9ae";
const obj = (name: string, id: number, slots: string, type = guid(99)) =>
  `<chunk name="Object"><items>${f("GUID",type,"9","gh_guid")}${f("Name",name)}</items><chunks><chunk name="Container"><items>${g("InstanceGuid",id)}${f("Name",name)}</items><chunks>${slots}</chunks></chunk></chunks></chunk>`;
const xml = `<Archive><chunks><chunk name="Definition"><chunks><chunk name="DefinitionObjects"><chunks>
${obj("Point Tree Producer",1,port("OutputParam",0,"Point",11))}
${obj("Index Producer",2,port("OutputParam",0,"Index",12))}
${obj("Boolean Producer",3,port("OutputParam",0,"Boolean",13))}
${obj("List Item",4,`<chunk name="ParameterData"><items>${g("InputId",31)}</items><chunks>
${port("InputParam",2,"Wrap",23,13,f("boolean","false","1","gh_bool"))}
${port("InputParam",0,"List",21,11)}
${port("InputParam",1,"Index",22,12,f("number",-3,"3","gh_int32"))}
${port("OutputParam",1,"Item",25)}
${port("OutputParam",0,"Item",24)}
</chunks></chunk>`,stock)}
${obj("Base Sink",5,port("InputParam",0,"In",26,24))}
${obj("Offset Sink",6,port("InputParam",0,"In",27,25))}
</chunks></chunk></chunks></chunk></chunks></Archive>`;

it("preserves 3 live inputs, original UUIDs/defaults, and independent indexed outputs through .orbp and GHX", () => {
  const imported = parseGhxString(xml);
  const item = imported.graph.nodes.find(n => n.id === guid(4))!;
  expect(item.kind).toBe("gh.unmapped");
  const archive = item.params.gh_list_item_original;
  if (archive?.kind !== "String") throw new Error("Missing original List Item archive");
  for (const id of [11,12,13,21,22,23,24,25,31]) expect(archive.value).toContain(guid(id));
  const saved = deserializeTomo3DProject(serializeStandaloneBlueprint(imported.graph, imported.commentGroups));
  if (!saved.ok) throw new Error(saved.error);
  const graph = saved.project.blueprint;
  expect(graph.wires).toEqual(imported.graph.wires);
  const { xml: output } = exportBlueprintToGhx(graph);
  expect(output).toContain(stock);
  expect(output).toContain('name="number" type_name="gh_int32" type_code="3">-3</item>');
  expect(output).toContain('name="boolean" type_name="gh_bool" type_code="1">false</item>');
  const opened = parseGhxString(output).graph;
  const target = opened.nodes.find(n => n.label === item.label)!;
  expect(target.params.gh_list_item_original).toEqual(archive);
  // The existing generic exporter changes unrelated component labels.
  // Object order gives identity correspondence for this non-lowered graph.
  const producerGuids = [...output.matchAll(/<chunk name="Container"><items count="\d+"><item name="InstanceGuid"[^>]*>([^<]*)/g)];
  expect(producerGuids).toHaveLength(graph.nodes.length);
  const n = new Map(producerGuids.map((match,i) => [match[1],graph.nodes[i].label]));
  expect(opened.wires.filter(w => w.to_node === target.id).map(w =>
    [n.get(w.from_node),w.to_pin]).sort()).toEqual([
    ["Boolean Producer","wrap"],["Index Producer","index"],["Point Tree Producer","list"],
  ]);
  expect(opened.wires.filter(w => w.from_node === target.id).map(w =>
    [w.from_pin,n.get(w.to_node)]).sort()).toEqual([["item","Base Sink"],["out_1","Offset Sink"]]);
});

it("does not resurrect a removed live Wrap source from the retained original UUID", () => {
  const {graph} = parseGhxString(xml);
  const item = graph.nodes.find(n => n.id === guid(4))!;
  expect(graph.wires.some(w => w.to_node === item.id && w.to_pin === "wrap")).toBe(true);
  const reopened = parseGhxString(exportBlueprintToGhx({
    ...graph, wires: graph.wires.filter(w => w.to_node !== item.id || w.to_pin !== "wrap"),
  }).xml).graph;
  const restored = reopened.nodes.find(n => n.params.gh_list_item_original)!;
  const archive = restored.params.gh_list_item_original;
  if (archive?.kind !== "String") throw new Error("Missing original List Item archive");
  expect(archive.value).toContain(guid(13));
  expect(reopened.wires.some(w => w.to_node === restored.id && w.to_pin === "wrap")).toBe(false);
});

it("keeps supported native Series to in-range List Item", () => {
  const stockSeries = "e64c5fb1-845c-4ab1-8911-5f338516ba67";
  const numeric = xml.replace(obj("Point Tree Producer",1,port("OutputParam",0,"Point",11)),
    obj("Series",1,port("OutputParam",0,"Series",11),stockSeries))
    .replace(port("InputParam",2,"Wrap",23,13,f("boolean","false","1","gh_bool")),
      port("InputParam",2,"Wrap",23,undefined,f("boolean","true","1","gh_bool")))
    .replace(port("InputParam",1,"Index",22,12,f("number",-3,"3","gh_int32")),
      port("InputParam",1,"Index",22,undefined,f("number",2,"3","gh_int32")))
    .replace(port("OutputParam",1,"Item",25), "")
    .replace(port("InputParam",0,"List",21,11),port("InputParam",0,"List",21,11).replace("</items>",f("NickName","L")+"</items>"))
    .replace(obj("Offset Sink",6,port("InputParam",0,"In",27,25)),"");
  const {graph} = parseGhxString(numeric);
  expect(graph.nodes.find(n => n.id === guid(4))).toMatchObject({
    kind:"list.get_float", params:{index:{kind:"Int",value:2}},
  });
  expect(graph.wires).toEqual(expect.arrayContaining([expect.objectContaining({
    from_node:guid(1),from_pin:"values",to_node:guid(4),to_pin:"values",
  })]));
  const {xml: output} = exportBlueprintToGhx(graph);
  expect(output).toContain(stock);
  const reopened = parseGhxString(output).graph;
  const item = reopened.nodes.find(n => n.kind === "list.get_float")!;
  expect(item.params.index).toEqual({kind:"Int",value:2});
  expect(reopened.wires.some(w => w.to_node === item.id && w.to_pin === "values")).toBe(true);
  expect(reopened.wires.some(w => w.from_node === item.id && w.from_pin === "value")).toBe(true);

  const archived = item.params.gh_list_item_original;
  item.params.index = {kind:"Int", value:3};
  const saved = deserializeTomo3DProject(serializeStandaloneBlueprint(reopened, []));
  if (!saved.ok) throw new Error(saved.error);
  const changed = parseGhxString(exportBlueprintToGhx(saved.project.blueprint).xml).graph;
  const edited = changed.nodes.find(n => n.kind === "list.get_float")!;
  expect(edited.params.index).toEqual({kind:"Int", value:3});
  expect(edited.params.gh_list_item_original).toEqual(archived);

  const series = changed.nodes.find(n => n.kind === "list.series")!;
  const wire = {id:"author-index-wire", from_node:series.id, from_pin:"values", to_node:edited.id, to_pin:"index"};
  const indexDriver = {id:"index-driver", kind:"input.int_slider", label:"Index Driver",
    position:[0,0] as [number,number], params:{value:{kind:"Int" as const,value:2}}};
  const withDriver = {...changed,nodes:[...changed.nodes,indexDriver],wires:[...changed.wires,
    {...wire,from_node:indexDriver.id,from_pin:"value"}]};
  const attached = parseGhxString(exportBlueprintToGhx(withDriver).xml).graph;
  const linked = attached.nodes.find(n => n.kind === "list.get_float")!;
  const link = attached.wires.find(w => w.to_node === linked.id && w.to_pin === "index")!;
  expect(link).toBeDefined();
  expect(linked.params.index).toEqual({kind:"Int", value:3});
  const detached = {...attached,wires:attached.wires.filter(w => w.id !== link.id)};
  const disconnected = parseGhxString(exportBlueprintToGhx(detached).xml).graph;
  const unlinked = disconnected.nodes.find(n => n.kind === "list.get_float")!;
  expect(disconnected.wires.some(w => w.to_node === unlinked.id && w.to_pin === "index")).toBe(false);
  expect(unlinked.params.index).toEqual({kind:"Int", value:3});
  const reconnected = parseGhxString(exportBlueprintToGhx({...detached,wires:[...detached.wires,link]}).xml).graph;
  const reattached = reconnected.nodes.find(n => n.kind === "list.get_float")!;
  expect(reconnected.wires.filter(w => w.to_node === reattached.id && w.to_pin === "index")).toHaveLength(1);
  expect(reattached.params.index).toEqual({kind:"Int", value:3});
});
