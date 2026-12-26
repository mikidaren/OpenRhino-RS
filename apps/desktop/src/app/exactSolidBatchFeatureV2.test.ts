import {expect,it} from "vitest";
import {prepareExactSolidBatchFeatureV2 as prepare,readExactSolidBatchInputV2 as read} from "./exactSolidBatchFeatureV2";
import type {ExactSolidFeatureAuthorityV2,ExactSolidFeatureTargetV2} from "./exactSolidFeatureV2";
const model={kind:"body" as const,faceIds:new Set(["f","g","h"]),edgeIds:new Set(["e"])};
const lease={documentId:"D",revision:4};
const authority:ExactSolidFeatureAuthorityV2={...lease,entities:new Map([["a",model],["b",model]])};
const body=(bodyId:string):ExactSolidFeatureTargetV2=>({kind:"body",bodyId});
const face=(faceId:string,bodyId="a"):ExactSolidFeatureTargetV2=>({kind:"face",bodyId,faceId});
const edge=(edgeId:string):ExactSolidFeatureTargetV2=>({kind:"edge",bodyId:"a",edgeId});
const input=(targets:ExactSolidFeatureTargetV2[])=>({...lease,targets});
it("parses plain engineering lengths and named options without requiring Key=Val",()=>{
  expect(read("Shell","200mm","m")).toEqual({value:.2});
  expect(read("Shell","Thickness 0.2","m")).toEqual({value:.2});
  expect(read("Shell","Thickness=200 mm Boundary=Open","m")).toEqual({value:.2,boundary:"open"});
  expect(read("Shell","Boundary=Closed","m")).toEqual({boundary:"closed"});
  expect(read("OffsetSolid","-200mm","m")).toEqual({value:-.2});
  expect(read("OffsetSolid","Distance=.2m","mm")).toEqual({value:.2});
  expect(read("Shell","-1mm","m")).toBeNull();
  expect(read("OffsetSolid","0","m")).toBeNull();
  expect(read("Shell","Box","m")).toBeUndefined();
});
it("groups any number of real opening faces by body and creates sealed member independently",()=>{
  expect(prepare("Shell",{value:.2},input([face("f"),face("g"),face("h"),body("b")]),authority,()=>"void:b")).toEqual({
    type:"shell_solids",members:[
      {body:"a",inward_thickness:.2,boundary:{kind:"open",opening_faces:["f","g","h"]}},
      {body:"b",inward_thickness:.2,boundary:{kind:"sealed",void_shell:"void:b"}}
    ]
  });
  let n=0;
  expect(prepare("Shell",{value:.2,boundary:"closed"},input([body("a"),body("b")]),authority,()=>"void:"+(++n))).toMatchObject({
    type:"shell_solids",members:[{body:"a",boundary:{kind:"sealed",void_shell:"void:1"}},{body:"b",boundary:{kind:"sealed",void_shell:"void:2"}}]
  });
});
it("allows positive and negative native OffsetSolid on multiple rooted bodies",()=>{
  for(const value of [.2,-.2])expect(prepare("OffsetSolid",{value},input([body("a"),body("b")]),authority,()=>{throw Error("no mint");})).toEqual({
    type:"offset_solids",members:[{body:"a",signed_distance:value},{body:"b",signed_distance:value}]
  });
});
it("Cap consumes whole sheet/selected edge identities, letting Rust discover all loops",()=>{
  let n=0;
  expect(prepare("Cap",{},input([edge("e"),body("b")]),authority,()=>"cap:"+(++n))).toEqual({
    type:"cap_solids",members:[{body:"a",face_prefix:"cap:1"},{body:"b",face_prefix:"cap:2"}]
  });
});
it("rejects nonfinite/zero, absent or stale authentic topology, and duplicate allocation",()=>{
  expect(prepare("Shell",{value:0},input([body("a")]),authority,()=>"fresh")).toBeUndefined();
  expect(prepare("Shell",{value:.2},input([face("missing")]),authority,()=>"fresh")).toBeUndefined();
  expect(prepare("OffsetSolid",{value:NaN},input([body("a")]),authority,()=>"fresh")).toBeUndefined();
  expect(prepare("Cap",{},input([body("a"),body("b")]),authority,()=>"same")).toBeUndefined();
  expect(prepare("Cap",{},{...input([body("a")]),revision:3},authority,()=>"fresh")).toBeUndefined();
});
