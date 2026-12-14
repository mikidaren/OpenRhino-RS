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
