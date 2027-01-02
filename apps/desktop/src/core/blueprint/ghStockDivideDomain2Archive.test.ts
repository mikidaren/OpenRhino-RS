import { expect, it } from "vitest";
import type { BlueprintGraph } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";
import { GH_DIVIDE_DOMAIN2_GUID, readStockDivideDomain2 } from "./ghStockDivideDomain2Archive";
import { GH_CIRCLE_CNR_GUID, readStockCircleCnr } from "./ghStockCircleCnrArchive";
import { GH_DIVIDE_CURVE_GUID, GH_REPEAT_DATA_GUID, GH_SHORTEST_LIST_GUID, GH_STOCK_VECTOR_GUID, readStockListArchive } from "./ghStockListArchive";

const id = (n: number) => `8040fd61-a817-48ad-9e84-${String(n).padStart(12, "0")}`;
const item = (name: string, text: string, type = "10", index?: number): ArchiveNode =>
  ({ tag: "Item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, text, children: [] });
const chunk = (tag: string, children: ArchiveNode[], index?: number): ArchiveNode =>
  ({ tag, attrs: index === undefined ? {} : { index: String(index) }, text: "", children });
const named = (node: ArchiveNode, name: string) => archiveEntries(node).filter(c => archiveLabel(c) === name);
const field = (node: ArchiveNode, name: string) => named(node, name)[0];
const object = (classId: string, n: number, name: string, body: ArchiveNode[], nickname = name) => chunk("Object", [
  item("GUID", classId, "9"), item("Name", name), chunk("Container", [
    item("InstanceGuid", id(n), "9"), item("Name", name), item("NickName", nickname), ...body,
  ]),
]);
const sources = (...addresses: string[]) => [item("SourceCount", String(addresses.length), "3"),
  ...addresses.map((value, i) => item("Source", value, "9", i))];
const port = (dir: "in" | "out", index: number, n: number, name: string, fields: ArchiveNode[] = []) =>
  chunk(`param_${dir}put`, [item("InstanceGuid", id(n), "9"), item("Name", name), ...fields], index);
const data = (...branches: [string, number[]][]) => chunk("PersistentData", [item("Count", String(branches.length), "3"),
  ...branches.map(([path, values], i) => chunk("Branch", [item("Path", path), item("Count", String(values.length), "3"),
    ...values.map((val, j) => chunk("Item", [item("number", String(val), "3")], j))], i)),
]);
const slider = (n: number, value: number) => object("57da07bd-ecab-415d-9d86-af36d7073abc", n, "Number Slider", [
  ...sources(), chunk("Slider", [item("Interval", "1", "3"), item("Digits", "3", "3"),
    item("Min", "1", "6"), item("Max", "40", "6"), item("Value", String(value), "6")]),
]);
const divider = (classId = GH_DIVIDE_DOMAIN2_GUID) => object(classId, 4, "Divide Domain²", [
  // The factory indices, not arbitrary serialization order, own these sockets.
  port("in", 2, 42, "V Count", [...sources(id(3)), data(["{7;2}", [13, 13]], ["{9}", []])]),
  port("in", 0, 40, "Domain", sources(id(1))),
  port("in", 1, 41, "U Count", [...sources(id(2)), data(["{0}", [7]])]),
  port("out", 0, 43, "Segments", [...sources(), item("Access", "1", "3")]),
], "Div");
const fixture = (classId?: string) => [
  object("deaf8653-5528-4286-807c-3de8b8dad781", 1, "Surface", sources()),
  slider(2, 5), slider(3, 9), slider(7, 23), divider(classId),
  object(id(99), 5, "Surface consumer", [port("in", 0, 50, "Domain", sources(id(43)))]),
  object(id(98), 6, "Domain consumer", [port("in", 0, 60, "Partitions", sources(id(43)))]),
];
const load = (objects: ArchiveNode[]) => parseGhxString(
  `<Archive><chunk name="DefinitionObjects">${objects.map(xmlChunk).join("")}</chunk></Archive>`);
const round = (graph: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(graph).xml).graph;
const slot = (g: BlueprintGraph, pin: string) => readStockDivideDomain2(
  g.nodes.find(n => n.id === id(4))?.params.gh_stock_divide_domain2_original)!.ports.find(p => p.pin === pin)!;

it("preserves both slider wires, three Source addresses, fixed UUIDs and the Segments fanout on two GHX rounds", () => {
  const loaded = load(fixture(`{${GH_DIVIDE_DOMAIN2_GUID.toUpperCase()}}`));
  expect(loaded.warnings.some(w => w.includes("without evaluating Grasshopper surface subdivision as numeric division"))).toBe(true);
  let g = loaded.graph;
  for (let i = 0; i < 3; i++) {
    expect(g.nodes.find(n => n.id === id(4))?.kind).toBe("gh.unmapped");
    const ins = g.wires.filter(w => w.to_node === id(4));
    expect(ins.map(w => w.to_pin).sort()).toEqual(["domain", "u_count", "v_count"]);
    expect(ins.find(w => w.to_pin === "u_count")?.from_node).toBe(id(2));
    expect(ins.find(w => w.to_pin === "v_count")?.from_node).toBe(id(3));
    expect(g.nodes.find(n => n.id === id(2))?.params.value).toEqual({ kind: "Int", value: 5 });
    expect(g.nodes.find(n => n.id === id(3))?.params.value).toEqual({ kind: "Int", value: 9 });
    for (const [pin, portId, address] of [["domain", 40, 1], ["u_count", 41, 2], ["v_count", 42, 3]] as const) {
      expect(slot(g, pin).instance).toBe(id(portId));
      expect(field(slot(g, pin).node, "Source").text).toBe(id(address));
    }
    const output = slot(g, "segments").node;
    expect(field(output, "InstanceGuid").text).toBe(id(43));
    expect(field(output, "Access").text).toBe("1");
    expect(g.wires.filter(w => w.from_node === id(4)).map(w => [w.from_pin, w.to_pin])).toEqual([
      ["segments", "domain"], ["segments", "partitions"],
    ]);
    if (i < 2) g = round(g);
  }
});

it("retains dormant count Int32 branches on rewire or deletion without resurrecting V's original source", () => {
  const g = load(fixture()).graph;
  const v = g.wires.find(w => w.to_node === id(4) && w.to_pin === "v_count")!;
  v.from_node = id(7);
  let edited = round(round(g));
  const moved = edited.wires.find(w => w.to_node === id(4) && w.to_pin === "v_count")!;
  expect(edited.nodes.find(n => n.id === moved.from_node)?.params.value).toEqual({ kind: "Int", value: 23 });
  expect(field(slot(edited, "v_count").node, "Source").text).toBe(moved.from_node);
  expect(moved.from_node).not.toBe(id(3));
  edited.wires = edited.wires.filter(w => w !== moved);
  edited = round(round(edited));
  const storedV = slot(edited, "v_count").node;
  expect(field(storedV, "SourceCount").text).toBe("0");
  expect(field(storedV, "Source")).toBeUndefined();
  expect(edited.wires.some(w => w.to_node === id(4) && w.to_pin === "v_count")).toBe(false);
  expect(field(slot(edited, "u_count").node, "Source").text).toBe(id(2));
  expect(named(field(storedV, "PersistentData"), "Branch").map(branch => [
    field(branch, "Path").text, named(branch, "Item").map(leaf => {
      const datum = field(leaf, "number");
      return [datum.attrs.type_code, datum.text];
    }),
  ])).toEqual([["{7;2}", [["3", "13"], ["3", "13"]]], ["{9}", []]]);
});

it("keeps the actual scalar Division class native and does not assume a lookalike uses Domain² ports", () => {
  const scalar = object("9c85271f-89fa-4e9f-9f4a-d75802120ccc", 21, "Division", [
    port("in", 0, 210, "A", sources(id(2))), port("in", 1, 211, "B", sources(id(3))), port("out", 0, 212, "Result"),
  ], "Div");
  const g = load([...fixture(id(999)), scalar]).graph;
  expect(g.nodes.find(n => n.id === id(21))?.kind).toBe("math.div");
  expect(g.wires.filter(w => w.to_node === id(21)).map(w => w.to_pin).sort()).toEqual(["a", "b"]);
  expect(g.nodes.find(n => n.id === id(4))?.params.gh_stock_divide_domain2_original).toBeUndefined();
});

it("roundtrips mixed Divide Domain², Vector, Divide Curve, CNR and list branches with shared original output addresses", () => {
  const dividerCurve = object(GH_DIVIDE_CURVE_GUID, 31, "Divide Curve", [
    port("in", 0, 310, "Curve"), port("in", 1, 311, "Count"), port("in", 2, 312, "Kinks"),
    port("out", 0, 313, "Points"), port("out", 1, 314, "Tangents"), port("out", 2, 315, "Parameters"),
  ]);
  const vector = object(GH_STOCK_VECTOR_GUID, 32, "Vector", sources(id(313)));
  const cnr = object(GH_CIRCLE_CNR_GUID, 33, "Circle CNR", [
    port("in", 0, 330, "Center", sources(id(313))), port("in", 1, 331, "Normal", sources(id(32))),
    port("in", 2, 332, "Radius", sources(id(2))), port("out", 0, 333, "Circle"),
  ]);
  const shortest = object(GH_SHORTEST_LIST_GUID, 34, "Shortest List", [
    item("TrimMode", "2", "3"), chunk("ParameterData", [
      ...[313, 43, 333].map((n, i) => chunk("InputParam", [
        item("InstanceGuid", id(340+i), "9"), item("Name", `List ${i}`), ...sources(id(n)),
      ], i)),
      chunk("OutputParam", [item("InstanceGuid", id(343), "9"), item("Name", "List A")], 0),
    ]),
  ]);
  const repeat = object(GH_REPEAT_DATA_GUID, 35, "Repeat Data", [
    port("in", 0, 350, "Data", sources(id(343))), port("in", 1, 351, "Length", sources(id(2))),
    port("out", 0, 352, "Data"),
  ]);
  let g = load([...fixture(), dividerCurve, vector, cnr, shortest, repeat]).graph;
  const source = (p: ArchiveNode) => field(p, "Source")?.text;
  for (let i = 0; i < 3; i++) {
    const read = (n: number) => readStockListArchive(g.nodes.find(x => x.id === id(n))?.params.gh_stock_list_original)!;
    const c = readStockCircleCnr(g.nodes.find(n => n.id === id(33))?.params.gh_stock_circle_cnr_original)!;
    expect([read(31).flavor, read(32).flavor, read(34).flavor, read(35).flavor]).toEqual(["divide","vector","shortest","repeat"]);
    expect(g.nodes.find(n => n.id === id(31))?.kind).toBe("list.curve_divide");
    expect(read(31).ports.map(p => p.instance)).toContain(id(313));
    expect(read(32).sources).toEqual([id(313)]);
    expect(c.ports.filter(p => p.dir === "in").map(p => source(p.node))).toEqual([id(313),id(32),id(2)]);
    expect(read(34).ports.filter(p => p.direction === "in").map(p => source(p.node))).toEqual([id(313),id(43),id(333)]);
    expect(read(35).ports.filter(p => p.direction === "in").map(p => source(p.node))).toEqual([id(343),id(2)]);
    expect([source(slot(g, "u_count").node),source(slot(g, "v_count").node)]).toEqual([id(2),id(3)]);
    expect(g.wires.filter(w => w.from_node === id(31) && w.from_pin === "points").map(w => [w.to_node,w.to_pin])).toEqual([
      [id(32),"vec"],[id(33),"center"],[id(34),"list_a"],
    ]);
    expect(g.wires.filter(w => w.from_node === id(4) && w.from_pin === "segments").map(w => w.to_pin).sort())
      .toEqual(["domain","list_b","partitions"].sort());
    expect(g.wires.filter(w => w.from_node === id(2)).map(w => w.to_pin).sort()).toEqual(["length","radius","u_count"]);
    if (i < 2) g = round(g);
  }
});
