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

  it.each(["inline","V option"])("places a vertical circle in two points through the %s",entry=>{
    const vertical=entry==="inline"?start("Circle","_Vertical"):draft(typed(start("Circle"),"V"));
    expect(vertical.options?.Vertical).toBe("Yes");
    const center:Point=[1,2,3],radiusPoint:Point=[3,5,7];
    const d=draft(typed(vertical,"w1m,2m,3m"));
    expect(d.points).toEqual([center]);
    const preview=d.preview!(radiusPoint)!.curves[0];
    const circle=cmd<Circle>(typed(d,"w3m,5m,7m"));
    expect(circle).toEqual(cmd<Circle>(pick(d,radiusPoint)));
    expect(circle.radius).toBeCloseTo(Math.sqrt(29),11);
    expect(circle.placement.origin).toEqual({x:1,y:2,z:3});
    const n=circle.placement.normal;
    near([n.x,n.y,n.z],[3/Math.sqrt(13),-2/Math.sqrt(13),0]);
    near(worldAt(circle,0),radiusPoint);
    const first=preview.points[0];
    near([first.x,first.y,first.z],radiusPoint);
    expect(preview.closed).toBe(true);
  });

  it("uses actual aim for typed vertical diameter and keeps the mode through Undo and CPlane reselect",()=>{
    const d=p(start("Circle","_Vertical"),[0,0,0]);
    const empty=draft(typed(d,"_U"));
    const plane={name:"Tilt",origin:[10,20,30] as Point,xAxis:[1,0,0] as Point,yAxis:[0,.6,.8] as Point};
    const rebased=empty.rebaseEmpty!({id:"real-id",plane,units:"mm"});
    expect(rebased.options?.Vertical).toBe("Yes");
    const radius=p(rebased,[1,2,3]),diameter=draft(typed(radius,"Diameter=Yes"));
    expect(typed(diameter,"4000")).toHaveProperty("error");
    const aim:Point=[4,4.4,6.2],circle=cmd<Circle>(typed(diameter,"4000",aim));
    expect(circle.radius).toBe(2);
    near(worldAt(circle,0),[2.2,2.96,4.28]);
    const n=circle.placement.normal;
    near([n.x,n.y,n.z],[.8,-.36,-.48]);
    const axial:Point=[1,-2,6];
    expect(pick(radius,axial)).toHaveProperty("error");
    const withAim=cmd<Circle>(typed(radius,"w1m,-2m,6m",aim));
    near(worldAt(withAim,0),axial);
    near([withAim.placement.normal.x,withAim.placement.normal.y,withAim.placement.normal.z],[.8,-.36,-.48]);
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

  it.each(["direction first","endpoint first"])("keeps the exact tilted start tangent and endpoint with %s",order=>{
    const first:Point=[1,0,0],end:Point=[0,1,1],direction:Point=[1,2,0];
    let d=draft(typed(start("Arc","_StartPoint"),"w1m,0,0"));
    const endFirst=order==="endpoint first";
    if(endFirst)d=draft(typed(d,"w0,1m,1m"));
    d=draft(typed(d,"_Direction"));
    if(!endFirst)d=draft(typed(d,"r0,2m"));

    const finalPoint=endFirst?direction:end;
    const preview=d.preview!(finalPoint)!.curves[0]!;
    const arc=cmd<Arc>(typed(d,endFirst?"w1m,2m,0":"w0,1m,1m"));
    expect(arc).toMatchObject({type:"arc",placement:{origin:{x:expect.closeTo(.25),y:0,z:expect.closeTo(.75)}}});
    near(worldAt(arc,0),first);
    near(worldAt(arc,angle(arc)),end);
    near([arc.placement.y_axis.x,arc.placement.y_axis.y,arc.placement.y_axis.z],[0,1,0]);
    const tip=preview.points[preview.points.length-1]!;
    near([tip.x,tip.y,tip.z],end);
    expect(draft(typed(d,"U")).points).toEqual([first]);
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
    const wider=draft(typed(r,"2m"));
    expect(pick(wider,[0,2,0])).toHaveProperty("error");
    expect(angle(cmd<Arc>(pick(wider,[0,3,0])))).toBeCloseTo(5*Math.PI/3,9);
  });

  it.each(["Radius after endpoints","inline Radius"])("keeps a true world chord with %s",order=>{
    const a:Point=[0,0,0],b:Point=[2,0,2],middle:Point=[1,2,1];
    const inline=order==="inline Radius";
    let d=draft(typed(start("Arc",inline?"_StartPoint _Radius":"_StartPoint"),"w0,0,0"));
    d=draft(typed(d,"w2m,0,2m"));
    expect(d.points).toEqual([a,b]);
    if(!inline)d=draft(typed(d,"_Radius"));
    expect(typed(d,"1.4m")).toHaveProperty("error");
    const limit=draft(typed(d,`${Math.SQRT2}m`));
    const semicircle=cmd<Arc>(typed(limit,"w1m,2m,1m"));
    expect(angle(semicircle)).toBeCloseTo(Math.PI,9);
    near(worldAt(semicircle,angle(semicircle)),b);
    const undo=draft(typed(limit,"_U"));
    expect(undo.points).toEqual([a]);
    expect(draft(typed(undo,"w2m,0,2m")).points).toEqual([a,b]);

    const side=draft(typed(d,"2m")),arc=cmd<Arc>(typed(side,"w1m,2m,1m"));
    expect(side.planePolicy).toBe("free");
    expect(arc.radius).toBe(2);
    expect(angle(arc)).toBeCloseTo(Math.PI/2,9);
    near(worldAt(arc,0),a);
    near(worldAt(arc,angle(arc)),b);
    const ghost=side.preview!(middle)!.curves[0]!.points;
    near([ghost[0].x,ghost[0].y,ghost[0].z],a);
    near([ghost[32].x,ghost[32].y,ghost[32].z],[1,2-Math.SQRT2,1]);
    near([ghost[64].x,ghost[64].y,ghost[64].z],b);
    const major=cmd<Arc>(pick(side,[1,3,1]));
    expect(angle(major)).toBeCloseTo(3*Math.PI/2,9);
    near(worldAt(major,angle(major)),b);
    expect(pick(side,[1,0,1])).toHaveProperty("error");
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

function assertValidNurbsInvariants(c:Extract<ExactCurveCommandV2,{type:"nurbs_curve"}>){
  const {degree,knots,controls,closed}=c;
  expect(closed).toBe(true);
  expect(knots.length).toBe(controls.length+degree+1);
  // Clamped ends
  for(let i=0;i<=degree;i++){
    expect(knots[i]).toBe(knots[0]);
    expect(knots[knots.length-1-i]).toBe(knots[knots.length-1]);
  }
  // Non-decreasing and valid domain
  for(let i=1;i<knots.length;i++)expect(knots[i]!).toBeGreaterThanOrEqual(knots[i-1]!);
  expect(knots[degree]!).toBeLessThan(knots[controls.length]!);
  // Interior knot multiplicity < degree + 1
  const u0=knots[degree]!,u1=knots[controls.length]!;
  const mult=new Map<number,number>();
  for(const k of knots){
    if(k>u0&&k<u1)mult.set(k,(mult.get(k)??0)+1);
  }
  for(const count of mult.values())expect(count).toBeLessThan(degree+1);
  // Euclidean controls with positive weights
  for(const [x,y,z,w] of controls){
    expect(Number.isFinite(x)&&Number.isFinite(y)&&Number.isFinite(z)&&Number.isFinite(w)).toBe(true);
    expect(w).toBeGreaterThan(0);
  }
}

describe("Wave 1B circle additions",()=>{
  it("builds a _Vertical _Diameter circle through two 3D endpoints in a vertical plane",()=>{
    const d=start("Circle","_Vertical _Diameter");
    expect(d.prompt).toMatch(/vertical diameter/i);
    expect(d.options?.Vertical).toBe("Yes");
    const p1:Point=[0,0,0],p2:Point=[6,0,8];
    const second=p(d,p1);
    const circle=cmd<Circle>(pick(second,p2));
    expect(circle.type).toBe("circle");
    expect(circle.radius).toBeCloseTo(5,9);
    expect(circle.placement.origin).toEqual({x:3,y:0,z:4});
    // Plane contains both CPlane Z (0,0,1) and p2-p1 (6,0,8), so normal is along Y.
    expect(Math.abs(circle.placement.normal.y)).toBeCloseTo(1,9);
    expect(circle.placement.normal.z).toBeCloseTo(0,9);
    near(worldAt(circle,0),p2);
    near(worldAt(circle,Math.PI),p1);
    // Typed numeric diameter along cursor
    const typedRes=cmd<Circle>(typed(second,"10000mm",[3,0,4]));
    expect(typedRes.radius).toBeCloseTo(5,9);
    expect(Math.abs(typedRes.placement.normal.y)).toBeCloseTo(1,9);
    // Strictly vertical diameter falls back to frameX
    const vert=cmd<Circle>(pick(p(start("Circle","_Vertical _Diameter"),[1,2,0]),[1,2,6]));
    expect(vert.radius).toBeCloseTo(3,9);
    expect(vert.placement.origin).toEqual({x:1,y:2,z:3});
    expect(Math.abs(vert.placement.normal.y)).toBeCloseTo(1,9);
  });

  it("fits a circle via _FitPoints for 3 exact points and 4+ least-squares points",()=>{
    const d0=start("Circle","_FitPoints");
    expect(d0.canFinish).toBe(false);
    expect(d0.step({kind:"finish"})).toHaveProperty("error");
    const d1=p(d0,[5,0,0]);
    const d2=p(d1,[0,5,0]);
    expect(d2.canFinish).toBe(false);
    const d3=p(d2,[-5,0,0]);
    expect(d3.canFinish).toBe(true);
    expect(d3.preview!([0,-5,0])?.curves[0]).toMatchObject({kind:"Circle",closed:true});
    const exact3=cmd<Circle>(d3.step({kind:"finish"}));
    expect(exact3.type).toBe("circle");
    expect(exact3.radius).toBeCloseTo(5,9);
    expect(exact3.placement.origin.x).toBeCloseTo(0,9);
    expect(exact3.placement.origin.y).toBeCloseTo(0,9);
    // 4+ points on tilted circle centered at (2, 1, 3) with radius 4
    const pts:Point[]=[0,Math.PI/3,2*Math.PI/3,Math.PI,4*Math.PI/3,5*Math.PI/3]
      .map(a=>[2+4*Math.cos(a),1+4*Math.sin(a),3]);
    let cur=start("Circle","_FitPoints");
    for(const pt of pts)cur=p(cur,pt);
    expect(cur.canFinish).toBe(true);
    const fitted=cmd<Circle>(cur.step({kind:"finish"}));
    expect(fitted.radius).toBeCloseTo(4,6);
    near([fitted.placement.origin.x,fitted.placement.origin.y,fitted.placement.origin.z],[2,1,3]);
  });

  it("emits a valid closed degree-3 NURBS circle via _Deformable with editable PointCount",()=>{
    const d0=start("Circle","_Deformable");
    expect(d0.options?.PointCount).toBe("12");
    const d1=draft(typed(d0,"PointCount=16"));
    expect(d1.options?.PointCount).toBe("16");
    expect(typed(d1,"PointCount=3")).toHaveProperty("error");
    const d2=p(d1,[1,2,0]);
    const res=d2.step({kind:"text",text:"5000mm"});
    if(!("command" in res))throw Error(JSON.stringify(res));
    const curve=res.command as Extract<ExactCurveCommandV2,{type:"nurbs_curve"}>;
    expect(curve.type).toBe("nurbs_curve");
    expect(curve.degree).toBe(3);
    assertValidNurbsInvariants(curve);
    expect(curve.controls.length).toBe(16+3);
    expect(curve.knots.length).toBe(16+7);
    // Endpoints match exactly for closed curve
    expect(curve.controls[0]).toEqual(curve.controls[curve.controls.length-1]);
  });
});
