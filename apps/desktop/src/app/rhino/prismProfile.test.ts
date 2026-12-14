import { expect, it } from "vitest";
import type { CurveData } from "../../types/blueprint";
import { profileRequest, checkProfileMap } from "./prismProfile";

const points = [[0,0],[3,0],[3,1],[1,1],[1,3],[0,3]].map(([x,y])=>({x,y,z:0}));
const input:CurveData={id:"L", kind:"Polyline", closed:true, points};

it("keeps authored XY and drops only an identical terminal closure",()=>{
  const request=profileRequest(input,2,"body");
  expect(request).toEqual({version:3,unit:"m",op:"createProfile",height:2,shellId:"body",ring:points.map(({x,y})=>[x,y])});
  expect(profileRequest({...input,points:[...points,points[0]]},2,"body")).toEqual(request);
  for(const height of [0,-1,Infinity,NaN]) expect(()=>profileRequest(input,height,"body")).toThrow();
  for(const bad of [{closed:false},{kind:"Arc" as const},{points:points.map(p=>({...p,z:1e-12}))},{id:""}])
    expect(()=>profileRequest({...input,...bad},2,"body")).toThrow();
});

it("requires two n-2 triangle caps and every two-triangle wall on the same shell",()=>{
  const faces=["z+","z-",...points.map((_,i)=>"wall/"+i)].map(role=>({faceId:"L/face/"+role}));
  const ids=faces.flatMap(({faceId},i)=>Array(i<2?4:2).fill(faceId));
  checkProfileMap("L",faces,ids);
  expect(()=>checkProfileMap("foreign",faces,ids)).toThrow();
  expect(()=>checkProfileMap("L",faces,[...ids.slice(1),ids[4]])).toThrow();
  expect(()=>checkProfileMap("L",[faces[1],...faces.slice(1)],ids)).toThrow();
});
