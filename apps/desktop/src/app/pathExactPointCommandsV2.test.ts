import {describe,expect,it} from "vitest";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import {findCommandSpec} from "../rhino/commands";
import type {ExactPointDraftV2,ExactPointInputV2} from "./exactPointCommandV2";
import {pathExactPointCommandsV2 as commands} from "./pathExactPointCommandsV2";
import {exactPointDefinitionV2,keepsExplicitExactCurveV2} from "./exactPointCatalogV2";
import {prepareExactCurveV2} from "./exactCurveV2";
import {exactFrameFromCPlaneV2} from "./exactAppSessionV2";

const context={id:"drawn",plane:WORLD_TOP_CPLANE,units:"mm"} as const;
const advance=(draft:ExactPointDraftV2,input:ExactPointInputV2):ExactPointDraftV2=>{
  const next=draft.step(input);
  if (!("step" in next)) throw Error(JSON.stringify(next));
  return next;
};
describe("exact Rhino curve point commands",()=>{
  it("keeps Curve distinct from the interpolation command and alias",()=>{
    expect(findCommandSpec("Curve")?.name).toBe("Curve");
    expect(findCommandSpec("Crv")?.name).toBe("Curve");
    expect(findCommandSpec("InterpCurve")?.name).toBe("InterpCrv");
  });
  it("keeps every polyline point pending; Escape can discard a draft; Undo removes the last point",()=>{
    const init=commands.Polyline.start("",context)!;
    const a=advance(init,{kind:"point",point:[0,0,0]});
    const b=advance(a,{kind:"point",point:[1,0,0]});
    const c=advance(b,{kind:"point",point:[1,1,0]});
    expect(c.preview?.([2,2,0])?.guideLines).toEqual([
      {from:[0,0,0],to:[1,0,0],dashed:false},
      {from:[1,0,0],to:[1,1,0],dashed:false},
      {from:[1,1,0],to:[2,2,0],dashed:true},
    ]);
    expect(c.step({kind:"text",text:"_Close"})).toMatchObject({command:{type:"polyline",closed:true}});
    const back=advance(c,{kind:"text",text:"u"});
    expect(back.step({kind:"finish"})).toEqual({command:{type:"polyline",id:"drawn",
      points:[{x:0,y:0,z:0},{x:1,y:0,z:0}],closed:false}});
    expect(init.points).toEqual([]);
  });
  it("takes CPlane points, relative offsets, world coordinates and a model-length aimed at the current cursor",()=>{
    const init=commands.Polyline.start("_Mode=Line",{...context,plane:WORLD_FRONT_CPLANE})!;
    const a=advance(init,{kind:"text",text:"1000,2000"});
    const b=advance(a,{kind:"text",text:"r500,0,0"});
    const c=advance(b,{kind:"text",text:"w1500,1000,2000"});
    const d=advance(c,{kind:"text",text:"Length=1m",cursor:[1.5,4,2]});
    expect(d.points).toEqual([[1,0,2],[1.5,0,2],[1.5,1,2],[1.5,2,2]]);
    expect(commands.Polyline.start("_Mode=Arc",context)).toBeUndefined();
  });
  it("never confuses clicked control points with authored interpolation points",()=>{
    const points=[[0,0,0],[1,1,0],[2,1,0],[3,0,0]] as const;
    for (const [name,mode] of [["Curve","controls"],["InterpCrv","interpolate"]] as const) {
      const draft=points.reduce((draft,[x,y,z])=>advance(draft,{kind:"point",point:[x,y,z]}),commands[name].start("",context)!);
      expect(draft.step({kind:"finish"})).toEqual({prepareRequest:{type:"curve_points",bodyId:"drawn",
        points:points.map(([x,y,z])=>({x,y,z})),closed:false,mode}});
    }
    expect(commands.InterpCrv.start("Degree=2",context)).toBeUndefined();
    expect(commands.Curve.start("Degree=2",context)?.canFinish).toBe(false);
  });
});

it("NurbsCurve bare is an actual control point command, while a named weighted spline keeps the explicit native grammar",()=>{
  const explicit="Degree=2 Knots=0,0,0,1,1,1 Controls=0,0,0,1|1000,1000,0,2|2000,0,0,1";
  const start=exactPointDefinitionV2("NurbsCurve")?.start("",context);expect(start).toBeDefined();expect(start!.prompt).toContain("control point");
  expect(keepsExplicitExactCurveV2("NurbsCurve",explicit)).toBe(true);
  expect(keepsExplicitExactCurveV2("NurbsCurve"," ")).toBe(false);
  let draft=start!;for(const point of [[0,0,0],[1,1,0],[2,1,0],[3,0,0]] as const)draft=advance(draft,{kind:"point",point:[...point]});
  expect(draft.preview?.([4,1,0])?.guideLines).toHaveLength(4);
  expect(draft.step({kind:"finish"})).toEqual({prepareRequest:{type:"curve_points",bodyId:"drawn",points:[{x:0,y:0,z:0},{x:1,y:1,z:0},{x:2,y:1,z:0},{x:3,y:0,z:0}],mode:"controls",closed:false}});
  expect(prepareExactCurveV2("NurbsCurve",explicit,"mm","weighted",exactFrameFromCPlaneV2(WORLD_TOP_CPLANE))).toMatchObject({type:"nurbs_curve",degree:2,controls:[[0,0,0,1],[1,1,0,2],[2,0,0,1]]});
});

it("finishes a short control curve at its preview degree and grows to the requested degree",()=>{
  const pts=[[0,0,0],[2,4,0],[4,0,0],[6,0,0],[8,0,0]] as const;
  let draft=commands.Curve.start("Degree=4",context)!;
  for(let i=0;i<pts.length;i++){
    const point=[...pts[i]] as [number,number,number];
    const preview=draft.preview?.(point)?.curves[0]?.points;
    draft=advance(draft,{kind:"point",point});
    if(i===0)continue;
    expect(draft.canFinish).toBe(true);
    expect(draft.acceptedPreview?.()?.curves[0]?.points).toEqual(preview);
    expect(draft.step({kind:"finish"})).toMatchObject({prepareRequest:{degree:i,closed:false,mode:"controls"}});
    if(i===1)expect(preview?.[32]).toEqual({x:1,y:2,z:0});
    if(i===4)expect(preview?.[16]).toEqual({x:2,y:1.6875,z:0});
  }
  const back=advance(draft,{kind:"text",text:"U"});
  expect(back.step({kind:"finish"})).toMatchObject({prepareRequest:{degree:3}});
  expect(back.step({kind:"text",text:"Close"})).toMatchObject({prepareRequest:{degree:3,closed:true}});
  const a=advance(commands.InterpCrv.start("Degree=3",context)!,{kind:"point",point:[0,0,0]});
  expect(advance(a,{kind:"point",point:[2,4,0]}).step({kind:"finish"}))
    .toMatchObject({prepareRequest:{mode:"interpolate",degree:3}});
});

it("keeps PersistentClose in preview and commit as points change, including Undo and a repeated seam",()=>{
  const start=commands.Curve.start("_PersistentClose _Degree=4",context)!;
  const a=advance(start,{kind:"point",point:[1,2,3]});
  const b=advance(a,{kind:"point",point:[3,5,7]});
  expect(b.canFinish).toBe(true);expect(b.options?.PersistentClose).toBe("Yes");
  const line=b.acceptedPreview?.()?.curves[0];
  expect(line?.closed).toBe(true);
  expect(line?.points[0]).toEqual({x:1,y:2,z:3});
  expect(line?.points[32]).toEqual({x:3,y:5,z:7});
  expect(line?.points[64]).toEqual(line?.points[0]);
  expect(b.step({kind:"finish"})).toMatchObject({prepareRequest:{closed:true,mode:"controls",degree:1}});
  const ghost=b.preview?.([4,1,9])?.curves[0];
  const c=advance(b,{kind:"point",point:[4,1,9]});
  expect(c.acceptedPreview?.()?.curves[0]).toEqual(ghost);
  expect(c.step({kind:"text",text:"Close"})).toMatchObject({prepareRequest:{closed:true,degree:2}});
  const back=advance(advance(c,{kind:"text",text:"Degree=5"}),{kind:"text",text:"U"});
  expect(back.acceptedPreview?.()?.curves[0]).toEqual(line);
  const opened=advance(c,{kind:"text",text:"PersistentClose=No"});
  expect(opened.step({kind:"finish"})).toMatchObject({prepareRequest:{closed:false,degree:2}});
  const seam=advance(advance(opened,{kind:"text",text:"_P"}),{kind:"point",point:[1,2,3]});
  expect(seam.acceptedPreview?.()?.curves[0]).toEqual(ghost);
  expect(seam.step({kind:"finish"})).toMatchObject({prepareRequest:{closed:true,degree:2,points:[
    {x:1,y:2,z:3},{x:3,y:5,z:7},{x:4,y:1,z:9}]}});
});


it("Polyline PersistentClose keeps the real closing edge through mouse, typed length, Undo and repeated seam",()=>{
  const a:[number,number,number]=[0,0,2],b:[number,number,number]=[4,0,2],c:[number,number,number]=[4,3,2];
  const init=commands.Polyline.start("_Mode=Line _PersistentClose=Yes",{...context,units:"m"})!;
  expect(init.options?.PersistentClose).toBe("Yes");
  const two=advance(advance(init,{kind:"point",point:a}),{kind:"text",text:"r4,0"});
  expect(two.canFinish).toBe(false);
  expect(two.acceptedPreview?.()?.guideLines).toEqual([{from:a,to:b,dashed:false}]);
  expect(two.preview?.(c)?.guideLines).toEqual([
    {from:a,to:b,dashed:false},{from:b,to:c,dashed:true},{from:c,to:a,dashed:true},
  ]);
  const triangle=advance(two,{kind:"text",text:"Length=3m",cursor:c});
  const simple=[{x:0,y:0,z:2},{x:4,y:0,z:2},{x:4,y:3,z:2}];
  const command={type:"polyline",id:"drawn",points:simple,closed:true};
  expect(triangle.canFinish).toBe(true);
  expect(triangle.acceptedPreview?.()?.guideLines).toEqual([
    {from:a,to:b,dashed:false},{from:b,to:c,dashed:false},{from:c,to:a,dashed:true},
  ]);
  expect(triangle.step({kind:"finish"})).toEqual({command});
  const back=advance(triangle,{kind:"text",text:"_U"});
  expect(back.points).toEqual(two.points);
  expect(back.options?.PersistentClose).toBe("Yes");
  expect(back.canFinish).toBe(false);
  const seam=advance(triangle,{kind:"point",point:a});
  expect(seam.acceptedPreview?.()?.guideLines).toEqual([
    {from:a,to:b,dashed:false},{from:b,to:c,dashed:false},{from:c,to:a,dashed:false},
  ]);
  expect(seam.step({kind:"finish"})).toEqual({command});
  const open=advance(triangle,{kind:"text",text:"_PersistentClose=No"});
  expect(open.acceptedPreview?.()?.guideLines).toHaveLength(2);
  expect(open.step({kind:"finish"})).toEqual({command:{...command,closed:false}});
  expect(open.step({kind:"text",text:"_C"})).toEqual({command});
  expect(advance(open,{kind:"text",text:"_P"}).options?.PersistentClose).toBe("Yes");
});


it("InterpCrv PersistentClose needs four through-points and shares exact Enter and C",()=>{
  const points=[[0,0,0],[5,0,1],[4,4,2],[0,3,0]] as const;
  let draft=commands.InterpCrv.start("_PersistentClose _Degree=3",context)!;
  for(const [x,y,z] of points.slice(0,3))draft=advance(draft,{kind:"point",point:[x,y,z]});
  expect(draft.canFinish).toBe(false);
  expect(draft.step({kind:"finish"})).toHaveProperty("error");
  const closed=advance(draft,{kind:"text",text:"w0,3000,0"});
  expect(closed.canFinish).toBe(true);
  const prepared={prepareRequest:{type:"curve_points",bodyId:"drawn",mode:"interpolate",degree:3,closed:true,
    points:points.map(([x,y,z])=>({x,y,z}))}};
  expect(closed.step({kind:"finish"})).toEqual(prepared);
  expect(closed.step({kind:"text",text:"_C"})).toEqual(prepared);
  const back=advance(closed,{kind:"text",text:"_U"});
  expect(back.points).toEqual(draft.points);
  expect(back.options?.PersistentClose).toBe("Yes");
  const open=advance(closed,{kind:"text",text:"PersistentClose=No"});
  expect(open.step({kind:"finish"})).toEqual({prepareRequest:{...prepared.prepareRequest,closed:false}});
  const seam=advance(advance(open,{kind:"text",text:"_P"}),{kind:"point",point:[0,0,0]});
  expect(seam.step({kind:"finish"})).toEqual(prepared);
});

it("routes open InterpCrv knot styles and relative direction options to the canonical creation request",()=>{
  const raw="_Knots=SqrtChrd _StartTangent=0, 1000, 0 _EndTangent=w0,0,-1000 Degree=3";
  const plane={...WORLD_FRONT_CPLANE,origin:[1e8,-2e8,3e8] as [number,number,number]};
  expect(keepsExplicitExactCurveV2("InterpCrv",raw)).toBe(false);
  let draft=exactPointDefinitionV2("InterpCrv")!.start(raw,{...context,plane})!;
  expect(draft.options).toMatchObject({Knots:"SqrtChrd",StartTangent:"Direction",EndTangent:"Direction"});
  for(const point of [[0,0,0],[4,0,1],[4,3,1]] as const)
    draft=advance(draft,{kind:"point",point:[...point]});
  const back=advance(draft,{kind:"text",text:"Undo"});
  expect(back.step({kind:"finish"})).toEqual({prepareRequest:{type:"open_interp_curve",bodyId:"drawn",knotStyle:"sqrt_chord",startTangent:{type:"direction",vector:{x:0,y:0,z:1}},
    endTangent:{type:"direction",vector:{x:0,y:0,z:-1}},points:[{x:0,y:0,z:0},{x:4,y:0,z:1}]}});
  expect(back.step({kind:"text",text:"StartTangent=0,0,0"})).toHaveProperty("error");
});

it("lets Rhino option chips change an open draft without clearing its points, and keeps ordinary Close",()=>{
  let draft=commands.InterpCrv.start("",context)!;
  for(const point of [[0,0,0],[5,0,1],[4,4,2],[0,3,0]] as const)
    draft=advance(draft,{kind:"point",point:[...point]});
  const uniform=advance(draft,{kind:"text",text:"Knots"});
  const chord=advance(uniform,{kind:"text",text:"Knots"});
  const sqrt=advance(chord,{kind:"text",text:"Knots"});
  const tangents=advance(advance(sqrt,{kind:"text",text:"StartTangent"}),{kind:"text",text:"EndTangent=Chord"});
  expect(tangents.points).toEqual(draft.points);
  expect(tangents.options).toMatchObject({Knots:"SqrtChrd",StartTangent:"Chord",EndTangent:"Chord"});
  expect(tangents.step({kind:"finish"})).toMatchObject({prepareRequest:{knotStyle:"sqrt_chord",
    startTangent:{type:"chord"},endTangent:{type:"chord"}}});
  expect(tangents.step({kind:"text",text:"Close"})).toHaveProperty("error",expect.stringContaining("Knots=Default"));
  const reset=advance(advance(advance(tangents,{kind:"text",text:"Knots"}),
    {kind:"text",text:"StartTangent"}),{kind:"text",text:"EndTangent=None"});
  expect(reset.options).toMatchObject({Knots:"Default",StartTangent:"None",EndTangent:"None"});
  expect(reset.step({kind:"text",text:"Close"})).toEqual(draft.step({kind:"text",text:"Close"}));
});
