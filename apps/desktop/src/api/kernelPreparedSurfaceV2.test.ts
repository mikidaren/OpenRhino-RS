import {describe,expect,it} from "vitest";
import {matchesSurfacePreparationV2} from "./kernelPreparedSurfaceV2";

const points=[{x:0,y:0,z:1},{x:2,y:4,z:3},{x:4,y:1,z:5}];
const control=(p:typeof points[number])=>[p.x,p.y,p.z,1];
const command={type:"nurbs_curve",id:"curve",degree:2,closed:true,
  knots:[0,0,0,1,2,3,3,3],
  controls:[[1,2,2,1],control(points[1]),control(points[2]),control(points[0]),[1,2,2,1]]};
const feature={type:"curve_points",bodyId:"curve",mode:"controls",degree:2,closed:true,points};

describe("prepared control curves",()=>{
  it("accepts only the clamped closed seam and unchanged authored interior poles",()=>{
    expect(matchesSurfacePreparationV2(feature,command)).toBe(true);
    expect(matchesSurfacePreparationV2(feature,{...command,knots:[-2,-1,0,1,2,3,4,5]})).toBe(false);
    expect(matchesSurfacePreparationV2(feature,{...command,controls:[...command.controls.slice(0,-1),[1,2,3,1]]})).toBe(false);
    expect(matchesSurfacePreparationV2(feature,{...command,controls:[command.controls[0],control(points[0]),
      ...command.controls.slice(2)]})).toBe(false);
    expect(matchesSurfacePreparationV2(feature,{...command,id:"wrong"})).toBe(false);
  });
  it("still binds the entire open control sequence",()=>{
    const open={...command,closed:false,knots:[0,0,0,1,1,1],controls:points.map(control)};
    expect(matchesSurfacePreparationV2({...feature,closed:false},open)).toBe(true);
    expect(matchesSurfacePreparationV2({...feature,closed:false},
      {...open,controls:[control(points[0]),[1,2,2,1],control(points[2])]})).toBe(false);
  });
  it("accepts the two-control degree-one closed basis, not an open substitute",()=>{
    const short={...feature,degree:1,points:points.slice(0,2)};
    const pair=[control(points[0]),control(points[1])];
    expect(matchesSurfacePreparationV2(short,{...command,degree:1,knots:[0,0,1,2,2],controls:[...pair,pair[0]]})).toBe(true);
    expect(matchesSurfacePreparationV2(short,{...command,degree:1,knots:[0,0,1,1],controls:pair,closed:false})).toBe(false);
  });
});
