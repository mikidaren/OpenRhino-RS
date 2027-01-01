import {describe,expect,it} from "vitest";
import {prepareExactCurveEditV2 as prepare} from "./exactCurveEditV2";
import type {ExactEditAuthorityV2} from "./exactEditV2";
const xyz=(x:number,y:number,z:number)=>({x,y,z});
const chart={origin:xyz(8,0,0),x_axis:xyz(1,0,0),y_axis:xyz(0,0,1),normal:xyz(0,-1,0)};
const authority:ExactEditAuthorityV2={documentId:"scene",revision:4,entities:new Map([
  ["a",{kind:"curve"}],["b",{kind:"curve"}],["z",{kind:"body",faceIds:new Set<string>()}],
])};
const selection=(...ids:string[])=>({documentId:"scene",revision:4,ids});
function prep(name:string,args:string,...ids:string[]){
  return prepare(name,args,"mm",selection(...ids),authority,chart,()=>"fresh");
}
const cases:Array<[string,string,string[],object]>=[
 ["Offset2D","Distance=-12",["a"],{operation:"offset_2d",curve:"a",distance:-.012}],
 ["Trim2D","To=.8 From=-.2",["a"],{operation:"trim_2d",curve:"a",from:-.2,to:.8}],
 ["Fillet2D","Radius=2 cm",["b","a"],{operation:"fillet_2d",incoming:"b",outgoing:"a",connector:"fresh",radius:.02}],
 ["Chamfer2D","Second=1m First=5",["a","b"],{operation:"chamfer_2d",incoming:"a",outgoing:"b",connector:"fresh",first_setback:.005,second_setback:1}],
 ["JoinCurves","Closed=true",["b","a"],{operation:"join_curves",pieces:["b","a"],result:"fresh",closed:true}],
 ["JoinCurves","",["a","b"],{operation:"join_curves",pieces:["a","b"],result:"fresh",closed:false}],
];
describe("exact planar curve edit",()=>{
 it.each(cases)("projects %s to the Rust command", (name,args,ids,op)=>{
  expect(prep(name,args,...ids)).toEqual({kind:"ready",documentId:"scene",expectedRevision:4,command:{type:"curve_edit",edits:[{...op,chart}]}});
 });
 const invalid:Array<[string,string,string[]]>=[
  ["Offset2D","Distance=0",["a"]],["Offset2D","Distance=1 junk",["a"]],
  ["Offset2D","Distance=2",["z"]],["Offset2D","Distance=2",["ghost"]],
  ["Offset2D","Distance=2",["a","b"]],["Offset2D","Distance=2 Curve=a",["a"]],
  ["Trim2D","From=1 To=0",["a"]],["Trim2D","From=0mm To=1",["a"]],
  ["Trim2D","From=0 From=1",["a"]],["Trim2D","From=0 To=1e999",["a"]],
  ["Fillet2D","Radius=-1",["a","b"]],["Fillet2D","Radius=2",["a","a"]],
  ["Chamfer2D","First=2",["a","b"]],["JoinCurves","Closed=1",["b","a"]],
  ["JoinCurves","",["a"]],["JoinCurves","",Array(257).fill("a")],
 ];
 it.each(invalid)("rejects invalid %s", (name,args,ids)=>expect(prep(name,args,...ids).kind).toBe("rejected"));
 it.each([257,1024,32768])("keeps all %i directed native line candidates in the authored order",count=>{
   const ids=Array.from({length:count},(_,i)=>`line-${i}`);
   const live:ExactEditAuthorityV2={...authority,entities:new Map(ids.map(id=>[id,{kind:"curve" as const}]))};
   expect(prepare("JoinCurves","","m",selection(...ids),live,chart,()=>"fresh")).toEqual({
     kind:"ready",documentId:"scene",expectedRevision:4,command:{type:"curve_edit",edits:[{
       operation:"join_curves",pieces:ids,result:"fresh",chart,closed:false,
     }]},
   });
 });
 it("retains the genuine single displayed curve point budget for interactive JoinCurves",()=>{
   const ids=Array.from({length:32769},(_,i)=>`line-${i}`);
   const live:ExactEditAuthorityV2={...authority,entities:new Map(ids.map(id=>[id,{kind:"curve" as const}]))};
   expect(prepare("JoinCurves","","m",selection(...ids),live,chart,()=>"fresh")).toEqual({kind:"rejected",reason:"invalidCurves"});
 });
 it("cannot use a stale selection or cross-document selection",()=>{
   for(const sel of [{...selection("a"),revision:3},{...selection("a"),documentId:"old"}])
     expect(prepare("Offset2D","Distance=.1","m",sel,authority,chart,()=>"fresh")).toEqual({kind:"rejected",reason:"staleSelection"});
 });
 it("refuses left-handed or non-cardinal charts and reused output IDs",()=>{
   for(const bad of [{...chart,normal:xyz(0,1,0)},{...chart,x_axis:xyz(Math.SQRT1_2,Math.SQRT1_2,0)}])
     expect(prepare("JoinCurves","","m",selection("a","b"),authority,bad,()=>"fresh")).toEqual({kind:"rejected",reason:"invalidChart"});
   expect(prepare("JoinCurves","","m",selection("a","b"),authority,chart,()=>"a")).toEqual({kind:"rejected",reason:"invalidOutputId"});
 });
 it("does not claim ordinary legacy commands",()=>expect(prep("Offset","Distance=1","a")).toEqual({kind:"unhandled"}));
});

