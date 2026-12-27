import {expect,it,vi} from "vitest";
import {matchesSurfacePreparationV2} from "../api/kernelPreparedSurfaceV2";
import {cplanePointToWorld,cplaneZAxis,crossPt,dotPt,WORLD_TOP_CPLANE,type CPlaneState} from "../viewport/cplane";
import type {InteractiveSessionState} from "../types/blueprint";
import {resolveRawCatalogCommand,type ResolveRawCatalogCommandPorts} from "./commands/dispatch/resolveRawCatalogCommand";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./commands/dispatch/runParsedCommandV2";
import {exactPointDefinitionV2} from "./exactPointCatalogV2";
import type {ExactPointDraftV2,ExactPointStepV2} from "./exactPointCommandV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactSurfaceFeatureV2} from "./exactSurfacePickToolV2";

const toDraft=(step:ExactPointStepV2)=>{
  if(!("step" in step))throw Error("Expected ellipse draft");
  return step;
};
const start=(plane=WORLD_TOP_CPLANE)=>exactPointDefinitionV2("Ellipse")!.start("",{id:"ellipse-1",plane,units:"mm"})!;
const xyz=({x,y,z}:{x:number;y:number;z:number}):[number,number,number]=>[x,y,z];
const prepared=(id:string)=>({id,type:"nurbs_curve",degree:2,closed:true,knots:[0,0,0,.25,.25,.5,.5,.75,.75,1,1,1],
  controls:[[2,0],[2,5],[0,5],[-2,5],[-2,0],[-2,-5],[0,-5],[2,-5],[2,0]].map(([x,y],i)=>[x,y,0,i%2?Math.SQRT1_2:1])});

it("projects ellipse picks and ghost onto a tilted plane before emitting its native frame",()=>{
  const a=Math.SQRT1_2,b=Math.sqrt(1/6);
  const plane:CPlaneState={name:"Tilted",origin:[2,-4,3],xAxis:[a,a,0],yAxis:[-b,b,2*b]},normal=cplaneZAxis(plane);
  const at=(u:number,v:number,h=0)=>cplanePointToWorld(plane,u,v).map((n,i)=>n+normal[i]*h) as [number,number,number];
  const first=toDraft(start(plane).step({kind:"point",point:at(0,0)}));
  expect(first.preview!(at(2,0,4))?.dimensionLabel).toBe("2000 mm");
  const second=toDraft(first.step({kind:"point",point:at(2,0,4)}));
  expect(second.step({kind:"point",point:at(5,0,3)})).toHaveProperty("error");
  const ghost=second.preview!(at(4,-5,1))!;
  expect(ghost.dimensionLabel).toBe("2000 mm × 5000 mm");
  expect(ghost.curves[0].closed).toBe(true);
  for(const p of ghost.curves[0].points)
    expect(dotPt(xyz(p).map((n,i)=>n-plane.origin[i]) as [number,number,number],normal)).toBeCloseTo(0,12);
  const result=second.step({kind:"point",point:at(4,-5,1)});
  if(!("prepareRequest" in result)||result.prepareRequest.type!=="ellipse")throw Error("Expected native ellipse preparation");
  const {frame,radiusX,radiusY}=result.prepareRequest,x=xyz(frame.x_axis),y=xyz(frame.y_axis);
  expect(xyz(frame.origin)).toEqual(plane.origin);
  expect(radiusX).toBeCloseTo(2,12);expect(radiusY).toBeCloseTo(5,12);
  expect(Math.hypot(...x)).toBeCloseTo(1,12);expect(Math.hypot(...y)).toBeCloseTo(1,12);
  expect(dotPt(x,y)).toBeCloseTo(0,12);
  expect(dotPt(crossPt(x,y),xyz(frame.normal))).toBeCloseTo(1,12);
});

it("uses the hovered direction for numeric ellipse axes and retains the center on Undo",()=>{
  const first=toDraft(start().step({kind:"text",text:"w1000,-2000,3000"}));
  expect(first.step({kind:"text",text:"0"})).toHaveProperty("error");
  const second=toDraft(first.step({kind:"text",text:"2000",cursor:[1,0,5]}));
  expect(second.points).toEqual([[1,-2,3],[1,0,3]]);
  expect(second.step({kind:"text",text:"-1m"})).toHaveProperty("error");
  expect(second.step({kind:"finish"})).toHaveProperty("error");
  const rewound=toDraft(second.step({kind:"text",text:"U"}));
  expect(rewound.points).toEqual([[1,-2,3]]);
  const repick=toDraft(rewound.step({kind:"text",text:"r2000,0,7000"}));
  expect(repick.points).toEqual([[1,-2,3],[3,-2,3]]);
  expect(repick.step({kind:"text",text:"5m",cursor:[3,-7,9]})).toMatchObject({prepareRequest:{
    type:"ellipse",bodyId:"ellipse-1",radiusX:2,radiusY:5,
    frame:{origin:{x:1,y:-2,z:3},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0}},
  }});
  expect(toDraft(rewound.step({kind:"text",text:"Undo"})).points).toEqual([]);
});

it("runs the bare catalog entry and executes only the prepared native ellipse after the final valid pick",async()=>{
  const lease={documentId:"doc",revision:4};
  const prepareSurfaceFeature=vi.fn(async (_l:ExactAuthoringLeaseV2,feature:ExactSurfaceFeatureV2)=>({
    kind:"prepared",command:prepared(feature.bodyId),
  }));
  const execute=vi.fn(async()=>({kind:"published"})),owner={controller:{prepareSurfaceFeature,execute}};
  const exactV2={active:()=>owner,current:()=>lease,locked:()=>true};
  const interactiveSessionRef:{current:InteractiveSessionState|null}={current:null};
  const cancel=vi.fn(),executeParsedBody=vi.fn(),setActivePrompt=vi.fn();
  const raw={rhinoOptionsRef:{current:{units:"m",customAliases:{},appearance:{language:"en"}}},setActivePrompt,
    setLastCommand:vi.fn(),lastExecutedRef:{current:null},log:vi.fn(),exactV2,exactEligible:()=>false} as unknown as ResolveRawCatalogCommandPorts;
  const dispatch={...raw,cplaneRef:{current:WORLD_TOP_CPLANE},documentStore:{session:{},revision:4},
    primitiveGate:{reset:vi.fn()},featurePicker:{cancel},solidTool:{cancel},exactSurface:{cancel},exactCurveEdit:{cancel},
    interactiveSessionRef,setArraySession:(s:InteractiveSessionState|null)=>{interactiveSessionRef.current=s;},
    lineLayerReady:()=>true,executeParsedBody} as unknown as RunParsedCommandV2Ports;
  await resolveRawCatalogCommand(raw,"Ellipse",false,parsed=>runParsedCommandV2(dispatch,parsed));
  expect(setActivePrompt).not.toHaveBeenCalled();expect(executeParsedBody).not.toHaveBeenCalled();
  const input=()=>interactiveSessionRef.current!.exactCurveConstruction!;
  input().point([0,0,0]);input().point([2,0,0]);input().point([1,0,0]);
  expect(input().preview([0,5,0])?.curves).toHaveLength(1);
  expect(prepareSurfaceFeature).not.toHaveBeenCalled();expect(execute).not.toHaveBeenCalled();
  input().point([0,5,0]);
  await vi.waitFor(()=>expect(interactiveSessionRef.current).toBeNull());
  expect(prepareSurfaceFeature).toHaveBeenCalledOnce();
  const request=prepareSurfaceFeature.mock.calls[0][1];
  expect(request).toMatchObject({type:"ellipse",radiusX:2,radiusY:5});
  expect(execute.mock.calls).toEqual([[lease,prepared(request.bodyId)]]);
});

it("admits the rational Rust ellipse response for this ID and rejects incompatible shapes",()=>{
  const target={type:"ellipse",bodyId:"ellipse-1"},command=prepared(target.bodyId);
  expect(matchesSurfacePreparationV2(target,command)).toBe(true);
  for(const bad of [{...command,id:"different"},{...command,type:"circle"},{...command,closed:false},
    {...command,degree:3},{...command,knots:command.knots.slice(1)},{...command,controls:command.controls.slice(1)},
    {...command,controls:command.controls.map(([x,y,z])=>[x,y,z,1])}])
    expect(matchesSurfacePreparationV2(target,bad)).toBe(false);
});

const modeStart=(raw="",plane=WORLD_TOP_CPLANE)=>exactPointDefinitionV2("Ellipse")!.start(raw,{id:"ellipse-variants",plane,units:"mm"})!;
const point=(d:ExactPointDraftV2,p:[number,number,number])=>d.step({kind:"point",point:p});
const text=(d:ExactPointDraftV2,option:string,cursor?:[number,number,number])=>d.step({kind:"text",text:option,cursor});
const ellipse=(result:ExactPointStepV2)=>{
  if(!("prepareRequest" in result)||result.prepareRequest.type!=="ellipse")throw Error(JSON.stringify(result));
  return result.prepareRequest;
};

it("takes two diameter endpoints before the second semiaxis, with actual pane and model units",()=>{
  const plane:CPlaneState={name:"Side",origin:[1,6,2],xAxis:[0,1,0],yAxis:[0,0,1]};
  const d=modeStart("_Diameter",plane);
  expect(d.prompt).toMatch(/^Start.*diameter/);
  const one=toDraft(point(d,[1,1,2]));
  expect(one.preview!([8,7,2])?.dimensionLabel).toBe("6000 mm");
  const two=toDraft(text(one,"6000",[8,7,2]));
  expect(two.points).toEqual([[1,1,2],[1,7,2]]);
  const ghost=two.preview!([9,4,0])!;
  expect(ghost.dimensionLabel).toBe("3000 mm × 2000 mm");
  expect(ghost.curves[0].points[0]).toEqual({x:1,y:7,z:2});
  const expected={type:"ellipse",radiusX:3,radiusY:2,frame:{
    origin:{x:1,y:4,z:2}, normal:{x:1,y:0,z:0}, x_axis:{x:0,y:1,z:0},y_axis:{x:0,y:0,z:1},
  }};
  expect(ellipse(point(two,[9,4,0]))).toMatchObject(expected);
  expect(ellipse(text(two,"2m"))).toMatchObject(expected);
  expect(toDraft(text(two,"Undo")).points).toEqual([[1,1,2]]);
  expect(toDraft(text(toDraft(text(two,"U")),"U")).prompt).toMatch(/^Start.*diameter/);
});

it.each([
  {end:[0,0,6],center:[0,0,4],minor:[0,3,4],radius:2,x:[0,0,1]},
  {end:[6,0,10],center:[3,0,6],minor:[3,3,6],radius:5,x:[.6,0,.8]},
] as const)("retains world diameter endpoint $end and uses the true perpendicular second axis",({end,center,minor,radius,x})=>{
  const first:[number,number,number]=[0,0,2],world=(point:readonly number[])=>"w"+point.map(c=>c+"m").join(",");
  const one=toDraft(text(modeStart("_Diameter"),world(first)));
  const two=toDraft(text(one,world(end)));
  expect(two.points).toEqual([first,end]);
  expect(two.planePolicy).toBe("free");
  const projectedFrom:[number,number,number]=[end[0],3,end[2]];
  const ghost=two.preview!(projectedFrom)!.curves[0]!.points;
  const result=ellipse(text(two,world(projectedFrom)));
  expect(result.radiusX).toBeCloseTo(radius,10);
  expect(result.radiusY).toBeCloseTo(3,10);
  expect([result.frame.origin.x,result.frame.origin.y,result.frame.origin.z]).toEqual(center);
  expect([result.frame.x_axis.x,result.frame.x_axis.y,result.frame.x_axis.z]).toEqual(x.map(c=>expect.closeTo(c,9)));
  expect(result.frame.y_axis).toEqual({x:expect.closeTo(0,9),y:expect.closeTo(1,9),z:expect.closeTo(0,9)});
  for(const [index,expected] of [[0,end],[16,minor],[32,first]] as const){
    expect(ghost[index]).toMatchObject({x:expect.closeTo(expected[0],9),y:expect.closeTo(expected[1],9),z:expect.closeTo(expected[2],9)});
  }
  expect(ellipse(text(two,"3m",projectedFrom))).toEqual(result);
  const undo=toDraft(text(two,"U"));
  expect(undo.points).toEqual([first]);
  const planar=toDraft(point(undo,[4,0,6]));
  expect(planar.points).toEqual([first,[4,0,2]]);
  expect(planar.planePolicy).toBe("plane");
});

it("builds a CPlane-aligned Corner ellipse from signed opposite bounding-box corners",()=>{
  const plane:CPlaneState={name:"Side",origin:[1,6,2],xAxis:[0,1,0],yAxis:[0,0,1]};
  const d=toDraft(text(modeStart("",plane),"_Corner"));
  expect(d.prompt).toMatch(/^First corner/);
  const one=toDraft(text(d,"w1000,6000,2000"));
  expect(point(one,[3,3,2])).toHaveProperty("error");
  const ghost=one.preview!([3,2,8])!;
  const result=ellipse(text(one,"r-4000,6000"));
  expect(result).toMatchObject({type:"ellipse",radiusX:2,radiusY:3,frame:{
    origin:{x:1,y:4,z:5},normal:{x:1,y:0,z:0},
  }});
  expect(ghost.curves[0].closed).toBe(true);
  expect(ghost.curves[0].points[0]).toEqual({x:1,y:6,z:5});
  expect(ghost.dimensionLabel).toBe("2000 mm × 3000 mm");
  expect(toDraft(text(one,"U")).prompt).toMatch(/^First corner/);
});

it("uses two real spatial foci and a through point and stays accurate for a very thin ellipse",()=>{
  const d=modeStart("_FromFoci");
  expect(d.planePolicy).toBe("free");
  const one=toDraft(text(d,"w0,0,-3000"));
  const two=toDraft(text(one,"w0,0,3000"));
  expect(two.preview!([0,4,0])?.curves[0].points[16].y).toBeCloseTo(4,12);
  const result=ellipse(point(two,[0,4,0]));
  expect(result).toMatchObject({type:"ellipse",frame:{
    origin:{x:0,y:0,z:0},x_axis:{x:0,y:0,z:1},y_axis:{x:0,y:1,z:0},normal:{x:-1,y:0,z:0},
  }});
  expect(result.radiusX).toBeCloseTo(5,12);
  expect(result.radiusY).toBeCloseTo(4,12);
  const oblique=ellipse(point(two,[0,3.2,3]));
  expect(oblique.radiusX).toBeCloseTo(5,12);
  expect(oblique.radiusY).toBeCloseTo(4,12);
  expect(point(two,[0,0,2])).toHaveProperty("error");
  const long=toDraft(point(toDraft(point(d,[-1e9,0,0])),[1e9,0,0]));
  const thin=ellipse(point(long,[0,1e-4,0]));
  expect(thin.radiusX).toBeCloseTo(1e9,8);
  expect(thin.radiusY).toBeCloseTo(1e-4,12);
  expect(d.step({kind:"text",text:"Deformable"})).toHaveProperty("error");
});

it("fits a centered oriented ellipse via _FitPoints from 3+ points",()=>{
  const d0=modeStart("_FitPoints");
  expect(d0.planePolicy).toBe("free");
  expect(d0.canFinish).toBe(false);
  expect(d0.step({kind:"finish"})).toHaveProperty("error");
  const d1=toDraft(point(d0,[4,0,0]));
  const d2=toDraft(point(d1,[-4,0,0]));
  expect(d2.canFinish).toBe(false);
  const d3=toDraft(point(d2,[0,2,0]));
  expect(d3.canFinish).toBe(true);
  const d4=toDraft(point(d3,[0,-2,0]));
  expect(d4.preview!([3,1,0])?.curves[0]).toMatchObject({kind:"Nurbs",closed:true});
  const res=ellipse(d4.step({kind:"finish"}));
  expect(res.type).toBe("ellipse");
  expect(res.radiusX).toBeGreaterThanOrEqual(4-1e-6);
  expect(res.radiusY).toBeGreaterThanOrEqual(2-1e-6);
  expect(res.frame.origin.x).toBeCloseTo(0,9);
  expect(res.frame.origin.y).toBeCloseTo(0,9);
});

it("emits a valid closed degree-3 NURBS ellipse via _Deformable with editable PointCount",()=>{
  const d0=modeStart("_Deformable");
  expect(d0.options?.PointCount).toBe("12");
  const d1=toDraft(text(d0,"PointCount=16"));
  expect(d1.options?.PointCount).toBe("16");
  const d2=toDraft(point(d1,[0,0,0]));
  const d3=toDraft(point(d2,[5,0,0]));
  const res=point(d3,[0,3,0]);
  if(!("command" in res)||res.command.type!=="nurbs_curve")throw Error(JSON.stringify(res));
  const c=res.command as {type:"nurbs_curve";degree:number;closed:boolean;knots:number[];controls:[number,number,number,number][]};
  expect(c.degree).toBe(3);
  expect(c.closed).toBe(true);
  expect(c.controls.length).toBe(16+3);
  expect(c.knots.length).toBe(c.controls.length+c.degree+1);
  // Clamped ends and interior multiplicity < degree + 1
  for(let i=0;i<=c.degree;i++){
    expect(c.knots[i]).toBe(c.knots[0]);
    expect(c.knots[c.knots.length-1-i]).toBe(c.knots[c.knots.length-1]);
  }
  const u0=c.knots[c.degree]!,u1=c.knots[c.controls.length]!;
  expect(u0).toBeLessThan(u1);
  const mult=new Map<number,number>();
  for(const k of c.knots)if(k>u0&&k<u1)mult.set(k,(mult.get(k)??0)+1);
  for(const count of mult.values())expect(count).toBeLessThan(c.degree+1);
  expect(c.controls[0]).toEqual(c.controls[c.controls.length-1]);
  for(const [,,,w] of c.controls)expect(w).toBeGreaterThan(0);
});
