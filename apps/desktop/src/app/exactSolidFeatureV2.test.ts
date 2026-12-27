import {expect,it} from "vitest";
import {prepareExactSolidFeatureV2 as prepare,type ExactSolidFeatureAuthorityV2,type ExactSolidFeatureTargetV2} from "./exactSolidFeatureV2";
const model={kind:"body" as const,faceIds:new Set(["f","g"]),edgeIds:new Set(["e","q"])};
const authority:ExactSolidFeatureAuthorityV2={documentId:"D",revision:12,entities:new Map([["a",model],["b",model]])};
const body=(bodyId:string):ExactSolidFeatureTargetV2=>({kind:"body",bodyId});
const face=(faceId:string,bodyId="a"):ExactSolidFeatureTargetV2=>({kind:"face",bodyId,faceId});
const edge=(edgeId:string,bodyId="a"):ExactSolidFeatureTargetV2=>({kind:"edge",bodyId,edgeId});
const sel=(targets:ExactSolidFeatureTargetV2[])=>({documentId:"D",revision:12,targets});
const cases:Array<[string,string,ExactSolidFeatureTargetV2[],object]>=[
 ["FilletEdge","Radius=5 mm",[edge("e")],{type:"fillet_edge",target:{body:"a",edge:"e"},radius:.005,new_face:"fresh"}],
 ["ChamferEdge","Distance=5",[edge("q")],{type:"chamfer_edge",target:{body:"a",edge:"q"},distance:.005,new_face:"fresh"}],
 ["OffsetSolid","Distance=-2cm",[body("a")],{type:"offset_solid",body:"a",signed_distance:-.02}],
 ["Shell","Boundary=Closed Thickness=6",[body("a")],{type:"shell_solid",body:"a",inward_thickness:.006,boundary:{kind:"sealed",void_shell:"fresh"}}],
 ["Shell","Thickness=6 Boundary=Open",[face("f"),face("g")],{type:"shell_solid",body:"a",inward_thickness:.006,boundary:{kind:"open",opening_faces:["f","g"]}}],
 ["Shell","Thickness=6",[face("g")],{type:"shell_solid",body:"a",inward_thickness:.006,boundary:{kind:"open",opening_faces:["g"]}}],
];
it.each(cases)("prepares %s against unchanged expected revision",(name,args,targets,command)=>{
 expect(prepare(name,args,"mm",sel(targets),authority,()=>"fresh")).toEqual({kind:"ready",documentId:"D",expectedRevision:12,command});
});
const bad:Array<[string,string,ExactSolidFeatureTargetV2[]]>=[
 ["Shell","Thickness=6",[face("f"),face("f")]],["Shell","Thickness=6",[face("f"),face("g","b")]],
 ["Shell","Thickness=6 Boundary=Open",[body("a")]],["Shell","Thickness=6 Boundary=Closed",[face("f")]],
 ["Shell","Thickness=-6",[body("a")]],
 ["FilletEdge","Radius=2",[face("f")]],["FilletEdge","Radius=2 Edge=e",[edge("e")]],
 ["ChamferEdge","Distance=2",[edge("unknown")]],["ChamferEdge","Distance=0",[edge("e")]],
 ["OffsetSolid","Distance=1e999",[body("a")]],["OffsetSolid","Distance=2 Distance=3",[body("a")]],
 ["OffsetSolid","Distance=2",[face("f")]],["Shell","Thickness=2 Boundary=Open",[]],
];
it.each(bad)("refuses %s without minting",(name,args,targets)=>{
 expect(prepare(name,args,"mm",sel(targets),authority,()=>{throw Error("unexpected mint");}).kind).toBe("rejected");
});
it("rejects cancelled or stale selection; rejects current topology ID reuse",()=>{
 expect(prepare("FilletEdge","Radius=2","mm",undefined,authority,()=>"fresh")).toEqual({kind:"rejected",reason:"staleSelection"});
 expect(prepare("FilletEdge","Radius=2","mm",{...sel([edge("e")]),revision:11},authority,()=>"fresh")).toEqual({kind:"rejected",reason:"staleSelection"});
 expect(prepare("FilletEdge","Radius=2","mm",sel([edge("e")]),authority,()=>"f")).toEqual({kind:"rejected",reason:"invalidOutputId"});
});



it.each([
  ["FilletEdge","200mm","radius",.2],
  ["FilletEdge","Radius=.2m","radius",.2],
  ["ChamferEdge","0.2","distance",.0002],
  ["ChamferEdge","Distance=200 mm","distance",.2],
] as const)("prepares ordered native %s for three edges spanning two bodies", (name,raw,key,metres)=>{
  let n=0;
  expect(prepare(name,raw,"mm",sel([edge("e","a"),edge("q","a"),edge("e","b")]),authority,()=>`fresh-${++n}`)).toEqual({
    kind:"ready",documentId:"D",expectedRevision:12,
    command:{type:name==="FilletEdge"?"fillet_edges":"chamfer_edges",members:[
      {target:{body:"a",edge:"e"},[key]:metres,new_face:"fresh-1"},
      {target:{body:"a",edge:"q"},[key]:metres,new_face:"fresh-2"},
      {target:{body:"b",edge:"e"},[key]:metres,new_face:"fresh-3"},
    ]},
  });
});
it("prepares a bare direct radius for one native edge and never trusts text IDs",()=>{
  expect(prepare("FilletEdge","200mm","m",sel([edge("e")]),authority,()=>"fresh")).toMatchObject({kind:"ready",command:{radius:.2}});
  expect(prepare("FilletEdge","200mm","m",sel([edge("e"),edge("e")]),authority,()=>"fresh")).toMatchObject({kind:"rejected"});
});
