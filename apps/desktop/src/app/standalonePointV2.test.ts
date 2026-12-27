import {expect,it,vi} from "vitest";
import type {CameraPreset,InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {exactPointDefinitionV2} from "./exactPointCatalogV2";
import {startExactPointCommandV2} from "./exactPointCommandV2";

function draft(name:"Point"|"Points",raw="",pane:CameraPreset="top"){
  const lease={documentId:"points",revision:7},execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}};
  let session:InteractiveSessionState|null=null;
  startExactPointCommandV2(exactPointDefinitionV2(name)!,{name,raw,
    context:{id:"point-gesture",plane:WORLD_TOP_CPLANE,units:"mm"},operation:{current:()=>lease,active:()=>owner} as never,
    current:()=>true,eligible:()=>true,session:()=>session,setSession:value=>{session=value;},
    readPane:()=>pane,log:vi.fn(),
  });
  return {lease,execute,session:()=>session,input:()=>session!.exactCurveConstruction!};
}

it("places a standalone Point with one physical click and retires that gesture",async()=>{
  const f=draft("Point"),entry=f.input();
  expect(f.execute).not.toHaveBeenCalled();
  entry.point([2,4,1]);
  expect(f.execute).toHaveBeenCalledTimes(1);
  entry.point([8,9,7]);entry.finish!();
  await vi.waitFor(()=>expect(f.session()).toBeNull());
  expect(f.execute.mock.calls).toEqual([[f.lease,{type:"point",id:"point-gesture",point:{x:2,y:4,z:1}}]]);
});

it("places a standalone Point with one CPlane coordinate entry and no final confirmation",async()=>{
  const f=draft("Point","","front");
  f.input().text("2000,3m");
  await vi.waitFor(()=>expect(f.session()).toBeNull());
  expect(f.execute.mock.calls).toEqual([[f.lease,{type:"point",id:"point-gesture",point:{x:2,y:0,z:3}}]]);
});

it("preserves the existing prefilled Point syntax until Enter",async()=>{
  const f=draft("Point","Center=w2000mm,3m,4m","front");
  expect(f.session()?.pickedPoints).toEqual([[2,3,4]]);
  expect(f.execute).not.toHaveBeenCalled();
  f.input().finish!();
  await vi.waitFor(()=>expect(f.session()).toBeNull());
  expect(f.execute.mock.calls).toEqual([[f.lease,{type:"point",id:"point-gesture",point:{x:2,y:3,z:4}}]]);
});

it("keeps Points as one multi-point batch, with U removing only the last pick before Enter",async()=>{
  const f=draft("Points");
  f.input().point([2,4,1]);f.input().point([8,9,7]);f.input().point([0,1,4]);
  f.input().text("U");
  expect(f.session()?.pickedPoints).toEqual([[2,4,1],[8,9,7]]);
  expect(f.execute).not.toHaveBeenCalled();
  f.input().finish!();
  await vi.waitFor(()=>expect(f.session()).toBeNull());
  expect(f.execute.mock.calls).toEqual([[f.lease,{type:"point_batch",points:[
    {id:"point-gesture",point:{x:2,y:4,z:1}},{id:expect.any(String),point:{x:8,y:9,z:7}},
  ]}]]);
});
