import * as THREE from "three";
import { expect, it, vi } from "vitest";
import type { DraftingAnnotation } from "./drafting";
import { DraftingLayer } from "./draftingLayer";

it("redraws only measured labels in document units, without changing the annotations", () => {
  const p = (x = 0, y = 0, z = 0) => ({x,y,z});
  const square = [p(), p(1), p(1,1), p(0,1)];
  const line = {p1:p(), p2:p(0.3048), gap:1};
  const items: DraftingAnnotation[] = [
    {kind:"dim_aligned", id:"a", ...line},
    {kind:"dim_linear", id:"b", ...line, p2:p(0.001)},
    {kind:"dim_rotated", id:"c", ...line, angle:0, text:"AS-BUILT"},
    {kind:"dim_angle", id:"d", vertex:p(), p1:p(1), p2:p(0,1)},
    {kind:"dim_radius", id:"r", center:p(), point:p(1)},
    {kind:"dim_diameter", id:"o", center:p(), points:[p(-1),p(1)]},
    {kind:"dim_ordinate", id:"y", axis:"y", coordinate:-1},
    {kind:"dim_area", id:"area", boundary:square},
    {kind:"dim_volume", id:"volume", boundary:[...square,...square.map(v=>({...v,z:1}))]},
    {kind:"dim_curve_length", id:"length", curve:{points:square,kind:"Polyline",closed:true}},
    {kind:"text", id:"note", value:"100 mm", insertion:p(), height:1},
  ];
  const before = structuredClone(items);
  const fillText = vi.fn();
  const ctx = {fillText, measureText: (s:string) => ({width:s.length*32})};
  vi.stubGlobal("document", {createElement: () => ({getContext: () => ctx})});
  const layer = new DraftingLayer();
  const scene = new THREE.Scene();
  const labels = (unit?: "m"|"mm"|"ft") => {
    fillText.mockClear();
    layer.replace(scene, items, null, unit);
    return fillText.mock.calls.map(([s]) => s);
  };
  try {
    expect(labels("mm")).toEqual(["304.8 mm","1 mm","AS-BUILT","90.0°","R1000 mm","Ø2000 mm","-1000 mm",
      "BBox XY A=1000000 mm²","BBox V=1000000000 mm³","L=4000 mm","100 mm"]);
    expect(labels("m").slice(0,3)).toEqual(["0.3048 m","0.001 m","AS-BUILT"]);
    expect(labels("ft")[0]).toBe("1 ft");
    expect(labels()[0]).toBe("0.30");
    expect(items).toEqual(before);
    items.push({kind:"dim_area", id:"triangle", boundary:square.slice(0,3)});
    expect(labels("m").slice(-1)).toEqual(["Projected A=0.5 m²"]);
  } finally {
    layer.clear();
    vi.unstubAllGlobals();
  }
});
