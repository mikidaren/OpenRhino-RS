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

const typed=(d:ExactPointDraftV2,text:string,cursor?:Point)=>d.step({kind:"text",text,cursor});

it("fits translated 3Point circles and arcs in local coordinates at survey scale",()=>{
  const origin:Point=[123456789,-987654321,456789012];
  const shifted=(q:Point)=>q.map((v,i)=>v+origin[i]!) as Point;
  const first:Point=[2,1,5],second:Point=[-4,3,8],third:Point=[6,-2,9];
  for(const [name,raw] of [["Circle","_3Point"],["Arc","_StartPoint"]] as const){
    const atOrigin=p(p(start(name,raw),first),second);
    const survey=p(p(start(name,raw),shifted(first)),shifted(second));
    const base=cmd<Circle|Arc>(pick(atOrigin,third));
    const placed=cmd<Circle|Arc>(pick(survey,shifted(third)));
    expect(placed.radius).toBeCloseTo(base.radius,12);
    expect(placed.placement.x_axis).toEqual(base.placement.x_axis);
    expect(placed.placement.normal).toEqual(base.placement.normal);
    const xyz=placed.placement.origin;
    [xyz.x,xyz.y,xyz.z].forEach((v,i)=>expect(v).toBeCloseTo(
      shifted([base.placement.origin.x,base.placement.origin.y,base.placement.origin.z])[i]!,6));
    if(base.type==="arc"&&placed.type==="arc")expect(placed.angles).toEqual(base.angles);
    expect(survey.preview!(shifted(third))?.curves).toHaveLength(1);
  }
});

it("honors the actual Diameter toggle chip without changing pointer radius or toolbar 2Point",()=>{
  const center:Point=[3,2,1],pointer:Point=[6,6,1];
  const c=p(start("Circle"),center);
  expect(c.options).toMatchObject({Diameter:"No"});
  const d=draft(typed(c,"Diameter=Yes"));
  expect(d.options).toMatchObject({Diameter:"Yes"});
  expect(d.preview!(pointer)?.dimensionLabel).toBe("10000 mm");
  expect(cmd<Circle>(pick(d,pointer)).radius).toBe(5);
  expect(cmd<Circle>(typed(d,"5000")).radius).toBe(2.5);
  expect(cmd<Circle>(typed(draft(typed(d,"Diameter=No")),"5000")).radius).toBe(5);
  expect(start("Circle").options).toHaveProperty("2Point");
  const two=draft(typed(start("Circle"),"_2Point"));
  expect(cmd<Circle>(pick(p(two,center),pointer))).toEqual(cmd<Circle>(pick(p(start("Circle","_Diameter"),center),pointer)));
});

it("undoes accepted points while retaining the method and clearing an endpoint radius",()=>{
  const first:Point=[-1,0,0],end:Point=[1,0,0];
  const radius=p(p(start("Arc","_StartPoint _Radius"),first),end);
  const choose=draft(typed(radius,"1m"));
  expect(choose.options).toHaveProperty("Undo");
  const back=draft(typed(choose,"_Undo"));
  expect(back.points).toEqual([first]);
  expect(p(back,end).prompt).toMatch(/^Type the arc radius/);
  expect(draft(typed(back,"u")).points).toEqual([]);
  const third=p(p(start("Circle","_3Point"),first),end);
  expect(draft(typed(third,"U")).prompt).toMatch(/^Second point/);
});

it("accepts circumference as a document or explicit length and previews that dimension while picking",()=>{
  const center:Point=[4,3,2],cursor:Point=[7,7,2];
  const mode=draft(typed(start("Circle"),"Circumference"));
  const c=p(mode,center);
  expect(c.prompt).toMatch(/^Circumference/);
  expect(c.preview!(cursor)?.dimensionLabel).toBe("31415.9265359 mm");
  expect(cmd<Circle>(pick(c,cursor)).radius).toBe(5);
  expect(cmd<Circle>(typed(c,`${2000*Math.PI}`)).radius).toBeCloseTo(1,12);
  expect(cmd<Circle>(typed(c,`Circumference=${4*Math.PI}m`)).radius).toBeCloseTo(2,12);
});

it("uses squared model units for circle Area without changing the pointer geometry",()=>{
  const center:Point=[4,3,2],cursor:Point=[7,7,2];
  const c=draft(typed(p(start("Circle"),center),"Area"));
  expect(c.prompt).toMatch(/^Area/);
  expect(c.preview!(cursor)?.dimensionLabel).toBe("78539816.3397 mm²");
  expect(cmd<Circle>(pick(c,cursor)).radius).toBe(5);
  expect(cmd<Circle>(typed(c,`${Math.PI*1e6}`)).radius).toBeCloseTo(1,12);
  expect(cmd<Circle>(typed(c,`Area=${Math.PI*10000}cm²`)).radius).toBeCloseTo(1,12);
  expect(cmd<Circle>(typed(c,`${4*Math.PI}ft^2`)).radius).toBeCloseTo(.6096,12);
  expect(typed(c,"0mm²")).toHaveProperty("error");
});

it("accepts a numeric center-arc radius along the cursor and then a sweep in the captured CPlane",()=>{
  const center:Point=[1,2,3],cursor:Point=[1,8,12];
  const d=p(start("Arc","",WORLD_FRONT_CPLANE),center);
  expect(typed(d,"2m")).toHaveProperty("error");
  const startSet=draft(typed(d,"Radius=2000mm",cursor));
  expect(startSet.points).toEqual([center,[1,2,5]]);
  expect(startSet.prompt).toMatch(/^End of arc/);
  const a=cmd<Arc>(typed(startSet,"90"));
  expect(a.radius).toBe(2);
  near(worldAt(a,0),[1,2,5]);near(worldAt(a,angle(a)),[-1,2,3]);
  expect(draft(typed(startSet,"Undo")).prompt).toMatch(/^Start of arc/);
});
