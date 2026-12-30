import { describe, expect, it } from "vitest";
import { parseGhBytesSync, parseGhxString } from "./ghImport";

const id = (n: number) => `8426b122-080d-42be-81cd-${n.toString(16).padStart(12, "0")}`;
const exprGuid = "9df5e896-552d-4c8c-b9ca-4fc147ffa022";
const evaluateGuid = "cc2b626f-6eff-4d08-9829-2877560693f4";
const panelGuid = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const item = (name: string, value: string) => `<item name="${name}">${value}</item>`;
const source = (n: number) => item("Source", id(n));
const object = (n: number, guid: string, name: string, body: string) =>
  `<chunk name="Object">${item("GUID", guid)}<chunk name="Container">${item("InstanceGuid", id(n))}${item("Name", name)}${body}</chunk></chunk>`;
const param = (direction: "Input" | "Output", index: number, n: number, name: string, body = "") =>
  `<chunk name="${direction}Param" index="${index}">${item("InstanceGuid", id(n))}${item("Name", name)}${item("NickName", name)}${body}</chunk>`;
const expr = (literal: string, first = "span", second = "rise", outputBody = "") =>
  object(10, exprGuid, "Expression", item("Expression", literal) +
    `<chunk name="ParameterData">${param("Input", 1, 12, second, source(2))}${param("Input", 0, 11, first, source(1))}${param("Output", 0, 13, "Result", outputBody)}</chunk>`);
const panel = (n: number, text: string, body = "") => object(n, panelGuid, "Panel", item("UserText", text) + body);
const evaluate = object(20, evaluateGuid, "Evaluate", param("Input", 0, 21, "Expression", source(1)));
const load = (objects: string) => parseGhxString(`<Archive><chunk name="DefinitionObjects">${objects}</chunk></Archive>`);
const routes = (r: ReturnType<typeof load>) => r.graph.wires.map(w => [w.from_node, w.from_pin, w.to_node, w.to_pin]);
const get = (r: ReturnType<typeof load>, n: number) => r.graph.nodes.find(node => node.id === id(n));
const stringParam = (node: ReturnType<typeof get>, key: string) => {
  const value = node?.params[key];
  expect(value?.kind).toBe("String");
  return value?.kind === "String" ? value.value : undefined;
};

describe("Stock GH Scalar Expression", () => {
  const dormantX = `<chunk name="PersistentData"><chunk name="Branch"><chunk name="Item" index="0">
    <item name="Number" type_code="6">3.5</item></chunk></chunk></chunk>`;
  const partial = (x: string, y?: string) => object(10, exprGuid, "Expression", item("Expression", "x+x") +
    `<chunk name="ParameterData">${param("Input", 0, 11, "x", x)}
    ${y === undefined ? "" : param("Input", 1, 12, "y", y)}${param("Output", 0, 13, "Result")}</chunk>`);
  const slider = object(1, "57da07bd-ecab-415d-9d86-af36d7073abc", "Number Slider", item("Value", "4"));
  const external = (from: number, to: number, index = 0) => `<Wire From="${id(from)}" To="${id(to)}" FromIndex="${index}"/>`;
  const linked = (body: string, wires: string) =>
    parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk>${wires}</Archive>`);

  it("uses an explicit live source ahead of dormant data and deduplicates one authored edge", () => {
    for (const input of [dormantX, dormantX + source(1)]) {
      const r = linked(slider + partial(input), external(1, 11));
      expect(get(r, 10)?.kind).toBe("math.expression_scalar");
      expect(get(r, 10)?.params.v0).toBeUndefined();
      expect(routes(r).filter(w => w[2] === id(10))).toEqual([[id(1), "value", id(10), "v0"]]);
    }
  });

  it.each([
    ["missing explicit source", dormantX, external(92, 11)],
    ["one good explicit source plus one missing", dormantX, external(1, 11) + external(92, 11)],
    ["missing embedded source", dormantX + source(92), ""],
    ["wrong explicit output index", dormantX, external(1, 11, 4)],
    ["wrong embedded output index", dormantX + `<item name="Source" index="0">${id(1)}</item>
      <item name="SourceIndex" index="0">4</item>`, ""],
    ["wrong target index on an identified input", dormantX,
      `<Wire From="${id(1)}" To="${id(11)}" ToIndex="1"/>`],
  ])("never takes dormant input or a guessed socket with %s", (_, input, wires) => {
    const r = linked(slider + partial(input), wires);
    const node = get(r, 10)!;
    expect(node.kind).toBe("gh.unmapped");
    expect(stringParam(node, "gh_expression_original")).toContain("3.5");
    expect(node.params.v0).toBeUndefined();
    if (wires) expect(stringParam(node, "gh_expression_external_wires")).toContain(id(11));
    else expect(stringParam(node, "gh_expression_original")).toContain(input.includes(id(92)) ? id(92) : "SourceIndex");
    if (wires.includes(id(1)) && wires.includes(id(92))) {
      expect(routes(r)).toContainEqual([id(1), "value", id(10), "v0"]);
      expect(stringParam(node, "gh_expression_external_wires")).toContain(id(92));
    }
  });

  it("checks the original Relay socket before taking its transparent source", () => {
    const relay = object(2, "b6236720-8d88-4289-93c3-ac4c99f9b97b", "Relay", source(1));
    const at = (index: number) => `<item name="Source" index="0">${id(2)}</item>
      <item name="SourceIndex" index="0">${index}</item>`;
    const valid = load(slider + relay + partial(at(0)));
    expect(get(valid, 10)?.kind).toBe("math.expression_scalar");
    expect(routes(valid)).toContainEqual([id(1), "value", id(10), "v0"]);
    for (const invalid of [
      load(slider + relay + partial(at(4))),
      linked(slider + relay + partial(dormantX), external(2, 11, 4)),
      linked(slider + relay + object(3, "b6236720-8d88-4289-93c3-ac4c99f9b97b", "Relay", "") +
        partial(source(3)), external(2, 3, 4)),
    ]) {
      const node = get(invalid, 10)!;
      expect(node.kind).toBe("gh.unmapped");
      expect(node.params.v0).toBeUndefined();
      expect(routes(invalid).some(w => w[2] === id(10))).toBe(false);
    }
  });

  it.each([
    ["Panel", panel(2, "22"), "panel", "user_text"],
    ["Number", object(2, "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312", "Number", dormantX), "number", "gh_number_persistent"],
  ])("does not activate a stock %s literal behind an explicit incoming wire", (_, parameter, port, archive) => {
    for (const sourceId of [1, 92]) {
      const r = linked(slider + parameter + partial(source(2)), external(sourceId, 2));
      const node = get(r, 2)!;
      expect(node.kind).toBe("gh.unmapped");
      expect(node.params.value).toBeUndefined();
      expect(node.params.gh_scalar_expression_panel).toBeUndefined();
      expect(node.params.gh_scalar_expression_number).toBeUndefined();
      expect(stringParam(node, archive)).toContain(archive === "user_text" ? "22" : "3.5");
      expect(stringParam(node, "gh_external_source_ports")).toContain(id(sourceId));
      expect(routes(r)).toContainEqual([id(2), port, id(10), "v0"]);
      expect(routes(r).filter(w => w[2] === id(2))).toEqual(sourceId === 1 ? [[id(1), "value", id(2), port]] : []);
    }
    const dropped = linked(slider + parameter + partial(source(2)), external(1, 2, 4));
    expect(get(dropped, 2)?.kind).toBe("gh.unmapped");
    expect(routes(dropped).some(w => w[2] === id(2))).toBe(false);
    expect(stringParam(get(dropped, 2), "gh_external_source_ports")).toContain('"sourceIndex":"4"');
  });

  it("keeps an unresolved unused port without blocking the independent result", () => {
    const r = linked(slider + partial(source(1), ""), external(92, 12, 4));
    expect(get(r, 10)?.kind).toBe("math.expression_scalar");
    expect(stringParam(get(r, 10), "gh_expression_external_wires")).toContain(id(92));
    expect(routes(r)).toContainEqual([id(1), "value", id(10), "v0"]);
  });

  it("retains the complete literal and maps the two unequal sources by parameter index, not traversal", () => {
    const literal = "  2*rise-span/3  ";
    const r = load(panel(1, "9") + panel(2, "4") + expr(literal) + panel(3, "", source(13)));
    expect(get(r, 10)).toMatchObject({
      kind: "math.expression_scalar",
      params: {
        expression: {kind: "String", value: literal},
        variable_slots: {kind: "String", value: '["span","rise"]'},
      },
    });
    expect(get(r, 1)?.params.value).toEqual({kind: "Float", value: 9});
    expect(get(r, 2)?.params.value).toEqual({kind: "Float", value: 4});
    expect(routes(r)).toEqual(expect.arrayContaining([
      [id(1), "value", id(10), "v0"],
      [id(2), "value", id(10), "v1"],
      [id(10), "result", id(3), "panel"],
    ]));
  });

  it("reads one Number at an Expression without changing its list consumer or archive", () => {
    const stockNumber = (value: string, count: number) => object(1, "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312", "Number",
      `<chunk name="PersistentData">${item("Count", "1")}<chunk name="Branch">
      ${item("Path", "{2;8}")}${item("Count", String(count))}${value}</chunk></chunk>`);
    const typed = (value: number, index: number) => `<chunk name="Item" index="${index}">
      <item name="number" type_code="6">${value}</item></chunk>`;
    const list = object(3, "1817fd29-20ae-4503-b542-f0fb651e67d7", "List Length", param("Input", 0, 31, "List", source(1)));
    const expression = partial(source(1));
    const mixed = load(stockNumber(typed(3.5, 0), 1) + list + expression);
    const number = get(mixed, 1)!;
    expect(number.kind).toBe("gh.unmapped");
    expect(number.params.gh_scalar_expression_number).toEqual({kind: "Float", value: 3.5});
    expect(stringParam(number, "gh_number_persistent")).toContain("{2;8}");
    expect(stringParam(number, "gh_number_persistent")).toContain("3.5");
    expect(number.params.value).toBeUndefined();
    expect(number.params.values).toBeUndefined();
    expect(mixed.graph.nodes.filter(node => node.id === id(1))).toHaveLength(1);
    expect(routes(mixed)).toEqual(expect.arrayContaining([
      [id(1), "number", id(3), "values"], [id(1), "number", id(10), "v0"],
    ]));
    const multiple = load(stockNumber(typed(3.5, 0) + typed(8, 1), 2) + list + expression);
    expect(get(multiple, 1)?.params.gh_scalar_expression_number).toBeUndefined();
    expect(get(multiple, 1)?.params.values).toEqual({kind: "FloatList", value: [3.5, 8]});
  });

  it("keeps a mixed-consumer Panel, with a scalar view only at the arithmetic input", () => {
    const r = load(panel(1, " 9 ") + panel(2, "4") + expr("span-rise") + evaluate);
    expect(get(r, 1)).toMatchObject({kind: "gh.unmapped", params: {
      user_text: {kind: "String", value: " 9 "},
      gh_scalar_expression_panel: {kind: "Bool", value: true},
    }});
    expect(get(r, 20)?.kind).toBe("gh.unmapped");
    expect(routes(r)).toEqual(expect.arrayContaining([
      [id(1), "panel", id(10), "v0"],
      [id(1), "panel", id(20), "expression"],
    ]));
  });

  it.each([item("Graft", "true"), item("Simplify", "true"), item("DataMapping", "1")])(
    "preserves the output tree operator %s rather than exposing a scalar pin", modifier => {
      const r = load(panel(1, "9") + panel(2, "4") + expr("span-rise", "span", "rise", modifier) + panel(3, "", source(13)));
      expect(get(r, 10)?.kind).toBe("gh.unmapped");
      expect(stringParam(get(r, 10), "gh_expression_original")).toContain(modifier.split('"')[1]);
      expect(r.graph.wires.some(w => w.from_node === id(10) && w.to_node === id(3))).toBe(true);
    },
  );

  it.each([
    ["9007199254740993", undefined],
    ["9007199254740994", 9007199254740994],
    ["-9223372036854775808", -9223372036854775808],
    ["9223372036854775807", undefined],
  ])("preserves Int64 %s and promotes only an exactly representable operand", (raw, exact) => {
    const persistent = `<chunk name="PersistentData"><chunk name="Branch"><chunk name="Item"><item name="Number" type_code="4">${raw}</item></chunk></chunk></chunk>`;
    const gm = object(10, exprGuid, "Expression", item("Expression", "span/2") +
      param("Input", 0, 11, "span", persistent) + param("Output", 0, 13, "Result"));
    const node = get(load(gm), 10);
    expect(stringParam(node, "gh_expression_original")).toContain(raw);
    expect(node?.kind).toBe(exact === undefined ? "gh.unmapped" : "math.expression_scalar");
    if (exact !== undefined) expect(node?.params.v0).toEqual({kind: "Float", value: exact});
  });

  it("keeps a native binary Int64 operand's authored digits before scalar classification", () => {
    // Purpose-authored GH_IO binary tree; do not round through Number in the fixture.
    const concat = (parts: Uint8Array[]) => {
      const bytes = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
      let offset = 0;
      for (const part of parts) { bytes.set(part, offset); offset += part.length; }
      return bytes;
    };
    const str = (value: string) => {
      const bytes = new TextEncoder().encode(value);
      return concat([Uint8Array.of(bytes.length), bytes]);
    };
    const i32 = (value: number) => {
      const bytes = new Uint8Array(4);
      new DataView(bytes.buffer).setInt32(0, value, true);
      return bytes;
    };
    const field = (name: string, type: number, value: Uint8Array) =>
      concat([str(name), i32(-1), i32(type), value]);
    const txt = (name: string, value: string) => field(name, 10, str(value));
    const chunk = (name: string, index: number, fields: Uint8Array[], children: Uint8Array[] = []) =>
      concat([str(name), i32(index), i32(fields.length), i32(children.length), ...fields, ...children]);
    const raw = 9007199254740993n;
    const operand = new Uint8Array(8);
    new DataView(operand.buffer).setBigInt64(0, raw, true);
    const tree = chunk("PersistentData", -1, [], [
      chunk("Branch", 0, [], [chunk("Item", 0, [field("Number", 4, operand)])]),
    ]);
    const bytes = chunk("Root", -1, [], [chunk("DefinitionObjects", -1, [], [
      chunk("Object", 0, [txt("GUID", exprGuid)], [
        chunk("Container", -1, [txt("InstanceGuid", id(10)), txt("Name", "Expression"), txt("Expression", "span/2")], [
          chunk("InputParam", 0, [txt("InstanceGuid", id(11)), txt("Name", "span")], [tree]),
          chunk("OutputParam", 0, [txt("InstanceGuid", id(13)), txt("Name", "Result")]),
        ]),
      ]),
    ])]);
    const node = get(parseGhBytesSync(bytes), 10);
    expect(node?.kind).toBe("gh.unmapped");
    expect(stringParam(node, "gh_expression_original")).toContain(String(raw));
    expect(stringParam(node, "gh_expression_original")).not.toContain("9007199254740992");
  });

  it.each([
    ['Format("{0}", span)', "span", "rise"],
    ["R/r", "R", "r"],
    ["sin(span)", "span", "rise"],
  ])("preserves unsupported dialect %s without fabricating a numeric result", (literal, first, second) => {
    const r = load(panel(1, "9") + panel(2, "4") + expr(literal, first, second));
    expect(get(r, 10)).toMatchObject({
      kind: "gh.unmapped",
      params: {expression: {kind: "String", value: literal}, gh_expression_original: {kind: "String"}},
    });
    expect(r.graph.wires.filter(w => w.to_node === id(10))).toHaveLength(2);
  });
});
