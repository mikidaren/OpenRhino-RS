import {expect,it} from "vitest";
import {authoredSurfaceGeometryV2} from "./authoredSurfaceGeometryV2";
import {contourFrameV2} from "./exactContourAppV2";
import {WORLD_FRONT_CPLANE} from "../viewport/cplane";

const frame=contourFrameV2(WORLD_FRONT_CPLANE);
const profile={bodyId:"contour",frame,outer:[{type:"line",start:[0,0],end:[1,0]},
  {type:"arc",center:[0,0],radius:1,startAngle:0,sweepAngle:Math.PI}],holes:[]};
it("relays an authored profile without archive construction, including signed arcs and model-space displacement",()=>{
  expect(authoredSurfaceGeometryV2({type:"extrude_profile",profile:{...profile,displacement:[0,-2,0]}})).toEqual({
    type:"extrude_profile",id:"contour",displacement:{x:0,y:-2,z:0},
    profile:{frame:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}},
      outer:[{kind:"line",start:[0,0],end:[1,0]},{kind:"arc",center:[0,0],radius:1,start_angle:0,sweep_angle:Math.PI}],holes:[]}});
  expect(authoredSurfaceGeometryV2({type:"planar_srf_profile",profile})).toMatchObject({type:"planar_srf",id:"contour"});
});
it("preserves the submitted 3-D controls and their weights for an authored ruled sheet",()=>{
  const sections=[{degree:1,knots:[0,0,1,1],controlPoints:[{position:[1,5,2],weight:1},{position:[3,4,5],weight:2}]}];
  expect(authoredSurfaceGeometryV2({type:"loft_sections_payload",loft:{bodyId:"sheet",sections}})).toEqual({
    type:"loft_sections",id:"sheet",sections:[{degree:1,knots:[0,0,1,1],controls:[[1,5,2,1],[3,4,5,2]]}]});
});
it("passes already native geometry by reference",()=>{
 const c={type:"cylinder",id:"c"}; expect(authoredSurfaceGeometryV2(c)).toBe(c);
});
