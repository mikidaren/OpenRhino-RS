import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject } from "../projectIO";
import { parseGhxString } from "./ghImport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

const textGuid = "3ede854e-c753-40eb-84cb-b48008f14fd4";
const numberGuid = "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312";
const id = (n: number) => `4e011808-ae9c-44aa-a22e-${n.toString().padStart(12, "0")}`;
const field = (name: string, value: string, type?: number) =>
  `<item name="${name}"${type === undefined ? "" : ` type_code="${type}"`}>${value}</item>`;
const object = (guid: string, n: number, name: string, children: string) =>
  `<chunk name="Object">${field("GUID", guid)}<chunk name="Container">
    ${field("Name", name)}${field("InstanceGuid", id(n))}${children}
  </chunk></chunk>`;
const source = (n: number) => field("Source", id(n));
const port = (direction: string, n: number, children = "") =>
  `<chunk name="param_${direction}">${field("InstanceGuid", id(n))}${field("Name", "Text")}${children}</chunk>`;
const tree = (body: string) => `<chunk name="PersistentData">${body}</chunk>`;
const branch = (n: number, path: string, body: string) =>
  `<chunk name="Branch" index="${n}">${field("Path", path)}<chunks>${body}</chunks></chunk>`;
const item = (n: number, body: string) => `<chunk name="Item" index="${n}">${body}</chunk>`;
const parse = (objects: string) => parseGhxString(`<Archive><chunk name="DefinitionObjects">${objects}</chunk></Archive>`);
const stockText = (data: string) => object(textGuid, 1, "Text", port("input", 11, source(2)) + port("output", 12) + data);

interface ArchiveNode {
  tag: string;
  attrs: Record<string, string>;
  text: string;
  children: ArchiveNode[];
}
const name = (x: ArchiveNode) => (x.attrs.name ?? x.tag).toLowerCase();
function entries(node: ArchiveNode): ArchiveNode[] {
  return node.children.flatMap(c => ["items", "chunks"].includes(c.tag.toLowerCase()) ? entries(c) : [c]);
}

describe("opaque Grasshopper persistence", () => {
  it("preserves stored Text paths and record order without evaluating text or dropping wires", () => {
    const text = (n: number, value: string) => item(n, field("null_string", "false", 1) + field("string", value, 10));
    const data = tree(
      branch(2, "{9}", text(0, "0") + item(1, field("null_string", "true", 1)) + text(2, "0")) +
      branch(1, "{3}", "") + branch(0, "{9}", text(0, "")),
    );
    const privateTree = `<chunk name="OtherArchive">${tree(branch(0, "{99}", text(0, "not-owned")))}</chunk>`;
    const slider = object("57da07bd-ecab-415d-9d86-af36d7073abc", 2, "Number Slider", field("Value", "4"));
    const target = object(textGuid, 3, "Text receiver", port("input", 13, source(12)));
    const report = parse(slider + stockText(data + privateTree) + target);
    const node = report.graph.nodes.find(n => n.id === id(1))!;
    expect(node.kind).toBe("gh.unmapped");
    for (const key of ["value", "values", "string", "null_string"]) expect(node.params[key]).toBeUndefined();
    const opaque = node.params.gh_persistent_original;
    if (opaque?.kind !== "String") throw Error("Missing opaque Text tree");
    expect(opaque.value).not.toContain("not-owned");
    const rows = entries(JSON.parse(opaque.value)).filter(x => name(x) === "branch").map(row => [
      row.attrs.index, entries(row).find(x => name(x) === "path")?.text,
      entries(row).filter(x => name(x) === "item").map(x =>
        entries(x).map(leaf => [name(leaf), leaf.attrs.type_code, leaf.text])),
    ]);
    const zero = [["null_string", "1", "false"], ["string", "10", "0"]];
    expect(rows).toEqual([
      ["2", "{9}", [zero, [["null_string", "1", "true"]], zero]],
      ["1", "{3}", []],
      ["0", "{9}", [[["null_string", "1", "false"], ["string", "10", ""]]]],
    ]);
    expect(report.graph.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({ from_node: id(2), to_node: id(1) }),
      expect.objectContaining({ from_node: id(1), to_node: id(3) }),
    ]));
    const reopened = deserializeTomo3DProject(serializeStandaloneBlueprint(report.graph, report.commentGroups));
    if (!reopened.ok || !reopened.project.blueprint) throw Error("Could not reopen Text archive");
    expect(reopened.project.blueprint.nodes.find(n => n.id === id(1))?.params.gh_persistent_original).toEqual(opaque);
    expect(reopened.project.blueprint.wires).toEqual(report.graph.wires);
  });

  it("does not mistake a sibling or a nested document for the parameter's own Text archive", () => {
    const privateTree = tree(branch(0, "{99}", item(0, field("string", "not-owned", 10))));
    const nested = tree(branch(0, "{9}", item(0, `<chunk name="Archive">${privateTree}</chunk>`)));
    for (const data of [`<chunk name="OtherArchive">${privateTree}</chunk>`, nested]) {
      const node = parse(stockText(data)).graph.nodes.find(n => n.id === id(1))!;
      expect(node.kind).toBe("gh.unmapped");
      expect(node.params.gh_persistent_original).toBeUndefined();
      expect(node.params.string).toBeUndefined();
      expect(node.params.values).toBeUndefined();
    }
  });

  it("retains both duplicate Number Tree version records without activating either interpretation", () => {
    const v2 = "2:[[[2],[-1]]]";
    const marker = (value: string) => field("TOMO3D_NumberTree", value);
    const data = tree(branch(0, "{2}", item(0, field("number", "0", 6))));
    const read = (markers: string) => parse(object(numberGuid, 1, "Number", markers + data))
      .graph.nodes.find(n => n.id === id(1))!;
    expect(read(marker(v2)).params.values).toEqual({ kind: "FloatTree", value: [{ path: [-1], items: [0] }] });
    expect(read(marker("1")).params.values).toEqual({ kind: "FloatTree", value: [{ path: [2], items: [0] }] });
    const repeated = read(marker(v2) + marker(v2));
    expect(repeated.params.values).toEqual(read(marker(v2)).params.values);
    expect(repeated.params.gh_number_tree_markers).toEqual({ kind: "String", value: JSON.stringify([v2, v2]) });
    const ambiguous = read(marker(v2) + marker("1"));
    expect(ambiguous.kind).toBe("gh.unmapped");
    expect(ambiguous.params.gh_number_tree_markers).toEqual({ kind: "String", value: JSON.stringify([v2, "1"]) });
    expect(ambiguous.params.gh_number_persistent?.kind).toBe("String");
    expect(ambiguous.params.values).toBeUndefined();
    expect(ambiguous.params.value).toBeUndefined();
  });
});
