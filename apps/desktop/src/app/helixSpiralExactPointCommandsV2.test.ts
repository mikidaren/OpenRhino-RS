import {expect,it,vi} from "vitest";
import {matchesSurfacePreparationV2} from "../api/kernelPreparedSurfaceV2";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {CameraPreset,InteractiveSessionState} from "../types/blueprint";
import {resolveSketchCommandInput} from "../rhino/sketchSuperLine";
import {resolveRawCatalogCommand,type ResolveRawCatalogCommandPorts} from "./commands/dispatch/resolveRawCatalogCommand";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./commands/dispatch/runParsedCommandV2";
import {exactPointDefinitionV2} from "./exactPointCatalogV2";
import {startExactPointCommandV2,type ExactPointStepV2} from "./exactPointCommandV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactSurfaceFeatureV2} from "./exactSurfacePickToolV2";

const draft=(step:ExactPointStepV2)=>{
  if(!("step" in step))throw Error("Expected another drawing step");
  return step;
};
const wire=(step:ExactPointStepV2)=>{
  if(!("prepareRequest" in step)||step.prepareRequest.type!=="spiral_curve")throw Error("Expected native spiral wire");
  return step.prepareRequest;
};
const start=(name:"Helix"|"Spiral",raw="",plane=WORLD_TOP_CPLANE)=>
  exactPointDefinitionV2(name)!.start(raw,{id:"draft",plane,units:"mm"})!;
const prepared=(id:string)=>({id,type:"nurbs_curve",degree:5,closed:false,knots:[0,0,0,0,0,0,1,1,1,1,1,1],
  controls:[[2,0,0,1],[2,1,1,1],[2,2,2,1],[1,3,3,1],[0,4,4,1],[-2,3,5,1]]});

it("orients Helix by an arbitrary axis and derives turns from pitch without losing numeric diameter or Undo",()=>{
  const height=draft(start("Helix").step({kind:"text",text:"w1000,2000,3000"}));
  expect(height.step({kind:"point",point:[1,2,3]})).toHaveProperty("error");
  const radius=draft(height.step({kind:"point",point:[4,6,3]}));
  const prompt=draft(radius.step({kind:"text",text:"Pitch"}));
  const pitch=draft(prompt.step({kind:"text",text:"2m"}));
  const reverse=draft(pitch.step({kind:"text",text:"ReverseTwist=Yes"}));
  expect(reverse.preview!([1,2,5])?.dimensionLabel).toContain("2.5 turns · Approx. NURBS");
  const result=wire(reverse.step({kind:"text",text:"Diameter=4000",cursor:[1,2,6]}));
  expect(result).toMatchObject({bodyId:"draft",radiusStart:2,radiusEnd:2,height:5,turns:2.5,tolerance:1e-6});
  expect(result.frame).toMatchObject({origin:{x:1,y:2,z:3},x_axis:{x:0,y:0,z:1}});
  expect(result.frame.normal.x).toBeCloseTo(.6);expect(result.frame.normal.y).toBeCloseTo(.8);
  expect(result.frame.y_axis.x).toBeCloseTo(.8);expect(result.frame.y_axis.y).toBeCloseTo(-.6);
  expect(draft(reverse.step({kind:"text",text:"U"})).points).toEqual([[1,2,3]]);
  const tolerance=draft(draft(reverse.step({kind:"text",text:"Tolerance"})).step({kind:"text",text:"0.01mm"}));
  expect(wire(tolerance.step({kind:"text",text:"2m"})).tolerance).toBe(1e-5);
});

it("honors Vertical in a non-Top pane and keeps Turns fixed as pitch adjusts",()=>{
  const base=draft(start("Helix","_Vertical Turns=1.25",WORLD_FRONT_CPLANE).step({kind:"point",point:[1,2,3]}));
  expect(base.pickConstraint).toMatchObject({kind:"surface-distance",basePoint:[1,2,3],axis:[0,-1,0]});
  const radius=draft(base.step({kind:"text",text:"2500",cursor:[1,1,3]}));
  expect(radius.points).toEqual([[1,2,3],[1,-.5,3]]);
  expect(radius.options?.Pitch).toBe("2000 mm");
  expect(wire(radius.step({kind:"point",point:[3,2,3]}))).toMatchObject({height:2.5,turns:-1.25,radiusStart:2,radiusEnd:2});
});

it.each(["Helix","Spiral"] as const)("toggles and reselects the bare %s diameter option without changing the axis",name=>{
  const first:[number,number,number]=[1,2,3],end:[number,number,number]=[4,6,3],atRadius:[number,number,number]=[1,2,7];
  const initial=start(name,name==="Spiral"?"_Flat=No":"");
  const firstPick=draft(initial.step({kind:"text",text:"w1m,2m,3m"}));
  const ring=draft(firstPick.step({kind:"text",text:"r3m,4m,0"}));
  const diameter=draft(ring.step({kind:"text",text:"Diameter"}));
  expect(diameter.options?.Diameter).toBe("Yes");
  const radius=draft(diameter.step({kind:"text",text:"_Diameter"}));
  expect(radius.options?.Diameter).toBe("No");
  expect(radius.points).toEqual([first,end]);
  const undo=draft(radius.step({kind:"text",text:"U"}));
  const reselect=draft(undo.step({kind:"point",point:end}));
  expect(reselect.options?.Diameter).toBe("No");
  expect(draft(diameter.step({kind:"text",text:"Radius"})).options?.Diameter).toBe("No");
  expect(draft(reselect.step({kind:"text",text:"Diameter=Yes"})).options?.Diameter).toBe("Yes");

  const numeric=reselect.step({kind:"text",text:"4000",cursor:atRadius});
  if(name==="Helix"){
    const ghost=reselect.preview!(atRadius)!.curves[0].points;
    expect(ghost[0]).toEqual({x:1,y:2,z:7});
    expect(wire(numeric)).toMatchObject({radiusStart:4,radiusEnd:4,height:5});
    expect(wire(numeric)).toEqual(wire(reselect.step({kind:"point",point:atRadius})));
  }else{
    const endDiameter=draft(draft(numeric).step({kind:"text",text:"_Diameter"}));
    const atDiameter:[number,number,number]=[4,6,9];
    const ghost=endDiameter.preview!(atDiameter)!.curves[0].points;
    expect(ghost[0]).toEqual({x:1,y:2,z:7});
    expect(ghost[ghost.length-1]).toEqual({x:4,y:6,z:6});
    const native=wire(endDiameter.step({kind:"text",text:"6000",cursor:atDiameter}));
    expect(native).toMatchObject({radiusStart:4,radiusEnd:3,height:5});
    expect(native).toEqual(wire(endDiameter.step({kind:"point",point:atDiameter})));
  }
});

it.each(["Helix","SpiralCrv"])("keeps %s live settings after Undo and recaptures the Front CPlane",async command=>{
  const {spec,rawArgs}=resolveSketchCommandInput(command,false,false,{}, {authority:"exactV2"})!;
  const lease={documentId:"doc",revision:7};
  const prepareSurfaceFeature=vi.fn(async (_lease:ExactAuthoringLeaseV2,feature:ExactSurfaceFeatureV2)=>({
    kind:"prepared",command:prepared(feature.bodyId),
  }));
  const execute=vi.fn(async()=>({kind:"published"})),owner={controller:{prepareSurfaceFeature,execute}};
  const session:{current:InteractiveSessionState|null}={current:null};
  let pane:CameraPreset="top";
  startExactPointCommandV2(exactPointDefinitionV2(spec.name)!,{
    name:spec.name,raw:rawArgs,context:{id:"rebase",plane:WORLD_TOP_CPLANE,units:"mm"},
    operation:{active:()=>owner,current:()=>lease} as never,eligible:()=>true,current:()=>true,
    session:()=>session.current,setSession:next=>{session.current=next;},readPane:()=>pane,log:vi.fn(),
  });
  const input=()=>session.current!.exactCurveConstruction!;
  const pick=(p:[number,number,number])=>input().point(p,{session:session.current!,pane,generation:0});
  pick([0,0,0]);
  for(const option of ["Vertical=Yes","Pitch=2m","ReverseTwist=Yes","Diameter=Yes","Tolerance=0.01mm","Undo"])input().text(option);
  expect(session.current!.pickedPoints).toEqual([]);
  pane="front";
  pick([4,8,1]);
  expect(session.current!.options).toMatchObject({Vertical:"Yes",Mode:"Pitch",Pitch:"2000 mm",ReverseTwist:"Yes",Diameter:"Yes",Tolerance:"0.01 mm",
    ...(spec.name==="Spiral"?{Flat:"No"}:{})});
  expect(session.current!.pickConstraint).toMatchObject({kind:"surface-distance",basePoint:[4,8,1],axis:[0,-1,0]});
  input().text("4m",[4,7,1]);
  expect(session.current!.pickedPoints).toEqual([[4,8,1],[4,4,1]]);
  input().text("4m",[6,8,1]);
  if(spec.name==="Spiral"){
    expect(prepareSurfaceFeature).not.toHaveBeenCalled();
    input().text("0");
  }
  await vi.waitFor(()=>expect(session.current).toBeNull());
  expect(prepareSurfaceFeature).toHaveBeenCalledTimes(1);
  expect(prepareSurfaceFeature.mock.calls[0][1]).toMatchObject({type:"spiral_curve",bodyId:"rebase",height:4,turns:2,
    radiusStart:2,radiusEnd:spec.name==="Spiral"?0:2,tolerance:1e-5,frame:{origin:{x:4,y:8,z:1},normal:{y:-1}}});
  expect(execute.mock.calls).toEqual([[lease,prepared("rebase")]]);
});

it("retains 1024 genuine revolutions in the hover ghost",()=>{
  const base=draft(start("Helix","Turns=1024 Tolerance=0.01mm").step({kind:"point",point:[0,0,0]}));
  const radius=draft(base.step({kind:"point",point:[0,0,.01]}));
  const points=radius.preview!([.001,0,0])!.curves[0].points;
  expect(points.some(p=>p.y>.0009)).toBe(true);expect(points.some(p=>p.y<-.0009)).toBe(true);
  const winding=points.slice(1).reduce((angle,b,i)=>{
    const a=points[i];return angle+Math.atan2(a.x*b.y-a.y*b.x,a.x*b.x+a.y*b.y);
  },0);
  expect(winding/(2*Math.PI)).toBeCloseTo(-1024,8);
  expect(points[points.length-1].z).toBe(.01);
  expect(wire(radius.step({kind:"point",point:[.001,0,0]}))).toMatchObject({turns:-1024,tolerance:1e-5});
});

it("retains guides and the native request when the winding exceeds display resolution",()=>{
  const base=draft(start("Helix","Turns=8193 Tolerance=1m").step({kind:"point",point:[0,0,0]}));
  const radius=draft(base.step({kind:"point",point:[0,0,.01]}));
  const ghost=radius.preview!([.001,0,0])!;
  expect(ghost.curves).toEqual([]);expect(ghost.guideLines).toHaveLength(2);
  expect(ghost.dimensionLabel).toContain("Guide preview only");
  expect(wire(radius.step({kind:"point",point:[.001,0,0]}))).toMatchObject({turns:-8193,tolerance:1});
});

it("draws a Flat spiral on the captured oblique pane starting with a zero radius and typed phase",()=>{
  const center=draft(start("Spiral","_Flat Turns=2.5 ReverseTwist=Yes",WORLD_FRONT_CPLANE).step({kind:"point",point:[1,4,2]}));
  expect(center.preview!([3,4,2])?.curves).toEqual([]);
  const first=draft(center.step({kind:"text",text:"0",cursor:[1,9,3]}));
  expect(first.points).toEqual([[1,4,2],[1,4,2]]);
  expect(first.step({kind:"point",point:[1,4,2]})).toHaveProperty("error");
  const ghost=first.preview!([4,8,2])!,points=ghost.curves[0].points;
  expect(points.every(p=>p.y===4)).toBe(true);expect(points[points.length-1].z).toBeCloseTo(-1,10);
  expect(ghost.dimensionLabel).toContain("Approx. NURBS");
  expect(wire(first.step({kind:"text",text:"3m"}))).toMatchObject({height:0,radiusStart:0,radiusEnd:3,turns:2.5,
    frame:{origin:{x:1,y:4,z:2},x_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}}});
  expect(draft(first.step({kind:"text",text:"Undo"})).points).toEqual([[1,4,2]]);
});

it("uses flat pitch as radial travel per turn and supports a spatial spiral ending on its axis",()=>{
  const planar=draft(draft(start("Spiral","Pitch=1m").step({kind:"point",point:[0,0,0]})).step({kind:"point",point:[1,0,0]}));
  expect(wire(planar.step({kind:"point",point:[3,0,0]}))).toMatchObject({height:0,turns:-2,radiusStart:1,radiusEnd:3});
  const center=draft(start("Spiral","Flat=No Turns=2").step({kind:"point",point:[0,0,0]}));
  const axis=draft(center.step({kind:"point",point:[0,0,5]}));
  const radial=draft(axis.step({kind:"point",point:[2,0,0]}));
  expect(wire(radial.step({kind:"point",point:[0,0,5]}))).toMatchObject({height:5,turns:-2,radiusStart:2,radiusEnd:0});
});

it.each(["Helix","SpiralCrv"])("routes %s via the native draft and writes once after valid preparation",async name=>{
  const lease={documentId:"doc",revision:4};
  const prepareSurfaceFeature=vi.fn(async (_l:ExactAuthoringLeaseV2,feature:ExactSurfaceFeatureV2)=>{
    const command=prepared(feature.bodyId);
    expect(matchesSurfacePreparationV2(feature,command)).toBe(true);
    return {kind:"prepared",command};
  });
  const execute=vi.fn(async()=>({kind:"published"})),owner={controller:{prepareSurfaceFeature,execute}};
  const exactV2={active:()=>owner,current:()=>lease,locked:()=>true};
  const interactiveSessionRef:{current:InteractiveSessionState|null}={current:null};
  const cancel=vi.fn(),executeParsedBody=vi.fn(),setActivePrompt=vi.fn();
  const raw={rhinoOptionsRef:{current:{units:"m",customAliases:{},appearance:{language:"en"}}},setActivePrompt,
    setLastCommand:vi.fn(),lastExecutedRef:{current:null},log:vi.fn(),exactV2,exactEligible:()=>false} as unknown as ResolveRawCatalogCommandPorts;
  const dispatch={...raw,cplaneRef:{current:WORLD_TOP_CPLANE},documentStore:{session:{},revision:4},
    primitiveGate:{reset:vi.fn()},featurePicker:{cancel},solidTool:{cancel},exactSurface:{cancel},exactCurveEdit:{cancel},
    interactiveSessionRef,setArraySession:(value:InteractiveSessionState|null)=>{interactiveSessionRef.current=value;},
    lineLayerReady:()=>true,executeParsedBody} as unknown as RunParsedCommandV2Ports;
  await resolveRawCatalogCommand(raw,name,false,parsed=>runParsedCommandV2(dispatch,parsed));
  expect(setActivePrompt).not.toHaveBeenCalled();expect(executeParsedBody).not.toHaveBeenCalled();
  const input=()=>interactiveSessionRef.current!.exactCurveConstruction!;
  input().point([0,0,0]);input().point(name==="Helix"?[0,0,5]:[2,0,0]);
  expect(prepareSurfaceFeature).not.toHaveBeenCalled();expect(execute).not.toHaveBeenCalled();
  input().point([4,0,0]);
  await vi.waitFor(()=>expect(interactiveSessionRef.current).toBeNull());
  const request=prepareSurfaceFeature.mock.calls[0][1];
  expect(request).toMatchObject({type:"spiral_curve",radiusStart:name==="Helix"?4:2,radiusEnd:4});
  expect(prepareSurfaceFeature).toHaveBeenCalledOnce();
  expect(execute.mock.calls).toEqual([[lease,prepared(request.bodyId)]]);
});

it("matches native quintic outputs without accepting wrong IDs, malformed knot vectors or rational impostors",()=>{
  const feature={type:"spiral_curve",bodyId:"draft"},command=prepared("draft");
  expect(matchesSurfacePreparationV2(feature,command)).toBe(true);
  for(const wrong of [{...command,id:"other"},{...command,degree:3},{...command,closed:true},
    {...command,knots:command.knots.slice(1)},{...command,knots:[0,0,0,0,0,0,1,1,.5,1,1,1]},
    {...command,controls:command.controls.slice(1)},{...command,controls:command.controls.map(([x,y,z])=>[x,y,z,.5])}])
    expect(matchesSurfacePreparationV2(feature,wrong)).toBe(false);
});
