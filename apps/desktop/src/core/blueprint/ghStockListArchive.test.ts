import { describe, expect, it } from "vitest";
import type { BlueprintGraph, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { archiveEntries, archiveLabel, type ArchiveNode } from "./ghListItemArchive";
import { GH_REPEAT_DATA_GUID, GH_SHORTEST_LIST_GUID, readStockListArchive } from "./ghStockListArchive";
import { GH_PANEL_GUID } from "./ghStockPanelArchive";

const uid = (i: number) => `aa00000b-00c0-400d-800e-${String(i).padStart(12, "0")}`;
const sizes = [[1, 2], [10, 20, 30], [0.2, 0.4, 0.6, 0.8, 1]];
const axes = ["x", "y", "z"];
const items = (body: string) => `<items>${body}</items>`;
const chunk = (name: string, body: string, index?: number) =>
  `<chunk name="${name}"${index === undefined ? "" : ` index="${index}"`}>${body}</chunk>`;
const field = (name: string, value: string | number, type = 10, index?: number) =>
  `<item name="${name}" type_code="${type}"${index === undefined ? "" : ` index="${index}"`}>${value}</item>`;
const object = (component: string, id: number, name: string, body = "", config = "") =>
  chunk("Object", items(field("GUID", component, 9) + field("Name", name)) +
    chunk("Container", items(field("InstanceGuid", uid(id), 9) + field("Name", name) + config) + body));
const port = (tag: string, index: number, id: number, name: string, source?: number, access = true) =>
  chunk(tag, items(field("InstanceGuid", uid(id), 9) + field("Name", name) + field("Optional", "False", 1) +
    (access ? field("Access", 1, 3) : "") +
    field("SourceCount", source === undefined ? 0 : 1, 3) +
    (source === undefined ? "" : field("Source", uid(source), 9, 0))), index);
const number = (id: number, values: number[]) => object("3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312", id, "Number",
  chunk("PersistentData", items(field("Count", 1, 3)) + chunk("Branch",
    items(field("Path", "{0}") + field("Count", values.length, 3)) +
    values.map((v, i) => chunk("Item", items(field("number", v, 6)), i)).join(""), 0)));
const point = (id: number, source: number) => object("3581f42a-9592-4549-bd6b-1c0fc39d067b", id, "Construct Point",
  axes.map((axis, i) => port("param_input", i, id + 100 + i, axis.toUpperCase(), source + i, false)).join(""));
const panel = (id: number, source: number) => object(GH_PANEL_GUID, id, "Panel", "", field("SourceCount", 1, 3) +
  field("Source", uid(source), 9, 0) + field("UserText", ""));
const shortest = (classId = GH_SHORTEST_LIST_GUID, middle = 2) => {
  const labels = ["List (A)", "List (B)", "List (C)"];
  const types = (name: string) => labels.map((_, i) => field(name, uid(998), 9, i)).join("");
  // Deliberately serialize the ports out of order: the declared index, not
  // presentation name or archive order, is their identity.
  return object(classId, 40, "Shortest List", chunk("ParameterData",
    items(field("InputCount", 3, 3) + types("InputId") + field("OutputCount", 3, 3) + types("OutputId")) +
    [2, 0, 1].map(i => port("InputParam", i, 50 + i, labels[i], [1, middle, 3][i])).join("") +
    [1, 2, 0].map(i => port("OutputParam", i, 60 + i, labels[i])).join("")), field("TrimMode", 2, 3));
};
const repeat = (i: number) => object(GH_REPEAT_DATA_GUID, 70 + i, "Repeat Data",
  port("param_input", 0, 80 + i, "Data", 1 + i) + port("param_input", 1, 90 + i, "Length", 110, false) +
  port("param_output", 0, 100 + i, "Data"));
const fixture = (classId?: string, middle?: number) => `<Archive>${chunk("DefinitionObjects", [
  ...sizes.map((value, i) => number(i + 1, value)), number(4, [90, 92]), number(5, [21, 22]),
  object("57da07bd-ecab-415d-9d86-af36d7073abc", 6, "Number Slider", chunk("Slider",
    items(field("Interval", 1, 3) + field("Digits", 3, 3) + field("Min", 0, 6) + field("Max", 10, 6) + field("Value", 4, 6)))),
  object(uid(999), 7, "Opaque interval source", port("param_output", 0, 110, "End", undefined, false)),
  shortest(classId, middle), ...axes.map((_, i) => repeat(i)),
  point(200, 60), point(210, 100),
  ...axes.flatMap((_, i) => [panel(230 + i, 60 + i), panel(240 + i, 100 + i)]),
].join(""))}</Archive>`;

const read = (node: ArchiveNode, name: string) => archiveEntries(node).find(field => archiveLabel(field) === name);
const type = (node: ArchiveNode | undefined) => node?.attrs.type_code ?? node?.attrs.type;
const graphNode = (graph: BlueprintGraph, id: string) => graph.nodes.find(n => n.id === id)!;
const input = (graph: BlueprintGraph, id: string, pin?: string) =>
  graph.wires.filter(w => w.to_node === id && (!pin || w.to_pin === pin));
const output = (graph: BlueprintGraph, id: string) => graph.wires.filter(w => w.from_node === id);
const ar = (graph: BlueprintGraph, id: number) => readStockListArchive(graphNode(graph, uid(id)).params.gh_stock_list_original)!;
const sources = (port: ArchiveNode) => archiveEntries(port).filter(p => archiveLabel(p) === "Source");
const round = (graph: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(graph).xml);
const outboundPins = (graph: BlueprintGraph, id: string) =>
  output(graph, id).map(w => `${w.from_pin}/${w.to_pin}`).sort();

function checkShortest(graph: BlueprintGraph) {
  const a=ar(graph, 40);
  expect(graphNode(graph, uid(40)).kind).toBe("gh.unmapped");
  expect([GH_SHORTEST_LIST_GUID, `{${GH_SHORTEST_LIST_GUID}}`])
    .toContain(read(a.root, "GUID")?.text.trim().toLowerCase());
  const trim=read(a.container, "TrimMode");
  expect([type(trim), trim?.text]).toEqual(["3", "2"]);
  expect(archiveLabel(a.section)).toBe("ParameterData");
  for (const side of ["Input", "Output"]) {
    const size = read(a.section, `${side}Count`);
    expect([type(size), size?.text]).toEqual(["3", "3"]);
    expect(archiveEntries(a.section).filter(e => archiveLabel(e) === `${side}Id`)
      .map(e => [e.attrs.index, type(e), e.text])).toEqual(["0","1","2"].map(i => [i,"9",uid(998)]));
  }
  expect(a.ports.map(p => [p.direction, p.index, p.instance])).toEqual([
    ["in",2,uid(52)],["in",0,uid(50)],["in",1,uid(51)],
    ["out",1,uid(61)],["out",2,uid(62)],["out",0,uid(60)],
  ]);
  for (const p of a.ports) {
    expect([type(read(p.node, "Access")), read(p.node, "Access")?.text]).toEqual(["3","1"]);
    expect([type(read(p.node, "Optional")), read(p.node, "Optional")?.text]).toEqual(["1","False"]);
  }
}
function expectSources(graph: BlueprintGraph, id: number, pin: string, expected: number) {
  const stored = ar(graph,id).ports.find(p => p.direction === "in" && p.pin === pin)!.node;
  const count = read(stored, "SourceCount");
  expect([type(count), count?.text]).toEqual(["3", String(expected)]);
  expect(sources(stored).map(s => [type(s), s.attrs.index])).toEqual(
    Array.from({length:expected}, (_, i) => ["9",String(i)]));
  expect(input(graph,uid(id),pin)).toHaveLength(expected);
  return sources(stored).map(s => s.text);
}
const valueLists = (graph: BlueprintGraph, wires: Wire[]) => wires.map(w => {
  const value = graphNode(graph, w.from_node).params.values;
  return value?.kind === "FloatList" ? value.value : undefined;
});

describe("stock list archives (data exchange, not a native solver)", () => {
  it("keeps nested configuration and direct fixed sockets with the same fanout for two GHX cycles", () => {
    let report = parseGhxString(fixture());
    for (let i = 0; i < 2; ++i) {
      report = round(report.graph);
      const {graph}=report;
      checkShortest(graph);
      expect(input(graph,uid(40))).toHaveLength(3);
      expect(outboundPins(graph,uid(40))).toEqual([
        "list_a/panel", "list_a/x", "list_b/panel", "list_b/y", "list_c/panel", "list_c/z",
      ]);
      const sharedLength: string[] = [];
      for (const [i, axis] of axes.entries()) {
        const pin = `list_${"abc"[i]}`;
        expectSources(graph,40,pin,1);
        expect(valueLists(graph,input(graph,uid(40),pin))).toEqual([sizes[i]]);
        const r = ar(graph, 70 + i);
        expect(graphNode(graph, uid(70+i)).kind).toBe("gh.unmapped");
        expect(read(r.root, "GUID")?.text).toBe(GH_REPEAT_DATA_GUID);
        expect(r.section).toBe(r.container);
        expect(r.ports.map(p => [p.direction,p.index,p.pin,p.instance,read(p.node,"Access")?.text])).toEqual([
          ["in",0,"data",uid(80+i),"1"], ["in",1,"length",uid(90+i),undefined], ["out",0,"data",uid(100+i),"1"],
        ]);
        expect(r.ports.every(p => read(p.node,"Optional")?.text === "False")).toBe(true);
        expect(read(r.ports[2].node,"SourceCount")?.text).toBe("0");
        expectSources(graph,70+i,"data",1);
        sharedLength.push(...expectSources(graph,70+i,"length",1));
        expect(input(graph,uid(70+i),"length")[0].from_pin).toBe("end");
        expect(outboundPins(graph,uid(70+i))).toEqual([`data/${axis}`,"data/panel"].sort());
      }
      expect(new Set(sharedLength).size).toBe(1);
      expect(report.warnings.filter(w => /without native evaluation/.test(w))).toHaveLength(4);
    }
  });

  it("drops deleted sources without reviving fanout, and follows the current ordered replacement links", () => {
    const {graph} = parseGhxString(fixture());
    const filtered = graph.wires.filter(w => !(w.to_node === uid(40) && w.to_pin === "list_b" ||
      w.from_node === uid(40) && w.from_pin === "list_b" && w.to_pin === "panel" ||
      w.to_node === uid(70) && w.to_pin === "length"));
    const deleted = { ...graph, wires: filtered };
    const edited = { ...deleted, wires: [...filtered,
      { id:"list-new-1",from_node:uid(4),from_pin:"values",to_node:uid(40),to_pin:"list_b" },
      { id:"list-new-2",from_node:uid(5),from_pin:"values",to_node:uid(40),to_pin:"list_b" },
      { id:"length-new",from_node:uid(6),from_pin:"value",to_node:uid(70),to_pin:"length" },
    ] };
    let a = deleted, b = edited;
    for (let i = 0; i < 2; ++i) {
      a = round(a).graph;
      b = round(b).graph;
      checkShortest(a);
      checkShortest(b);
      expectSources(a,40,"list_b",0);
      expectSources(a,70,"length",0);
      expectSources(b,40,"list_b",2);
      expectSources(b,70,"length",1);
      expect(valueLists(b,input(b,uid(40),"list_b"))).toEqual([[90,92],[21,22]]);
      const replacement = input(b,uid(70),"length")[0];
      expect(graphNode(b,replacement.from_node).params.value).toEqual({ kind: "Int", value: 4 });
      for (const current of [a,b]) {
        expect(input(current,uid(71),"length")[0].from_pin).toBe("end");
        expect(input(current,uid(72),"length")[0].from_pin).toBe("end");
        expect(outboundPins(current,uid(40))).toEqual([
          "list_a/panel", "list_a/x", "list_b/y", "list_c/panel", "list_c/z",
        ]);
        expect(outboundPins(current,uid(70))).toEqual(["data/panel","data/x"]);
      }
    }
  });

  it.each([false, true])("retains case-insensitive stock UUIDs and their Source references (braces=%s)", braces => {
    const xml = fixture().replace(/(<item name="(?:GUID|InstanceGuid|Source)"[^>]*>)([a-f0-9-]{36})(<\/item>)/gi,
      (_, lead, id, tail) => lead + (braces ? `{${id.toUpperCase()}}` : id.toUpperCase()) + tail);
    const original = parseGhxString(xml).graph;
    const node = original.nodes.find(n => n.id.toLowerCase() === uid(40))!;
    expect(readStockListArchive(node.params.gh_stock_list_original)?.instance).toBe(uid(40));
    const reopened = round(round(original).graph).graph;
    checkShortest(reopened);
    expect(input(reopened,uid(40))).toHaveLength(3);
    expect(outboundPins(reopened,uid(40))).toEqual([
      "list_a/panel", "list_a/x", "list_b/panel", "list_b/y", "list_c/panel", "list_c/z",
    ]);
    for (let i = 0; i < 3; i++) {
      expect(ar(reopened,70+i).ports.map(p => p.instance)).toEqual([uid(80+i),uid(90+i),uid(100+i)]);
      expect(input(reopened,uid(70+i))).toHaveLength(2);
      expect(output(reopened,uid(70+i))).toHaveLength(2);
    }
  });

  it("does not forge a stock class from a matching label or create a live edge for a missing source", () => {
    const alias = parseGhxString(fixture(uid(890)));
    expect(graphNode(alias.graph,uid(40)).kind).toBe("gh.unmapped");
    expect(graphNode(alias.graph,uid(40)).params.gh_stock_list_original).toBeUndefined();
    expect(exportBlueprintToGhx(alias.graph).xml).not.toContain(GH_SHORTEST_LIST_GUID);
    for (const malformed of [`{${GH_SHORTEST_LIST_GUID}`, `{{${GH_SHORTEST_LIST_GUID}}}`, `z${GH_SHORTEST_LIST_GUID.slice(1)}`]) {
      const {graph}=parseGhxString(fixture(malformed));
      expect(graphNode(graph,uid(40)).params.gh_stock_list_original).toBeUndefined();
    }
    const orphan = parseGhxString(fixture(undefined, 898));
    expect(graphNode(orphan.graph,uid(40)).kind).toBe("gh.unmapped");
    expect(orphan.warnings.some(w => w.includes("Skipped Grasshopper wire") && w.includes(uid(898)))).toBe(true);
    expect(input(orphan.graph,uid(40),"list_b")).toHaveLength(0);
    expectSources(round(orphan.graph).graph,40,"list_b",0);
  });
});

it("allocates independent socket UUIDs when a stock node is copied in the editor", () => {
  const { graph } = parseGhxString(fixture());
  const original = graphNode(graph, uid(70));
  const copy = { ...original, id: "copied-repeat" };
  const graphCopy = { ...graph, nodes: [...graph.nodes, copy], wires: [
    ...graph.wires, ...input(graph, original.id).map(w => ({ ...w, id: "copy:" + w.id, to_node: copy.id })),
  ] };
  const result = round(graphCopy).graph;
  const newNode = result.nodes.find(n => ![70, 71, 72].some(i => n.id === uid(i)) && n.label === "Repeat Data")!;
  const originalPorts = ar(result, 70).ports.map(p => p.instance);
  const copiedPorts = readStockListArchive(newNode.params.gh_stock_list_original)!.ports.map(p => p.instance);
  expect(originalPorts).toEqual([uid(80), uid(90), uid(100)]);
  expect(copiedPorts).toHaveLength(3);
  expect(new Set([...originalPorts, ...copiedPorts]).size).toBe(6);
  expect(input(result, newNode.id).map(w => w.to_pin).sort()).toEqual(["data", "length"]);
});
