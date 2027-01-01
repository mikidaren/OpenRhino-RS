import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { prepareExactBlueprintBakeV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { describe, expect, it } from "vitest";
import { buildCatalog, bv, fv, iv, sv, vecPin } from "../core/blueprint/catalog";
import {
  GH_COMPONENT_MAP,
  GH_NODE_WIDTH,
  GH_UNMAPPED_KIND,
  decompressGzip,
  decompressGzipSync,
  detectGhFormat,
  importGhBytes,
  importGhxString,
  parseGHXString,
  parseGh,
  parseGhBytes,
  parseGhBytesSync,
  parseGhFile,
  parseGhxString,
} from "../core/blueprint/ghImport";
import {
  CAPSULE_STRIP_H,
  READABILITY_NODE_WIDTH,
  READABILITY_STRIP_H,
  SUBTITLE_STRIP_H,
  autoLayoutGraph,
  computeDataFlowHighlight,
  computeMinimapTransform,
  computeNodeDepths,
  computeWorldBounds,
  dagHierarchicalLayout,
  describeWire,
  downstreamNodeIds,
  estimateNodeHeightForLayout,
  formatCapsuleNumber,
  formatWireTooltip,
  getDataFlowHighlight,
  getMinimapViewportRect,
  getReadableNodeTitle,
  getSemanticSubtitle,
  humanizeId,
  layoutBlueprintGraph,
  minimapToWorldPoint,
  nodeSubtitle,
  parameterCapsule,
  parameterSummary,
  paramNumber,
  paramVec3,
  panForMinimapPoint,
  readableTitleForKind,
  semanticSubtitle,
  upstreamNodeIds,
  viewportRectInWorld,
  wireTooltipText,
  worldToMinimapPoint,
} from "../core/blueprint/blueprintReadability";
import type {
  BlueprintGraph,
  NodeInstance,
  NodeSpec,
  PinDef,
  PinValue,
  Wire,
} from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Shared GUIDs + GHX fixture builders                                 */
/* ------------------------------------------------------------------ */

const G_SLIDER = "11111111-1111-1111-1111-111111111111";
const G_SLIDER_PARAM = "aa110011-aa11-aa11-aa11-aa110011aa11";
const G_BOOL = "22222222-2222-2222-2222-222222222222";
const G_BOX = "33333333-3333-3333-3333-333333333333";
const G_CIRCLE = "44444444-4444-4444-4444-444444444444";
const G_GROUP = "55555555-5555-5555-5555-555555555555";
const G_UNMAPPED = "66666666-6666-6666-6666-666666666666";
const G_SPHERE = "77777777-7777-7777-7777-777777777777";
const G_VIEWPORT = "88888888-8888-8888-8888-888888888888";
const G_MISSING = "99999999-9999-9999-9999-999999999999";

function itemsXml(entries: ReadonlyArray<readonly [string, string]>): string {
  return entries.map(([k, v]) => `<Item name="${k}">${v}</Item>`).join("");
}

function ghx(objectsXml: string, topLevelXml = ""): string {
  return `<Archive>${topLevelXml}<DefinitionObjects>${objectsXml}</DefinitionObjects></Archive>`;
}

interface SliderOpts {
  name?: string;
  nick?: string;
  min?: number;
  max?: number;
  value?: number;
  paramGuid?: string;
  sliderType?: string;
  domain?: string;
  extraItems?: ReadonlyArray<readonly [string, string]>;
  inputsXml?: string;
}

function sliderObject(guid: string, opts: SliderOpts = {}): string {
  const entries: Array<readonly [string, string]> = [
    ["InstanceGuid", guid],
    ["Name", opts.name ?? "R"],
    ["NickName", opts.nick ?? opts.name ?? "R"],
    ["Type", "GH_NumberSlider"],
  ];
  if (opts.sliderType !== undefined) entries.push(["SliderType", opts.sliderType]);
  if (opts.domain !== undefined) entries.push(["Domain", opts.domain]);
  if (opts.min !== undefined) entries.push(["Minimum", String(opts.min)]);
  if (opts.max !== undefined) entries.push(["Maximum", String(opts.max)]);
  if (opts.value !== undefined) entries.push(["Value", String(opts.value)]);
  if (opts.extraItems) entries.push(...opts.extraItems);
  const inputs = opts.inputsXml ? `<Inputs>${opts.inputsXml}</Inputs>` : "";
  return `<Object type="GH_NumberSlider"><Container>${itemsXml(entries)}${inputs}<Outputs><Param name="Value" nickname="V" InstanceGuid="${opts.paramGuid ?? G_SLIDER_PARAM}"><Item name="Type">System.Double</Item></Param></Outputs></Container></Object>`;
}

interface BoxOpts {
  name?: string;
  width?: number;
  depth?: number;
  height?: number;
  bounds?: string;
  inputsXml?: string;
  outputsXml?: string;
}

function boxObject(guid: string, opts: BoxOpts = {}): string {
  const entries: Array<readonly [string, string]> = [
    ["InstanceGuid", guid],
    ["Name", opts.name ?? "Block"],
    ["NickName", "Box"],
    ["Type", "Box"],
  ];
  if (opts.width !== undefined) entries.push(["Width", String(opts.width)]);
  if (opts.depth !== undefined) entries.push(["Depth", String(opts.depth)]);
  if (opts.height !== undefined) entries.push(["Height", String(opts.height)]);
  if (opts.bounds !== undefined) entries.push(["Bounds", opts.bounds]);
  const inputs = opts.inputsXml ? `<Inputs>${opts.inputsXml}</Inputs>` : "<Inputs></Inputs>";
  const outputs = opts.outputsXml ?? `<Outputs><Param name="Geometry" nickname="G" InstanceGuid="bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"></Param></Outputs>`;
  return `<Object type="GH_Box"><Container>${itemsXml(entries)}${inputs}${outputs}</Container></Object>`;
}

function widthParamWithSource(sourceGuid: string): string {
  return `<Param name="Width" nickname="W"><Item name="Source" type="System.Guid">${sourceGuid}</Item></Param>`;
}

function nodeByKind(graph: BlueprintGraph, kind: string): NodeInstance | undefined {
  return graph.nodes.find((n) => n.kind === kind);
}

function floatParam(node: NodeInstance | undefined, pin: string): number | undefined {
  const v = node?.params[pin];
  return v?.kind === "Float" || v?.kind === "Int" ? v.value : undefined;
}

const catalog = buildCatalog();
const specByKind = new Map(catalog.map((s) => [s.kind, s]));

/* ------------------------------------------------------------------ */
/* ghImport: mapping table + constants                                 */
/* ------------------------------------------------------------------ */

describe("ghImport component mapping table", () => {
  it("exposes the unmapped kind + node width constants", () => {
    expect(GH_UNMAPPED_KIND).toBe("gh.unmapped");
    expect(GH_NODE_WIDTH).toBe(248);
  });

  it("maps at least 40 Grasshopper component names", () => {
    expect(Object.keys(GH_COMPONENT_MAP).length).toBeGreaterThanOrEqual(40);
  });

  it("maps every component onto a kind that exists in the 220-node catalog", () => {
    const kinds = new Set(catalog.map((s) => s.kind));
    const missing = Object.entries(GH_COMPONENT_MAP).filter(([, kind]) => !kinds.has(kind));
    expect(missing).toEqual([]);
  });

  it("maps the headline components to the expected kinds", () => {
    expect(GH_COMPONENT_MAP.NumberSlider).toBe("input.float_slider");
    expect(GH_COMPONENT_MAP.IntegerSlider).toBe("input.int_slider");
    expect(GH_COMPONENT_MAP.Box).toBe("solid.box");
    expect(GH_COMPONENT_MAP.Circle).toBe("curve.circle");
    expect(GH_COMPONENT_MAP.Addition).toBe(GH_COMPONENT_MAP.Add);
    expect(GH_COMPONENT_MAP.CustomPreview).toBe("output.viewport");
    expect(GH_COMPONENT_MAP.BooleanUnion).toBe("solid.boolean_union");
  });

  it("keeps the built-in catalog at 220 nodes (no parity drift)", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(220);
  });
});

/* ------------------------------------------------------------------ */
/* ghImport: parseGhxString basics + sliders                           */
/* ------------------------------------------------------------------ */

describe("parseGhxString validation and sliders", () => {
  it("rejects empty XML", () => {
    expect(() => parseGhxString("")).toThrow(/empty/);
    expect(() => parseGhxString("   \n ")).toThrow(/empty/);
  });

  it("rejects non-XML input", () => {
    expect(() => parseGhxString("this is not xml")).toThrow(/does not look like GHX XML/);
  });

  it("parses a GH_NumberSlider into input.float_slider with value/min/max", () => {
    const result = parseGhxString(
      ghx(sliderObject(G_SLIDER, { name: "Radius", min: 0, max: 10, value: 4 })),
    );
    expect(result.format).toBe("ghx-xml");
    expect(result.mappedCount).toBe(1);
    expect(result.unmappedCount).toBe(0);
    const slider = nodeByKind(result.graph, "input.float_slider");
    expect(slider).toBeDefined();
    expect(slider?.id).toBe(G_SLIDER);
    expect(slider?.label).toBe("Radius");
    expect(floatParam(slider, "value")).toBe(4);
    expect(floatParam(slider, "min")).toBe(0);
    expect(floatParam(slider, "max")).toBe(10);
  });

  it("defaults a bare float slider to 0 / 0–1", () => {
    const result = parseGhxString(ghx(sliderObject(G_SLIDER, {})));
    const slider = nodeByKind(result.graph, "input.float_slider");
    expect(floatParam(slider, "value")).toBe(0);
    expect(floatParam(slider, "min")).toBe(0);
    expect(floatParam(slider, "max")).toBe(1);
  });

  it("clamps an out-of-range slider value to max", () => {
    const result = parseGhxString(
      ghx(sliderObject(G_SLIDER, { min: 2, max: 9, value: 20 })),
    );
    expect(floatParam(nodeByKind(result.graph, "input.float_slider"), "value")).toBe(9);
  });

  it("reads slider range from a Domain item when min/max items are absent", () => {
    const result = parseGhxString(
      ghx(sliderObject(G_SLIDER, { domain: "2 To 9", value: 5 })),
    );
    const slider = nodeByKind(result.graph, "input.float_slider");
    expect(floatParam(slider, "min")).toBe(2);
    expect(floatParam(slider, "max")).toBe(9);
    expect(floatParam(slider, "value")).toBe(5);
  });

  it("repairs an inverted slider range (max <= min)", () => {
    const result = parseGhxString(
      ghx(sliderObject(G_SLIDER, { min: 5, max: 5, value: 5 })),
    );
    const slider = nodeByKind(result.graph, "input.float_slider");
    expect(floatParam(slider, "min")).toBe(5);
    expect(floatParam(slider, "max")).toBe(6);
  });

  it("maps a NumberSlider with an Integer SliderType to input.int_slider (rounded)", () => {
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, {
          sliderType: "Integer",
          min: 0,
          max: 10,
          value: 3.6,
        }),
      ),
    );
    const slider = nodeByKind(result.graph, "input.int_slider");
    expect(slider).toBeDefined();
    expect(slider?.params.value).toEqual({ kind: "Int", value: 4 });
  });

  it("maps an integral NumberSlider with Decimals=0 to input.int_slider", () => {
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, {
          min: 0,
          max: 8,
          value: 3,
          extraItems: [["Decimals", "0"]],
        }),
      ),
    );
    expect(nodeByKind(result.graph, "input.int_slider")).toBeDefined();
    expect(nodeByKind(result.graph, "input.float_slider")).toBeUndefined();
  });

  it("keeps the nickname map alias exports identical", () => {
    expect(parseGHXString).toBe(parseGhxString);
    expect(importGhxString).toBe(parseGhxString);
    expect(parseGh).toBe(parseGhBytes);
    expect(importGhBytes).toBe(parseGhBytes);
  });
});

/* ------------------------------------------------------------------ */
/* ghImport: component mapping, params, names                          */
/* ------------------------------------------------------------------ */

describe("parseGhxString component mapping and parameters", () => {
  it("maps a Box and reads width/depth/height object items", () => {
    const result = parseGhxString(
      ghx(boxObject(G_BOX, { width: 12, depth: 10, height: 5 })),
    );
    const box = nodeByKind(result.graph, "solid.box");
    expect(box).toBeDefined();
    expect(floatParam(box, "width")).toBe(12);
    expect(floatParam(box, "depth")).toBe(10);
    expect(floatParam(box, "height")).toBe(5);
    expect(result.graph.version).toBe("1.0");
  });

  it("reads mapped params from input Param Value items when object items are absent", () => {
    const inputs =
      `<Param name="Width"><Item name="Value">12</Item></Param>` +
      `<Param name="Depth"><Item name="Value">10</Item></Param>` +
      `<Param name="Height"><Item name="Value">5</Item></Param>`;
    const result = parseGhxString(ghx(boxObject(G_BOX, { inputsXml: inputs })));
    const box = nodeByKind(result.graph, "solid.box");
    expect(floatParam(box, "width")).toBe(12);
    expect(floatParam(box, "depth")).toBe(10);
    expect(floatParam(box, "height")).toBe(5);
  });

  it("preserves GH bounds as the node position", () => {
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { min: 0, max: 1, value: 0 }) +
          boxObject(G_BOX, { width: 1, depth: 1, height: 1, bounds: "120,240,300,180" }),
      ),
    );
    expect(nodeByKind(result.graph, "solid.box")?.position).toEqual([120, 240]);
  });

  it("DAG-layouts unbounded nodes into left-to-right columns", () => {
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { min: 0, max: 10, value: 4 }) +
          boxObject(G_BOX, {
            width: 12,
            inputsXml: widthParamWithSource(G_SLIDER),
          }),
      ),
    );
    const slider = nodeByKind(result.graph, "input.float_slider");
    const box = nodeByKind(result.graph, "solid.box");
    expect(slider?.position[0]).toBe(48);
    expect(box?.position[0]).toBeGreaterThan((slider?.position[0] ?? 0) + 200);
  });

  it("maps by component Name case-insensitively when no type is serialized", () => {
    const xml = ghx(
      `<Object><Container>${itemsXml([
        ["InstanceGuid", G_BOX],
        ["Name", "BOX"],
      ])}<Outputs><Param name="Geometry"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    expect(nodeByKind(result.graph, "solid.box")).toBeDefined();
    expect(result.mappedCount).toBe(1);
  });

  it("maps by NickName symbol ('+') to math.add", () => {
    const xml = ghx(
      `<Object type="GH_MysteryComponent"><Container>${itemsXml([
        ["InstanceGuid", G_BOX],
        ["Name", "AddInputs"],
        ["NickName", "+"],
      ])}<Inputs><Param name="A"></Param><Param name="B"></Param></Inputs><Outputs><Param name="Result"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    expect(nodeByKind(result.graph, "math.add")).toBeDefined();
    expect(result.unmappedCount).toBe(0);
  });

  it("converts a Sphere center text + radius into params", () => {
    const xml = ghx(
      `<Object type="Sphere"><Container>${itemsXml([
        ["InstanceGuid", G_SPHERE],
        ["Name", "Ball"],
        ["Radius", "5"],
        ["Center", "1,2,3"],
      ])}<Outputs><Param name="Geometry"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    const sphere = nodeByKind(result.graph, "solid.sphere");
    expect(sphere).toBeDefined();
    expect(floatParam(sphere, "radius")).toBe(5);
    expect(sphere?.params.center).toEqual(vecPin(1, 2, 3));
  });

  it("converts RotateZ angle radians to degrees", () => {
    const xml = ghx(
      `<Object type="RotateZ"><Container>${itemsXml([
        ["InstanceGuid", G_CIRCLE],
        ["Name", "Spin"],
        ["Angle", "1.5708"],
      ])}<Inputs><Param name="Geometry"></Param></Inputs><Outputs><Param name="Geometry"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    const node = nodeByKind(result.graph, "transform.rotate_z");
    expect(node).toBeDefined();
    expect(floatParam(node, "angle_deg")).toBeCloseTo(90, 1);
  });

  it("maps a list Range domain + steps to start/end/count", () => {
    const xml = ghx(
      `<Object type="Range"><Container>${itemsXml([
        ["InstanceGuid", G_CIRCLE],
        ["Name", "Nums"],
        ["Domain", "0,5"],
        ["Steps", "4"],
      ])}<Outputs><Param name="Range"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    const node = nodeByKind(result.graph, "list.range");
    expect(floatParam(node, "start")).toBe(0);
    expect(floatParam(node, "end")).toBe(5);
    expect(floatParam(node, "count")).toBe(5);
  });

  it("upgrades Circle to curve.circle_plane when a Plane input feeds it", () => {
    const xml = ghx(
      `<Object type="Circle"><Container>${itemsXml([
        ["InstanceGuid", G_CIRCLE],
        ["Name", "Ring"],
        ["Radius", "3"],
      ])}<Inputs><Param name="Plane" type="GH_PlaneParam"><Item name="X">1</Item><Item name="Y">2</Item><Item name="Z">3</Item></Param></Inputs><Outputs><Param name="Curve"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    const circle = nodeByKind(result.graph, "curve.circle_plane");
    expect(circle).toBeDefined();
    const plane = circle?.params.plane;
    expect(plane?.kind).toBe("Plane");
    if (plane?.kind === "Plane") expect(plane.value.origin).toEqual({ x: 1, y: 2, z: 3 });
    expect(floatParam(circle, "radius")).toBe(3);
  });

  it("respects a caller-supplied empty catalog (mapped kind, no spec params)", () => {
    const result = parseGhxString(ghx(boxObject(G_BOX, { width: 12 })), {
      catalog: [],
    });
    const box = nodeByKind(result.graph, "solid.box");
    expect(box).toBeDefined();
    expect(box?.params).toEqual({});
    expect(result.mappedCount).toBe(1);
  });
});

/* ------------------------------------------------------------------ */
/* ghImport: wires                                                     */
/* ------------------------------------------------------------------ */

describe("parseGhxString wire resolution", () => {
  it("preserves Grasshopper Range relationships through cold reopen and does not fake an exact bake", async () => {
    const range = `<Object type="Range"><Container>${itemsXml([
      ["InstanceGuid", G_CIRCLE], ["Name", "Nums"], ["Domain", "0,5"],
    ])}<Inputs><Param name="Domain" nickname="D"></Param>
      <Param name="Steps" nickname="N"><Source>${G_SLIDER}</Source></Param></Inputs>
      <Outputs><Param name="Range" nickname="R"></Param></Outputs></Container></Object>`;
    const { graph } = parseGhxString(ghx(sliderObject(G_SLIDER, { min:0, max:10, value: 4 }) + range));
    expect(graph.wires.find(w => w.from_node === G_SLIDER && w.to_node === G_CIRCLE)?.to_pin).toBe("count");
    expect(graph.nodes.find(n => n.id === G_CIRCLE)?.params.count_is_steps).toEqual(bv(true));
    graph.nodes.push(
      {id:"square",kind:"list.eval_expr",position:[0,0],params:{expr:sv("t*t")}},
      {id:"points",kind:"list.make_vec3",position:[0,0],params:{}},
      {id:"curve",kind:"list.polyline_from_points",position:[0,0],params:{}},
    );
    graph.wires.push(
      {id:"x",from_node:G_CIRCLE,from_pin:"values",to_node:"points",to_pin:"xs"},
      {id:"square_t",from_node:G_CIRCLE,from_pin:"values",to_node:"square",to_pin:"values"},
      {id:"y",from_node:"square",from_pin:"values",to_node:"points",to_pin:"ys"},
      {id:"poly",from_node:"points",from_pin:"points",to_node:"curve",to_pin:"points"},
    );
    const reopened=deserializeTomo3DProject(serializeTomo3DProjectStrict({blueprint:graph}));
    expect(reopened.ok).toBe(true);
    if(!reopened.ok) throw Error(reopened.error);
    const {blueprint}=reopened.project;
    expect(blueprint.wires).toEqual(graph.wires);
    expect(blueprint.nodes.find(n=>n.id===G_CIRCLE)?.params).toEqual(graph.nodes.find(n=>n.id===G_CIRCLE)?.params);
    expect(blueprint.nodes.find(n=>n.id==="square")?.params.expr).toEqual(sv("t*t"));
    expect(blueprint.nodes.find(n=>n.id==="curve")?.kind).toBe("list.polyline_from_points");
    const slider=blueprint.nodes.find(n=>n.id===G_SLIDER)!;
    expect(slider.params.value).toEqual(fv(4));
    slider.params.value=fv(2);
    expect(blueprint.wires.find(w=>w.from_node===G_SLIDER&&w.to_node===G_CIRCLE)?.to_pin).toBe("count");
    expect(blueprint.nodes.find(n=>n.id===G_CIRCLE)?.params.count_is_steps).toEqual(bv(true));

    // Point-list polylines now have a native visual-only output. Use the
    // observed Rust receipt shapes here to test routing and Bake authority;
    // no chart math or body geometry is produced by the frontend.
    const samples = new Map<number, number[][]>([
      [4, [[0,0,0],[1.25,1.5625,0],[2.5,6.25,0],[3.75,14.0625,0],[5,25,0]]],
      [2, [[0,0,0],[2.5,6.25,0],[5,25,0]]],
    ]);
    const placement = {origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},
      y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    let requests=0, currentSteps=4;
    const preview=createExactBlueprintEvaluatorV2({
      catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),
      evaluate:async raw=>{
        requests++;
        const request=JSON.parse(raw);
        expect(request.graph.nodes.find((n:NodeInstance)=>n.id===G_SLIDER)?.params.value).toEqual(fv(currentSteps));
        expect(request.outputs).toEqual([{node:"curve",port:"curve",body:expect.any(String)}]);
        const body=request.outputs[0].body, positions=samples.get(currentSteps);
        if(positions) return JSON.stringify({ok:true,views:[{entityId:body,display:{
          kind:"curve",status:"ready",representation:"nurbs_polyline",placement,positions,
        }}]});
        const message=currentSteps===100000 ? "Blueprint node points: non-finite or invalid result on points"
          : `Blueprint node ${G_CIRCLE}: list.range: steps must be a positive integer.`;
        return JSON.stringify({ok:true,partial:true,views:[],diagnostics:[
          {node:"curve",port:"curve",body,message},
        ]});
      },
    });
    const refuseBake=(result:Awaited<ReturnType<typeof preview>>)=>{
      expect(result).toMatchObject({meshes:[],curves:[],exactBlueprint:{pins:[],visuals:[]}});
      const published={graph:blueprint,evaluationRevision:2,...result.exactBlueprint!};
      expect(prepareExactBlueprintBakeV2(published,published,{kind:"all"},{documentId:"doc",revision:3},()=>{throw Error("unexpected mint");}))
        .toEqual({kind:"rejected",reason:"empty"});
    };
    for(const steps of [4,2,0,-2,2.25,100000]) {
      currentSteps=steps;
      slider.params.value=fv(steps);
      const result=await preview(blueprint);
      expect(result.exactBlueprint?.complete).toBe(true);
      refuseBake(result);
      const positions=samples.get(steps);
      if(positions) {
        expect(result.diagnostics).toEqual([]);
        expect(result.blueprintVisuals).toEqual([expect.objectContaining({
          node:"curve",port:"curve",kind:"curve",positions,
        })]);
      } else {
        expect(result.blueprintVisuals??[]).toEqual([]);
        expect(result.diagnostics).toEqual([{node_id:"curve",severity:"error",
          message:expect.stringMatching(steps===100000 ? /invalid result on points/ : /steps must be a positive integer/),
        }]);
      }
    }
    expect(requests).toBe(6);

    // Turn off the final curve and its point guide: no visible demand remains.
    blueprint.nodes.find(n=>n.id==="curve")!.preview=false;
    blueprint.nodes.find(n=>n.id==="points")!.preview=false;
    currentSteps=2;slider.params.value=fv(2);
    const hidden=await preview(blueprint);
    expect(hidden).toMatchObject({meshes:[],curves:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
    expect(hidden.blueprintVisuals??[]).toEqual([]);
    const hiddenPublished={graph:blueprint,evaluationRevision:2,...hidden.exactBlueprint!};
    expect(prepareExactBlueprintBakeV2(hiddenPublished,hiddenPublished,{kind:"all"},{documentId:"doc",revision:3},()=>{throw Error("unexpected mint");}))
      .toEqual({kind:"rejected",reason:"empty"});
    expect(requests).toBe(6);
  });

  it("refuses to attach a wired Grasshopper Range Domain to a misleading scalar port", () => {
    const range = `<Object type="Range"><Container>${itemsXml([
      ["InstanceGuid", G_CIRCLE], ["Name", "Nums"], ["Domain", "0,5"],
    ])}<Inputs><Param name="Domain" nickname="D"><Source>${G_SLIDER}</Source></Param></Inputs>
      <Outputs><Param name="Range" nickname="R"></Param></Outputs></Container></Object>`;
    const {graph,warnings}=parseGhxString(ghx(sliderObject(G_SLIDER,{value:4})+range));
    expect(graph.wires.some(w=>w.to_node===G_CIRCLE)).toBe(false);
    expect(warnings.join(" ")).toMatch(/Domain must be literal/);
  });

  it("does not reinterpret a nonnumeric upstream graph as Grasshopper Range steps", () => {
    const range = `<Object type="Range"><Container>${itemsXml([
      ["InstanceGuid", G_CIRCLE], ["Name", "Nums"], ["Domain", "0,5"], ["Steps", "4"],
    ])}<Inputs><Param name="Steps" nickname="N"><Source>${G_BOX}</Source></Param></Inputs>
      <Outputs><Param name="Range" nickname="R"></Param></Outputs></Container></Object>`;
    const {graph,warnings}=parseGhxString(ghx(boxObject(G_BOX)+range));
    expect(graph.wires.some(w=>w.to_node===G_CIRCLE)).toBe(false);
    expect(graph.nodes.find(n=>n.id===G_CIRCLE)?.params.count).toEqual(iv(5));
    expect(graph.nodes.find(n=>n.id===G_CIRCLE)?.params.count_is_steps).toBeUndefined();
    expect(warnings.join(" ")).toMatch(/expected a single numeric source/);
  });

  it("resolves a Param Source GUID (object GUID) into a Wire", () => {
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { min: 0, max: 10, value: 4 }) +
          boxObject(G_BOX, { inputsXml: widthParamWithSource(G_SLIDER) }),
      ),
    );
    const wire = result.graph.wires.find(
      (w) => w.from_node === G_SLIDER && w.to_node === G_BOX,
    );
    expect(wire).toBeDefined();
    expect(wire?.from_pin).toBe("value");
    expect(wire?.to_pin).toBe("width");
  });

  it("resolves a Param Source GUID (source parameter GUID) into a Wire", () => {
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { min: 0, max: 10, value: 4, paramGuid: G_SLIDER_PARAM }) +
          boxObject(G_BOX, { inputsXml: widthParamWithSource(G_SLIDER_PARAM) }),
      ),
    );
    const wire = result.graph.wires.find(
      (w) => w.from_node === G_SLIDER && w.to_node === G_BOX,
    );
    expect(wire?.from_pin).toBe("value");
    expect(wire?.to_pin).toBe("width");
  });

  it("resolves a definition-level <Wire Source Target> element by pin index", () => {
    const wiresXml = `<Wires><Wire Source="${G_SLIDER}" Target="${G_BOX}" SourceIndex="0" TargetIndex="0"/></Wires>`;
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { min: 0, max: 10, value: 4 }) +
          boxObject(G_BOX, { width: 12 }),
        wiresXml,
      ),
    );
    const wire = result.graph.wires.find(
      (w) => w.from_node === G_SLIDER && w.to_node === G_BOX,
    );
    expect(wire).toBeDefined();
    expect(wire?.to_pin).toBe("width");
  });

  it("deduplicates a wire declared both as Param Source and <Wire>", () => {
    const wiresXml = `<Wires><Wire Source="${G_SLIDER}" Target="${G_BOX}"/></Wires>`;
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { min: 0, max: 10, value: 4 }) +
          boxObject(G_BOX, { inputsXml: widthParamWithSource(G_SLIDER) }),
        wiresXml,
      ),
    );
    const copies = result.graph.wires.filter(
      (w) => w.from_node === G_SLIDER && w.to_node === G_BOX,
    );
    expect(copies.length).toBe(1);
  });

  it("warns and skips a wire whose source GUID cannot be resolved", () => {
    const result = parseGhxString(
      ghx(boxObject(G_BOX, { inputsXml: widthParamWithSource(G_MISSING) })),
    );
    expect(
      result.graph.wires.some((w) => w.from_node === G_MISSING),
    ).toBe(false);
    expect(result.warnings.some((w) => /unresolved source/.test(w))).toBe(true);
  });

  it("reports the missing wire end and the surviving node without reconnecting it", () => {
    const nodes = sliderObject(G_SLIDER, { value: 1 }) + boxObject(G_BOX);
    const missing = parseGhxString(ghx(nodes,
      `<Wires><Wire Source="${G_SLIDER_PARAM}" Target="${G_MISSING}"/><Wire Target="${G_BOX}"/></Wires>`,
    ));
    expect(missing.graph).toEqual(parseGhxString(ghx(nodes)).graph);
    expect(missing.warnings).toEqual(expect.arrayContaining([
      expect.stringContaining(`source '${G_SLIDER}.Value' -> unresolved target '${G_MISSING}'`),
      expect.stringContaining(`missing source -> target '${G_BOX}'`),
    ]));
    const orphan = parseGhxString(ghx(boxObject(G_BOX, { inputsXml: widthParamWithSource(G_MISSING) })));
    expect(orphan.warnings).toContainEqual(expect.stringContaining(
      `unresolved source '${G_MISSING}' -> target '${G_BOX}.Width'`,
    ));
  });

  it("warns and skips a self-wire", () => {
    const selfParam = `<Param name="Value"><Item name="Source">${G_SLIDER}</Item></Param>`;
    const result = parseGhxString(
      ghx(sliderObject(G_SLIDER, { min: 0, max: 10, value: 4, inputsXml: selfParam })),
    );
    expect(result.graph.wires.some((w) => w.from_node === w.to_node)).toBe(false);
    expect(result.warnings.some((w) => /self-wire/.test(w))).toBe(true);
  });

  it("skips a type-incompatible wire (Bool -> Float) with a warning", () => {
    const boolXml =
      `<Object type="BooleanToggle"><Container>${itemsXml([
        ["InstanceGuid", G_BOOL],
        ["Name", "Flag"],
        ["Type", "BooleanToggle"],
        ["Value", "True"],
      ])}<Outputs><Param name="Value"></Param></Outputs></Container></Object>`;
    const result = parseGhxString(
      ghx(boolXml + boxObject(G_BOX, { inputsXml: widthParamWithSource(G_BOOL) })),
    );
    expect(
      result.graph.wires.some((w) => w.from_node === G_BOOL && w.to_node === G_BOX),
    ).toBe(false);
    expect(result.warnings.some((w) => /incompatible pin types/.test(w))).toBe(true);
  });

  it("warns on duplicate InstanceGuids and keeps node ids unique", () => {
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { value: 1 }) +
          sliderObject(G_SLIDER, { value: 2 }),
      ),
    );
    expect(result.warnings.some((w) => /Duplicate Grasshopper InstanceGuid/.test(w))).toBe(true);
    const ids = result.graph.nodes.map((n) => n.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids).toContain(G_SLIDER);
    expect(ids).toContain("gh_obj_2");
  });
});

/* ------------------------------------------------------------------ */
/* ghImport: unmapped nodes, groups, auto-wiring, naming               */
/* ------------------------------------------------------------------ */

describe("parseGhxString unmapped nodes, groups and auto-wiring", () => {
  it("preserves an unmapped plugin component with readable label + scalar params + warning", () => {
    const xml = ghx(
      `<Object type="CustomPluginComponent"><Container>${itemsXml([
        ["InstanceGuid", G_UNMAPPED],
        ["Name", "Wallacei"],
        ["Type", "CustomPluginComponent"],
        ["Factor", "2.5"],
        ["Enabled", "True"],
        ["Mode", "Fast"],
      ])}<Outputs><Param name="Result"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    const node = nodeByKind(result.graph, GH_UNMAPPED_KIND);
    expect(node).toBeDefined();
    expect(node?.label).toBe("Wallacei");
    expect(node?.params.factor).toEqual({ kind: "Float", value: 2.5 });
    expect(node?.params.enabled).toEqual({ kind: "Bool", value: true });
    expect(node?.params.mode).toEqual({ kind: "String", value: "Fast" });
    expect(result.unmappedCount).toBe(1);
    expect(result.mappedCount).toBe(0);
    expect(result.warnings.some((w) => /Unmapped Grasshopper component/.test(w))).toBe(true);
  });

  it("converts GH_Group into a comment group bracketing its members", () => {
    const groupXml =
      `<Object type="GH_Group"><Container>${itemsXml([
        ["InstanceGuid", G_GROUP],
        ["Name", "Shell Study"],
        ["IDs", `${G_SLIDER} ${G_BOX}`],
        ["Colour", "#112233"],
      ])}</Container></Object>`;
    const result = parseGhxString(
      ghx(
        sliderObject(G_SLIDER, { min: 0, max: 10, value: 4 }) +
          boxObject(G_BOX, { width: 12, depth: 10, height: 5, bounds: "100,100,248,180" }) +
          groupXml,
      ),
    );
    expect(result.commentGroups.length).toBe(1);
    const group = result.commentGroups[0];
    expect(group.label).toBe("Shell Study");
    expect(group.nodeIds).toEqual(expect.arrayContaining([G_SLIDER, G_BOX]));
    expect(group.color).toBe("#112233");
    expect(group.x).toBeLessThan(100);
    expect(group.y).toBeLessThan(100);
    expect(group.width).toBeGreaterThan(0);
    expect(group.height).toBeGreaterThan(0);
  });

  it("keeps authored group whitespace around positioned nodes without changing wires", () => {
    const nodes = sliderObject(G_SLIDER, { value: 4, extraItems: [["Bounds", "-640,80,248,180"]] }) +
      boxObject(G_BOX, { bounds: "80,140,248,180", inputsXml: widthParamWithSource(G_SLIDER) });
    const group = (bounds: string) => `<Object type="GH_Group"><Container>${itemsXml([
      ["InstanceGuid", G_GROUP], ["Name", "Shell Study"], ["IDs", `${G_SLIDER} ${G_BOX}`],
    ])}${bounds}</Container></Object>`;
    const auto = parseGhxString(ghx(nodes + group("")));
    const pinned = parseGhxString(ghx(nodes + group('<Item name="Bounds">-900,-80,1600,800</Item>')));
    expect(pinned.graph).toEqual(auto.graph);
    expect(nodeByKind(pinned.graph, "input.float_slider")?.position).toEqual([-640, 80]);
    expect(nodeByKind(pinned.graph, "solid.box")?.position).toEqual([80, 140]);
    expect(pinned.graph.wires.some(w => w.from_node === G_SLIDER && w.to_node === G_BOX)).toBe(true);
    expect(pinned.commentGroups[0]).toEqual({ ...auto.commentGroups[0], x: -900, y: -80, width: 1600, height: 800 });
    const nested = '<Item name="Bounds"><X>-900</X><Y>-80</Y><Width>1600</Width><Height>800</Height></Item>';
    expect(parseGhxString(ghx(nodes + group(nested))).commentGroups).toEqual(pinned.commentGroups);
    const partial = nodes.replace("-640,80,248,180", "");
    expect(parseGhxString(ghx(partial + group(nested))).commentGroups)
      .toEqual(parseGhxString(ghx(partial + group(""))).commentGroups);
    for (const bad of ['<Item name="Position">1,2</Item>', '<Item name="Bounds">-900,-80,0,800</Item>']) {
      expect(parseGhxString(ghx(nodes + group(bad))).commentGroups).toEqual(auto.commentGroups);
    }
  });

  it("keeps an empty GH_Group with default bounds + warning", () => {
    const groupXml =
      `<Object type="GH_Group"><Container>${itemsXml([
        ["InstanceGuid", G_GROUP],
        ["Name", "Orphan"],
        ["IDs", G_MISSING],
      ])}</Container></Object>`;
    const result = parseGhxString(
      ghx(boxObject(G_BOX, { width: 1, depth: 1, height: 1 }) + groupXml),
    );
    expect(result.commentGroups.length).toBe(1);
    const group = result.commentGroups[0];
    expect(group.nodeIds).toEqual([]);
    expect(group.width).toBe(320);
    expect(group.height).toBe(200);
    expect(result.warnings.some((w) => /references no imported nodes/.test(w))).toBe(true);
  });

  it("auto-wires event.on_build + output.viewport for a terminal Box", () => {
    const result = parseGhxString(ghx(boxObject(G_BOX, { width: 12, depth: 10, height: 5 })));
    const event = nodeByKind(result.graph, "event.on_build");
    const output = nodeByKind(result.graph, "output.viewport");
    expect(event).toBeDefined();
    expect(output).toBeDefined();
    expect(event?.label).toBe("Begin Build");
    const geomWire = result.graph.wires.find(
      (w) => w.from_node === G_BOX && w.to_node === output?.id,
    );
    expect(geomWire?.from_pin).toBe("geometry");
    expect(geomWire?.to_pin).toBe("geometry");
    expect(
      result.graph.wires.some(
        (w) => w.from_node === event?.id && w.to_node === output?.id && w.from_pin === "exec",
      ),
    ).toBe(true);
    expect((event?.position[0] ?? 0)).toBeLessThan((output?.position[0] ?? 0));
  });

  it("auto-wires output.curve_preview (not viewport) for a terminal Circle curve", () => {
    const xml = ghx(
      `<Object type="Circle"><Container>${itemsXml([
        ["InstanceGuid", G_CIRCLE],
        ["Name", "Ring"],
        ["Radius", "3"],
      ])}<Outputs><Param name="Curve"></Param></Outputs></Container></Object>`,
    );
    const result = parseGhxString(xml);
    const preview = nodeByKind(result.graph, "output.curve_preview");
    expect(preview).toBeDefined();
    expect(nodeByKind(result.graph, "output.viewport")).toBeUndefined();
    const wire = result.graph.wires.find(
      (w) => w.from_node === G_CIRCLE && w.to_node === preview?.id,
    );
    expect(wire?.to_pin).toBe("curve");
    expect(preview?.label).toBe("Preview Curve");
  });

  it("reuses an existing CustomPreview output instead of creating a second one", () => {
    const previewXml =
      `<Object type="CustomPreview"><Container>${itemsXml([
        ["InstanceGuid", G_VIEWPORT],
        ["Name", "Preview"],
        ["Type", "CustomPreview"],
      ])}<Inputs><Param name="Geometry"><Item name="Source">${G_BOX}</Item></Param></Inputs></Container></Object>`;
    const result = parseGhxString(
      ghx(boxObject(G_BOX, { width: 12, depth: 10, height: 5 }) + previewXml),
    );
    const outputs = result.graph.nodes.filter(
      (n) => n.kind === "output.viewport" || n.id.startsWith("gh_output"),
    );
    expect(outputs.length).toBe(1);
    expect(outputs[0].id).toBe(G_VIEWPORT);
    const event = nodeByKind(result.graph, "event.on_build");
    expect(event).toBeDefined();
    expect(
      result.graph.wires.some((w) => w.from_node === event?.id && w.to_node === G_VIEWPORT),
    ).toBe(true);
  });

  it("adds only event.on_build (+ warning) when there is no terminal geometry", () => {
    const result = parseGhxString(ghx(sliderObject(G_SLIDER, { min: 0, max: 10, value: 4 })));
    expect(nodeByKind(result.graph, "event.on_build")).toBeDefined();
    expect(nodeByKind(result.graph, "output.viewport")).toBeUndefined();
    expect(result.warnings.some((w) => /no terminal geometry/.test(w))).toBe(true);
  });

  it("creates an event-only empty graph for a file with no components", () => {
    const result = parseGhxString(ghx(""));
    expect(result.graph.nodes.length).toBe(1);
    expect(result.graph.nodes[0].kind).toBe("event.on_build");
    expect(result.graph.name).toBe("Imported Grasshopper");
    expect(result.warnings.some((w) => /contained no components/.test(w))).toBe(true);
    expect(result.mappedCount).toBe(0);
  });
});

describe("parseGhxString graph naming", () => {
  it("prefers the explicit options.name over document/source names", () => {
    const result = parseGhxString(ghx(sliderObject(G_SLIDER, {})), {
      name: "My Graph",
      sourceName: "Facade.ghx",
    });
    expect(result.graph.name).toBe("My Graph");
    expect(result.sourceName).toBe("Facade.ghx");
  });

  it("derives the graph name from the source file stem", () => {
    const result = parseGhxString(ghx(sliderObject(G_SLIDER, {})), {
      sourceName: "Facade.ghx",
    });
    expect(result.graph.name).toBe("Facade");
  });

  it("reads document Name + Description items outside component objects", () => {
    const top = `${itemsXml([
      ["Name", "Tower Study"],
      ["Description", "Massing model"],
    ])}`;
    const result = parseGhxString(ghx(sliderObject(G_SLIDER, {}), top));
    expect(result.graph.name).toBe("Tower Study");
    expect(result.graph.description).toBe("Massing model");
  });

  it("does not leak a component Name item into the document name", () => {
    const result = parseGhxString(
      ghx(sliderObject(G_SLIDER, { name: "OnlySliderName", value: 1 })),
    );
    expect(result.graph.name).not.toBe("OnlySliderName");
  });
});

/* ------------------------------------------------------------------ */
/* ghImport: .gh bytes, gzip, binary chunks, file dispatch             */
/* ------------------------------------------------------------------ */

// gzip of a one-slider GHX (R, 0..10, value 4), generated with zlib.
const GZIP_SLIDER_B64 =
  "H4sIAAAAAAAACnWQwQrCMAyGX2XkLnXgsQuIwtzBCQpepasRo2smXSv69iJzoFD/Qwh8/IF8eu7tme+EekknFg7cyaa5kA096mHJwvNGBZSrQx1dQ37X8pE8oF50EgwLedRVIJeJcVRAJX0wYqmMfATMP5kkxhit3vWfI7VxBLhNEbbX/3TNwi46wGkKmscA8xTdmzYS4GxE6us9NZhArRKW1KjwBa7dwKFMAQAA";

function gzipSliderBytes(): Uint8Array {
  return Uint8Array.from(atob(GZIP_SLIDER_B64), (c) => c.charCodeAt(0));
}

describe("ghImport .gh bytes + gzip handling", () => {
  it("detectGhFormat distinguishes gzip, xml and binary payloads", () => {
    expect(detectGhFormat(gzipSliderBytes())).toBe("gh-gzip-xml");
    expect(detectGhFormat(new TextEncoder().encode("<Archive/>"))).toBe("ghx-xml");
    expect(detectGhFormat(new Uint8Array([1, 2, 3, 4]))).toBe("gh-binary");
  });

  it("decompressGzipSync gunzips a real gzip stream", () => {
    const text = new TextDecoder().decode(decompressGzipSync(gzipSliderBytes()));
    expect(text).toContain("<Archive>");
    expect(text).toContain("11111111-1111-1111-1111-111111111111");
  });

  it("decompressGzipSync rejects non-gzip bytes", () => {
    expect(() => decompressGzipSync(new TextEncoder().encode("not gzip at all..... "))).toThrow(
      /Not a gzip/,
    );
  });

  it("decompressGzip (async) gunzips the same stream", async () => {
    const text = new TextDecoder().decode(await decompressGzip(gzipSliderBytes()));
    expect(text.startsWith("<Archive>")).toBe(true);
  });

  it("parseGhBytes gunzips and parses a .gh payload", async () => {
    const result = await parseGhBytes(gzipSliderBytes());
    expect(result.format).toBe("gh-gzip-xml");
    const slider = nodeByKind(result.graph, "input.float_slider");
    expect(floatParam(slider, "value")).toBe(4);
    expect(floatParam(slider, "max")).toBe(10);
  });

  it("parseGhBytesSync gunzips without DecompressionStream", () => {
    const result = parseGhBytesSync(gzipSliderBytes());
    expect(result.format).toBe("gh-gzip-xml");
    expect(nodeByKind(result.graph, "input.float_slider")).toBeDefined();
  });

  it("parseGhBytes accepts raw (ungzipped) XML bytes as ghx-xml", async () => {
    const xml = ghx(sliderObject(G_SLIDER, { min: 0, max: 3, value: 2 }));
    const result = await parseGhBytes(new TextEncoder().encode(xml));
    expect(result.format).toBe("ghx-xml");
    expect(floatParam(nodeByKind(result.graph, "input.float_slider"), "value")).toBe(2);
  });

  it("parseGhBytesSync rejects empty data; parseGhBytes rejects empty too", async () => {
    expect(() => parseGhBytesSync(new Uint8Array(0))).toThrow(/empty/);
    await expect(parseGhBytes(new Uint8Array(0))).rejects.toThrow(/empty/);
  });

  it("parseGhFile routes .ghx by extension and names the graph from the file", async () => {
    const xml = ghx(sliderObject(G_SLIDER, { min: 0, max: 3, value: 1 }));
    const result = await parseGhFile(new TextEncoder().encode(xml), "Facade.ghx");
    expect(result.format).toBe("ghx-xml");
    expect(result.graph.name).toBe("Facade");
    expect(result.sourceName).toBe("Facade.ghx");
  });

  it("parseGhFile handles a gzipped .gh file (case-insensitive stem)", async () => {
    const result = await parseGhFile(gzipSliderBytes(), "Tower.GH");
    expect(result.format).toBe("gh-gzip-xml");
    expect(result.graph.name).toBe("Tower");
  });

  it("parseGhBytesSync throws a wrapped error for garbage binary data", () => {
    expect(() => parseGhBytesSync(new Uint8Array([255, 255, 255, 255, 255, 255]))).toThrow(
      /could not parse binary GH_Archive/,
    );
  });
});

/* --- binary GH_Archive chunk fixture encoder ------------------------ */

type BinItemSpec =
  | { kind: "string"; name: string; value: string }
  | { kind: "f64"; name: string; value: number }
  | { kind: "guid"; name: string; byte: number };

interface BinChunkSpec {
  name: string;
  index: number;
  items: BinItemSpec[];
  chunks: BinChunkSpec[];
}

function encodeString7(out: number[], text: string): void {
  const bytes = new TextEncoder().encode(text);
  let len = bytes.length;
  while (len >= 0x80) {
    out.push((len & 0x7f) | 0x80);
    len >>>= 7;
  }
  out.push(len);
  out.push(...bytes);
}

function encodeI32(out: number[], value: number): void {
  const buf = new ArrayBuffer(4);
  new DataView(buf).setInt32(0, value, true);
  out.push(...new Uint8Array(buf));
}

function encodeChunk(out: number[], chunk: BinChunkSpec): void {
  encodeString7(out, chunk.name);
  encodeI32(out, chunk.index);
  encodeI32(out, chunk.items.length);
  encodeI32(out, chunk.chunks.length);
  for (const item of chunk.items) {
    encodeString7(out, item.name);
    encodeI32(out, -1);
    if (item.kind === "string") {
      encodeI32(out, 12);
      encodeString7(out, item.value);
    } else if (item.kind === "f64") {
      encodeI32(out, 10);
      const buf = new ArrayBuffer(8);
      new DataView(buf).setFloat64(0, item.value, true);
      out.push(...new Uint8Array(buf));
    } else {
      encodeI32(out, 14);
      out.push(...new Array<number>(16).fill(item.byte));
    }
  }
  for (const sub of chunk.chunks) encodeChunk(out, sub);
}

function binaryGhFixture(): Uint8Array {
  const sliderChunk: BinChunkSpec = {
    name: "Object",
    index: 0,
    items: [
      { kind: "string", name: "Type", value: "GH_NumberSlider" },
      { kind: "guid", name: "InstanceGuid", byte: 0x11 },
      { kind: "string", name: "Name", value: "R" },
      { kind: "string", name: "NickName", value: "R" },
      { kind: "f64", name: "Minimum", value: 0 },
      { kind: "f64", name: "Maximum", value: 10 },
      { kind: "f64", name: "Value", value: 4 },
    ],
    chunks: [],
  };
  const boxChunk: BinChunkSpec = {
    name: "Object",
    index: 1,
    items: [
      { kind: "string", name: "Type", value: "Box" },
      { kind: "guid", name: "InstanceGuid", byte: 0x33 },
      { kind: "string", name: "Name", value: "Block" },
      { kind: "f64", name: "Width", value: 12 },
      { kind: "f64", name: "Depth", value: 10 },
      { kind: "f64", name: "Height", value: 5 },
    ],
    chunks: [],
  };
  const root: BinChunkSpec = {
    name: "DefinitionObjects",
    index: -1,
    items: [],
    chunks: [sliderChunk, boxChunk],
  };
  const out: number[] = [];
  encodeChunk(out, root);
  return Uint8Array.from(out);
}

describe("ghImport binary GH_Archive chunks", () => {
  it("never promotes an empty geometry parameter nicknamed Box to a solid", () => {
    for (const name of ["Mesh", "Brep", "Surface", "Geometry"]) {
      const xml = ghx(`<Object><Container>${itemsXml([
        ["InstanceGuid", G_BOX], ["Name", name], ["NickName", "Box"],
      ])}</Container></Object>`);
      const bytes: number[] = [];
      encodeChunk(bytes, {name:"DefinitionObjects", index:-1, items:[], chunks:[{
        name:"Object", index:0, chunks:[], items:[
          {kind:"guid", name:"InstanceGuid", byte:0x33},
          {kind:"string", name:"Name", value:name},
          {kind:"string", name:"NickName", value:"Box"},
          {kind:"guid", name:"ReferenceID", byte:0x99},
        ],
      }]});
      for (const result of [parseGhxString(xml), parseGhBytesSync(Uint8Array.from(bytes))]) {
        expect(result.graph.nodes.find(n => n.id === G_BOX)?.kind).toBe("gh.unmapped");
        expect(nodeByKind(result.graph, "output.viewport")).toBeUndefined();
        expect(result.warnings.some(w => w.includes("Rhino") && w.includes(G_BOX))).toBe(true);
      }
    }
    // Explicit component type wins over a user-edited display name.
    expect(nodeByKind(parseGhxString(ghx(boxObject(G_BOX, { name: "Mesh" }))).graph, "solid.box")).toBeDefined();
  });

  it("keeps a binary GH Curve ReferenceID unresolved instead of drawing a sample", () => {
    const bytes: number[] = [];
    encodeChunk(bytes, {name:"DefinitionObjects",index:-1,items:[],chunks:[{
      name:"Object", index:0, chunks:[], items:[
        {kind:"guid",name:"InstanceGuid",byte:0x11},
        {kind:"string",name:"Name",value:"Curve"},
        {kind:"guid",name:"ReferenceID",byte:0x99},
      ],
    }]});
    const result = parseGhBytesSync(Uint8Array.from(bytes));
    expect(result.format).toBe("gh-binary");
    expect(nodeByKind(result.graph,"curve.polyline")?.params.points_json).toEqual(sv("[]"));
    expect(result.warnings.some(w => w.includes("Rhino") && w.includes("11111111-"))).toBe(true);
  });

  it("detectGhFormat reports gh-binary for chunk-tree bytes", () => {
    expect(detectGhFormat(binaryGhFixture())).toBe("gh-binary");
  });

  it("parses a binary GH_Archive chunk tree into mapped nodes", () => {
    const result = parseGhBytesSync(binaryGhFixture());
    expect(result.format).toBe("gh-binary");
    expect(result.mappedCount).toBe(2);
    const slider = nodeByKind(result.graph, "input.float_slider");
    expect(slider?.id).toBe("11111111-1111-1111-1111-111111111111");
    expect(floatParam(slider, "value")).toBe(4);
    expect(floatParam(slider, "max")).toBe(10);
    const box = nodeByKind(result.graph, "solid.box");
    expect(box?.id).toBe("33333333-3333-3333-3333-333333333333");
    expect(floatParam(box, "width")).toBe(12);
    expect(floatParam(box, "height")).toBe(5);
  });

  it("async parseGhBytes also handles the binary chunk tree", async () => {
    const result = await parseGhBytes(binaryGhFixture());
    expect(result.format).toBe("gh-binary");
    expect(nodeByKind(result.graph, "solid.box")).toBeDefined();
  });
});

/* --- native GH binary (raw DEFLATE) fixture ----------------------- */

// Native .gh files are a binary chunk tree compressed as a raw DEFLATE
// stream (no gzip/zlib header). This payload was generated once offline
// with node zlib `deflateRawSync` from the chunk tree built by
// `nativeGhChunkBytes()` below (Root/ArchiveVersion type 80 >
// DefinitionObjects > Object slider, native codes string=10, guid=9,
// f64=6); it is hardcoded here so the test needs no node import or file.
const NATIVE_GH_DEFLATE_B64 =
  "ZY3dCsIwDIUzmZuK+PMOPsgEYXqxKVN2K1sXMbq20rWiT18pG4p6IIR8OTnxMym1tdZ6AOBqslTsTHfMUTUkhVvtoFWv6/MVnkiQJim25QWZbpwLuoCgZW4MuwP/8Lyh84wAYBqvj6nhJap9TRWq8UY0uhAMY0OVMw3dix/5acHfCV42SIldv1GYkCBuuCMBfBQmxeOfL6J+XtQGv+ksegE=";

function nativeGhDeflateBytes(): Uint8Array {
  return Uint8Array.from(atob(NATIVE_GH_DEFLATE_B64), (c) => c.charCodeAt(0));
}

function encodeF64(out: number[], value: number): void {
  const buf = new ArrayBuffer(8);
  new DataView(buf).setFloat64(0, value, true);
  out.push(...new Uint8Array(buf));
}

/** Native-code chunk tree; `valueType` overrides the Value item type. */
function nativeGhChunkBytes(valueType = 6): Uint8Array {
  const out: number[] = [];
  const header = (name: string, index: number, itemCount: number, chunkCount: number) => {
    encodeString7(out, name);
    encodeI32(out, index);
    encodeI32(out, itemCount);
    encodeI32(out, chunkCount);
  };
  const stringItem = (name: string, value: string) => {
    encodeString7(out, name);
    encodeI32(out, -1);
    encodeI32(out, 10); // native GH_IO string
    encodeString7(out, value);
  };
  const f64Item = (name: string, value: number, type = 6) => {
    encodeString7(out, name);
    encodeI32(out, -1);
    encodeI32(out, type); // native GH_IO float64
    encodeF64(out, value);
  };

  header("Root", -1, 1, 1);
  encodeString7(out, "ArchiveVersion");
  encodeI32(out, -1);
  encodeI32(out, 80); // native GH_IO version (3 x i32)
  encodeI32(out, 0);
  encodeI32(out, 2);
  encodeI32(out, 0);
  header("DefinitionObjects", -1, 0, 1);
  header("Object", 0, 7, 0);
  stringItem("Type", "GH_NumberSlider");
  encodeString7(out, "InstanceGuid");
  encodeI32(out, -1);
  encodeI32(out, 9); // native GH_IO guid
  out.push(...new Array<number>(16).fill(0x11));
  stringItem("Name", "R");
  stringItem("NickName", "R");
  f64Item("Minimum", 0);
  f64Item("Maximum", 10);
  f64Item("Value", 4, valueType);
  return Uint8Array.from(out);
}

/** Wrap bytes in a single stored (uncompressed) DEFLATE block. */
function storedDeflate(bytes: Uint8Array): Uint8Array {
  const out = new Uint8Array(bytes.length + 5);
  out[0] = 0x01; // BFINAL=1, BTYPE=00 (stored); remaining bits are padding
  out[1] = bytes.length & 0xff;
  out[2] = (bytes.length >>> 8) & 0xff;
  const nlen = ~bytes.length & 0xffff;
  out[3] = nlen & 0xff;
  out[4] = (nlen >>> 8) & 0xff;
  out.set(bytes, 5);
  return out;
}

describe("ghImport native raw-DEFLATE GH binary", () => {
  it("detectGhFormat reports gh-binary for native deflate bytes", () => {
    expect(detectGhFormat(nativeGhDeflateBytes())).toBe("gh-binary");
  });

  it("parseGhBytesSync raw-inflates native GH binary and reads the slider", () => {
    const result = parseGhBytesSync(nativeGhDeflateBytes());
    expect(result.format).toBe("gh-binary");
    expect(result.mappedCount).toBe(1);
    const slider = nodeByKind(result.graph, "input.float_slider");
    expect(slider?.id).toBe(G_SLIDER);
    expect(floatParam(slider, "value")).toBe(4);
    expect(floatParam(slider, "max")).toBe(10);
  });

  it("reads GH_IO geometry records and the following object without shifting archive frames", () => {
    const bytes: number[] = [];
    const header = (name: string, index: number, items: number, chunks: number) => {
      encodeString7(bytes, name);
      for (const value of [index, items, chunks]) encodeI32(bytes, value);
    };
    const item = (name: string, type: number) => {
      encodeString7(bytes, name);
      encodeI32(bytes, -1);
      encodeI32(bytes, type);
    };
    const str = (name: string, value: string) => {
      item(name, 10);
      encodeString7(bytes, value);
    };
    const guid = (name: string, byte: number) => {
      item(name, 9);
      bytes.push(...new Array<number>(16).fill(byte));
    };
    header("Root", -1, 1, 1);
    item("ArchiveVersion", 80);
    for (const value of [0, 2, 2]) encodeI32(bytes, value);
    header("DefinitionObjects", -1, 0, 2);
    header("Object", 0, 3, 1);
    str("Name", "Line");
    guid("InstanceGuid", 0x33);
    item("NoteLocation", 50); // GH_IO Point2D
    for (const n of [-1.25, 33.75]) encodeF64(bytes, n);
    header("PersistentData", -1, 3, 0);
    item("HomogeneousPoint", 52); // GH_IO Point4D
    for (const n of [1.5, 2.75, 3, 1]) encodeF64(bytes, n);
    item("Bounds3D", 71); // GH_IO BoundingBox
    for (const n of [-10, -20, -30, 10, 20, 30]) encodeF64(bytes, n);
    item("Line", 70); // GH_IO Line
    for (const n of [-2.25, 3.5, 0.125, 8.2, 11.2, 10.2]) encodeF64(bytes, n);
    header("Object", 1, 5, 0);
    str("Type", "GH_NumberSlider");
    str("Name", "Following slider");
    guid("InstanceGuid", 0x11);
    item("Maximum", 6);
    encodeF64(bytes, 10);
    item("Value", 6);
    encodeF64(bytes, 7.25);

    const result = parseGhBytesSync(storedDeflate(Uint8Array.from(bytes)));
    expect(result.format).toBe("gh-binary");
    expect(result.mappedCount).toBe(2);
    expect(nodeByKind(result.graph, "curve.line")?.params).toMatchObject({
      start: vecPin(-2.25, 3.5, 0.125),
      end: vecPin(8.2, 11.2, 10.2),
    });
    expect(floatParam(nodeByKind(result.graph, "input.float_slider"), "value")).toBe(7.25);
  });

  it("reads both point records from an internalized GHX Line without flattening either point", () => {
    const point = (tag: string, [x, y, z]: [number, number, number]) =>
      `<${tag}><X>${x}</X><Y>${y}</Y><Z>${z}</Z></${tag}>`;
    const object = `<Object><Items><Item name="GUID">8529dbdf-9b6f-42e9-8e1f-c7a2bde56a70</Item><Item name="Name">Line</Item></Items><Container>
      <Item name="InstanceGuid">${G_BOX}</Item>
      <PersistentData><Item name="Line" type_name="gh_line" type_code="70">${point("A",[1, -2.5, 3.25])}${point("B",[4, 5, 6])}</Item></PersistentData>
    </Container></Object>`;
    expect(nodeByKind(parseGhxString(ghx(object)).graph,"curve.line")?.params).toMatchObject({
      start: vecPin(1,-2.5,3.25), end: vecPin(4,5,6),
    });
    const multiple = object.replace("</PersistentData>", '<Item name="Line">7,8,9,10,11,12</Item></PersistentData>');
    const unsupported = parseGhxString(ghx(multiple));
    expect(unsupported.graph.nodes.find(n => n.id === G_BOX)?.kind).toBe(GH_UNMAPPED_KIND);
    expect(unsupported.warnings[0]).toMatch(/does not contain one internalized line/);
  });

  it("rejects unsupported native item types", () => {
    expect(() => parseGhBytesSync(storedDeflate(nativeGhChunkBytes(999)))).toThrow(
      /Unsupported GH chunk item type 999/,
    );
    expect(() => parseGhBytesSync(storedDeflate(nativeGhChunkBytes(0)))).toThrow(
      /Unsupported GH chunk item type 0/,
    );
  });
});

/* ------------------------------------------------------------------ */
/* blueprintReadability: titles, subtitles, constants                  */
/* ------------------------------------------------------------------ */

function makeNode(
  id: string,
  kind: string,
  params: Record<string, PinValue> = {},
  label?: string,
  position: [number, number] = [0, 0],
): NodeInstance {
  return { id, kind, params, label: label ?? null, position };
}

function makeSpec(overrides: Partial<NodeSpec> = {}): NodeSpec {
  return {
    kind: "math.add",
    title: "Add",
    category: "Math",
    is_pure: true,
    description: "",
    inputs: [],
    outputs: [],
    ...overrides,
  };
}

describe("blueprintReadability titles and subtitles", () => {
  it("exposes the readability strip constants (16 + 22 = 38, width 248)", () => {
    expect(SUBTITLE_STRIP_H).toBe(16);
    expect(CAPSULE_STRIP_H).toBe(22);
    expect(READABILITY_STRIP_H).toBe(38);
    expect(READABILITY_NODE_WIDTH).toBe(248);
  });

  it("humanizeId capitalizes underscore-separated words", () => {
    expect(humanizeId("float_slider")).toBe("Float Slider");
    expect(humanizeId("a_b_c")).toBe("A B C");
    expect(humanizeId("value")).toBe("Value");
  });

  it("formatCapsuleNumber trims to 2dp and normalizes -0 / non-finite", () => {
    expect(formatCapsuleNumber(12)).toBe("12");
    expect(formatCapsuleNumber(3.5)).toBe("3.5");
    expect(formatCapsuleNumber(3.14159)).toBe("3.14");
    expect(formatCapsuleNumber(-0)).toBe("0");
    expect(formatCapsuleNumber(Number.POSITIVE_INFINITY)).toBe("0");
    expect(formatCapsuleNumber(Number.NaN)).toBe("0");
  });

  it("gives bilingual readable titles for known kinds", () => {
    expect(readableTitleForKind("solid.box", "en")).toBe("Box");
    expect(readableTitleForKind("solid.box", "zh-CN")).toBe("长方体");
    expect(readableTitleForKind("input.float_slider", "zh-CN")).toBe("浮点滑杆");
    expect(readableTitleForKind("event.on_build", "en")).toBe("Begin Build");
    expect(readableTitleForKind("event.on_build", "zh-CN")).toBe("开始构建");
  });

  it("gives a bilingual title for gh.unmapped kinds", () => {
    expect(readableTitleForKind("gh.unmapped", "en")).toBe("Unmapped Component");
    expect(readableTitleForKind("gh.unmapped", "zh-CN")).toBe("未映射组件");
    expect(readableTitleForKind("gh.unmapped_custom", "en")).toBe("Unmapped Component");
  });

  it("falls back to the spec title, then a humanized kind suffix", () => {
    const spec = makeSpec({ kind: "custom.thing", title: "Spec Title" });
    expect(readableTitleForKind("custom.thing", "en", spec)).toBe("Spec Title");
    expect(readableTitleForKind("custom.bar_baz", "en")).toBe("Bar Baz");
    expect(readableTitleForKind("nosuchkind", "en")).toBe("Nosuchkind");
  });

  it("prefers an explicit node label over the kind title", () => {
    const node = makeNode("n1", "solid.box", {}, "My Mass");
    expect(getReadableNodeTitle(node, specByKind.get("solid.box"), "en")).toBe("My Mass");
    expect(getReadableNodeTitle(node, undefined, "zh-CN")).toBe("My Mass");
  });

  it("falls back to the kind title for missing/blank labels", () => {
    expect(getReadableNodeTitle(makeNode("n1", "solid.box"), undefined, "en")).toBe("Box");
    expect(
      getReadableNodeTitle(makeNode("n1", "solid.box", {}, "   "), undefined, "en"),
    ).toBe("Box");
  });

  it("provides semantic subtitles for curated kinds in both languages", () => {
    for (const lang of ["en", "zh-CN"] as const) {
      expect(semanticSubtitle(makeNode("n", "solid.extrude"), undefined, lang)).toContain("1 m = 1000 mm");
      expect(semanticSubtitle(makeNode("n", "solid.loft_sections"), undefined, lang)).toContain("A → B → C → D");
    }
    expect(semanticSubtitle(makeNode("n", "solid.box"), undefined, "en")).toBe(
      "Width × depth × height in m · 1 m = 1000 mm",
    );
    expect(semanticSubtitle(makeNode("n", "solid.box"), undefined, "zh-CN")).toBe(
      "长 × 宽 × 高（米）· 1 m = 1000 mm",
    );
    expect(semanticSubtitle(makeNode("n", "input.float_slider"), undefined, "en")).toContain(
      "Number parameter",
    );
  });

  it("provides a preserved-node subtitle for gh.unmapped kinds", () => {
    expect(semanticSubtitle(makeNode("n", "gh.unmapped"), undefined, "en")).toBe(
      "Unmapped GH plugin node · preserved",
    );
    expect(semanticSubtitle(makeNode("n", "gh.unmapped"), undefined, "zh-CN")).toBe(
      "未映射的 GH 插件节点 · 已保留",
    );
  });

  it("builds category subtitles from the spec when no curated subtitle exists", () => {
    const spec = specByKind.get("math.add");
    expect(semanticSubtitle(makeNode("n", "math.add"), spec, "en")).toBe("Math · Add");
    expect(semanticSubtitle(makeNode("n", "math.add"), spec, "zh-CN")).toBe("数学 · 加法");
  });

  it("falls back to the readable title when neither subtitle nor spec exist", () => {
    expect(semanticSubtitle(makeNode("n", "math.add"), undefined, "en")).toBe("Addition");
  });

  it("keeps alias exports identical to the canonical functions", () => {
    expect(getSemanticSubtitle).toBe(semanticSubtitle);
    expect(nodeSubtitle).toBe(semanticSubtitle);
    expect(parameterCapsule).toBe(parameterSummary);
    expect(getDataFlowHighlight).toBe(computeDataFlowHighlight);
    expect(wireTooltipText).toBe(formatWireTooltip);
  });
});

/* ------------------------------------------------------------------ */
/* blueprintReadability: param access + parameter capsule              */
/* ------------------------------------------------------------------ */

describe("blueprintReadability parameter capsule", () => {
  it("paramNumber reads Float/Int params and ignores other kinds", () => {
    const node = makeNode("n", "math.add", { a: fv(2.5), b: iv(3), s: sv("x") });
    expect(paramNumber(node, undefined, "a")).toBe(2.5);
    expect(paramNumber(node, undefined, "b")).toBe(3);
    expect(paramNumber(node, undefined, "s")).toBeUndefined();
    expect(paramNumber(node, undefined, "missing")).toBeUndefined();
  });

  it("paramNumber/paramVec3 fall back to spec pin defaults", () => {
    const pin: PinDef = {
      id: "radius",
      name: "Radius",
      pin_type: "Float",
      direction: "Input",
      default_value: fv(7),
    };
    const vecPinDef: PinDef = {
      id: "center",
      name: "Center",
      pin_type: "Vec3",
      direction: "Input",
      default_value: vecPin(1, 2, 3),
    };
    const spec = makeSpec({ inputs: [pin, vecPinDef] });
    const node = makeNode("n", "solid.sphere");
    expect(paramNumber(node, spec, "radius")).toBe(7);
    expect(paramVec3(node, spec, "center")).toEqual({ x: 1, y: 2, z: 3 });
  });

  it("paramVec3 reads Vec3 params and Plane origins", () => {
    const plane: PinValue = {
      kind: "Plane",
      value: {
        origin: { x: 4, y: 5, z: 6 },
        x_axis: { x: 1, y: 0, z: 0 },
        y_axis: { x: 0, y: 1, z: 0 },
        normal: { x: 0, y: 0, z: 1 },
      },
    };
    expect(paramVec3(makeNode("n", "input.vec3", { vec: vecPin(1, 2, 3) }), undefined, "vec"))
      .toEqual({ x: 1, y: 2, z: 3 });
    expect(paramVec3(makeNode("n", "input.plane", { plane }), undefined, "plane")).toEqual({
      x: 4,
      y: 5,
      z: 6,
    });
  });

  it("summarizes sliders as 'value · min–max'", () => {
    const node = makeNode("n", "input.float_slider", {
      value: fv(5),
      min: fv(0),
      max: fv(10),
    });
    expect(parameterSummary(node)).toBe("5 · 0–10");
    const intNode = makeNode("n", "input.int_slider", { value: iv(3), min: iv(0), max: iv(8) });
    expect(parameterSummary(intNode)).toBe("3 · 0–8");
  });

  it("summarizes a bool toggle in EN and zh-CN", () => {
    const on = makeNode("n", "input.bool_toggle", { value: bv(true) });
    expect(parameterSummary(on, undefined, "en")).toBe("true");
    expect(parameterSummary(on, undefined, "zh-CN")).toBe("开");
    expect(parameterSummary(makeNode("n", "input.bool_toggle", { value: bv(false) }))).toBe(
      "false",
    );
  });

  it("summarizes Box dimensions as 12×10×5 (and '?' for missing dims)", () => {
    const box = makeNode("n", "solid.box", { width: fv(12), depth: fv(10), height: fv(5) });
    expect(parameterSummary(box)).toBe("12×10×5");
    expect(parameterSummary(makeNode("n", "solid.box"))).toBe("?×?×?");
  });

  it("uses spec defaults for Box capsule when the node has no params", () => {
    const box = makeNode("n", "solid.box");
    expect(parameterSummary(box, specByKind.get("solid.box"))).toBe("2×2×2");
  });

  it("summarizes Cylinder / Sphere / Circle radius + segments", () => {
    const cyl = makeNode("n", "solid.cylinder", {
      radius: fv(3),
      height: fv(7),
      segments: iv(24),
    });
    expect(parameterSummary(cyl)).toBe("r=3 · h=7 · 24 seg");
    const sphere = makeNode("n", "solid.sphere", { radius: fv(2), segments: iv(12) });
    expect(parameterSummary(sphere)).toBe("r=2 · 12 seg");
    const circle = makeNode("n", "curve.circle", { radius: fv(4) });
    expect(parameterSummary(circle)).toBe("r=4");
  });

  it("summarizes Torus, Ellipsoid, Plane surface, Pipe, Polygon, Arc, Helix", () => {
    expect(
      parameterSummary(
        makeNode("n", "solid.torus", { major_radius: fv(6), minor_radius: fv(1.5) }),
      ),
    ).toBe("R=6 · r=1.5");
    expect(
      parameterSummary(makeNode("n", "solid.ellipsoid", { rx: fv(1), ry: fv(2), rz: fv(3) })),
    ).toBe("1×2×3");
    expect(
      parameterSummary(makeNode("n", "solid.plane", { width: fv(10), depth: fv(4) })),
    ).toBe("10×4");
    expect(parameterSummary(makeNode("n", "solid.pipe", { radius: fv(0.5) }))).toBe("r=0.5");
    expect(
      parameterSummary(makeNode("n", "curve.polygon", { radius: fv(5), sides: iv(6) })),
    ).toBe("r=5 · 6 sides");
    expect(
      parameterSummary(
        makeNode("n", "curve.arc", { radius: fv(5), start_deg: fv(0), end_deg: fv(90) }),
      ),
    ).toBe("r=5 · 0°→90°");
    expect(
      parameterSummary(
        makeNode("n", "curve.helix", { radius: fv(2), height: fv(9), turns: fv(3) }),
      ),
    ).toBe("r=2 · h=9 · 3 turns");
  });

  it("summarizes a Line from start→end vectors", () => {
    const line = makeNode("n", "curve.line", {
      start: vecPin(0, 0, 0),
      end: vecPin(1, 2, 3),
    });
    expect(parameterSummary(line)).toBe("(0,0,0)→(1,2,3)");
  });

  it("summarizes Vec3 inputs from the vec pin or x/y/z scalars", () => {
    expect(parameterSummary(makeNode("n", "math.make_vec3", { vec: vecPin(1, 2, 3) }))).toBe(
      "(1,2,3)",
    );
    expect(
      parameterSummary(
        makeNode("n", "input.vec3", { x: fv(1), y: fv(2), z: fv(3) }),
      ),
    ).toBe("(1,2,3)");
  });

  it("summarizes math operators as symbolic capsules", () => {
    expect(parameterSummary(makeNode("n", "math.add"))).toBe("a + b");
    expect(parameterSummary(makeNode("n", "math.sub"))).toBe("a − b");
    expect(parameterSummary(makeNode("n", "math.mul"))).toBe("a × b");
    expect(parameterSummary(makeNode("n", "math.div"))).toBe("a ÷ b");
    expect(parameterSummary(makeNode("n", "math.pow"))).toBe("base ^ exp");
    expect(parameterSummary(makeNode("n", "math.clamp", { min: fv(0), max: fv(1) }))).toBe(
      "0 … 1",
    );
    expect(parameterSummary(makeNode("n", "math.lerp", { t: fv(0.25) }))).toBe("t=0.25");
    expect(parameterSummary(makeNode("n", "math.sin_cos", { angle_deg: fv(45) }))).toBe("45°");
    expect(
      parameterSummary(
        makeNode("n", "math.remap", {
          in_min: fv(0),
          in_max: fv(10),
          out_min: fv(-1),
          out_max: fv(1),
        }),
      ),
    ).toBe("0→10 ⇒ -1→1");
  });

  it("summarizes transforms (move / rotate / scale_xyz / arrays)", () => {
    expect(
      parameterSummary(makeNode("n", "transform.move", { offset: vecPin(1, 0, 0) })),
    ).toBe("(1,0,0)");
    expect(
      parameterSummary(makeNode("n", "transform.rotate_z", { angle_deg: fv(90) })),
    ).toBe("90°");
    expect(
      parameterSummary(
        makeNode("n", "transform.scale_xyz", { sx: fv(1), sy: fv(2), sz: fv(3) }),
      ),
    ).toBe("1×2×3");
    expect(
      parameterSummary(
        makeNode("n", "transform.linear_array", { count: iv(3), step: vecPin(1, 0, 0) }),
      ),
    ).toBe("×3 · step (1,0,0)");
    expect(
      parameterSummary(
        makeNode("n", "transform.polar_array", { count: iv(6), total_angle_deg: fv(180) }),
      ),
    ).toBe("×6 · 180°");
  });

  it("summarizes list nodes (range / series / length / get / divide)", () => {
    expect(
      parameterSummary(
        makeNode("n", "list.range", { start: fv(0), end: fv(1), count: iv(5) }),
      ),
    ).toBe("0→1 · 5");
    expect(
      parameterSummary(
        makeNode("n", "list.series", { start: fv(2), step: fv(3), count: iv(4) }),
      ),
    ).toBe("2 + 3 × 4");
    expect(parameterSummary(makeNode("n", "list.length"))).toBe("count");
    expect(parameterSummary(makeNode("n", "list.get_float", { index: iv(2) }))).toBe("index 2");
    expect(parameterSummary(makeNode("n", "list.curve_divide", { count: iv(8) }))).toBe(
      "8 points",
    );
  });

  it("summarizes output.viewport from its name/layer string params", () => {
    expect(parameterSummary(makeNode("n", "output.viewport", { name: sv("Tower") }))).toBe(
      "Tower",
    );
    expect(parameterSummary(makeNode("n", "output.viewport", { layer: sv("L1") }))).toBe("L1");
  });

  it("falls back to the first scalar params for unknown kinds", () => {
    const node = makeNode("n", "math.graph_mapper", {
      value: fv(2),
      labelText: sv("hi"),
      flag: iv(1),
    });
    expect(parameterSummary(node)).toBe("value=2 · labelText=hi · flag=1");
  });

  it("falls back to pure/exec markers from the spec when no params exist", () => {
    const pure = makeSpec({ kind: "custom.pure", is_pure: true });
    const exec = makeSpec({ kind: "custom.exec", is_pure: false });
    expect(parameterSummary(makeNode("n", "custom.pure"), pure)).toBe("pure");
    expect(parameterSummary(makeNode("n", "custom.exec"), exec)).toBe("exec");
  });

  it("falls back to label/kind for unmapped GH nodes", () => {
    expect(parameterSummary(makeNode("n", "gh.unmapped", {}, "Kangaroo"))).toBe("Kangaroo");
    expect(parameterSummary(makeNode("n", "gh.unmapped"))).toBe("gh.unmapped");
  });

  it("always returns a single line of at most 34 chars", () => {
    const node = makeNode("n", "custom.long", {
      a: sv("a very long string value that keeps going and going"),
      b: sv("second value here"),
      c: fv(123456),
    });
    const text = parameterSummary(node);
    expect(text).not.toContain("\n");
    expect(text.length).toBeLessThanOrEqual(34);
    expect(text.endsWith("…")).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* blueprintReadability: data-flow highlighting + wire tooltip         */
/* ------------------------------------------------------------------ */

function flowGraph(): BlueprintGraph {
  const nodes = ["a", "b", "c", "d", "isolated"].map((id) => makeNode(id, "math.add"));
  const wires: Wire[] = [
    { id: "w1", from_node: "a", from_pin: "result", to_node: "b", to_pin: "a" },
    { id: "w2", from_node: "b", from_pin: "result", to_node: "c", to_pin: "a" },
    { id: "w3", from_node: "b", from_pin: "result", to_node: "d", to_pin: "a" },
  ];
  return { version: "1.0", name: "g", description: "", nodes, wires };
}

describe("blueprintReadability data-flow highlighting", () => {
  it("highlights upstream + downstream nodes and wires around the selection", () => {
    const h = computeDataFlowHighlight(flowGraph(), "b");
    expect(h.active).toBe(true);
    expect([...h.selectedNodeIds]).toEqual(["b"]);
    expect([...h.upstreamNodeIds]).toEqual(["a"]);
    expect(new Set(h.downstreamNodeIds)).toEqual(new Set(["c", "d"]));
    expect(new Set(h.nodeIds)).toEqual(new Set(["a", "b", "c", "d"]));
    expect(new Set(h.wireIds)).toEqual(new Set(["w1", "w2", "w3"]));
    expect(h.nodeIds.has("isolated")).toBe(false);
  });

  it("is inactive with empty sets for null/undefined/empty selection", () => {
    for (const sel of [null, undefined, [] as string[]]) {
      const h = computeDataFlowHighlight(flowGraph(), sel);
      expect(h.active).toBe(false);
      expect(h.nodeIds.size).toBe(0);
      expect(h.wireIds.size).toBe(0);
    }
  });

  it("drops unknown selected ids (inactive when none remain)", () => {
    const h = computeDataFlowHighlight(flowGraph(), "nope");
    expect(h.active).toBe(false);
    expect(h.selectedNodeIds.size).toBe(0);
  });

  it("supports multi-node selection", () => {
    const h = computeDataFlowHighlight(flowGraph(), ["a", "c"]);
    expect(h.active).toBe(true);
    expect(new Set(h.selectedNodeIds)).toEqual(new Set(["a", "c"]));
    expect(h.downstreamNodeIds.has("b")).toBe(true);
    expect(h.upstreamNodeIds.has("b")).toBe(true);
  });

  it("upstreamNodeIds / downstreamNodeIds helpers match the highlight sets", () => {
    expect([...upstreamNodeIds(flowGraph(), "c")].sort()).toEqual(["a", "b"]);
    expect([...downstreamNodeIds(flowGraph(), "a")].sort()).toEqual(["b", "c", "d"]);
    expect(downstreamNodeIds(flowGraph(), "isolated").size).toBe(0);
  });

  it("terminates on cyclic graphs", () => {
    const graph: BlueprintGraph = {
      version: "1.0",
      name: "cycle",
      description: "",
      nodes: [makeNode("x", "math.add"), makeNode("y", "math.add")],
      wires: [
        { id: "w1", from_node: "x", from_pin: "result", to_node: "y", to_pin: "a" },
        { id: "w2", from_node: "y", from_pin: "result", to_node: "x", to_pin: "a" },
      ],
    };
    const h = computeDataFlowHighlight(graph, "x");
    expect(new Set(h.nodeIds)).toEqual(new Set(["x", "y"]));
  });
});

describe("blueprintReadability wire tooltip", () => {
  const graph: BlueprintGraph = {
    version: "1.0",
    name: "g",
    description: "",
    nodes: [
      makeNode("s1", "input.float_slider", {}, "Span"),
      makeNode("box1", "solid.box"),
    ],
    wires: [
      { id: "w1", from_node: "s1", from_pin: "value", to_node: "box1", to_pin: "width" },
    ],
  };

  it("describeWire resolves labels, pin names, type badge and text", () => {
    const info = describeWire(graph.wires[0], graph, specByKind, "en");
    expect(info.wireId).toBe("w1");
    expect(info.sourceNodeLabel).toBe("Span"); // explicit label wins
    expect(info.targetNodeLabel).toBe("Box");
    expect(info.sourcePinName).toBe("Value");
    expect(info.targetPinName).toBe("Width");
    expect(info.pinType).toBe("Float");
    expect(info.typeBadge).toBe("Float");
    expect(info.text).toBe("Span · Value (Float) → Box · Width (Float)");
  });

  it("formatWireTooltip returns the one-line text (EN + zh-CN titles)", () => {
    expect(formatWireTooltip(graph.wires[0], graph, specByKind, "en")).toBe(
      "Span · Value (Float) → Box · Width (Float)",
    );
    const bare: BlueprintGraph = {
      ...graph,
      nodes: [makeNode("s1", "input.float_slider"), makeNode("box1", "solid.box")],
    };
    expect(formatWireTooltip(graph.wires[0], bare, specByKind, "zh-CN")).toBe(
      "浮点滑杆 · Value (Float) → 长方体 · Width (Float)",
    );
  });

  it("falls back to humanized pin ids + Float badge without specs", () => {
    const info = describeWire(graph.wires[0], graph);
    expect(info.sourcePinName).toBe("Value");
    expect(info.targetPinName).toBe("Width");
    expect(info.pinType).toBe("Float");
    expect(info.sourceNodeLabel).toBe("Span");
  });

  it("falls back to raw node ids for dangling endpoints", () => {
    const dangling: Wire = {
      id: "w9",
      from_node: "ghost-a",
      from_pin: "out",
      to_node: "ghost-b",
      to_pin: "in_x",
    };
    const info = describeWire(dangling, graph, specByKind);
    expect(info.sourceNodeLabel).toBe("ghost-a");
    expect(info.targetNodeLabel).toBe("ghost-b");
    expect(info.targetPinName).toBe("In X");
  });
});

/* ------------------------------------------------------------------ */
/* blueprintReadability: DAG layout + node heights                     */
/* ------------------------------------------------------------------ */

describe("blueprintReadability DAG layout", () => {
  const chain: BlueprintGraph = {
    version: "1.0",
    name: "chain",
    description: "",
    nodes: [
      makeNode("src", "input.float_slider", {}, undefined, [500, 300]),
      makeNode("mid", "math.add", {}, undefined, [0, 0]),
      makeNode("sink", "solid.box", {}, undefined, [999, 900]),
      makeNode("free", "math.mul", {}, undefined, [10, 20]),
    ],
    wires: [
      { id: "w1", from_node: "src", from_pin: "value", to_node: "mid", to_pin: "a" },
      { id: "w2", from_node: "mid", from_pin: "result", to_node: "sink", to_pin: "width" },
    ],
  };

  it("computeNodeDepths assigns longest-path topological columns", () => {
    const depths = computeNodeDepths(chain.nodes, chain.wires);
    expect(depths.get("src")).toBe(0);
    expect(depths.get("mid")).toBe(1);
    expect(depths.get("sink")).toBe(2);
    expect(depths.get("free")).toBe(0);
  });

  it("computeNodeDepths takes the longest path through a diamond", () => {
    const nodes = ["a", "b", "c", "d"].map((id) => makeNode(id, "math.add"));
    const wires: Wire[] = [
      { id: "w1", from_node: "a", from_pin: "r", to_node: "b", to_pin: "a" },
      { id: "w2", from_node: "a", from_pin: "r", to_node: "c", to_pin: "a" },
      { id: "w3", from_node: "b", from_pin: "r", to_node: "d", to_pin: "a" },
      { id: "w4", from_node: "c", from_pin: "r", to_node: "d", to_pin: "a" },
    ];
    const depths = computeNodeDepths(nodes, wires);
    expect(depths.get("d")).toBe(2);
    expect(depths.get("b")).toBe(1);
  });

  it("computeNodeDepths terminates (capped) on cycles and ignores self-loops", () => {
    const nodes = [makeNode("x", "math.add"), makeNode("y", "math.add")];
    const wires: Wire[] = [
      { id: "w1", from_node: "x", from_pin: "r", to_node: "y", to_pin: "a" },
      { id: "w2", from_node: "y", from_pin: "r", to_node: "x", to_pin: "a" },
      { id: "w3", from_node: "x", from_pin: "r", to_node: "x", to_pin: "a" },
    ];
    const depths = computeNodeDepths(nodes, wires);
    expect(Number.isFinite(depths.get("x"))).toBe(true);
    expect(Number.isFinite(depths.get("y"))).toBe(true);
  });

  it("dagHierarchicalLayout places columns left-to-right with default spacing", () => {
    const pos = dagHierarchicalLayout(chain.nodes, chain.wires);
    // depth-0 column keeps original-Y order: "free" (y=20) before "src" (y=300)
    expect(pos.get("free")).toEqual([48, 36]);
    expect(pos.get("src")?.[0]).toBe(48);
    expect(pos.get("src")?.[1]).toBeGreaterThan(36);
    expect(pos.get("mid")?.[0]).toBe(48 + 248 + 80);
    expect(pos.get("sink")?.[0]).toBe(48 + 2 * (248 + 80));
  });

  it("dagHierarchicalLayout stacks same-column nodes by original Y with row gap", () => {
    const pos = dagHierarchicalLayout(chain.nodes, chain.wires, {
      heightForNode: () => 100,
    });
    // depth-0 column: "free" (y=20) sorts before "src" (y=300)
    expect(pos.get("free")).toEqual([48, 36]);
    expect(pos.get("src")).toEqual([48, 36 + 100 + 52]);
  });

  it("dagHierarchicalLayout honors custom gaps, origin, nodeWidth and height maps", () => {
    const nodes = [makeNode("a", "math.add"), makeNode("b", "math.add")];
    const wires: Wire[] = [
      { id: "w1", from_node: "a", from_pin: "r", to_node: "b", to_pin: "a" },
    ];
    const byMap = dagHierarchicalLayout(nodes, wires, {
      nodeWidth: 100,
      columnGap: 10,
      rowGap: 5,
      originX: 7,
      originY: 9,
      heights: new Map([["a", 50]]),
    });
    expect(byMap.get("a")).toEqual([7, 9]);
    expect(byMap.get("b")).toEqual([7 + 100 + 10, 9]);
    const byRecord = dagHierarchicalLayout(nodes, wires, {
      heights: { a: 50 },
      heightForNode: () => 50,
    });
    expect(byRecord.get("b")?.[0]).toBeGreaterThan(0);
  });

  it("dagHierarchicalLayout handles an empty node list", () => {
    expect(dagHierarchicalLayout([], []).size).toBe(0);
  });

  it("layoutBlueprintGraph returns a repositioned copy, leaving the input untouched", () => {
    const laid = layoutBlueprintGraph(chain, specByKind);
    expect(laid).not.toBe(chain);
    expect(laid.nodes.find((n) => n.id === "sink")?.position[0]).toBe(48 + 2 * (248 + 80));
    expect(chain.nodes.find((n) => n.id === "sink")?.position).toEqual([999, 900]);
    expect(autoLayoutGraph).toBe(layoutBlueprintGraph);
  });

  it("estimateNodeHeightForLayout grows with pin rows + slider extra", () => {
    const plain = estimateNodeHeightForLayout(makeNode("n", "math.add"));
    const slider = estimateNodeHeightForLayout(makeNode("n", "input.float_slider"));
    expect(slider).toBe(plain + 70);
    const boxSpec = specByKind.get("solid.box");
    expect(estimateNodeHeightForLayout(makeNode("n", "solid.box"), boxSpec)).toBe(
      36 + READABILITY_STRIP_H + 20 + 4 * 48,
    );
  });
});

/* ------------------------------------------------------------------ */
/* blueprintReadability: minimap geometry                              */
/* ------------------------------------------------------------------ */

describe("blueprintReadability minimap geometry", () => {
  const nodes = [
    makeNode("a", "math.add", {}, undefined, [0, 0]),
    makeNode("b", "math.add", {}, undefined, [100, 0]),
  ];
  const opts = { heightForNode: () => 100 };

  it("computeWorldBounds covers node rects; empty graph gets a unit box", () => {
    const bounds = computeWorldBounds(nodes, opts);
    expect(bounds).toMatchObject({ minX: 0, minY: 0, maxX: 100 + 248, maxY: 100 });
    expect(bounds.width).toBe(348);
    expect(bounds.height).toBe(100);
    expect(computeWorldBounds([])).toEqual({
      minX: 0,
      minY: 0,
      maxX: 1,
      maxY: 1,
      width: 1,
      height: 1,
    });
  });

  it("computeWorldBounds honors a custom nodeWidth", () => {
    const bounds = computeWorldBounds(nodes, { ...opts, nodeWidth: 50 });
    expect(bounds.maxX).toBe(150);
  });

  it("computeMinimapTransform fits the world into the minimap with padding", () => {
    const t = computeMinimapTransform(nodes, { width: 200, height: 100 }, opts);
    expect(t.scale).toBeCloseTo(Math.min((200 - 16) / 348, (100 - 16) / 100));
    expect(t.bounds.width).toBe(348);
    expect(t.width).toBe(200);
  });

  it("worldToMinimapPoint / minimapToWorldPoint round-trip", () => {
    const t = computeMinimapTransform(nodes, { width: 200, height: 100 }, opts);
    const mini = worldToMinimapPoint({ x: 123, y: 45 }, t);
    const back = minimapToWorldPoint(mini, t);
    expect(back.x).toBeCloseTo(123);
    expect(back.y).toBeCloseTo(45);
  });

  it("viewportRectInWorld converts pan/zoom to a world rect (bad zoom -> 1)", () => {
    expect(
      viewportRectInWorld({ x: -100, y: -50 }, 2, { width: 400, height: 200 }),
    ).toEqual({ x: 50, y: 25, width: 200, height: 100 });
    expect(viewportRectInWorld({ x: -10, y: -20 }, 0, { width: 300, height: 150 })).toEqual({
      x: 10,
      y: 20,
      width: 300,
      height: 150,
    });
  });

  it("getMinimapViewportRect projects the visible rect into minimap pixels", () => {
    const t = computeMinimapTransform(nodes, { width: 200, height: 100 }, opts);
    const rect = getMinimapViewportRect(
      t,
      { x: 0, y: 0 },
      1,
      { width: 400, height: 200 },
    );
    const topLeft = worldToMinimapPoint({ x: 0, y: 0 }, t);
    expect(rect.x).toBeCloseTo(topLeft.x);
    expect(rect.width).toBeCloseTo(400 * t.scale);
    expect(rect.height).toBeCloseTo(200 * t.scale);
  });

  it("panForMinimapPoint centers the clicked world point in the container", () => {
    const t = computeMinimapTransform(nodes, { width: 200, height: 100 }, opts);
    const container = { width: 800, height: 600 };
    const zoom = 1.5;
    const click = { x: 60, y: 40 };
    const pan = panForMinimapPoint(click, t, container, zoom);
    const world = minimapToWorldPoint(click, t);
    expect(pan.x + world.x * zoom).toBeCloseTo(container.width / 2);
    expect(pan.y + world.y * zoom).toBeCloseTo(container.height / 2);
  });
});

/* ------------------------------------------------------------------ */
/* Cross-module: imported graphs feed the readability helpers          */
/* ------------------------------------------------------------------ */

describe("ghImport + blueprintReadability integration", () => {
  const imported = parseGhxString(
    ghx(
      sliderObject(G_SLIDER, { name: "Radius", min: 0, max: 10, value: 4 }) +
        boxObject(G_BOX, { width: 12, depth: 10, height: 5, inputsXml: widthParamWithSource(G_SLIDER) }),
    ),
  );

  it("imported slider capsule reads '4 · 0–10' and its title is the GH label", () => {
    const slider = nodeByKind(imported.graph, "input.float_slider");
    expect(slider).toBeDefined();
    if (!slider) return;
    expect(parameterSummary(slider, specByKind.get(slider.kind))).toBe("4 · 0–10");
    expect(getReadableNodeTitle(slider, specByKind.get(slider.kind), "en")).toBe("Radius");
  });

  it("data-flow highlight over the imported graph spans slider -> box -> viewport", () => {
    const box = nodeByKind(imported.graph, "solid.box");
    expect(box).toBeDefined();
    if (!box) return;
    const h = computeDataFlowHighlight(imported.graph, box.id);
    expect(h.upstreamNodeIds.has(G_SLIDER)).toBe(true);
    expect([...h.downstreamNodeIds].some((id) => id.startsWith("gh_output"))).toBe(true);
  });

  it("auto-layout of the imported graph is idempotent-ish (columns ordered)", () => {
    const laid = layoutBlueprintGraph(imported.graph, specByKind);
    const slider = laid.nodes.find((n) => n.id === G_SLIDER);
    const box = laid.nodes.find((n) => n.id === G_BOX);
    expect((box?.position[0] ?? 0)).toBeGreaterThan((slider?.position[0] ?? 0));
  });

  it("wire tooltip over an imported wire names the slider value -> box width", () => {
    const wire = imported.graph.wires.find(
      (w) => w.from_node === G_SLIDER && w.to_node === G_BOX,
    );
    expect(wire).toBeDefined();
    if (!wire) return;
    const info = describeWire(wire, imported.graph, specByKind);
    expect(info.sourcePinName).toBe("Value");
    expect(info.targetPinName).toBe("Width");
    expect(info.text).toContain("→");
  });
});
