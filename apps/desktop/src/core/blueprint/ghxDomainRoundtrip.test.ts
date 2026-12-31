import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "./ghExport";
import { parseGhxString } from "./ghImport";

const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance =>
  ({ id, kind, params, position: [100, 200] });
const wire = (from_node: string, from_pin: string, to_node: string, to_pin: string): Wire =>
  ({ id: [from_node, from_pin, to_node, to_pin].join("/"), from_node, from_pin, to_node, to_pin });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Oriented Domain round trip", description: "", nodes, wires });
const number = (value: number): PinValue => ({ kind: "Float", value });
const integer = (value: number): PinValue => ({ kind: "Int", value });
const interval = (start: number, end: number): PinValue => ({ kind: "Interval", value: {start,end} });
const roundTrip = (source: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(source).xml);
const kinds = (g: BlueprintGraph, name: string) => g.nodes.filter(n => n.kind === name);
const from = (n: NodeInstance, g: BlueprintGraph) => g.wires.filter(w => w.from_node === n.id);

describe("GHX stock-oriented Domain export", () => {
  it.each([[2,6],[6,2],[2.25,2.25],[-0,0]])("retains %s → %s, live Range and Deconstruct directions", (start,end) => {
    const g = graph([
      node("range","list.domain_range",{steps:integer(4)}),
      node("domain","math.construct_domain",{start:number(start),end:number(end)}),
      node("split","math.deconstruct_domain"),
      node("length","list.length"),
      node("box","solid.box"),
      node("sphere","solid.sphere"),
    ],[
      wire("domain","domain","range","domain"),wire("domain","domain","split","domain"),
      wire("range","values","length","values"),wire("length","count","box","height"),
      // End before Start: output routing must use stock identity, not wire enumeration.
      wire("split","end","box","depth"),wire("split","start","box","width"),
      wire("split","end","sphere","radius"),
    ]);
    const out = exportBlueprintToGhx(g);
    expect(out.xml).toContain("9445ca40-cc73-4861-a455-146308676855");
    expect(out.xml).toContain("d1a28e95-cf96-4936-bf34-8bf142d731bf");
    expect(out.xml).toContain("825ea536-aebb-41e9-af32-8baeb2ecb590");
    const r = parseGhxString(out.xml);
    const [d] = kinds(r.graph,"math.construct_domain"), [s] = kinds(r.graph,"math.deconstruct_domain");
    const [range] = kinds(r.graph,"list.domain_range"), [length] = kinds(r.graph,"list.length");
    const [box] = kinds(r.graph,"solid.box"), [sphere] = kinds(r.graph,"solid.sphere");
    expect(d.params.start).toEqual(number(start));
    expect(d.params.end).toEqual(number(end));
    expect(range.params.steps).toEqual(number(4));
    expect(from(d,r.graph).map(w=>[w.from_pin,w.to_node,w.to_pin])).toEqual([
      ["domain",range.id,"domain"],["domain",s.id,"domain"],
    ]);
    expect(from(s,r.graph).map(w=>[w.from_pin,w.to_node,w.to_pin])).toEqual([
      ["end",box.id,"depth"],["start",box.id,"width"],["end",sphere.id,"radius"],
    ]);
    expect(from(range,r.graph)).toEqual([expect.objectContaining({from_pin:"values",to_node:length.id,to_pin:"values"})]);
    expect(r.warnings).toEqual([]);
  });

  it("preserves both live numeric endpoint inputs and live Steps instead of replaying inactive literals", () => {
    const r=roundTrip(graph([
      node("start","input.float_literal",{value:number(8)}),
      node("end","input.float_literal",{value:number(2)}),
      node("steps","input.float_literal",{value:number(5)}),
      node("domain","math.construct_domain",{start:number(1),end:number(4)}),
      node("range","list.domain_range",{steps:integer(10)}),
      node("length","list.length"),
      node("box","solid.box"),
    ],[
      wire("start","value","domain","start"),wire("end","value","domain","end"),
      wire("steps","value","range","steps"),wire("domain","domain","range","domain"),
      wire("range","values","length","values"),wire("length","count","box","height"),
    ]));
    const [d] = kinds(r.graph,"math.construct_domain"), [range] = kinds(r.graph,"list.domain_range");
    const connected = new Map(r.graph.wires.map(w=>[w.to_node+"/"+w.to_pin,w.from_node]));
    const values = new Map(kinds(r.graph,"input.float_literal").map(n=>[n.id,n.params.value]));
    expect(values.get(connected.get(d.id+"/start")!)).toEqual(number(8));
    expect(values.get(connected.get(d.id+"/end")!)).toEqual(number(2));
    expect(values.get(connected.get(range.id+"/steps")!)).toEqual(number(5));
    expect(d.params.start).toEqual(number(1));
    expect(d.params.end).toEqual(number(4));
    expect(range.params.steps).toEqual(number(10));
    expect(r.warnings).toEqual([]);
  });

  it("uses an explicit stock Construct Domain for a native literal Range, retaining typed subdivision", () => {
    const r=roundTrip(graph([
      node("range","list.domain_range",{domain:interval(7,2.5),steps:integer(7)}),
      node("length","list.length"),
    ],[wire("range","values","length","values")]));
    const [d] = kinds(r.graph,"math.construct_domain"), [range] = kinds(r.graph,"list.domain_range");
    expect(d.params.start).toEqual(number(7));
    expect(d.params.end).toEqual(number(2.5));
    expect(range.params.steps).toEqual(number(7));
    expect(from(d,r.graph)).toEqual([expect.objectContaining({from_pin:"domain",to_node:range.id,to_pin:"domain"})]);
    expect(kinds(r.graph,"list.range")).toEqual([]);
  });

  it("uses the native 0 to 1 Domain and ten Steps when no authored Range inputs exist", () => {
    const r=roundTrip(graph([node("default","list.domain_range")]));
    const [d] = kinds(r.graph,"math.construct_domain"), [range] = kinds(r.graph,"list.domain_range");
    expect(d.params.start).toEqual(number(0));
    expect(d.params.end).toEqual(number(1));
    expect(range.params.steps).toBeUndefined(); // native catalog still supplies Steps
    expect(from(d,r.graph)).toEqual([expect.objectContaining({to_node:range.id,to_pin:"domain"})]);
  });

  it("does not flatten multiple authored Domain edges to a guessed source", () => {
    const r=roundTrip(graph([
      node("a","math.construct_domain",{start:number(8),end:number(2)}),
      node("b","math.construct_domain",{start:number(3),end:number(6)}),
      node("range","list.domain_range",{domain:interval(100,200)}),
    ],[wire("a","domain","range","domain"),wire("b","domain","range","domain")]));
    const [range] = kinds(r.graph,"gh.unmapped");
    expect(range.params.gh_range_domain_persistent).toMatchObject({kind:"String",value:expect.stringContaining('"text":"100"')});
    expect(r.graph.wires.filter(w=>w.to_node===range.id&&w.to_pin==="domain")).toHaveLength(2);
    expect(kinds(r.graph,"list.domain_range")).toHaveLength(0);
  });

  it("does not turn a missing Deconstruct Domain into a fabricated interval", () => {
    const r=roundTrip(graph([node("split","math.deconstruct_domain")]));
    expect(kinds(r.graph,"math.construct_domain")).toEqual([]);
    expect(kinds(r.graph,"gh.unmapped")).toHaveLength(1);
  });

  it("preserves an authored reversed Deconstruct Domain with no incoming wire", () => {
    const r=roundTrip(graph([node("split","math.deconstruct_domain",{domain:interval(8,2)})]));
    const [d] = kinds(r.graph,"math.construct_domain"), [split] = kinds(r.graph,"math.deconstruct_domain");
    expect(d.params.start).toEqual(number(8));
    expect(d.params.end).toEqual(number(2));
    expect(from(d,r.graph)).toEqual([expect.objectContaining({to_node:split.id,to_pin:"domain"})]);
  });

  it("keeps the external compatibility and full-native-project boundary explicit", () => {
    const notice=ghxCurveNotice(graph([node("domain","math.construct_domain")]),false);
    expect(notice).toContain("Domain");
    expect(notice).toContain("Rhino/Grasshopper");
    expect(notice).toContain(".orbp");
  });
});

it("keeps the inactive stock Range Domain and list access across re-export", () => {
  const initial = graph([
    node("source","math.construct_domain",{start:number(-3),end:number(-8)}),
    node("range","list.domain_range",{domain:interval(12.75,-9.5),steps:integer(10)}),
  ], [wire("source","domain","range","domain")]);
  const imported = roundTrip(initial);
  const [before] = kinds(imported.graph,"list.domain_range");
  const beforeArchive = before.params.gh_range_domain_persistent;
  expect(beforeArchive?.kind).toBe("String");
  expect(beforeArchive?.kind === "String" ? beforeArchive.value : undefined).toMatch(/"tag":"A"[^]*?"text":"12.75"[^]*?"tag":"B"[^]*?"text":"-9.5"/);
  const {xml} = exportBlueprintToGhx(imported.graph);
  expect(xml).toContain("<A>12.75</A><B>-9.5</B>");
  expect(xml).toMatch(/<chunk name="param_output" index="0"><items[^]*?<item name="Name"[^>]*>Range<\/item>[^]*?<item name="Access" type_name="gh_int32" type_code="3">1<\/item>/);
  expect(xml).toContain('<item name="number" type_name="gh_int32" type_code="3">10</item>');
  const reopened = parseGhxString(xml);
  const [after] = kinds(reopened.graph,"list.domain_range");
  expect(after.params.steps).toEqual(number(10));
  const afterArchive = after.params.gh_range_domain_persistent;
  expect(afterArchive?.kind).toBe("String");
  expect(afterArchive?.kind === "String" ? afterArchive.value : undefined).toMatch(/"tag":"A"[^]*?"text":"12.75"[^]*?"tag":"B"[^]*?"text":"-9.5"/);
  const [source] = kinds(reopened.graph,"math.construct_domain");
  expect(source.params).toMatchObject({start:number(-3),end:number(-8)});
  expect(from(source,reopened.graph)).toEqual([expect.objectContaining({to_node:after.id,to_pin:"domain"})]);
});

it("exports a Grasshopper step-count Range with literal Domain and live Steps, without rekeying pins to list-size Count", () => {
  const g = graph([
    node("steps","input.int_slider",{value:integer(6)}),
    node("range","list.range",{start:number(9.25),end:number(-2.5),count:integer(10),count_is_steps:{kind:"Bool",value:true}}),
    node("length","list.length"),
  ], [wire("steps","value","range","count"),wire("range","values","length","values")]);
  const {xml} = exportBlueprintToGhx(g);
  expect(xml).toContain("9445ca40-cc73-4861-a455-146308676855");
  expect(xml).toContain("<A>9.25</A><B>-2.5</B>");
  const r = parseGhxString(xml);
  const [range] = kinds(r.graph,"list.range"), [slider] = kinds(r.graph,"input.int_slider"), [length] = kinds(r.graph,"list.length");
  expect(range?.params).toMatchObject({
    start:number(9.25),end:number(-2.5),count:integer(10),count_is_steps:{kind:"Bool",value:true},
  });
  expect(slider.params.value).toEqual(integer(6));
  expect(from(slider,r.graph)).toEqual([expect.objectContaining({from_pin:"value",to_node:range.id,to_pin:"count"})]);
  expect(from(range,r.graph)).toEqual([expect.objectContaining({from_pin:"values",to_node:length.id,to_pin:"values"})]);
});

it("does not reinterpret a TOMO3D list-size Count as Grasshopper Steps", () => {
  const {xml} = exportBlueprintToGhx(graph([node("range","list.range",{count:integer(4)})]));
  expect(xml).not.toContain("9445ca40-cc73-4861-a455-146308676855");
});

it("does not turn a native literal Steps error into a legacy one-sample Range on GHX reopen", () => {
  const g = graph([
    node("range","list.range",{start:number(9.25),end:number(-2.5),count:integer(0),count_is_steps:{kind:"Bool",value:true}}),
  ]);
  const { xml, mappedCount } = exportBlueprintToGhx(g);
  expect(mappedCount).toBe(0);
  expect(xml).not.toContain("9445ca40-cc73-4861-a455-146308676855");
  expect(kinds(parseGhxString(xml).graph,"list.range")).toEqual([]);
});

it("does not present multiple live Count sources as a stock Range Steps socket", () => {
  const g = graph([
    node("a","input.int_slider",{value:integer(6)}),
    node("b","input.int_slider",{value:integer(7)}),
    node("range","list.range",{start:number(9.25),end:number(-2.5),count:integer(10),count_is_steps:{kind:"Bool",value:true}}),
  ],[
    wire("a","value","range","count"),wire("b","value","range","count"),
  ]);
  const { xml, mappedCount, wireCount } = exportBlueprintToGhx(g);
  expect(mappedCount).toBe(2);
  expect(wireCount).toBe(2);
  expect(xml).not.toContain("9445ca40-cc73-4861-a455-146308676855");
  const reopened = parseGhxString(xml);
  const [original] = kinds(reopened.graph,"gh.unmapped");
  const [a,b] = kinds(reopened.graph,"input.int_slider");
  expect(reopened.graph.wires.filter(edge=>edge.to_node === original.id)).toEqual([
    expect.objectContaining({from_node:a.id,from_pin:"value",to_pin:"count"}),
    expect.objectContaining({from_node:b.id,from_pin:"value",to_pin:"count_2"}),
  ]);
});

it.each([["Int",4],["Float",4],["default",5]] as const)(
  "round-trips a positive literal Steps pin (%s) without inventing a wire", (mode, steps) => {
    const count = mode === "Int" ? integer(steps) : mode === "Float" ? number(steps) : undefined;
    const stepped = node("range","list.range",{
      start:number(9.25),end:number(-2.5),count_is_steps:{kind:"Bool",value:true},
      ...(count ? { count } : {}),
    });
    const g = graph([stepped,node("length","list.length")],[wire("range","values","length","values")]);
    const { xml } = exportBlueprintToGhx(g);
    expect(xml).toContain("9445ca40-cc73-4861-a455-146308676855");
    expect(xml).toContain('<A>9.25</A><B>-2.5</B>');
    expect(xml).toContain(`<item name="number" type_name="gh_int32" type_code="3">${steps}</item>`);
    const r = parseGhxString(xml);
    const [range] = kinds(r.graph,"list.range"), [length] = kinds(r.graph,"list.length");
    expect(range.params).toEqual({
      start:number(9.25),end:number(-2.5),count:count ?? integer(5),count_is_steps:{kind:"Bool",value:true},
    });
    expect(r.graph.wires.filter(w=>w.to_node===range.id)).toEqual([]);
    expect(from(range,r.graph)).toEqual([expect.objectContaining({from_pin:"values",to_node:length.id,to_pin:"values"})]);
    // Without the marker an externally authored, unwired archive keeps its
    // prior Count meaning, so a legacy read does not become Steps mode.
    const legacy = parseGhxString(xml.replace('name="TOMO3D_RangeLiteralSteps"','name="UnrelatedArchiveNote"'));
    const [legacyRange] = kinds(legacy.graph,"list.range");
    expect(legacyRange.params.count).toEqual(integer(steps + 1));
    expect(legacyRange.params.count_is_steps).toBeUndefined();
});

describe("stock GH Range Steps socket subtraction", () => {
  const stockWithSocketFormula = () => {
    const g = graph([
      node("source", "input.int_slider", { value: integer(4) }),
      node("domain", "math.construct_domain", { start: number(2), end: number(8) }),
      node("range", "list.domain_range", { steps: integer(10) }),
      node("length-a", "list.length"),
      node("length-b", "list.length"),
    ], [
      wire("source", "value", "range", "steps"),
      wire("domain", "domain", "range", "domain"),
      wire("range", "values", "length-a", "values"),
      wire("range", "values", "length-b", "values"),
    ]);
    const raw = exportBlueprintToGhx(g).xml;
    const pattern = /(<chunk name="param_input" index="1"><items count=")(\d+)(">(?:(?!<\/items>)[^])*?<item name="Name"[^>]*>Steps<\/item>)([^]*?<\/items>)/;
    expect(raw).toMatch(pattern);
    return raw.replace(pattern, (_, begin, count, throughName, rest) =>
      begin + (Number(count) + 1) + throughName +
      '<item name="InternalExpression" type_name="gh_string" type_code="10">x-1</item>' + rest);
  };

  it("restores a native scalar route and folds only unchanged arithmetic back to the same stock Steps socket", () => {
    const raw = stockWithSocketFormula();
    const unadapted = parseGhxString(raw.replace('>x-1</item>', '>x+0</item>')).graph;
    const first = parseGhxString(raw).graph;
    const [range] = kinds(first, "list.domain_range");
    const [source] = kinds(first, "input.int_slider");
    const [helper] = kinds(first, "math.sub");
    expect(helper.params.b).toEqual(number(1));
    expect(first.nodes.filter(n => n.id !== helper.id).map(n => [n.id,n.position]))
      .toEqual(unadapted.nodes.map(n => [n.id,n.position]));
    const rawRoute = unadapted.wires.find(w => w.from_node === source.id && w.to_node === range.id && w.to_pin === "steps")!;
    expect(first.wires.filter(w => w.from_node !== helper.id).map(w => w.to_node === helper.id ? { ...w, to_node: range.id, to_pin: "steps" } : w))
      .toEqual(unadapted.wires);
    expect(first.wires.find(w => w.from_node === source.id && w.to_node === helper.id)?.id).toBe(rawRoute.id);
    expect(first.wires.find(w => w.from_node === source.id && w.to_node === helper.id))
      .toMatchObject({ from_pin: "value", to_pin: "a" });
    expect(from(helper, first)).toEqual([expect.objectContaining({ from_pin: "result", to_node: range.id, to_pin: "steps" })]);
    expect(from(range, first).map(w => w.from_pin)).toEqual(["values", "values"]);
    expect(range.params.steps).toEqual(number(10)); // inactive source stays authored.
    source.params.value = integer(5);
    const next = exportBlueprintToGhx(first);
    // The parser inserts one Begin Build node; only the derived subtraction is folded.
    expect(next.nodeCount).toBe(first.nodes.length - 1);
    expect(next.mappedCount).toBe(5); // all original stock nodes, no extra Subtraction.
    expect(next.xml).toContain('<item name="InternalExpression" type_name="gh_string" type_code="10">x-1</item>');
    expect(next.xml).not.toContain("2c56ab33-c7cc-4129-886c-d5856b714010");
    const reopened = parseGhxString(next.xml).graph;
    expect(kinds(reopened, "math.sub")).toHaveLength(1);
    expect(kinds(reopened, "input.int_slider")[0].params.value).toEqual(integer(5));
    const [live] = kinds(reopened, "list.domain_range");
    expect(from(live, reopened).map(w => w.from_pin)).toEqual(["values", "values"]);
  });

  it.each(["edited right operand", "shared result"] as const)("exports an explicit stock Subtraction for %s", (edit) => {
    const first = parseGhxString(stockWithSocketFormula()).graph;
    const [helper] = kinds(first, "math.sub");
    if (edit === "edited right operand") helper.params.b = number(2);
    else {
      // A second numeric sink observes the same native result; the helper
      // cannot be encoded as the private expression of just one socket.
      first.nodes.push(node("extra", "solid.sphere"));
      first.wires.push(wire(helper.id, "result", "extra", "radius"));
    }
    const next = exportBlueprintToGhx(first);
    expect(next.xml).not.toContain('name="InternalExpression"');
    expect(next.xml).toContain("2c56ab33-c7cc-4129-886c-d5856b714010");
    const reopened = parseGhxString(next.xml).graph;
    const [explicit] = kinds(reopened, "math.sub");
    expect(explicit.params.b).toEqual(number(edit === "edited right operand" ? 2 : 1));
    expect(from(explicit, reopened)).toHaveLength(edit === "shared result" ? 2 : 1);
  });
});
