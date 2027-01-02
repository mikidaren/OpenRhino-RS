import { describe, expect, it } from "vitest";
import type { BlueprintGraph } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { archiveEntries, archiveLabel, type ArchiveNode } from "./ghListItemArchive";
import { GH_CIRCLE_CNR_GUID, readStockCircleCnr } from "./ghStockCircleCnrArchive";

const id = (n: number) => `abc00000-de00-400a-800b-${String(n).padStart(12, "0")}`;
const item = (name: string, text: string | number, type = 10, index?: number) =>
  `<item name="${name}" type_code="${type}"${index === undefined ? "" : ` index="${index}"`}>${text}</item>`;
const chunk = (name: string, body: string, index?: number) =>
  `<chunk name="${name}"${index === undefined ? "" : ` index="${index}"`}>${body}</chunk>`;
const port = (dir: string, index: number, guid: number, name: string, source?: number, extra = "") =>
  chunk(`param_${dir}`, item("InstanceGuid", id(guid), 9) + item("Name", name) + item("Optional", "False", 1) +
    item("SourceCount", source === undefined ? 0 : 1, 3) +
    (source === undefined ? "" : item("Source", id(source), 9, 0)) + extra, index);
const object = (guid: string, instance: number, name: string, ports: string) =>
  chunk("Object", item("GUID", guid, 9) + item("Name", name) +
    chunk("Container", item("InstanceGuid", id(instance), 9) + item("Name", name) + ports));
const stored = (datum: string) => chunk("PersistentData", item("Count", 1, 3) +
  chunk("Branch", item("Count", 1, 3) + item("Path", "{0}") + chunk("Item", datum, 0), 0));
const vector = (value: readonly number[]) => stored(item("vector",
  ["X", "Y", "Z"].map((axis, i) => `<${axis}>${value[i]}</${axis}>`).join(""), 51));
const evaluateGuid = "fc6979e4-7e91-4508-8e05-37c680779751";
const fixture = (
  { linked = true, normal = [0, 0, 1], guid = GH_CIRCLE_CNR_GUID }: {linked?: boolean;normal?: number[];guid?: string} = {},
) => `<Archive>${chunk("DefinitionObjects", [
  object(evaluateGuid, 1, "Evaluate Curve", port("output", 0, 11, "Point") + port("output", 1, 12, "Tangent")),
  object(id(99), 2, "Radius list", port("output", 0, 21, "Numbers")),
  object(id(98), 3, "Alternate vector", port("output", 0, 31, "New direction")),
  object(guid, 4, "Circle CNR",
    chunk("Attributes", item("Bounds", "30,40,62,64", 35) + item("Pivot", "61,72", 31)) +
    port("input", 0, 41, "Center", 11) +
    port("input", 1, 42, "Normal", linked ? 12 : undefined, vector(normal)) +
    port("input", 2, 43, "Radius", 21, stored(item("number", 1, 6))) +
    port("output", 0, 44, "Circle")),
  object(id(97), 5, "Circle sink A", port("input", 0, 51, "Profile", 44)),
  object(id(96), 6, "Circle sink B", port("input", 0, 61, "Profile", 44)),
  object(id(95), 7, "Normal sink", port("input", 0, 71, "Vector", 12)),
].join(""))}</Archive>`;

const node = (g: BlueprintGraph, i: number) => g.nodes.find(n => n.id === id(i))!;
const input = (g: BlueprintGraph, pin?: string) =>
  g.wires.filter(w => w.to_node === id(4) && (!pin || w.to_pin === pin));
const out = (g: BlueprintGraph) => g.wires.filter(w => w.from_node === id(4));
const archive = (g: BlueprintGraph) => readStockCircleCnr(node(g, 4).params.gh_stock_circle_cnr_original)!;
const entry = (node: ArchiveNode, name: string) => archiveEntries(node).find(n => archiveLabel(n) === name);
const childrenOf = (n: ArchiveNode, name: string) => archiveEntries(n).filter(n => archiveLabel(n) === name);
const round = (g: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(g).xml);

describe("stock Circle CNR archive", () => {
  it("keeps Center, Normal and Radius on their distinct slots and current sources through two round trips", () => {
    let g = parseGhxString(fixture()).graph;
    for (let i = 0; i < 3; i++) {
      expect(node(g, 4).kind).toBe("gh.unmapped");
      expect(node(g, 4).position).toEqual([30, 40]);
      expect(archive(g).ports.map(p => [p.dir, p.index, p.pin, p.instance])).toEqual([
        ["in",0,"center",id(41)],["in",1,"normal",id(42)],["in",2,"radius",id(43)],["out",0,"curve",id(44)],
      ]);
      expect(input(g).map(w => [w.from_pin,w.to_pin])).toEqual([
        ["point","center"],["tangent","normal"],["numbers","radius"],
      ]);
      expect(input(g,"center")[0].from_node).toBe(input(g,"normal")[0].from_node);
      expect(g.wires.filter(w => w.from_node === input(g,"normal")[0].from_node && w.from_pin === "tangent"))
        .toHaveLength(2);
      expect(out(g).map(w => w.from_pin)).toEqual(["curve","curve"]);
      expect(childrenOf(archive(g).ports[1].node,"PersistentData")).toHaveLength(1);
      expect(entry(archive(g).ports[2].node,"SourceCount")?.text).toBe("1");
      if (i < 2) g=round(g).graph;
    }
  });

  it("follows a Normal rewire, then removes the current Source without waking the dormant XY default", () => {
    const {graph}=parseGhxString(fixture());
    const replaced=graph.wires.map(w => w.to_node===id(4) && w.to_pin==="normal"
      ? { ...w, from_node:id(3), from_pin:"new_direction" } : w);
    const a=round({ ...graph, wires:replaced }).graph;
    expect(input(a,"normal").map(w=>w.from_pin)).toEqual(["new_direction"]);
    expect(input(a,"radius").map(w=>w.from_pin)).toEqual(["numbers"]);
    let detached={ ...a, wires:a.wires.filter(w => w.to_node!==id(4) || w.to_pin!=="normal") };
    for (let i = 0; i < 2; i++) {
      detached=round(detached).graph;
      expect(node(detached,4).kind).toBe("gh.unmapped");
      expect(input(detached,"normal")).toHaveLength(0);
      expect(input(detached,"radius")).toHaveLength(1);
      const normal=archive(detached).ports[1].node;
      expect(childrenOf(normal,"Source")).toHaveLength(0);
      expect(entry(normal,"SourceCount")?.text).toBe("0");
      expect(childrenOf(normal,"PersistentData")).toHaveLength(1);
    }
  });

  it("keeps an oblique stored Normal opaque, while the already supported fixed +Z path remains native", () => {
    const oblique=parseGhxString(fixture({linked:false,normal:[0,1,0]})).graph;
    expect(node(oblique,4).kind).toBe("gh.unmapped");
    const storedNormal=entry(archive(round(oblique).graph).ports[1].node,"PersistentData")!;
    const branch=entry(storedNormal,"Branch")!;
    const datum=entry(entry(branch,"Item")!,"vector")!;
    expect(datum.children.map(c=>c.text)).toEqual(["0","1","0"]);
    const xy=parseGhxString(fixture({linked:false})).graph;
    expect(node(xy,4).kind).toBe("curve.circle");
    expect(input(xy).map(w=>w.to_pin)).toEqual(["center","radius"]);
  });

  it("treats braced UUIDs as the same stock identities without claiming a non-stock lookalike", () => {
    const wrapped=fixture().replace(/(<item name="(?:GUID|InstanceGuid|Source)"[^>]*>)([\da-f-]{36})(<\/item>)/gi,
      (_, pre, guid, post)=>pre+`{${guid.toUpperCase()}}`+post);
    const opened=round(parseGhxString(wrapped).graph).graph;
    expect(archive(opened).instance).toBe(id(4));
    expect(archive(opened).ports.map(p=>p.instance)).toEqual([id(41),id(42),id(43),id(44)]);
    expect(input(opened,"normal").map(w=>w.from_pin)).toEqual(["tangent"]);
    const unknown=parseGhxString(fixture({guid:id(999)})).graph;
    expect(node(unknown,4).params.gh_stock_circle_cnr_original).toBeUndefined();
  });
});
