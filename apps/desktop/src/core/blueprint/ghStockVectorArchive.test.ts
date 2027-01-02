import { expect, it } from "vitest";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";
import { GH_CIRCLE_CNR_GUID, readStockCircleCnr } from "./ghStockCircleCnrArchive";
import { GH_DIVIDE_CURVE_GUID, GH_REPEAT_DATA_GUID, GH_SHORTEST_LIST_GUID, GH_STOCK_VECTOR_GUID, readStockListArchive } from "./ghStockListArchive";

const guid = (i: number) => `b446edf3-ad5b-49e1-9983-${String(i).padStart(12, "0")}`;
const item = (name: string, text: string, type = "10", index?: number): ArchiveNode =>
  ({ tag: "Item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, text, children: [] });
const chunk = (tag: string, children: ArchiveNode[], index?: number): ArchiveNode =>
  ({ tag, attrs: index === undefined ? {} : { index: String(index) }, text: "", children });
const by = (node: ArchiveNode, name: string) => archiveEntries(node).find(n => archiveLabel(n) === name);
const named = (node: ArchiveNode, name: string) => archiveEntries(node).filter(n => archiveLabel(n) === name);

const object = (id: number, group: string, name: string, children: ArchiveNode[]) =>
  chunk("Object", [item("GUID", group, "9"), item("Name", name), chunk("Container", [
    item("InstanceGuid", guid(id), "9"), item("Name", name), item("NickName", name), ...children,
  ])]);
const sources = (...ids: string[]) => [item("SourceCount", String(ids.length), "3"), ...ids.map((id, i) =>
  item("Source", id, "9", i))];
const tree = (...rows: [string, ArchiveNode[]][]) => chunk("PersistentData", [
  item("Count", String(rows.length), "3"), ...rows.map(([path, data], j) => chunk("Branch", [
    item("Path", path), item("Count", String(data.length), "3"),
    ...data.map((datum, k) => chunk("Item", [datum], k)),
  ], j)),
]);
const port = (dir: "input" | "output", i: number, id: number, name: string, extra: ArchiveNode[] = []) =>
  chunk(`param_${dir}`, [item("InstanceGuid", guid(id), "9"), item("Name", name), ...extra], i);
const divide = () => object(1, GH_DIVIDE_CURVE_GUID, "Divide Curve", [
  port("input", 0, 10, "Curve"), port("input", 1, 11, "Count", [tree(["{0}", [item("number", "10", "3")]])]),
  port("input", 2, 12, "Kinks", [tree(["{0}", [item("boolean", "False", "1")]])]),
  port("output", 0, 13, "Points", [item("Access", "1", "3")]), port("output", 1, 14, "Tangents"), port("output", 2, 15, "Parameters"),
]);
const vector = (id: number, refs: string[], data: ArchiveNode[] = [], classId = GH_STOCK_VECTOR_GUID) =>
  object(id, classId, "Vector", [...sources(...refs), ...data]);
const load = (...objects: ArchiveNode[]) =>
  parseGhxString(`<Archive><chunk name="DefinitionObjects">${objects.map(xmlChunk).join("")}</chunk></Archive>`);
const read = (g: ReturnType<typeof load>["graph"], id: string) =>
  readStockListArchive(g.nodes.find(n => n.id === id)?.params.gh_stock_list_original)!;
const cold = (g: ReturnType<typeof load>["graph"]) => parseGhxString(exportBlueprintToGhx(g).xml).graph;
const wireEnds = (g: ReturnType<typeof load>["graph"]) =>
  g.wires.map(w => [w.from_node, w.from_pin, w.to_node, w.to_pin]);

it("keeps a stock standalone Vector connected to Divide Curve's genuine list output across two exchanges", () => {
  const loaded = load(divide(), vector(2, [guid(13)]), vector(3, [guid(2)]), vector(4, [guid(2)]));
  expect(loaded.warnings.some(warning => warning.includes("Vector conversions are not evaluated natively"))).toBe(true);
  let g = loaded.graph;
  const expected = [[guid(1), "points", guid(2), "vec"], [guid(2), "vec", guid(3), "vec"], [guid(2), "vec", guid(4), "vec"]];
  for (let round = 0; round < 3; round++, g = cold(g)) {
    expect(wireEnds(g)).toEqual(expected);
    expect(g.nodes.find(n => n.id === guid(1))?.kind).toBe("list.curve_divide");
    expect(g.nodes.find(n => n.id === guid(2))).toMatchObject({ kind: "gh.unmapped", params: {
      gh_stock_list_original: { kind: "String", value: expect.stringContaining(GH_STOCK_VECTOR_GUID) },
    } });
    expect(g.nodes.find(n => n.id === guid(2))?.params.x).toBeUndefined();
    expect(read(g, guid(1)).ports.map(p => p.instance)).toEqual([10, 11, 12, 13, 14, 15].map(guid));
    expect(read(g, guid(2))).toMatchObject({ instance: guid(2), sources: [guid(13)], ports: [] });
    expect(read(g, guid(3)).sources).toEqual([guid(2)]);
    expect(read(g, guid(4)).sources).toEqual([guid(2)]);
  }
});

it("retains each typed Vector value, branch path and duplicate without evaluating dormant data", () => {
  const xyz = (text: string) => item("vector", text, "51");
  const data = tree(["{2;4}", [xyz("2.75,-4.625,-0"), xyz("-1.125,0,8.375")]],
    ["{3}", []], ["{7;1}", [xyz("9,1.25,-3"), xyz("9,1.25,-3")]]);
  const g = load(divide(), vector(2, [guid(13)], [data], `{${GH_STOCK_VECTOR_GUID.toUpperCase()}}`)).graph;
  const r = cold(cold(g));
  expect(wireEnds(r)).toEqual([[guid(1), "points", guid(2), "vec"]]);
  expect(r.nodes.find(n => n.id === guid(2))?.kind).toBe("gh.unmapped");
  const persistent = by(read(r, guid(2)).container, "PersistentData")!;
  const branch = (branch: ArchiveNode) => [by(branch, "Path")!.text, named(branch, "Item").map(row => {
    const value = by(row, "vector")!;
    return [value.attrs.type_code, value.children.map(axis => axis.text)];
  })];
  expect(named(persistent, "Branch").map(branch)).toEqual([
    ["{2;4}", [["51", ["2.75", "-4.625", "-0"]], ["51", ["-1.125", "0", "8.375"]]]],
    ["{3}", []], ["{7;1}", [["51", ["9", "1.25", "-3"]], ["51", ["9", "1.25", "-3"]]]],
  ]);
});

it("uses current wires and source port UUIDs after edits, without resurrecting removed links", () => {
  const g = load(divide(), vector(2, [guid(13)]), vector(3, [guid(2)])).graph;
  const first = g.wires.find(w => w.to_node === guid(2))!;
  g.wires = g.wires.filter(w => w !== first);
  const removed = cold(cold(g));
  expect(wireEnds(removed)).toEqual([[guid(2), "vec", guid(3), "vec"]]);
  expect(read(removed, guid(2)).sources).toEqual([]);
  expect(by(read(removed, guid(2)).container, "SourceCount")?.text).toBe("0");

  g.wires.unshift({ ...first, from_pin: "gh_divide_tangents" });
  const edited = cold(cold(g));
  expect(wireEnds(edited)).toEqual([[guid(1), "gh_divide_tangents", guid(2), "vec"], [guid(2), "vec", guid(3), "vec"]]);
  expect(read(edited, guid(2)).sources).toEqual([guid(14)]);
  expect(by(read(edited, guid(2)).container, "SourceCount")?.text).toBe("1");
});

it("keeps unresolved original Source addresses with their order only until the live socket is edited", () => {
  const r = load(divide(), vector(2, [guid(16), guid(13)])).graph;
  expect(wireEnds(r)).toEqual([[guid(1), "points", guid(2), "vec"]]);
  const again = cold(cold(r));
  expect(read(again, guid(2)).sources).toEqual([guid(16), guid(13)]);
  again.wires = [];
  expect(read(cold(again), guid(2)).sources).toEqual([]);
});

it("preserves committed count edits at the stock Divide Curve source and does not remint an existing parameter", () => {
  const g = load(divide(), vector(2, [guid(13)]), vector(3, [guid(2)])).graph;
  const div = g.nodes.find(n => n.id === guid(1))!, vec = g.nodes.find(n => n.id === guid(2))!;
  div.params.count = { kind: "Int", value: 17 };
  div.params.gh_divide_kinks = { kind: "Bool", value: true };
  g.nodes.push({ ...vec, id: "copied-vector", params: { ...vec.params } });
  g.wires.push({ ...g.wires[0], id: "new-vector-link", to_node: "copied-vector" });
  const r = cold(cold(g));
  expect(r.nodes.find(n => n.id === guid(1))?.params).toMatchObject({
    count: { kind: "Int", value: 17 }, gh_divide_kinks: { kind: "Bool", value: true },
  });
  expect(read(r, guid(2)).instance).toBe(guid(2));
  const [copy] = r.nodes.filter(n => n.params.gh_stock_list_original && ![1, 2, 3].map(guid).includes(n.id));
  expect(copy).toBeDefined();
  expect(read(r, copy.id).sources).toEqual([guid(13)]);
  expect(read(r, copy.id).instance).not.toBe(guid(2));
  expect(wireEnds(r)).toContainEqual([guid(1), "points", copy.id, "vec"]);
});

it("does not turn a different class using the same Vector label into a stock Vector archive", () => {
  const other = load(vector(2, [], [], guid(20))).graph.nodes[0];
  expect(other.params.gh_stock_list_original).toBeUndefined();
});


it("keeps one source socket per mixed Vector, CNR and list fanout on both GHX rounds", () => {
  const cnr = object(3, GH_CIRCLE_CNR_GUID, "Circle CNR", [
    port("input", 0, 30, "Center", sources(guid(13))), port("input", 1, 31, "Normal", sources(guid(2))),
    port("input", 2, 32, "Radius", sources(guid(61))), port("output", 0, 33, "Circle"),
  ]);
  const shortest = object(4, GH_SHORTEST_LIST_GUID, "Shortest List", [
    item("TrimMode", "2", "3"), chunk("ParameterData", [
      ...[13, 2, 33].map((n, i) => chunk("InputParam", [
        item("InstanceGuid", guid(40 + i), "9"), item("Name", `List ${i}`), ...sources(guid(n)),
      ], i)),
      chunk("OutputParam", [item("InstanceGuid", guid(43), "9"), item("Name", "List A")], 0),
    ]),
  ]);
  const repeat = object(5, GH_REPEAT_DATA_GUID, "Repeat Data", [
    port("input", 0, 50, "Data", sources(guid(43))), port("input", 1, 51, "Length", sources(guid(61))),
    port("output", 0, 52, "Data"),
  ]);
  const opaque = object(6, guid(60), "Opaque number producer", [port("output", 0, 61, "NumberValues")]);
  let g = load(divide(), vector(2, [guid(13)]), cnr, shortest, repeat, opaque).graph;
  for (let i = 0; i < 3; i++) {
    const c = readStockCircleCnr(g.nodes.find(n => n.id === guid(3))?.params.gh_stock_circle_cnr_original)!;
    const list = read(g, guid(4)), repeat = read(g, guid(5));
    expect(c.instance).toBe(guid(3));
    expect(c.ports.map(p => [p.pin, p.instance])).toEqual([
      ["center", guid(30)], ["normal", guid(31)], ["radius", guid(32)], ["curve", guid(33)],
    ]);
    expect(read(g, guid(2)).sources).toEqual([guid(13)]);
    expect(c.ports.slice(0, 2).map(p => by(p.node, "Source")?.text)).toEqual([guid(13), guid(2)]);
    expect(list.ports.filter(p => p.direction === "in").map(p => [p.instance, by(p.node, "Source")?.text]))
      .toEqual([[guid(40), guid(13)], [guid(41), guid(2)], [guid(42), guid(33)]]);
    expect(by(list.container, "TrimMode")?.text).toBe("2");
    const radius = by(c.ports[2].node, "Source")?.text;
    expect(radius).toBeTruthy();
    expect(by(repeat.ports[0].node, "Source")?.text).toBe(guid(43));
    expect(by(repeat.ports[1].node, "Source")?.text).toBe(radius);
    expect(wireEnds(g)).toEqual(expect.arrayContaining([
      [guid(1), "points", guid(2), "vec"], [guid(1), "points", guid(3), "center"], [guid(1), "points", guid(4), "list_a"],
      [guid(2), "vec", guid(3), "normal"], [guid(2), "vec", guid(4), "list_b"],
      [guid(3), "curve", guid(4), "list_c"], [guid(4), "list_a", guid(5), "data"],
    ]));
    const numberLinks = g.wires.filter(w =>
      (w.to_node === guid(3) && w.to_pin === "radius") || (w.to_node === guid(5) && w.to_pin === "length"));
    expect(numberLinks).toHaveLength(2);
    expect(numberLinks[0].from_node).toBe(numberLinks[1].from_node);
    expect(numberLinks[0].from_pin).toBe(numberLinks[1].from_pin);
    if (i < 2) g = cold(g);
  }
});
