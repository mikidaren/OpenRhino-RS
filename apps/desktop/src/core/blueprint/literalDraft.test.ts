import { expect, it } from "vitest";
import type { BlueprintGraph } from "../../types/blueprint";
import { deserializeTomo3DProject } from "../projectIO";
import {
  blueprintLiteralEditor, formatBlueprintLiteralNumber, parseBlueprintFloatList, parseBlueprintLiteralNumber,
} from "./literalDraft";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";
import { parseGhBytesSync } from "./ghImport";
import stockNumber from "./fixtures/stock-number-parameter.gh.json";

it("round-trips the finite scalar through the actual edit text without a range or display rounding", () => {
  for (const value of [-250.125, 1e-9, 1e100, Number.MIN_VALUE, Number.MAX_VALUE, -0]) {
    expect(parseBlueprintLiteralNumber(formatBlueprintLiteralNumber(value))).toBe(value);
  }
  expect(parseBlueprintLiteralNumber("  −2.5e−9 ")).toBe(-2.5e-9);
  expect(parseBlueprintLiteralNumber("-12500000", true)).toBe(-12500000);
});

it("pastes a flat numeric branch in authored order, retaining duplicates and a tiny value", () => {
  const values = [-2.5, 1e-9, -2.5, 1e100];
  expect(parseBlueprintFloatList("\t −2.5, 1e-9\r\n-2.5\t1e100\n")).toEqual(values);
  expect(parseBlueprintFloatList("[-2.5, 1e-9, -2.5, 1e100]")).toEqual(values);
});

it("treats an emptied editor as an empty branch, not an implicit zero", () => {
  expect(parseBlueprintFloatList("\t\r\n  ")).toEqual([]);
  expect(parseBlueprintFloatList("[]")).toEqual([]);
  expect(parseBlueprintFloatList("0")).toEqual([0]);
});

it("edits one flat literal without rewriting its GH archive or another node's multi-branch source", () => {
  const imported = parseGhBytesSync(Uint8Array.from(atob(stockNumber.base64), c => c.charCodeAt(0)));
  const original = imported.graph.nodes.find(n => n.id.endsWith("000000000002"));
  const multiple = imported.graph.nodes.find(n => n.id.endsWith("000000000004"));
  if (!original || !multiple) throw Error("Missing stock GH fixture nodes");
  expect(original.params.gh_number_persistent).toMatchObject({kind:"String"});
  expect(multiple.params.gh_number_persistent).toMatchObject({kind:"String"});

  // These are the typed parameter and output addresses the UI will edit.
  // The actual GH source metadata is kept independently of editable values.
  const graph: BlueprintGraph = {
    version:"1.0", name:"Numeric literals", description:"",
    nodes: [
      { ...original, kind:"input.float_list",
        params:{...original.params,values:{kind:"FloatList",value:[-2.5,1e100,-2.5]}} },
      multiple,
      {id:"sink",kind:"list.length",position:[220,80],params:{}},
    ],
    wires:[{id:"w0",from_node:original.id,from_pin:"values",to_node:"sink",to_pin:"values"}],
  };
  const reopened = deserializeTomo3DProject(serializeStandaloneBlueprint(graph, []));
  expect(reopened).toMatchObject({ok:true,project:{blueprint:graph,meshes:[],curves:[]}});
});

it("leaves the old bounded slider contract separate from the typed literal bodies", () => {
  expect(blueprintLiteralEditor("input.float_literal")).toMatchObject({ pin: "value", type: "Float" });
  expect(blueprintLiteralEditor("input.int_literal")).toMatchObject({ pin: "value", type: "Int" });
  expect(blueprintLiteralEditor("input.float_list")).toMatchObject({ pin: "values", type: "FloatList" });
  expect(blueprintLiteralEditor("input.float_slider")).toBeUndefined();
  expect(blueprintLiteralEditor("input.float")).toBeUndefined();
});

it("does not turn a half-written exponent, fractional integer or bad list token into a value", () => {
  expect(parseBlueprintLiteralNumber("1e-")).toBeNull();
  expect(parseBlueprintLiteralNumber("3.4", true)).toBeNull();
  expect(parseBlueprintLiteralNumber("1e400")).toBeNull();
  expect(parseBlueprintFloatList("1\nNaN\n-4")).toBeNull();
  expect(parseBlueprintFloatList("[[1,2],[3,4]]")).toBeNull();
});
