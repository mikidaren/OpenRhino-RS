import {describe,expect,it} from "vitest";
import {exactPointDefinitionV2,keepsExplicitExactCurveV2} from "./exactPointCatalogV2";
import type {ExactPointDraftV2,ExactPointStepV2} from "./exactPointCommandV2";
import {cplaneFromPoints,cplanePointToWorld,cplaneZAxis,WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE,WORLD_TOP_CPLANE,type CPlaneState,type CPlanePt} from "../viewport/cplane";

const tilted=cplaneFromPoints([3,4,5],[4,5,5],[3,4,6])!;
const xyz=([x,y,z]:CPlanePt)=>({x,y,z});
const draft=(s:ExactPointStepV2):ExactPointDraftV2=>{expect(s).toHaveProperty("step");return s as ExactPointDraftV2;};
function start(name:string,plane:CPlaneState){
  const def=exactPointDefinitionV2(name);
  expect(def).toBeDefined();
  return draft(def!.start("",{units:"m",id:"round-solid",plane})!);
}
describe("exact round solids use the captured construction plane",()=>{
  for(const plane of [WORLD_TOP_CPLANE,WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE,tilted]){
    for(const name of ["Cylinder","Cone"])it(name+" picked on "+plane.name+" preserves the picked base and signed height",()=>{
      const p=cplanePointToWorld(plane,2,3),rim=cplanePointToWorld(plane,4,3),n=cplaneZAxis(plane);
      let d=start(name,plane);
      d=draft(d.step({kind:"point",point:p}));
      expect(d.preview?.(rim)?.guideLines.length).toBeGreaterThan(4);
      d=draft(d.step({kind:"point",point:rim}));
      if(name==="Cylinder")expect(d.pickConstraint).toMatchObject({kind:"surface-distance",axis:n});
      else expect(d.pickConstraint).toMatchObject({kind:"cplane"});
      const lower=p.map((v,k)=>v-3*n[k]) as CPlanePt;
      const preview=d.preview?.(lower);
      expect(preview?.guideLines.length).toBeGreaterThan(6);
      expect(d.step({kind:"point",point:lower})).toMatchObject({command:{type:name.toLowerCase(),id:"round-solid",
        height:expect.closeTo(3),radius:expect.closeTo(2),placement:{origin:xyz(p),normal:xyz(n.map(v=>v===0?0:-v) as CPlanePt)}}});
    });
  }
  for(const name of ["Cylinder","Cone"]){
    it.each(["picked","world coordinate"])(name+" projects an elevated %s diameter onto the base",input=>{
      const center:CPlanePt=[0,0,0], elevated:CPlanePt=[4,0,3], top:CPlanePt=[0,0,3];
      let d=draft(start(name,WORLD_TOP_CPLANE).step({kind:"point",point:center}));
      d=draft(d.step({kind:"text",text:"Diameter=Yes"}));
      expect(d.preview?.(elevated)?.guideLines[0]?.from).toEqual([2,0,0]);
      d=draft(d.step(input==="picked"?{kind:"point",point:elevated}:{kind:"text",text:"w4,0,3"}));
      expect(d.previewCommand?.(top)).toMatchObject({radius:2,height:3});
      expect(d.step({kind:"point",point:top})).toMatchObject({command:{radius:2,height:3}});
    });
  }
  it("uses model units for radius and a signed typed height without a prior mouse move",()=>{
    let d=start("Cylinder",tilted);
    d=draft(d.step({kind:"point",point:tilted.origin}));
    d=draft(d.step({kind:"text",text:"350mm"}));
    expect(d.step({kind:"text",text:"-2m"})).toMatchObject({command:{radius:.35,height:2}});
  });
  it("sphere takes actual 3-D radius, accepts a typed radius, avoids heavy kernel previewCommand, and supports Diameter mode",()=>{
    let d=start("Sphere",WORLD_RIGHT_CPLANE);
    d=draft(d.step({kind:"point",point:[2,3,4]}));
    expect(d.previewCommand).toBeUndefined();
    expect(d.preview?.([5,7,4])?.guideLines.length).toBeGreaterThan(100);
    expect(d.step({kind:"point",point:[5,7,4]})).toMatchObject({command:{type:"sphere",radius:5}});
    expect(d.step({kind:"text",text:"60cm"})).toMatchObject({command:{type:"sphere",radius:.6}});
    let dd=draft(start("Sphere",WORLD_TOP_CPLANE).step({kind:"text",text:"Diameter=Yes"}));
    dd=draft(dd.step({kind:"point",point:[0,0,0]}));
    const dPrev=dd.preview?.([6,0,0]);
    expect(dPrev?.dimensionLabel).toContain("D ");
    expect(dPrev?.guideLines.length).toBeGreaterThan(100);
    expect(dd.step({kind:"point",point:[6,0,0]})).toMatchObject({command:{type:"sphere",radius:3,placement:{origin:{x:3,y:0,z:0}}}});
  });
  it("cone supports free 3-D spatial apex extrusion, custom 3-point base plane, and Vertical toggle",()=>{
    let d=start("Cone",WORLD_TOP_CPLANE);
    d=draft(d.step({kind:"point",point:[0,0,0]}));
    d=draft(d.step({kind:"point",point:[2,0,0]}));
    expect(d.planePolicy).toBe("free");
    const apex:CPlanePt=[3,0,4];
    expect(d.preview?.(apex)?.guideLines.length).toBeGreaterThan(32);
    expect(d.step({kind:"point",point:apex})).toMatchObject({
      command:{type:"cone",radius:expect.closeTo(2),height:expect.closeTo(5),placement:{origin:{x:0,y:0,z:0},normal:{x:expect.closeTo(0.6),y:expect.closeTo(0),z:expect.closeTo(0.8)}}},
    });
    const vert=draft(d.step({kind:"text",text:"Vertical=Yes"}));
    expect(vert.pickConstraint).toMatchObject({kind:"surface-distance",axis:[0,0,1]});

    // Custom 3-point base plane (XZ plane whose normal is -Y / +Y).
    let cp=draft(start("Cone",WORLD_TOP_CPLANE).step({kind:"text",text:"BasePlane"}));
    cp=draft(cp.step({kind:"point",point:[1,2,3]}));
    cp=draft(cp.step({kind:"point",point:[2,2,3]}));
    cp=draft(cp.step({kind:"point",point:[1,2,4]}));
    expect(cp.points).toEqual([[1,2,3]]);
    cp=draft(cp.step({kind:"point",point:[3,2,3]}));
    expect(cp.step({kind:"text",text:"4"})).toMatchObject({
      command:{type:"cone",radius:expect.closeTo(2),height:expect.closeTo(4),placement:{origin:{x:1,y:2,z:3},normal:{x:expect.closeTo(0),y:expect.closeTo(-1),z:expect.closeTo(0)}}},
    });
  });
  it("retains a zero or invalid radius as a recoverable prompt",()=>{
    const d=draft(start("Cone",tilted).step({kind:"point",point:tilted.origin}));
    expect(d.step({kind:"point",point:tilted.origin})).toHaveProperty("error");
    expect(d.step({kind:"text",text:"?"})).toHaveProperty("error");
  });
  it("leaves pre-existing fully specified parameter forms on the primitive route",()=>{
    for(const n of ["Cylinder","Cone","Sphere"])expect(keepsExplicitExactCurveV2(n,"Radius=1m")).toBe(true);
  });
});
