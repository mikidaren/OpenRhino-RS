import {expect,it,vi} from "vitest";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState} from "../types/blueprint";
import {startExactPointCommandV2} from "./exactPointCommandV2";
import {pathExactPointCommandsV2} from "./pathExactPointCommandsV2";
import type {Pt} from "./types";

const sample=vi.hoisted(()=>vi.fn((raw:string)=>{
  const {points}=JSON.parse(raw);
  return JSON.stringify({ok:true,points:[...Array(64).fill(points[0]),points.at(-1)]});
}));
vi.mock("tomo-body-wasm",()=>({default:async()=>{},preview_point_curve_v2:sample}));

const xyz=([x,y,z]:Pt)=>({x,y,z});
const picked:Pt[]=[[0,0,0],[4,0,0],[4,3,0]];
const aimed:Pt=[1.5,4,0];
function drawing(raw=""){
  sample.mockClear();
  let session:InteractiveSessionState|null=null;
  const lease={documentId:"doc",revision:1};
  const prepare=vi.fn(async()=>({kind:"prepared",command:{type:"nurbs_curve",id:"curve"}}));
  const execute=vi.fn(async()=>({kind:"published"}));
  const owner={controller:{prepareSurfaceFeature:prepare,execute}};
  startExactPointCommandV2(pathExactPointCommandsV2.InterpCrv,{
    name:"InterpCrv",raw,context:{id:"curve",plane:WORLD_TOP_CPLANE,units:"m"},
    operation:{current:()=>lease,active:()=>owner} as never,session:()=>session,setSession:next=>{session=next;},
    current:()=>true,eligible:()=>true,log:vi.fn(),
  });
  const mode=()=>session!;
  const tool=()=>mode().exactCurveConstruction!;
  for(const point of picked)tool().point(point);
  const endpoint=()=>{const points=tool().preview(aimed)?.curves[0]?.points;return points?points[points.length-1]:undefined;};
  const requests=()=>sample.mock.calls.map(([raw])=>JSON.parse(raw));
  return {mode,tool,endpoint,requests,prepare,execute,lease};
}

it.each([
  ["Knots=Uniform",{knotStyle:"uniform"}],
  ["Knots=SqrtChrd",{knotStyle:"sqrt_chord"}],
  ["StartTangent=Chord",{startTangent:{type:"chord"}}],
] as const)("refits the live InterpCrv preview at the same cursor after %s",async(option,fit)=>{
  const f=drawing(),previous=f.tool();
  previous.hover?.(aimed);
  await vi.waitFor(()=>expect(f.requests()).toHaveLength(1));
  expect(f.endpoint()).toEqual(xyz(aimed));
  previous.text(option,aimed);
  await vi.waitFor(()=>expect(f.endpoint()).toEqual(xyz(aimed)));
  expect(f.requests().slice(1)).toEqual([
    {mode:"interpolate",closed:false,points:picked.map(xyz),...fit},
    {mode:"interpolate",closed:false,points:[...picked,aimed].map(xyz),...fit},
  ]);
  expect(previous.preview(aimed)).toBeNull();
  expect(f.mode().pickedPoints).toEqual(picked);
  expect(f.prepare).not.toHaveBeenCalled();
  expect(f.execute).not.toHaveBeenCalled();
  f.tool().finish?.();
  await vi.waitFor(()=>expect(f.mode()).toBeNull());
  expect(f.prepare).toHaveBeenCalledOnce();
  expect(f.prepare).toHaveBeenCalledWith(f.lease,{type:"open_interp_curve",bodyId:"curve",points:picked.map(xyz),...fit});
  expect(f.execute).toHaveBeenCalledOnce();
});

it("does not restore a stale InterpCrv ray after the pointer leaves, even with its old coordinates in the input",async()=>{
  const f=drawing(),previous=f.tool();
  previous.hover?.(aimed);
  await vi.waitFor(()=>expect(f.requests()).toHaveLength(1));
  previous.hoverInvalid?.();
  previous.text("Knots=Chord",aimed);
  await vi.waitFor(()=>expect(f.endpoint()).toEqual(xyz(picked[2]!)));
  expect(f.requests().slice(1)).toEqual([
    {mode:"interpolate",closed:false,points:picked.map(xyz),knotStyle:"chord"},
  ]);
  expect(f.tool().preview(aimed)?.guideLines).toHaveLength(2);
  expect(f.execute).not.toHaveBeenCalled();
});

it.each([["", "Undo"], ["Knots=Chord", "u"]])("keeps an invalid InterpCrv ray invalid when undoing a pick (%s)",async(raw,undo)=>{
  const f=drawing(raw),previous=f.tool();
  previous.hover?.(aimed);
  await vi.waitFor(()=>expect(f.endpoint()).toEqual(xyz(aimed)));
  previous.hoverInvalid?.();
  previous.text(undo);
  expect(f.mode().pickedPoints).toEqual(picked.slice(0,2));
  expect(f.tool().preview(aimed)?.guideLines).toEqual([{from:picked[0],to:picked[1],dashed:true}]);
  await vi.waitFor(()=>expect(f.endpoint()).toEqual(xyz(picked[1]!)));
  f.tool().hover?.(aimed);
  await vi.waitFor(()=>expect(f.endpoint()).toEqual(xyz(aimed)));
  expect(f.tool().preview(aimed)?.guideLines).toHaveLength(2);
  expect(f.prepare).not.toHaveBeenCalled();
  expect(f.execute).not.toHaveBeenCalled();
});
