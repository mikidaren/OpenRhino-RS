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
