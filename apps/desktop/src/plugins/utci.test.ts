import { expect, it } from "vitest";
import { buildGridHeatmap } from "./urbanMicroclimatePlugin";
import { stressClass, utciAt, vapourKpa } from "./utci";

it("matches independent thermofeel 2.3.0 results in cold, temperate and hot conditions", () => {
  for (const [air, mrt, wind, rh, expected] of [
    [-35,-35,4,50,-47.730465195919805], [-10,-20,5,70,-30.022457904178765],
    [0,0,1,50,-0.8200674401509787], [25,25,1,50,24.612126260346315],
    [30,55,2,60,36.502836532092886], [40,65,0.5,40,47.8387568263218],
  ]) expect(utciAt(air,wind,rh)(mrt)).toBeCloseTo(expected, 8);
  expect(vapourKpa(25,50)).toBeCloseTo(1.58496009486465, 12);
});

it("preserves the fit domain without silently clamping wind or radiation", () => {
  for (const [t,v,rh] of [[-51,1,50],[51,1,50],[20,0.49,40],[20,17.01,0],[20,5,101],[45,1,100],[NaN,2,50]])
    expect(() => utciAt(t,v,rh)).toThrow();
  const at = utciAt(10,17,0);
  expect(at(-20)).not.toBeNull();
  expect(at(80)).not.toBeNull();
  for (const m of [-20.01,80.01,NaN]) expect(at(m)).toBeNull();
});

it("classifies raw values on both sides of all nine cutoffs", () => {
  [-40,-27,-13,0,9,26,32,38,46].forEach((edge, i) => {
    expect(stressClass(edge-0.001)).toBe(i);
    expect(stressClass(edge+0.001)).toBe(i+1);
    expect(stressClass(edge)).toBe(i < 5 ? i+1 : i);
  });
  expect(() => stressClass(NaN)).toThrow();
});

it("omits unavailable cells while preserving the grid coordinates and valid colour scale", () => {
  const mesh = buildGridHeatmap({name:"UTCI", layer:"test", title:"UTCI", unit:"°C",
    width:3, depth:1, cols:3, rows:1, values:[17,null,31], turbo:false});
  expect(mesh.indices).toHaveLength(12);
  expect(mesh.heatmapMeta).toMatchObject({minValue:17,maxValue:31});
  expect(mesh.positions.map(p => p[0])).toEqual([0,1,1,0,1,0,2,3,3,2,3,2]);
});
