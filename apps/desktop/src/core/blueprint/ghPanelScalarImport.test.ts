import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject } from "../projectIO";
import { parseGhxString } from "./ghImport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

const id = (n: number) => `8426b122-080d-42be-81cd-${n.toString(16).padStart(12, "0")}`;
const item = (name: string, value: number | string) => `<item name="${name}">${value}</item>`;
const source = (n: number) => item("Source", id(n));
const node = (n: number, guid: string, name: string, body: string, nick = name) =>
  `<chunk name="Object">${item("GUID", guid)}<chunk name="Container">${item("InstanceGuid", id(n))}${item("Name", name)}${item("NickName", nick)}${body}</chunk></chunk>`;
const param = (dir: "input" | "output", n: number, name: string, nick: string, body = "") =>
  `<chunk name="param_${dir}">${item("InstanceGuid", id(n))}${item("Name", name)}${item("NickName", nick)}${body}</chunk>`;
const panelGUID = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const panel = (text: string, extra = "", guid = panelGUID) =>
  node(1, guid, "Panel", item("Description", "Original input") + item("Bounds", "96,316,43,20") +
    item("UserText", text) + extra, "Authored value");
const sphere = (body = source(1)) => node(2, "dabc854d-f50e-408a-b001-d043c7de151d", "Sphere",
  param("input", 21, "Base", "B") + param("input", 22, "Radius", "R", body) + param("output", 23, "Sphere", "S"));
const unitZ = node(3, "9103c240-a6a9-4223-9b42-dbd19bf38e2b", "Unit Z",
  param("input", 31, "Factor", "F", source(1)) + param("output", 32, "Unit vector", "V"), "Z");
const listLength = node(4, "1817fd29-20ae-4503-b542-f0fb651e67d7", "List Length",
  param("input", 41, "List", "L", source(1)));
const note = node(5, panelGUID, "Panel", source(1), "Text sink");
const wire = (from: number, to: number) => `<Wire From="${id(from)}" To="${id(to)}" FromIndex="0"/>`;
const load = (body: string, wires = "") =>
  parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk>${wires}</Archive>`);
const get = (r: ReturnType<typeof load>, n = 1) => r.graph.nodes.find(node => node.id === id(n));
const routes = (r: ReturnType<typeof load>) => r.graph.wires.map(w => [w.from_node, w.from_pin, w.to_node, w.to_pin]);

describe("Grasshopper stock numeric Panel at known Float inputs", () => {
  it.each([
    ["0.5", 0.5], ["7", 7], ["  +2.50e-1  ", 0.25], ["-.625", -0.625], ["0", 0], ["007", 7],
  ])("feeds %s to both live Float inputs without losing original text or metadata", (text, numeric) => {
    const r = load(panel(text) + sphere() + unitZ);
    expect(get(r)).toMatchObject({
      kind: "input.float_literal",
      label: "Authored value",
      position: [96, 316],
      params: {
        value: {kind: "Float", value: numeric},
        user_text: {kind: "String", value: text},
        description: {kind: "String", value: "Original input"},
      },
    });
    expect(routes(r)).toEqual(expect.arrayContaining([
      [id(1), "value", id(2), "radius"], [id(1), "value", id(3), "z"],
    ]));
    expect(r.warnings).toEqual([]);
  });

  it("resolves an explicit archive wire to the actual Sphere Radius GUID", () => {
    const r = load(panel("0.5") + sphere(""), wire(1, 22));
    expect(get(r)?.params.value).toEqual({kind: "Float", value: 0.5});
    expect(routes(r)).toContainEqual([id(1), "value", id(2), "radius"]);
  });

  it("cold-decodes the editable value, unchanged source text, and original endpoints", () => {
    const r = load(panel("+007") + sphere() + unitZ);
    const n = get(r)!;
    n.params.value = {kind: "Float", value: 9};
    const saved = deserializeTomo3DProject(serializeStandaloneBlueprint(r.graph, r.commentGroups));
    if (!saved.ok || !saved.project.blueprint) throw Error("Panel graph did not cold-decode");
    expect(saved.project.blueprint.nodes.find(node => node.id === id(1))).toEqual(n);
    expect(saved.project.blueprint.wires).toEqual(r.graph.wires);
  });

  it.each(["1 to 3", "0.5 m", "3\r\n4", "3\n", "True", "Infinity", "2e999", ""])(
    "retains non-scalar authored text %j even at an otherwise numeric sink", text => {
      const r = load(panel(text) + sphere());
      expect(get(r)).toMatchObject({kind: "gh.unmapped", params: {user_text: {kind: "String", value: text}}});
      expect(get(r)?.params.value).toBeUndefined();
      expect(routes(r)).toContainEqual([id(1), "panel", id(2), "radius"]);
    },
  );

  it.each([
    ["standalone display text", "", ""],
    ["a mixed Float and text sink", sphere() + note, ""],
    ["a list-only consumer", listLength, ""],
    ["a Float and list sink", sphere() + listLength, ""],
    ["an unresolved consumer alongside a valid Float", sphere(), wire(1, 99)],
  ])("keeps the original Panel for %s", (_, sinks, wires) => {
    const r = load(panel("007") + sinks, wires);
    expect(get(r)).toMatchObject({kind: "gh.unmapped", params: {user_text: {kind: "String", value: "007"}}});
    expect(get(r)?.params.value).toBeUndefined();
    if (sinks.includes("Sphere")) expect(routes(r)).toContainEqual([id(1), "panel", id(2), "radius"]);
  });

  it("does not substitute dormant Panel text for a live upstream source", () => {
    const slider = node(6, "57da07bd-ecab-415d-9d86-af36d7073abc", "Number Slider", item("Value", 4));
    const embedded = load(panel("7", source(6)) + slider + sphere());
    const external = load(panel("7") + slider + sphere(), wire(6, 1));
    expect(routes(embedded)).toContainEqual([id(6), "value", id(1), "panel"]);
    expect(routes(external)).toContainEqual([id(6), "value", id(1), "panel"]);
    for (const r of [embedded, external, load(panel("7", item("SourceCount", 1)) + sphere())]) {
      expect(get(r)?.kind).toBe("gh.unmapped");
      expect(get(r)?.params.value).toBeUndefined();
      expect(routes(r)).toContainEqual([id(1), "panel", id(2), "radius"]);
    }
  });

  it("does not collapse the other source at a multi-source Float input", () => {
    const slider = node(6, "57da07bd-ecab-415d-9d86-af36d7073abc", "Number Slider", item("Value", 4));
    for (const r of [
      load(panel("7") + slider + sphere(source(1) + source(6))),
      load(panel("7") + slider + sphere(""), wire(1, 22) + wire(6, 22)),
    ]) {
      expect(get(r)?.kind).toBe("gh.unmapped");
      expect(routes(r)).toEqual(expect.arrayContaining([
        [id(1), "panel", id(2), "radius"], [id(6), "value", id(2), "radius"],
      ]));
    }
  });

  it("does not promote a Panel when the same socket has an unresolved authored source", () => {
    const r = load(panel("7") + sphere(""), wire(1, 22) + wire(99, 22));
    expect(get(r)?.kind).toBe("gh.unmapped");
    expect(routes(r)).toContainEqual([id(1), "panel", id(2), "radius"]);
    expect(r.warnings.some(w => w.includes(id(99)))).toBe(true);
  });

  it("keeps a Float Panel when an unrelated socket has an unresolved source", () => {
    const r = load(panel("7") + sphere(""), wire(1, 22) + wire(99, 21));
    expect(get(r)?.params.value).toEqual({kind: "Float", value: 7});
    expect(routes(r)).toContainEqual([id(1), "value", id(2), "radius"]);
  });

  it("counts an incompatible source skipped by wire lowering as a separate authored input", () => {
    const mul = node(7, id(70), "Multiplication",
      param("input", 71, "A", "A") + param("input", 72, "B", "B") + param("output", 73, "Result", "R"));
    const r = load(panel("7") + mul + unitZ, wire(1, 71) + wire(32, 71));
    expect(get(r)?.kind).toBe("gh.unmapped");
    expect(routes(r)).toContainEqual([id(1), "panel", id(7), "a"]);
    expect(r.warnings.some(w => w.includes("Skipped Grasshopper wire") && w.includes("incompatible pin types"))).toBe(true);
  });

  it("does not count an explicit duplicate of an embedded source as another source", () => {
    const r = load(panel("7") + sphere(), wire(1, 22));
    expect(get(r)?.params.value).toEqual({kind: "Float", value: 7});
    expect(routes(r).filter(([from, , to]) => from === id(1) && to === id(2))).toEqual([[id(1), "value", id(2), "radius"]]);
  });

  it("does not recognize a foreign component merely named Panel", () => {
    const r = load(panel("0.5", "", id(71)) + sphere());
    expect(get(r)?.kind).toBe("gh.unmapped");
  });
});
