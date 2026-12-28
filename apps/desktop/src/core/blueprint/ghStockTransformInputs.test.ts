import { assert, describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";

const guid = (n: number) => `476bd1a8-2d3f-4130-83b8-${n.toString(16).padStart(12, "0")}`;
const rotateGuid = "b7798b74-037e-4f0c-8ac7-dc1043d093e0";
const scaleGuid = "4d2a06bd-4b0f-4c65-9ee0-4220e4c01703";
const numberGuid = "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312";
const sliderGuid = "57da07bd-ecab-415d-9d86-af36d7073abc";
const item = (name: string, value: string | number) => `<item name="${name}">${value}</item>`;
const src = (n: number) => item("Source", guid(n));
const socket = (kind: "input" | "output", n: number, name: string, nick: string, contents = "") =>
  `<chunk name="param_${kind}">${item("InstanceGuid", guid(n))}${item("Name", name)}${item("NickName", nick)}${contents}</chunk>`;
const obj = (n: number, component: string, name: string, contents: string) =>
  `<chunk name="Object">${item("GUID", component)}<chunk name="Container">${item("InstanceGuid", guid(n))}
    ${item("Name", name)}${contents}</chunk></chunk>`;
const sphere = obj(1, "dabc854d-f50e-408a-b001-d043c7de151d", "Sphere",
  socket("input", 11, "Base", "B") + socket("input", 12, "Radius", "R", item("Value", 1)) +
  socket("output", 13, "Sphere", "S"));
const slider = obj(2, sliderGuid, "Number Slider", item("Value", 1.02) + item("Minimum", -2) + item("Maximum", 9));
const numbers = obj(2, numberGuid, "Number", `<chunk name="PersistentData">${item("Count", 1)}
  <chunk name="Branch">${item("Path", "{0}")}${item("Count", 3)}
  ${[-7.0685834705770345, 1, 7.0685834705770345].map(v => `<chunk name="Item">${item("number", v)}</chunk>`).join("")}
  </chunk></chunk>`);
const rotate = (n: number, angle: string, component = rotateGuid) =>
  obj(n, component, "Rotate",
    socket("input", n * 10 + 1, "Geometry", "G", src(13)) +
    socket("input", n * 10 + 2, "Angle", "A", angle) +
    socket("input", n * 10 + 3, "Plane", "P") +
    socket("output", n * 10 + 4, "Geometry", "G"));
const scale = (component = scaleGuid) => obj(4, component, "Scale",
  socket("input", 41, "Geometry", "G", src(13)) +
  socket("input", 42, "Center", "C") +
  socket("input", 43, "Factor", "F", src(2) + item("Value", .5)) +
  socket("output", 44, "Geometry", "G"));
const parsed = (contents: string) =>
  parseGhxString(`<Archive><chunk name="DefinitionObjects">${sphere}${contents}</chunk></Archive>`);
const routes = (g: ReturnType<typeof parsed>) =>
  g.graph.wires.map(w => [w.from_node, w.from_pin, w.to_node, w.to_pin]);

describe("stock GH Rotate angle units", () => {
  it("converts only the radians consumer without touching another consumer of the identical source", () => {
    const result = parsed(numbers + rotate(3, src(2) + item("UseDegrees", "False")) +
      rotate(4, src(2) + item("UseDegrees", "True")));
    const adapters = result.graph.nodes.filter(n => n.kind === "list.remap");
    expect(adapters).toHaveLength(1);
    expect(adapters[0].params.out_max).toEqual({ kind: "Float", value: 180 / Math.PI });
    expect(result.graph.nodes.find(n => n.id === guid(2))?.params.values).toEqual({
      kind: "FloatList", value: [-7.0685834705770345, 1, 7.0685834705770345],
    });
    expect(routes(result)).toContainEqual([guid(2), "values", adapters[0].id, "values"]);
    expect(routes(result)).toContainEqual([adapters[0].id, "values", guid(3), "angle_deg"]);
    expect(routes(result)).toContainEqual([guid(2), "values", guid(4), "angle_deg"]);
    expect(result.warnings).toEqual([]);
  });

  it("interprets an unmarked stock Angle as radians, keeping a live numeric slider", () => {
    const result = parsed(slider + rotate(3, src(2)));
    const remap = result.graph.nodes.find(n => n.kind === "list.remap");
    expect(remap).toBeDefined();
    expect(routes(result)).toContainEqual([guid(2), "value", remap!.id, "values"]);
    expect(routes(result)).toContainEqual([remap!.id, "values", guid(3), "angle_deg"]);
  });

  it.each([["True", 45, 45], ["False", Math.PI / 4, 45], ["True", 0, 0]])(
    "imports the baked stock angle with UseDegrees=%s",
    (flag, value, expected) => {
      const result = parsed(rotate(3, item("UseDegrees", flag) + item("Value", value)));
      const angle = result.graph.nodes.find(n => n.id === guid(3))?.params.angle_deg;
      assert(angle?.kind === "Float", "expected the baked angle in degrees");
      expect(angle.value).toBeCloseTo(expected, 12);
      expect(result.graph.nodes.some(n => n.kind === "list.remap")).toBe(false);
    },
  );

  it("does not infer stock angle units from an unrelated component's name", () => {
    const result = parsed(slider + rotate(3, src(2) + item("UseDegrees", "False"), guid(9)));
    expect(result.graph.nodes.some(n => n.kind === "list.remap")).toBe(false);
    expect(routes(result)).toContainEqual([guid(2), "value", guid(3), "angle_deg"]);
  });
});

describe("stock GH Scale Factor", () => {
  it.each([{ source: slider, port: "value" }, { source: numbers, port: "values" }])(
    "keeps the authored live numeric Factor connected through $port",
    ({ source, port }) => {
      const result = parsed(source + scale());
      expect(routes(result)).toContainEqual([guid(2), port, guid(4), "factor"]);
      const bakedFactor = result.graph.nodes.find(n => n.id === guid(4))?.params.factor;
      assert(bakedFactor?.kind === "Vec3", "expected the authored disconnected fallback factor");
      expect(bakedFactor.value).toEqual({ x: .5, y: .5, z: .5 });
      expect(result.warnings).toEqual([]);
    },
  );

  it("keeps a stock integer slider connected as an integer Scale factor", () => {
    const integer = obj(2, sliderGuid, "Number Slider", item("SliderType", "Integer") +
      item("Value", 2) + item("Minimum", 0) + item("Maximum", 4));
    const result = parsed(integer + scale());
    expect(result.graph.nodes.find(n => n.id === guid(2))?.params.value).toEqual({ kind: "Int", value: 2 });
    expect(routes(result)).toContainEqual([guid(2), "value", guid(4), "factor"]);
  });

  it("does not make unrelated Vec3 inputs consume numeric Scale factors", () => {
    const result = parsed(slider + scale(guid(9)));
    expect(routes(result)).not.toContainEqual([guid(2), "value", guid(4), "factor"]);
  });
});
