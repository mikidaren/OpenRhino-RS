import {expect,test} from "vitest";
import type {ExactEditAuthorityV2,ExactEditSelectionV2,ExactEditTargetV2} from "./exactEditV2";
import {prepareExactBooleanV2 as prep} from "./exactBooleanV2";
const entity={kind:"body" as const,faceIds:new Set(["in","out"])};
const authority:ExactEditAuthorityV2={documentId:"D",revision:8,entities:new Map<string, import("./exactEditV2").ExactEditEntityV2>([["a",entity],["b",entity],["extra",entity],["c",{kind:"curve"}]])};
const body=(id:string):ExactEditTargetV2=>({kind:"body",bodyId:id});
const face=(bodyId:string,faceId:string):ExactEditTargetV2=>({kind:"face",bodyId,faceId});
const sel=(...targets:ExactEditTargetV2[]):ExactEditSelectionV2=>({documentId:"D",revision:8,targets});
const cases: [string,string,ExactEditSelectionV2,object][]=[
 ["BooleanUnion","",sel(body("b"),body("a")), {type:"boolean_many",operation:"union",operands:["b","a"]}],
 ["BooleanDifference","",sel(body("b"),body("a")), {type:"boolean_sets",operation:"difference",targets:["b"],tools:["a"]}],
 ["BooleanIntersection","",sel(body("a"),body("b")), {type:"boolean_sets",operation:"intersection",targets:["a"],tools:["b"]}],
 ["BooleanSplit","",sel(body("b"),body("a")), {type:"boolean_sets",operation:"split",targets:["b"],tools:["a"]}],
 ["BooleanUnion","",sel(body("a"),body("extra"),body("b")), {type:"boolean_many",operation:"union",operands:["a","extra","b"]}],
 ["BooleanDifference","",sel(body("b"),body("extra"),body("a")), {type:"boolean_sets",operation:"difference",targets:["b"],tools:["extra","a"]}],
 ["BooleanIntersection","",sel(body("extra"),body("b"),body("a")), {type:"boolean_sets",operation:"intersection",targets:["extra"],tools:["b","a"]}],
 ["BooleanSplit","",sel(body("extra"),body("a"),body("b")), {type:"boolean_sets",operation:"split",targets:["extra"],tools:["a","b"]}],
 ["Split","",sel(body("b"),body("a")), {type:"split_solid",body:"b",cutter:"a",inside_body:"fresh"}],
 ["CutOpening","Sweep=.2,.6 Angle=-.4, .7",sel(face("a","out"),face("a","in")), {type:"cut_opening",body:"a",outer_face:"out",inner_face:"in",angle_range:{min:-.4,max:.7},sweep_range:{min:.2,max:.6}}],
];
test.each(cases)("prepares %s", (name,raw,selection,command)=>{
 expect(prep(name,raw,selection,authority,()=>"fresh")).toEqual({kind:"ready",documentId:"D",expectedRevision:8,command});
});
const invalid: [string,string,ExactEditSelectionV2,(()=>string)?][]=[
 ["BooleanDifference","", {...sel(body("a"),body("b")),revision:7}],
 ["BooleanDifference","", {...sel(body("a"),body("b")),documentId:"prior"}],
 ["BooleanDifference","",sel(body("a"),body("a"))],
 ["BooleanDifference","",sel(body("a"),body("c"))],
 ["BooleanDifference","",sel(body("a"),face("b","in"))],
 ["BooleanDifference","left=a right=b",sel(body("a"),body("b"))],
 ["Split","",sel(body("a"),body("b")),()=>"a"],
 ["CutOpening","Angle=.1,.2 Sweep=.2,.3",sel(face("a","out"),face("b","in"))],
 ["CutOpening","Angle=.1,.2 Sweep=.2,.3",sel(face("a","out"),face("a","out"))],
 ["CutOpening","Angle=.1,.2 Sweep=.2,.3",sel(face("a","out"),face("a","ghost"))],
 ["CutOpening","Angle=.1,.2 Sweep=-.2,.3",sel(face("a","out"),face("a","in"))],
 ["CutOpening","Angle=.1,.2 Angle=.2,.3",sel(face("a","out"),face("a","in"))],
 ["CutOpening","Angle=0x1,.2 Sweep=.2,.3",sel(face("a","out"),face("a","in"))],
];
test.each(invalid)("rejects invalid %s", (name,raw,selection,mint)=>{
 expect(prep(name,raw,selection,authority,mint??(()=>{throw Error("must not mint");})).kind).toBe("rejected");
});
test("leaves explicit plane split to its existing route",()=>expect(prep("Split","Point=0,0,0 Normal=1,0,0",sel(body("a")),authority,()=>"")).toEqual({kind:"unhandled"}));
