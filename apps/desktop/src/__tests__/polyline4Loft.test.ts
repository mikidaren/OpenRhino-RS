import {expect,it} from "vitest";
import {bv} from "../core/blueprint/catalog";
import {polyline4Loft} from "../core/geometry/polyline4Loft";
import {exactBlueprintPreviewRequestV2} from "../core/blueprint/exactBlueprintPreviewV2";
import type {BlueprintGraph} from "../types/blueprint";
// @ts-expect-error -- Vite raw fixture shared with the Rust evaluator
import raw from "../../../../crates/tomo-blueprint/tests/fixtures/polyline4.json?raw";

function fixture(){
  const graph:BlueprintGraph=JSON.parse(raw);
  const params=graph.nodes[0]!.params,input=params.curves;
  if(input?.kind!=="CurveList")throw Error("missing four authored sections");
  return {graph,params,curves:input.value};
}

it("retains the four-section opt-in and its explicit input pins in the Blueprint request",()=>{
  const {graph,params,curves}=fixture();
  expect(params.polyline4_v1).toEqual(bv(true));
  expect(params.u_samples).toEqual({kind:"Int",value:8});
  expect(params.v_samples).toEqual({kind:"Int",value:6});
  expect(curves.map(r=>r.points[0]?.z)).toEqual([0,12,32,55]);
  const request=exactBlueprintPreviewRequestV2(graph,k=>k==="nurbs.loft"?["geometry"]:[],.001,k=>k==="output.viewport");
  expect(request).toMatchObject({ok:true,value:{graph,outputs:[{node:"L",port:"geometry"}]}});
});

it("samples the independent U-linear/V-cubic helper at both grid sizes and keeps both seam normals",()=>{
  const {curves}=fixture();
  const m=polyline4Loft(curves,8,6);
  expect(m.positions).toHaveLength(9*7);
  expect(m.indices).toHaveLength(8*6*6);
  expect(m.positions[1]).toEqual([12.875,0,4.6875]);
  expect(m.positions[0]).toEqual(m.positions[56]);
  expect(m.normals[0]).not.toEqual(m.normals[56]);
  expect(polyline4Loft(curves,4,3).positions).toHaveLength(5*4);
});

it("refuses shifted seams and native precision collapse in the independent helper",()=>{
  const shifted=fixture().curves,p=shifted[2]!.points;
  p.push(p.shift()!);
  expect(()=>polyline4Loft(shifted,8,6)).toThrow(/Align first corners/);
  const collapsed=fixture().curves;
  for(const row of collapsed)for(const q of row.points)q.z=8192+q.z*1e-5;
  expect(()=>polyline4Loft(collapsed,8,6)).toThrow(/collapse at native precision/);
});

it("preserves dense authored stations and the helper's bounded sampling refusals",()=>{
  const {curves}=fixture(),n=144;
  curves.forEach((c,i)=>{
    const z=c.points[0]!.z,radius=[7,13,8,12][i]!;
    c.points=Array.from({length:n},(_,j)=>{
      const a=2*Math.PI*j/n;
      return {x:i/2+radius*Math.cos(a),y:radius*Math.sin(a),z};
    });
  });
  const m=polyline4Loft(curves,n,24);
  expect(m.positions).toHaveLength(145*25);
  curves.forEach((c,k)=>c.points.forEach(({x,y,z},j)=>expect(m.positions[j*25+k*8]).toEqual([x,y,z])));
  expect(m.positions[0]).toEqual(m.positions[144*25]);
  expect(m.normals[0]).not.toEqual(m.normals[144*25]);
  for(const [u,v] of [[128,24],[144,20],[144,114],[145,24]] as const)
    expect(()=>polyline4Loft(curves,u,v)).toThrow(/129–144 corners/);
});
