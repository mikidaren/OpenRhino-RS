/** Grasshopper data graphs at the exact-preview boundary. Positive
 * display packets are byte-replayable receipts captured from the already
 * built production Rust WASM; this suite does not run a second modeller. */
import { describe, expect, it, vi } from "vitest";
import ts from "typescript";
import { accentBlueprintPreview, blueprintPreviewNodes } from "../app/blueprintLivePreview";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { exactBlueprintPreviewRequestV2 } from "../core/blueprint/exactBlueprintPreviewV2";
import { importGhxString } from "../core/blueprint/ghImport";
import { exportBlueprintToGhx } from "../core/blueprint/ghExport";
import { deserializeTomo3DProject } from "../core/projectIO";
import { buildFifteenMinDistrictShowcase,buildTransitConcourseCrowdShowcase } from "./fixtures/legacyGraphs";
import receipts from "./fixtures/grasshopperExactPreviewRustReceipts.json";
import type { BlueprintGraph,NodeInstance,PinValue } from "../types/blueprint";
// @ts-expect-error -- Vite ?raw import
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawBlueprintCanvasSource from "../components/BlueprintCanvas.tsx?raw";

const ports:Readonly<Record<string,readonly string[]>>=receipts.catalogue;
function source(key: string): BlueprintGraph {
  const row = receipts.rows.find(candidate => candidate.key === key);
  if (!row) throw Error("Missing captured graph: " + key);
  const graph = structuredClone(row.request.graph);
  return { ...graph, nodes: graph.nodes.map(node => {
    if (node.position.length !== 2) throw Error("Invalid captured graph node position.");
    const position: [number, number] = [node.position[0]!, node.position[1]!];
    const params: Record<string, PinValue> = {};
    for (const [pin, value] of Object.entries(node.params)) {
      if (value?.kind === "Float" && typeof value.value === "number") {
        params[pin] = {kind:"Float", value:value.value};
      } else if (value?.kind === "Vec3" && typeof value.value === "object" && value.value) {
        params[pin] = {kind:"Vec3", value:value.value};
      } else {
        throw Error("Unexpected captured pin: " + pin);
      }
    }
    return {...node, position, params};
  }) };
}
const bodyPorts=(kind:string)=>ports[kind]??[];
const node=(kind:string, preview=true):NodeInstance=>({id:"node",kind,position:[0,0],params:{},preview});
const empty=():BlueprintGraph=>({version:"1.0",name:"empty",description:"",nodes:[],wires:[]});
function gate(){
  const evaluate=vi.fn(async (input:string)=>{
    const request:unknown=JSON.parse(input);
    const packet=receipts.rows.find(row=>JSON.stringify(row.request)===JSON.stringify(request));
    if(!packet)throw Error("No captured Rust receipt for this exact graph and output address");
    return JSON.stringify(packet.reply);
  });
  const catalog=vi.fn(async()=>JSON.stringify(ports));
  return {run:createExactBlueprintEvaluatorV2({catalog,evaluate}),evaluate,catalog};
}
function previewEnds(xs:number[]){
  expect(xs.length).toBeGreaterThanOrEqual(8);
  expect(xs.every(Number.isFinite)).toBe(true);
  return [Math.min(...xs),Math.max(...xs)];
}

it.each([
  ["box","box",[-8,8]],
  ["move16","move",[-3,13]],
  ["move10","move",[0,10]],
] as const)("replays actual production Rust display receipt %s for only the terminal body",async(key,id,limits)=>{
  const graph=source(key);
  expect(graph.nodes.every(n=>!["event.on_build","output.viewport"].includes(n.kind))).toBe(true);
  expect(graph.wires.every(w=>w.to_pin!=="exec")).toBe(true);
  const runtime=gate(),r=await runtime.run(graph);
  expect(runtime.evaluate).toHaveBeenCalledTimes(1);
  expect(runtime.evaluate).toHaveBeenCalledWith(JSON.stringify(receipts.rows.find(row=>row.key===key)!.request));
  expect(r.diagnostics).toEqual([]);
  expect(r.meshes).toHaveLength(1);
  expect(r.exactBlueprint).toEqual({complete:true,pins:[{node:id,port:"geometry",status:"ready"}],
    visuals:[{entityId:r.meshes[0]!.id,node:id,port:"geometry"}]});
  expect(r.meshes[0]!.id.startsWith("gh-preview::"+id+"::")).toBe(true);
  expect(r.meshes[0]!.bakeSource).toBeUndefined();
  expect(previewEnds(r.meshes[0]!.positions.map(p=>p[0]))).toEqual(limits);
});

it("loads a GHX archive with a real GH slider/box/move graph and authored wiring",()=>{
  const document=source("move16");
  document.nodes[0]!.params.max={kind:"Float",value:20};
  const archive=exportBlueprintToGhx(document);
  expect(archive.mappedCount).toBe(3);
  const {graph}=importGhxString(archive.xml);
  const slider=graph.nodes.find(n=>n.kind==="input.float_slider")!;
  const box=graph.nodes.find(n=>n.kind==="solid.box")!;
  const move=graph.nodes.find(n=>n.kind==="transform.move")!;
  expect(slider.params.value).toEqual({kind:"Float",value:16});
  expect(graph.wires).toEqual(expect.arrayContaining([
    expect.objectContaining({from_node:slider.id,to_node:box.id,to_pin:"width"}),
    expect.objectContaining({from_node:box.id,to_node:move.id,to_pin:"geometry"}),
  ]));
});

it("explicit viewport output refers to the wired exact source, not a fabricated viewport solid",()=>{
  const graph=source("move16");
  graph.nodes.push({...node("output.viewport"),id:"view"});
  graph.wires.push({id:"out",from_node:"move",from_pin:"geometry",to_node:"view",to_pin:"geometry"});
  const request=exactBlueprintPreviewRequestV2(graph,bodyPorts,.001,kind=>kind==="output.viewport");
  expect(request).toMatchObject({ok:true,value:{outputs:[{node:"move",port:"geometry",body:"blueprint-preview:1"}]}});
});

it("keeps an empty new graph empty without loading the catalogue or evaluator",async()=>{
  const runtime=gate();
  expect(await runtime.run(empty())).toMatchObject({exactBlueprint:{complete:true,pins:[]},diagnostics:[],meshes:[],curves:[]});
  expect(runtime.catalog).not.toHaveBeenCalled();
  expect(runtime.evaluate).not.toHaveBeenCalled();
});

it("completes an intentionally muted exact Box without a native request or bakeable pins",async()=>{
  const runtime=gate();
  const muted=await runtime.run({...empty(),nodes:[node("solid.box",false),
    {...node("input.float_slider"),id:"ordinary-parameter"}]});
  expect(muted).toMatchObject({exactBlueprint:{complete:true,pins:[]},meshes:[],curves:[],diagnostics:[]});
  expect(runtime.evaluate).not.toHaveBeenCalled();
});

it.each([
  ["unsupported standalone circle",node("curve.circle")],
  ["scalar-only slider",node("input.float_slider")],
  ["unknown plugin battery",node("gh.unmapped.synthetic")],
] as const)("%s refuses legacy guessing and never invokes geometry evaluation",async(_,item)=>{
  const runtime=gate(),result=await runtime.run({...empty(),nodes:[item]});
  expect(result).toMatchObject({exactBlueprint:{complete:false,pins:[]},meshes:[],curves:[],
    diagnostics:[{severity:"error",message:expect.stringMatching(/No visible exact Blueprint body outputs/)}]});
  expect(runtime.evaluate).not.toHaveBeenCalled();
});

it.each([buildFifteenMinDistrictShowcase,buildTransitConcourseCrowdShowcase])(
  "retains established graph assets at the project loader without claiming unsupported outputs",
  build=>{
    const graph=build(),loaded=deserializeTomo3DProject(JSON.stringify(graph));
    expect(loaded.ok).toBe(true);
    if(!loaded.ok)throw Error(loaded.error);
    expect(loaded.project.blueprint.nodes.map(n=>[n.id,n.kind])).toEqual(graph.nodes.map(n=>[n.id,n.kind]));
    expect(loaded.project.blueprint.wires).toEqual(graph.wires);
    expect(loaded.project.meshes).toEqual([]);
  },
);

describe("BlueprintCanvas Grasshopper-native UI wiring", () => {
  it("renders the gh-component-ribbon", () => {
    expect(rawBlueprintCanvasSource).toContain("gh-component-ribbon");
  });

  it("renders the Bake button", () => {
    expect(rawBlueprintCanvasSource).toContain("bp-bake-btn");
  });

  it("opens quick search on canvas double-click", () => {
    expect(rawBlueprintCanvasSource).toContain("onDoubleClick");
  });

  it("renders per-node preview toggles", () => {
    expect(rawBlueprintCanvasSource).toContain("preview");
  });
});

describe("App.tsx Grasshopper preview + bake wiring", () => {
  it("passes onSelectedNodeChange and onBakeToScene to BlueprintCanvas", () => {
    expect(rawAppSource).toContain("onSelectedNodeChange");
    expect(rawAppSource).toContain("onBakeToScene");
  });

  it("highlights only the selected current Rust output and leaves its original render data intact", async () => {
    const output = await gate().run(source("move16"));
    const sources = blueprintPreviewNodes(output,output);
    expect(accentBlueprintPreview(output,sources,"box")).toBe(output);
    const display = accentBlueprintPreview(output,sources,"move");
    expect(display?.meshes[0].color).toEqual([46,213,115]);
    expect(display?.meshes[0].positions).toBe(output.meshes[0].positions);
    expect(output.meshes[0].color).toEqual([214,92,92]);
  });

  it("keeps a single Rust bake boundary and no mesh fallback in the app handler", () => {
    const app = ts.createSourceFile("App.tsx", rawAppSource, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    const handlers: ts.VariableDeclaration[] = [];
    const inspect = (node: ts.Node) => {
      if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.name.text === "handleBakeBlueprintToScene")
        handlers.push(node);
      ts.forEachChild(node, inspect);
    };
    inspect(app);
    expect(handlers).toHaveLength(1);
    const initializer = handlers[0].initializer;
    expect(initializer && ts.isCallExpression(initializer)).toBe(true);
    if (!initializer || !ts.isCallExpression(initializer)) throw Error("Missing Blueprint Bake callback");
    const callback = initializer.arguments[0];
    if (!callback || !ts.isArrowFunction(callback)) throw Error("Missing Blueprint Bake handler body");
    // Inspect this handler only. Geometry patches in sibling commands are unrelated.
    const handler = callback.body.getText(app);
    expect(handler).toContain("graphRef.currentEvaluation!==published");
    expect(handler).toContain("prepareExactBlueprintBakeV2");
    expect(handler.match(/controller\.bakeBlueprint\(/g)).toHaveLength(1);
    expect(handler).not.toMatch(/sceneMeshes:|uid\("mesh"\)|clone\(mesh/);
  });
});
