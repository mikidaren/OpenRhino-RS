import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../projectIO";
import { parseGhxString } from "./ghImport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

const guid = {
  range: "9445ca40-cc73-4861-a455-146308676855",
  panel: "59e0b89a-e487-49f8-bab8-b5bab16be14c",
  slider: "57da07bd-ecab-415d-9d86-af36d7073abc",
  unitZ: "9103c240-a6a9-4223-9b42-dbd19bf38e2b",
  relay: "b6236720-8d88-4289-93c3-ac4c99f9b97b",
};
const id = (n: number) => `e760bbbc-d5d1-45e9-afde-${n.toString(16).padStart(12, "0")}`;
const item = (name: string, value: string | number, idx?: number) =>
  `<item name="${name}"${idx === undefined ? "" : ` index="${idx}"`}>${value}</item>`;
const source = (n: number) => item("Source", id(n), 0);
const obj = (n: number, type: string, name: string, fields: string, nick = name) =>
  `<chunk name="Object">${item("GUID", type)}<chunk name="Container">
  ${item("InstanceGuid", id(n))}${item("Name", name)}${item("NickName", nick)}${fields}</chunk></chunk>`;
const port = (dir: string, n: number, name: string, nick: string, fields = "") =>
  `<chunk name="param_${dir}">${item("InstanceGuid", id(n))}${item("Name", name)}${item("NickName", nick)}${fields}</chunk>`;
const branch = (path: string, datum: string) => `<chunk name="PersistentData">${item("Count", 1)}
  <chunks><chunk name="Branch" index="0"><items>${item("Path", path)}${item("Count", 1)}</items>
  <chunks><chunk name="Item" index="0">${datum}</chunk></chunks></chunk></chunks></chunk>`;
const domain = (a: number, b: number) => branch("{0}", `<item name="Interval" type_code="60">${a},${b}</item>`);
const slider = obj(2, guid.slider, "Number Slider",
  item("Value", 6) + item("Minimum", 0) + item("Maximum", 20));
const panel = obj(1, guid.panel, "Panel", item("UserText", "1 to 3"));
const range = (fields: string, nick = "Range") => obj(3, guid.range, "Range",
  port("input", 31, "Domain", "D", fields) +
  port("input", 32, "Steps", "N", source(2) + branch("{0}", item("number", 10))) +
  port("output", 33, "Range", "R"), nick);
const unit = obj(4, guid.unitZ, "Unit Z",
  port("input", 41, "Factor", "F", source(33)) + port("output", 42, "Unit vector", "V"));
const wire = (from: number, to: number, fromIndex = 0, toIndex = 0) =>
  `<Wire From="${id(from)}" To="${id(to)}" FromIndex="${fromIndex}" ToIndex="${toIndex}"/>`;
const load = (objs: string, wires = "") =>
  parseGhxString(`<Archive><chunk name="DefinitionObjects">${objs}</chunk>${wires}</Archive>`);
const get = (r: ReturnType<typeof load>, n: number) => r.graph.nodes.find(node => node.id === id(n));
const routes = (r: ReturnType<typeof load>) =>
  r.graph.wires.map(w => [w.from_node, w.from_pin, w.to_node, w.to_pin]);

describe("stock GH Range preserves the active Domain instead of computing the inactive one", () => {
  it.each([
    ["native indexed Source", source(1), ""],
    ["external Wire to Domain GUID", "", wire(1, 31)],
    ["external Wire to component input zero", "", wire(1, 3)],
  ])("keeps the real Domain through %s, the typed inactive tree and both other wires", (_, fields, wires) => {
    const r = load(panel + slider + range(domain(0, 1) + fields) + unit, wires);
    const node = get(r, 3);
    expect(node?.kind).toBe("gh.unmapped");
    expect(get(r, 1)?.params.user_text).toEqual({kind:"String",value:"1 to 3"});
    expect(node?.params.start).toBeUndefined();
    expect(node?.params.end).toBeUndefined();
    expect(node?.params.count_is_steps).toBeUndefined();
    const original = node?.params.gh_range_domain_persistent;
    expect(original).toMatchObject({ kind: "String", value: expect.stringContaining('"type_code":"60"') });
    expect(original).toMatchObject({ kind: "String", value: expect.stringContaining('"text":"0,1"') });
    expect(node?.params.gh_range_domain_sources).toEqual({
      kind:"String", value:JSON.stringify([{guid:id(1),...(wires ? {port:0} : {})}]),
    });
    expect(routes(r)).toEqual(expect.arrayContaining([
      [id(1), "panel", id(3), "domain"],
      [id(2), "value", id(3), "steps"],
      [id(3), "range", id(4), "z"],
    ]));
    expect(r.warnings.find(w => w.includes(id(3)))).toContain("instead of using the inactive default");
    expect(r.warnings.some(w => w.includes("Skipped Grasshopper Range input wire"))).toBe(false);
  });

  it("keeps the author's Relay output in provenance while retaining the edited source link", () => {
    const relay = obj(7, guid.relay, "Relay", source(1) + item("Bounds", "200,120,24,18"), "Domain route");
    const r = load(panel + relay + slider + range(domain(0, 1)) + unit, wire(7, 31));
    expect(get(r, 3)?.params.gh_range_domain_sources).toEqual({
      kind:"String", value:JSON.stringify([{guid:id(7),port:0}]),
    });
    expect(routes(r)).toContainEqual([id(1),"panel",id(3),"domain"]);
    expect(r.commentGroups).toContainEqual(expect.objectContaining({id:`gh_relay_${id(7)}`}));
  });

  it("does not use the stale default when an authored Domain source is missing", () => {
    const r = load(slider + range(domain(0, 1) + source(255)) + unit);
    const node = get(r, 3);
    expect(node?.kind).toBe("gh.unmapped");
    expect(node?.params.gh_range_domain_sources).toEqual({
      kind:"String", value:JSON.stringify([{guid:id(255)}]),
    });
    expect(node?.params.start).toBeUndefined();
    expect(routes(r)).toContainEqual([id(2),"value",id(3),"steps"]);
    expect(r.warnings.some(w=>w.includes("unresolved source")&&w.includes(id(255)))).toBe(true);
  });

  it("round-trips original Domain data and wires in .orbp and .tomo3d", () => {
    const r = load(panel + slider + range(domain(0, 1) + source(1)) + unit);
    for (const raw of [
      serializeStandaloneBlueprint(r.graph,r.commentGroups),
      serializeTomo3DProjectStrict({blueprint:r.graph,commentGroups:r.commentGroups}),
    ]) {
      const read=deserializeTomo3DProject(raw);
      if (!read.ok || !read.project.blueprint) throw Error("The authored Range graph did not reopen");
      expect(read.project.blueprint.nodes.find(n=>n.id===id(3))?.params).toEqual(get(r,3)?.params);
      expect(read.project.blueprint.wires).toEqual(r.graph.wires);
    }
  });

  it.each([[0, 1], [1, 3], [-2.5, 4.125], [3, 1], [2.5, 2.5]])
  ("keeps an ordinary literal %s..%s and a live Steps input active", (start, end) => {
    const r = load(slider + range(domain(start, end), "+") + unit);
    const node = get(r, 3);
    expect(node?.kind).toBe("list.range");
    expect(node?.params.start).toEqual({kind:"Float",value:start});
    expect(node?.params.end).toEqual({kind:"Float",value:end});
    expect(node?.params.count_is_steps).toEqual({kind:"Bool",value:true});
    expect(node?.params.gh_range_domain_sources).toBeUndefined();
    expect(routes(r)).toContainEqual([id(2),"value",id(3),"count"]);
    expect(routes(r)).toContainEqual([id(3),"values",id(4),"z"]);
    expect(r.warnings.some(w=>w.includes("not yet evaluated"))).toBe(false);
  });
});
