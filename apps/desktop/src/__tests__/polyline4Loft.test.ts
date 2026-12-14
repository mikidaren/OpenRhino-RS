import {expect,it} from "vitest";
import {evaluateGraphLocal} from "../core/blueprint/localEval";
import type {BlueprintGraph} from "../types/blueprint";
// @ts-expect-error -- Vite raw fixture shared with the Rust evaluator
import raw from "../../../../crates/openrhino-blueprint/tests/fixtures/polyline4.json?raw";

it("samples U-linear/V-cubic only when requested and keeps both seam normals",()=>{
  const graph: BlueprintGraph = JSON.parse(raw);
  const out = evaluateGraphLocal(graph);
  expect(out.diagnostics).toEqual([]);
  const m = out.meshes[0];
  expect(m.positions).toHaveLength(9*7);
  expect(m.indices).toHaveLength(8*6*6);
  expect(m.positions[1]).toEqual([12.875,0,4.6875]);
  expect(m.positions[0]).toEqual(m.positions[56]);
  expect(m.normals[0]).not.toEqual(m.normals[56]);
  const p = graph.nodes[0].params;
  delete p.u_samples;
  delete p.v_samples;
  expect(evaluateGraphLocal(graph).meshes[0].positions).toHaveLength(5*4);
  delete p.polyline4_v1;
  expect(evaluateGraphLocal(graph).meshes[0].indices).toHaveLength(4*3*6);
});

it("refuses a shifted seam or collapsed native samples without reverting to ruled output", () => {
  for (const shift of [true, false]) {
    const graph: BlueprintGraph = JSON.parse(raw);
    const input = graph.nodes[0].params.curves;
    if (input.kind !== "CurveList") throw Error("missing fixture");
    if (shift) {
      const p = input.value[2].points;
      p.push(p.shift()!);
    } else {
      for (const row of input.value) {
        for (const p of row.points) p.z = 8192 + p.z * 1e-5;
      }
    }
    const out = evaluateGraphLocal(graph);
    expect(out.diagnostics.some(d => d.message.includes("polyline4_v1"))).toBe(true);
    expect(out.meshes.every(m => !m.positions.length)).toBe(true);
  }
});

it("preserves dense authored stations under the old grid budget, or explicitly refuses", () => {
  const graph: BlueprintGraph = JSON.parse(raw);
  const p = graph.nodes[0].params, input = p.curves;
  if (input.kind !== "CurveList") throw Error("missing fixture");
  const n = 144;
  input.value.forEach((c, i) => {
    const z = c.points[0].z, radius = [7,13,8,12][i];
    c.points = Array.from({length:n}, (_,j) => {
      const a = 2*Math.PI*j/n;
      return {x:i/2 + radius*Math.cos(a), y:radius*Math.sin(a), z};
    });
  });
  p.u_steps = {kind:"Int", value:72};
  p.u_samples = {kind:"Int", value:n};
  p.v_samples = {kind:"Int", value:24};
  const r = evaluateGraphLocal(graph);
  expect(r.diagnostics).toEqual([]);
  const m = r.meshes[0];
  expect(m.positions).toHaveLength(145*25);
  input.value.forEach((c,k) => c.points.forEach(({x,y,z},j) => {
    expect(m.positions[j*25+k*8]).toEqual([x,y,z]);
  }));
  expect(m.positions[0]).toEqual(m.positions[144*25]);
  expect(m.normals[0]).not.toEqual(m.normals[144*25]);
  for (const [u,v] of [[128,24],[144,20],[144,114],[145,24]]) {
    p.u_samples.value = u;
    p.v_samples.value = v;
    const out = evaluateGraphLocal(graph);
    expect(out.diagnostics.some(d => d.message.includes("polyline4_v1"))).toBe(true);
    expect(out.meshes.every(m => !m.positions.length)).toBe(true);
  }
});
