import {describe,expect,it} from "vitest";
import {WORLD_TOP_CPLANE, WORLD_FRONT_CPLANE} from "../viewport/cplane";
import type {ExactPointDraftV2,ExactPointStepV2} from "./exactPointCommandV2";
import type {ExactCurveCommandV2} from "./exactCurveV2";
import {conicExactPointCommandsV2 as tool} from "./conicExactPointCommandsV2";

type Point=[number,number,number];
type Arc=Extract<ExactCurveCommandV2,{type:"arc"}>;
type Circle=Extract<ExactCurveCommandV2,{type:"circle"}>;
const start=(name:string,raw="",plane=WORLD_TOP_CPLANE)=>tool[name].start(raw,{id:"real-id",plane,units:"mm"})!;
const draft=(r:ExactPointStepV2):ExactPointDraftV2=>{
  if(!("step" in r))throw Error(JSON.stringify(r));
  return r;
};
const pick=(d:ExactPointDraftV2,point:Point)=>d.step({kind:"point",point});
const p=(d:ExactPointDraftV2,point:Point)=>draft(pick(d,point));
const cmd=<T extends Arc|Circle>(r:ExactPointStepV2):T=>{
  if(!("command" in r))throw Error(JSON.stringify(r));
  return r.command as T;
};
const angle=(a:Arc)=>a.angles.max;
function worldAt(c:Arc|Circle,t:number){
  const {origin,x_axis:x,y_axis:y}=c.placement;
  return (["x","y","z"] as const).map(k=>origin[k]+c.radius*(x[k]*Math.cos(t)+y[k]*Math.sin(t)));
}
function near(a:readonly number[],b:readonly number[]){
  b.forEach((v,i)=>expect(a[i]).toBeCloseTo(v,9));
}

describe("exact Rhino conic point state",()=>{
  it("arms center then shows the candidate radius and commits one analytic Circle",()=>{
    const c=start("Circle");
    expect(c.prompt).toMatch(/^Center/);
    expect(c.plane?.origin).toEqual([0,0,0]);
    expect(c.step({kind:"finish"})).toHaveProperty("error");
    const d=p(c,[6,-4,2]);
    expect(d.prompt).toMatch(/^Radius/);
    expect(d.plane?.origin).toEqual([6,-4,2]);
    const preview=d.preview!([9,0,2])!;
    expect(preview.curves[0]).toMatchObject({kind:"Circle",closed:true});
    expect(preview.dimensionLabel).toBe("5000 mm");
    expect(preview.meshes).toEqual([]);
    expect(cmd<Circle>(pick(d,[9,0,2]))).toMatchObject({type:"circle",id:"real-id",radius:5,placement:{origin:{x:6,y:-4,z:2}}});
    expect(cmd<Circle>(d.step({kind:"text",text:"250"})).radius).toBe(.25);
    expect(cmd<Circle>(d.step({kind:"text",text:"Diameter=250mm"})).radius).toBe(.125);
    expect(cmd<Circle>(pick(d,[9,0,3])).radius).toBe(5);
  });

  it("uses two diameter endpoints in the captured plane, including explicit typed diameter",()=>{
    const d=p(start("Circle","_Diameter",WORLD_FRONT_CPLANE),[2,3,1]);
    const c=cmd<Circle>(pick(d,[6,3,1]));
    expect(c).toMatchObject({type:"circle",radius:2,placement:{origin:{x:4,y:3,z:1},normal:{x:0,y:-1,z:0}}});
    expect(d.step({kind:"text",text:"2000"})).toHaveProperty("error");
    const typed=cmd<Circle>(d.step({kind:"text",text:"4m",cursor:[20,3,1]}));
    expect(typed).toEqual(c);
    expect(start("CircleDiameter").prompt).toMatch(/^Start of diameter/);
  });

  it("fits an analytic 3Point Circle in the real three-point plane and refuses collinearity",()=>{
    const d=p(p(start("Circle","_3Point"),[5,1,3]),[3,1,5]);
    expect(d.prompt).toMatch(/^Third/);
    expect(pick(d,[1,1,7])).toHaveProperty("error");
    const c=cmd<Circle>(pick(d,[1,1,3]));
    expect(c).toMatchObject({type:"circle",radius:2,placement:{origin:{x:3,y:1,z:3}}});
    near(worldAt(c,0),[5,1,3]);
    expect(d.preview!([1,1,3])?.curves[0].closed).toBe(true);
    expect(start("Circle3Pt").prompt).toMatch(/^First/);
  });

  it("uses center then start before end or typed signed sweep",()=>{
    const c=start("Arc");
    expect(c.prompt).toMatch(/^Center/);
    const d=p(p(c,[1,2,3]),[3,2,3]);
    expect(d.prompt).toMatch(/^End of arc/);
    const preview=d.preview!([1,7,3])!;
    expect(preview.curves[0]).toMatchObject({kind:"Arc",closed:false});
    expect(preview.dimensionLabel).toContain("90.0°");
    const a=cmd<Arc>(pick(d,[1,7,3]));
    expect(angle(a)).toBeCloseTo(Math.PI/2);
    near(worldAt(a,0),[3,2,3]);
    near(worldAt(a,angle(a)),[1,4,3]);
    const cw=cmd<Arc>(d.step({kind:"text",text:"-90"}));
    near(worldAt(cw,angle(cw)),[1,0,3]);
    expect(d.step({kind:"text",text:"360"})).toHaveProperty("error");
  });

  it("uses StartPoint's start → end → through point, including a major arc",()=>{
    const mode=start("Arc","_StartPoint");
    const a=[1,0,0] as Point,end=[0,1,0] as Point,through=[-1,0,0] as Point;
    expect(mode.prompt).toMatch(/^Start/);
    const endPick=p(mode,a);
    expect(endPick.prompt).toMatch(/^End/);
    const third=p(endPick,end);
    expect(third.prompt).toMatch(/^Point on arc/);
    expect(pick(third,[.5,.5,0])).toHaveProperty("error");
    const arc=cmd<Arc>(pick(third,through));
    expect(angle(arc)).toBeCloseTo(3*Math.PI/2);
    near(worldAt(arc,0),a);near(worldAt(arc,Math.PI),through);near(worldAt(arc,angle(arc)),end);
    expect(third.preview!(through)!.dimensionLabel).toContain("270.0°");
    expect(cmd<Arc>(pick(p(p(start("Arc","_StartPoint _ThroughPoint"),a),through),end))).toEqual(arc);
  });

  it("starts the tangent branch and retains its actual direction at the first endpoint",()=>{
    const d=p(p(start("Arc","_StartPoint _Direction"),[1,0,0]),[1,2,0]);
    const a=cmd<Arc>(pick(d,[0,1,0]));
    expect(a.placement.y_axis.y).toBeCloseTo(1);
    near(worldAt(a,angle(a)),[0,1,0]);
    expect(cmd<Arc>(pick(p(p(start("Arc","_StartPoint _EndDirection"),[1,0,0]),[0,1,0]),[1,2,0]))).toEqual(a);
  });

  it("arms StartPoint Radius, rejects an impossible number, and selects an actual solution after the radius",()=>{
    const r=p(p(start("Arc","_StartPoint _Radius"),[-1,0,0]),[1,0,0]);
    expect(r.prompt).toMatch(/^Type/);
    expect(r.step({kind:"text",text:"500mm"})).toHaveProperty("error");
    const choices=draft(r.step({kind:"text",text:"1m"}));
    expect(choices.prompt).toMatch(/^Pick/);
    const a=cmd<Arc>(pick(choices,[0,1,0]));
    expect(a.radius).toBe(1);near(worldAt(a,angle(a)/2),[0,1,0]);
    expect(pick(choices,[0,0,0])).toHaveProperty("error");
  });

  it("does not reinterpret unchecked or previously supported explicit production arguments",()=>{
    expect(start("Circle","Radius=3m")).toBeUndefined();
    expect(start("Arc","Radius=5m Start=0 End=90")).toBeUndefined();
    expect(start("Arc","_StartPoint ; _Delete")).toBeUndefined();
    expect(start("Circle","_Tangent")).toBeUndefined();
  });
});

it("projects slightly off-plane pointer snaps in center-circle / center-arc modes instead of rejecting",()=>{
  const d=p(start("Circle","",WORLD_FRONT_CPLANE),[6,3,2]);
  const c=cmd<Circle>(pick(d,[9,3.002,6]));
  expect(c.radius).toBeCloseTo(5);
  expect(c.placement.origin).toEqual({x:6,y:3,z:2});
  const arc=p(p(start("Arc","",WORLD_FRONT_CPLANE),[1,2,3]),[3,2.0001,3]);
  const a=cmd<Arc>(pick(arc,[1,2.0001,7]));
  near(worldAt(a,0),[3,2,3]);near(worldAt(a,angle(a)),[1,2,5]);
});
it("accepts 2Point and CPlane/relative/world numeric point coordinates",()=>{
  const a=p(start("Circle","_2Point",WORLD_FRONT_CPLANE),[2,3,1]);
  expect(cmd<Circle>(pick(a,[6,3,1])).radius).toBe(2);
  const b=draft(start("Circle","",WORLD_FRONT_CPLANE).step({kind:"text",text:"1000,2000"}));
  expect(b.points).toEqual([[1,0,2]]);
  expect(cmd<Circle>(b.step({kind:"text",text:"r3000,4000"})).radius).toBe(5);
  const c=draft(start("Circle","",WORLD_FRONT_CPLANE).step({kind:"text",text:"w1000,5000,2000"}));
  expect(c.points).toEqual([[1,5,2]]);
});
