import {expect,it} from "vitest";
import {orientedBoxBase,boxOffset} from "../rhino/orientedBoxGesture";
import {exactContourViewportHitV2} from "./exactContourViewportHitV2";
import {contourFrameV2} from "./exactContourAppV2";
import {startSrfPtV2} from "./planeExactPointCommandsV2";
import {WORLD_FRONT_CPLANE as plane,WORLD_TOP_CPLANE as top} from "../viewport/cplane";
const lease={documentId:"doc",revision:2};
it("takes UV dimensions of a Box corner despite a noisy perpendicular component",()=>{
  const base=orientedBoxBase(plane,[0,4,0],[2,4.0000002,7],false);
  expect(base).toMatchObject({width:2,depth:7,base:boxOffset(plane,[0,4,0],1,3.5)});
});
it("accepts sub-micrometre contour snap residual without inventing an off-plane extrusion",()=>{
  const f=contourFrameV2(plane);
  const h=exactContourViewportHitV2(lease,f,plane,[1,2e-7,3],{point:[1,2e-7,3]});
  expect(h?.uv).toEqual([1,3]);
  expect(exactContourViewportHitV2(lease,f,plane,[1,2e-2,3])).toBeUndefined();
});
it("does not silently flatten an explicitly warped SrfPt when the spans are large",()=>{
  const s=startSrfPtV2("",{id:"sheet",plane:top,units:"m"})!;
  type Pt=[number,number,number];
  const pick=(d:typeof s,p:Pt)=>d.step({kind:"point",point:p}) as typeof s;
  const p=pick(pick(pick(s,[0,0,0]),[1000,0,0]),[1000,1000,0]);
  expect(p.step({kind:"point",point:[0,1000,.0005]})).toMatchObject({command:{type:"loft_sections_payload",loft:{sections:[{},
    {controlPoints:[{position:[0,1000,.0005]},{}]}]}}});
});
