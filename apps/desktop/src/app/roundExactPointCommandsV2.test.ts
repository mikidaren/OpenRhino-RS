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
      expect(d.pickConstraint).toMatchObject({kind:"surface-distance",axis:n});
      const lower=p.map((v,k)=>v-3*n[k]) as CPlanePt;
      const preview=d.preview?.(lower);
      expect(preview?.guideLines.length).toBeGreaterThan(6);
      expect(d.step({kind:"point",point:lower})).toMatchObject({command:{type:name.toLowerCase(),id:"round-solid",
        height:expect.closeTo(3),radius:expect.closeTo(2),placement:{origin:xyz(p),normal:xyz(n.map(v=>v===0?0:-v) as CPlanePt)}}});
    });
  }
  it("uses model units for radius and a signed typed height without a prior mouse move",()=>{
    let d=start("Cylinder",tilted);
    d=draft(d.step({kind:"point",point:tilted.origin}));
    d=draft(d.step({kind:"text",text:"350mm"}));
    expect(d.step({kind:"text",text:"-2m"})).toMatchObject({command:{radius:.35,height:2}});
  });
  it("sphere takes actual 3-D radius, and accepts a typed radius",()=>{
    let d=start("Sphere",WORLD_RIGHT_CPLANE);
    d=draft(d.step({kind:"point",point:[2,3,4]}));
    expect(d.preview?.([5,7,4])?.guideLines.length).toBeGreaterThan(4);
    expect(d.step({kind:"point",point:[5,7,4]})).toMatchObject({command:{type:"sphere",radius:5}});
    expect(d.step({kind:"text",text:"60cm"})).toMatchObject({command:{type:"sphere",radius:.6}});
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
