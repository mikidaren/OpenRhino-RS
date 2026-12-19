import { describe, expect, it } from "vitest";
import { buildCatalog, fv, iv, vecPin } from "../core/blueprint/catalog";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { exactBlueprintPreviewRequestV2 } from "../core/blueprint/exactBlueprintPreviewV2";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import { makeBox } from "../core/geometry/meshBuilders";
import type { BlueprintGraph, PinValue, Vec3 } from "../types/blueprint";

const NEW_KINDS = [
  "curve.voronoi_2d",
  "solid.delaunay_mesh",
  "solid.convex_hull_3d",
  "solid.diagrid_frame",
  "solid.waffle_ribs",
  "math.attractor_field",
  "solid.geodesic_dome",
  "curve.hex_grid",
  "solid.spiral_stair",
  "solid.voxel_massing",
  "math.solar_incidence",
  "curve.mesh_short_path",
  "curve.isolines_2d",
] as const;

describe("Q-15B catalog parity (200 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 200 nodes", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(200);
  });

  it("has no duplicate kinds", () => {
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers each of the 13 new Q-15A kinds exactly once", () => {
    const kinds = catalog.map((s) => s.kind);
    for (const kind of NEW_KINDS) {
      expect(kinds.filter((k) => k === kind)).toHaveLength(1);
    }
  });

  it("assigns Curve/Solid/Math categories matching the kind prefixes", () => {
    for (const kind of NEW_KINDS) {
      const prefix = kind.split(".")[0] as string;
      const expected = prefix === "curve" ? "Curve" : prefix === "solid" ? "Solid" : "Math";
      expect(byKind.get(kind)?.category, kind).toBe(expected);
    }
  });

  it("marks all 13 new nodes pure", () => {
    for (const kind of NEW_KINDS) {
      expect(byKind.get(kind)?.is_pure, kind).toBe(true);
    }
  });

  it("registers curve.voronoi_2d with sites/bounds_min/bounds_max pins", () => {
    const spec = byKind.get("curve.voronoi_2d");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["sites", "bounds_min", "bounds_max"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(["curves"]);
  });

  it("registers solid.diagrid_frame with the Q-15A signature pins", () => {
    const spec = byKind.get("solid.diagrid_frame");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "radius_bottom", "radius_top", "height", "u_divisions", "v_divisions", "member_radius",
    ]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("registers solid.spiral_stair and curve.isolines_2d signature pins", () => {
    expect(byKind.get("solid.spiral_stair")?.inputs.map((p) => p.id)).toEqual([
      "center", "inner_radius", "outer_radius", "height", "turns", "steps",
    ]);
    expect(byKind.get("curve.isolines_2d")?.inputs.map((p) => p.id)).toEqual([
      "values", "cols", "rows", "bounds_min", "bounds_max", "level",
    ]);
  });
});

const vecs=(value:Vec3[]):PinValue=>({kind:"Vec3List",value});
const floats=(value:number[]):PinValue=>({kind:"FloatList",value});
const geometry:PinValue={kind:"Geometry",value:makeBox(4,4,4,{x:0,y:0,z:2})};
const grid=[0,1,2].flatMap(x=>[0,1,2].map(y=>({x,y,z:x+y})));
const corners=[-1,1].flatMap(x=>[-1,1].flatMap(y=>[-1,1].map(z=>({x,y,z}))));
const replayCases:Record<(typeof NEW_KINDS)[number],Record<string,PinValue>>={
  "curve.voronoi_2d":{sites:vecs([{x:-5,y:-5,z:0},{x:5,y:-5,z:0},{x:-5,y:5,z:0},{x:5,y:5,z:0}]),bounds_min:vecPin(-10,-10,2),bounds_max:vecPin(10,10,2)},
  "solid.delaunay_mesh":{points:vecs(grid)},
  "solid.convex_hull_3d":{points:vecs([...corners,{x:0,y:0,z:0}])},
  "solid.diagrid_frame":{radius_bottom:fv(8),radius_top:fv(5),height:fv(30),u_divisions:iv(12),v_divisions:iv(6),member_radius:fv(.28)},
  "solid.waffle_ribs":{geometry,nx:iv(5),ny:iv(5),thickness:fv(.15)},
  "math.attractor_field":{points:vecs([{x:0,y:0,z:0},{x:100,y:0,z:0}]),attractors:vecs([{x:0,y:0,z:0}]),radius:fv(10),min_val:fv(0),max_val:fv(1)},
  "solid.geodesic_dome":{center:vecPin(0,0,0),radius:fv(6),frequency:iv(2)},
  "curve.hex_grid":{origin:vecPin(0,0,1),cols:iv(3),rows:iv(2),radius:fv(1.5)},
  "solid.spiral_stair":{center:vecPin(0,0,0),inner_radius:fv(1),outer_radius:fv(4),height:fv(6),turns:fv(1),steps:iv(24)},
  "solid.voxel_massing":{geometry,voxel_size:fv(1)},
  "math.solar_incidence":{geometry,sun_dir:vecPin(.5,-.5,1)},
  "curve.mesh_short_path":{geometry,start_vertex:iv(0),end_vertex:iv(7)},
  "curve.isolines_2d":{values:floats(Array.from({length:81},(_,i)=>(i%9)/8)),cols:iv(9),rows:iv(9),bounds_min:vecPin(0,0,0),bounds_max:vecPin(10,10,0),level:fv(.5)},
};

// These are replayable inputs for not-yet-owned Blueprint operations. Test
// graph publication and fail-closed routing, not the retired numerical output.
it.each(Object.entries(replayCases))("retains the authored %s graph and never publishes a substitute",async(kind,params)=>{
  const graph:BlueprintGraph={version:"1",name:kind,description:"",
    nodes:[{id:"source",kind,position:[0,0],params}],wires:[]};
  const copy=JSON.parse(JSON.stringify(graph)) as BlueprintGraph;
  const before=JSON.stringify(copy);
  const outputs=buildCatalog().find(x=>x.kind===kind)?.outputs.filter(x=>x.pin_type==="Geometry").map(x=>x.id)??[];
  const planner=exactBlueprintPreviewRequestV2(copy,k=>k===kind?outputs:[],.001);
  if(outputs.length){
    expect(planner).toMatchObject({ok:true,value:{graph:copy,outputs:outputs.map(port=>({node:"source",port}))}});
  }else{
    expect(planner).toMatchObject({ok:false,error:{code:"noExactOutputs"}});
  }
  let attempts=0;
  const refusal="Exact body operation is unsupported on this transport.";
  const preview=createExactBlueprintEvaluatorV2({
    catalog:async()=>JSON.stringify({[kind]:outputs}),
    evaluate:async q=>{
      attempts++;
      expect(JSON.parse(q).graph).toEqual(copy);
      return JSON.stringify({ok:false,error:{code:"unsupported",message:refusal}});
    },
  });
  const result=await preview(copy);
  expect(result).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]}});
  expect(result.diagnostics).toEqual([{severity:"error",message:outputs.length?refusal:expect.stringContaining("No visible exact Blueprint body outputs")}]);
  expect(attempts).toBe(outputs.length?1:0);
  expect(JSON.stringify(copy)).toBe(before);
});
describe("Q-15B showcases", () => {
  it("voronoi_pavilion is built from the new Voronoi/geodesic/hex nodes", () => {
    const graph = getShowcaseBlueprint("voronoi_pavilion");
    expect(graph.name).toBe("showcase_voronoi_geodesic_pavilion");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("curve.voronoi_2d")).toBe(true);
    expect(kinds.has("solid.geodesic_dome")).toBe(true);
    expect(kinds.has("curve.hex_grid")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);
    expect(graph.wires.length).toBeGreaterThan(0);
  });


  it("diagrid_tower is built from the new diagrid/waffle/voxel nodes", () => {
    const graph = getShowcaseBlueprint("diagrid_tower");
    expect(graph.name).toBe("showcase_diagrid_waffle_tower");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("solid.diagrid_frame")).toBe(true);
    expect(kinds.has("solid.waffle_ribs")).toBe(true);
    expect(kinds.has("solid.voxel_massing")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);
    expect(graph.wires.length).toBeGreaterThan(0);
  });

});
