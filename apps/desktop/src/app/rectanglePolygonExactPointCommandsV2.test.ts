import { expect, it } from "vitest";
import { rectanglePolygonExactPointCommandsV2 as commands } from "./rectanglePolygonExactPointCommandsV2";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "../viewport/cplane";
import type { ExactPointDefinitionV2 } from "./exactPointCommandV2";

const ctx={id:"curve-proof",plane:WORLD_TOP_CPLANE,units:"m" as const};
const phase=(result: ReturnType<ExactPointDefinitionV2["start"]> | ReturnType<NonNullable<ReturnType<ExactPointDefinitionV2["start"]>>["step"]>)=>{
  if(!result||!("step" in result))throw Error(JSON.stringify(result));
  return result;
};
const pick=(d:ReturnType<typeof phase>,point:[number,number,number])=>d.step({kind:"point",point});
const text=(d:ReturnType<typeof phase>,text:string)=>d.step({kind:"text",text});
const file=(result: ReturnType<ReturnType<typeof phase>["step"]>)=>{
  if(!("command" in result))throw Error(JSON.stringify(result));
  return result.command;
};
const points=(...p:number[][])=>p.map(([x,y,z])=>({x,y,z}));
it("uses opposite corners, shows the same closed preview and projects Shift to a square", ()=>{
  const first=phase(commands.Rectangle.start("",ctx)),draft=phase(pick(first,[3,4,0]));
  const corner=draft.constrainPoint!([7,6,0],true);
  expect(corner).toEqual([7,8,0]);
  const expected=points([3,4,0],[7,4,0],[7,8,0],[3,8,0]);
  expect(draft.preview!(corner)?.curves[0]?.points).toEqual(expected);
  expect(file(pick(draft,corner))).toEqual({type:"polyline",id:"curve-proof",closed:true,points:expected});
});
it("uses Center and signs on a non-XY CPlane", ()=>{
  const first=phase(commands.Rectangle.start("_Center",{...ctx,plane:WORLD_FRONT_CPLANE}));
  const draft=phase(pick(first,[4,12,5]));
  expect(file(pick(draft,[2,12,8])).points).toEqual(points([2,12,2],[6,12,2],[6,12,8],[2,12,8]));
});
it("requires the third point and derives width perpendicular to the first edge", ()=>{
  const first=phase(commands.Rectangle.start("_3Point",ctx));
  const second=phase(pick(first,[2,2,0])), third=phase(pick(second,[4,4,0]));
  expect(second.preview!([4,4,0])?.guideLines).toHaveLength(1);
  expect(pick(third,[5,5,0])).toHaveProperty("error");
  const result = file(pick(third,[2,6,0]));
  expect(result.points).toEqual(points([2,2,0],[4,4,0],[2,6,0],[0,4,0]));
});
it("honors document units and two numeric dimensions after picking the anchor", ()=>{
  const first=phase(commands.Rectangle.start("",{...ctx,units:"mm"}));
  const draft=phase(pick(first,[2,4,0]));
  expect(file(text(draft,"Width=1000 Height=2m")).points).toEqual(points([2,4,0],[3,4,0],[3,6,0],[2,6,0]));
  expect(text(draft,"Width=0 Height=2m")).toHaveProperty("error");
});
it("prompts for Polygon sides before center, and authors the picked-phase radius", ()=>{
  const sides=phase(commands.Polygon.start("",ctx));
  expect(pick(sides,[0,0,0])).toHaveProperty("error");
  expect(text(sides,"4.5")).toHaveProperty("error");
  const center=phase(text(sides,"4")), vertex=phase(pick(center,[1,2,0]));
  const result=file(text(vertex,"Radius=2m"));
  const corners=result.points as {x:number;y:number;z:number}[];
  expect(corners).toHaveLength(4);
  expect(corners[0]).toEqual({x:3,y:2,z:0});
  corners.forEach(v=>expect(Math.hypot(v.x-1,v.y-2)).toBeCloseTo(2));
  expect(vertex.preview!([1,4,0])?.curves[0]?.points[0]).toEqual({x:1,y:4,z:0});
  expect(file(vertex.step({kind:"text",text:"Radius=3m",cursor:[1,4,0]})).points).toMatchObject([
    {x:1,y:5,z:0},{x:-2,y:expect.closeTo(2),z:0},{x:expect.closeTo(1),y:-1,z:0},{x:4,y:expect.closeTo(2),z:0},
  ]);
  const preselected=phase(commands.Polygon.start("_NumSides=4",ctx));
  expect(preselected.prompt).toContain("Center");
  expect(file(pick(phase(pick(preselected,[0,0,0])),[2,0,0])).points).toHaveLength(4);
});
it("does not make unsupported commands or concatenate macros", ()=>{
  expect(commands.Rectangle.start("_Rounded",ctx)).toBeUndefined();
  expect(commands.Rectangle.start("_Center; Delete",ctx)).toBeUndefined();
  expect(commands.Polygon.start("_Star",ctx)).toBeUndefined();
  expect(commands.Polygon.start("_NumSides=4 _Edge",ctx)).toBeUndefined();
  expect(commands.Rectangle.start("Width=3 Height=4",ctx)).toBeUndefined();
});

it("uses local CPlane and relative coordinates for corners rather than treating all triples as world coordinates",()=>{
  const front={...ctx,plane:WORLD_FRONT_CPLANE};
  const first=phase(text(phase(commands.Rectangle.start("",front)),"1,2"));
  expect(first.points).toEqual([[1,0,2]]);
  expect(file(text(first,"r3,4")).points).toEqual(points([1,0,2],[4,0,2],[4,0,6],[1,0,6]));
  const poly=phase(commands.Polygon.start("_NumSides=4",front));
  const center=phase(text(poly,"w1,3,5"));
  expect(center.points).toEqual([[1,3,5]]);
  expect(file(text(center,"r2,0")).points).toMatchObject([{x:3,y:3,z:5},expect.anything(),expect.anything(),expect.anything()]);
});
