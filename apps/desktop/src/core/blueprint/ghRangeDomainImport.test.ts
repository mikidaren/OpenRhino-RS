import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../projectIO";
import { parseGhxString } from "./ghImport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

const guid = {
  range: "9445ca40-cc73-4861-a455-146308676855",
  panel: "59e0b89a-e487-49f8-bab8-b5bab16be14c",
  construct: "d1a28e95-cf96-4936-bf34-8bf142d731bf",
  deconstruct: "825ea536-aebb-41e9-af32-8baeb2ecb590",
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
const panelText = (n: number, text: string, fields = "") => obj(n, guid.panel, "Panel", item("UserText", text) + fields);
const panel = panelText(1, "1 to 3");
const range = (fields: string, nick = "Range", steps = 2) => obj(3, guid.range, "Range",
  port("input", 31, "Domain", "D", fields) +
  port("input", 32, "Steps", "N", source(steps) + branch("{0}", item("number", 10))) +
  port("output", 33, "Range", "R"), nick);
const construct = (a: string, b: string, type = guid.construct) => obj(8, type, "Construct Domain",
  port("input", 81, "Domain start", "A", a) + port("input", 82, "Domain end", "B", b) +
  port("output", 83, "Domain", "I"), "Dom");
const deconstruct = (fields: string) => obj(9, guid.deconstruct, "Deconstruct Domain",
  port("input", 91, "Domain", "I", fields) +
  port("output", 92, "Start", "S") + port("output", 93, "End", "E"), "DeDomain");
const unit = obj(4, guid.unitZ, "Unit Z",
  port("input", 41, "Factor", "F", source(33)) + port("output", 42, "Unit vector", "V"));
const wire = (from: number, to: number, fromIndex = 0, toIndex = 0) =>
  `<Wire From="${id(from)}" To="${id(to)}" FromIndex="${fromIndex}" ToIndex="${toIndex}"/>`;
const load = (objs: string, wires = "") =>
  parseGhxString(`<Archive><chunk name="DefinitionObjects">${objs}</chunk>${wires}</Archive>`);
const get = (r: ReturnType<typeof load>, n: number) => r.graph.nodes.find(node => node.id === id(n));
const routes = (r: ReturnType<typeof load>) =>
  r.graph.wires.map(w => [w.from_node, w.from_pin, w.to_node, w.to_pin]);

describe("stock GH Range evaluates the active oriented Domain instead of the inactive default", () => {
  it.each([
    ["native indexed Source", source(1), ""],
    ["external Wire to Domain GUID", "", wire(1, 31)],
    ["external Wire to component input zero", "", wire(1, 3)],
  ])("evaluates the real Domain through %s, preserving the inactive tree and other wires", (_, fields, wires) => {
    const r = load(panel + slider + range(domain(0, 1) + fields) + unit, wires);
    const node = get(r, 3);
    expect(node?.kind).toBe("list.domain_range");
    expect(get(r, 1)?.kind).toBe("math.construct_domain");
    expect(get(r, 1)?.params.start).toEqual({ kind: "Float", value: 1 });
    expect(get(r, 1)?.params.end).toEqual({ kind: "Float", value: 3 });
    expect(get(r, 1)?.params.gh_domain_original).toMatchObject({kind:"String",value:expect.stringContaining("1 to 3")});
    expect(get(r, 1)?.params.user_text).toEqual({kind:"String",value:"1 to 3"});
    expect(node?.params.start).toBeUndefined();
    expect(node?.params.end).toBeUndefined();
    expect(node?.params.count_is_steps).toBeUndefined();
    expect(node?.params.domain).toBeUndefined();
    expect(node?.params.steps).toEqual({kind:"Float",value:10});
    const original = node?.params.gh_range_domain_persistent;
    expect(original).toMatchObject({ kind: "String", value: expect.stringContaining('"type_code":"60"') });
    expect(original).toMatchObject({ kind: "String", value: expect.stringContaining('"text":"0,1"') });
    expect(node?.params.gh_range_domain_sources).toEqual({
      kind:"String", value:JSON.stringify([{guid:id(1),...(wires ? {port:0} : {})}]),
    });
    expect(routes(r)).toEqual(expect.arrayContaining([
      [id(1), "domain", id(3), "domain"],
      [id(2), "value", id(3), "steps"],
      [id(3), "values", id(4), "z"],
    ]));
    expect(r.warnings.some(w => w.startsWith("Unmapped") && w.includes(id(3)))).toBe(false);
    expect(r.warnings.some(w => w.includes("Skipped Grasshopper Range input wire"))).toBe(false);
  });

  it("keeps the author's Relay output in provenance while retaining the edited source link", () => {
    const relay = obj(7, guid.relay, "Relay", source(1) + item("Bounds", "200,120,24,18"), "Domain route");
    const r = load(panel + relay + slider + range(domain(0, 1)) + unit, wire(7, 31));
    expect(get(r, 3)?.params.gh_range_domain_sources).toEqual({
      kind:"String", value:JSON.stringify([{guid:id(7),port:0}]),
    });
    expect(routes(r)).toContainEqual([id(1),"domain",id(3),"domain"]);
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

  it.each([["20", 0, 20], ["3 To 1", 3, 1], ["-2.5 to -2.5", -2.5, -2.5]])(
    "casts a stock Panel %s used as a Domain without sorting", (text, start, end) => {
      const r = load(panelText(1, text) + panelText(2, "4") + range(source(1)));
      expect(get(r, 1)?.kind).toBe("math.construct_domain");
      expect(get(r, 1)?.params.start).toEqual({kind:"Float",value:start});
      expect(get(r, 1)?.params.end).toEqual({kind:"Float",value:end});
      expect(get(r, 1)?.params.user_text).toEqual({kind:"String",value:text});
      expect(get(r, 2)?.kind).toBe("input.float_literal");
      expect(get(r, 2)?.params.value).toEqual({kind:"Float",value:4});
      expect(routes(r)).toContainEqual([id(2),"value",id(3),"steps"]);
  });

  it("maps actual stock A, B, I and I, S, E ports with editable sources, not the inactive persistent endpoints", () => {
    const r = load(panelText(1, "10") + panelText(2, "20") + panelText(7, "4") +
      construct(branch("{0}", item("number", 0)) + source(1), branch("{0}", item("number", 1)) + source(2)) +
      range(domain(0, 1) + source(83), "Actual Range", 7) +
      deconstruct(source(83)) + unit, wire(93, 41));
    expect([get(r,1)?.kind,get(r,2)?.kind,get(r,8)?.kind,get(r,9)?.kind,get(r,3)?.kind])
      .toEqual(["input.float_literal","input.float_literal","math.construct_domain","math.deconstruct_domain","list.domain_range"]);
    expect(routes(r)).toEqual(expect.arrayContaining([
      [id(1),"value",id(8),"start"],[id(2),"value",id(8),"end"],
      [id(8),"domain",id(3),"domain"],[id(8),"domain",id(9),"domain"],
      [id(9),"end",id(4),"z"],
    ]));
    expect(get(r,8)?.params.gh_domain_original).toMatchObject({kind:"String",value:expect.stringContaining("Domain start")});
  });

  it("decodes one authored typed interval on an unwired Deconstruct Domain", () => {
    const r = load(deconstruct(domain(4.75, -2.5)) + unit, wire(92, 41));
    expect(get(r, 9)?.kind).toBe("math.deconstruct_domain");
    expect(get(r, 9)?.params.domain).toEqual({kind:"Interval",value:{start:4.75,end:-2.5}});
    expect(routes(r)).toContainEqual([id(9),"start",id(4),"z"]);
  });

  it.each(["Height 1 to 3", "1 to 3 to 4", "1 to 3\n4 to 5", "Infinity to 2"])(
    "does not turn ordinary or multiple Panel data %s into one interval", text => {
      const r = load(panelText(1, text) + slider + range(domain(0, 1) + source(1)));
      expect(get(r, 1)?.kind).toBe("gh.unmapped");
      expect(get(r, 3)?.kind).toBe("gh.unmapped");
      expect(get(r, 1)?.params.user_text).toEqual({kind:"String",value:text});
      expect(get(r, 3)?.params.domain).toBeUndefined();
      expect(routes(r)).toContainEqual([id(1),"panel",id(3),"domain"]);
  });

  it("preserves a source-driven or mixed-consumer Panel rather than rewriting the other consumer", () => {
    for (const row of [
      load(panelText(1,"20",source(2)) + slider + range(domain(0,1) + source(1))),
      load(panelText(1,"20") + slider + range(domain(0,1) + source(1)) + unit, wire(1,41)),
    ]) {
      expect(get(row, 1)?.kind).toBe("gh.unmapped");
      expect(get(row, 3)?.kind).toBe("gh.unmapped");
      expect(routes(row)).toContainEqual([id(1),"panel",id(3),"domain"]);
    }
  });

  it("does not take the first of several Domains or invent semantics from an unknown component name", () => {
    const conflict = load(panel + panelText(7, "4 to 7") + slider + range(domain(0,1) + source(1)), wire(7,31));
    expect(get(conflict, 3)?.kind).toBe("gh.unmapped");
    expect(routes(conflict).filter(w=>w[2]===id(3)&&w[3]==="domain")).toHaveLength(2);
    const other = load(construct("", "", id(255)) + slider + range(domain(0,1) + source(83)));
    expect(get(other, 8)?.kind).toBe("gh.unmapped");
    expect(get(other, 3)?.kind).toBe("gh.unmapped");
    expect(routes(other)).toContainEqual([id(8),"domain",id(3),"domain"]);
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
