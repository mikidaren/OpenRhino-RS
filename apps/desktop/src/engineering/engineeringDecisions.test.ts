import {describe,expect,it} from "vitest";
import {buildReviewMinutes,type PreviewReceipt,type Vote} from "./ReviewReleaseTab";
import {selectedLineageResolution,type Ambiguity,type Choice} from "./LineageTab";

const a="a".repeat(64),b="b".repeat(64),head="1".repeat(64),version="2".repeat(64),manifest="3".repeat(64);
function receipt(ids:string[],sha:string,conflicts:{id:string;kind:string}[]=[]):PreviewReceipt{
  return {baseVersionSha256:version,headSha256:head,previewSha256:sha,preview:{
    schema:"tomo.discipline-merge-preview/1",baseManifestSha256:manifest,ready:!conflicts.length,
    dependencyDag:ids.map(sha256=>({sha256,profession:"architecture",dependencies:[],missing:[],ready:true})),
    mergeOrder:ids,conflicts,referenceReviews:[],spatial:[],
  }};
}
const orig=receipt([a,b],"4".repeat(64),[{id:"conflict-native",kind:"spatialCollision"}]);
const selected=receipt([a],"5".repeat(64));
const vote=(disposition:Vote["disposition"]):Vote=>({disposition,actor:"Operator",reason:"Explicit engineering scope",timestampUtc:"2026-12-30T00:00:00Z"});
const votes:Record<string,Vote>={
  ["commit:"+a]:vote("approved"),["commit:"+b]:vote("rejected"),
  "conflict:conflict-native":{...vote("approved"),correction:{repreviewSha256:selected.previewSha256,excludedCommits:[b]}},
};
describe("explicit engineering review payload guards (no native operation is mocked as completed)",()=>{
  it("never emits auto-approved or incomplete meeting votes",()=>{
    expect(buildReviewMinutes(orig,selected,head,[a,b],{},"meeting")).toBeUndefined();
    expect(buildReviewMinutes(orig,selected,head,[a,b],{...votes,["commit:"+a]:{...vote("approved"),actor:""}},"meeting")).toBeUndefined();
  });
  it("rejects stale HEAD, changed original set and mismatched selected subset",()=>{
    expect(buildReviewMinutes(orig,selected,"7".repeat(64),[a,b],votes,"meeting")).toBeUndefined();
    expect(buildReviewMinutes(orig,selected,head,[a],votes,"meeting")).toBeUndefined();
    expect(buildReviewMinutes(orig,receipt([b],"5".repeat(64)),head,[a,b],votes,"meeting")).toBeUndefined();
  });
  it("requires exact conflict evidence from the independently selected re-preview",()=>{
    const stale={...votes,"conflict:conflict-native":{...vote("approved"),correction:{repreviewSha256:"6".repeat(64),excludedCommits:[b]}}};
    expect(buildReviewMinutes(orig,selected,head,[a,b],stale,"meeting")).toBeUndefined();
    const result=buildReviewMinutes(orig,selected,head,[a,b],votes,"meeting");
    expect(result?.previewSha256).toBe(orig.previewSha256);
    expect(result?.decisions).toEqual([
      {subject:{kind:"commit",sha256:a},...votes["commit:"+a]},
      {subject:{kind:"commit",sha256:b},...votes["commit:"+b]},
      {subject:{kind:"conflict",id:"conflict-native"},...votes["conflict:conflict-native"]},
    ]);
  });
});
const split:Ambiguity={revision:9,component:0,kind:"split",affectedReferences:[],
  candidates:[
    {geometry:{entityId:"native-a"},areaFraction:0.5,volumeFraction:0.25},
    {geometry:{entityId:"native-b"},areaFraction:0.5,volumeFraction:0.75},
  ]};
const choose=(kind:Choice["kind"],partial:Partial<Choice>={}):Choice=>({kind,target:"",basis:"",source:"",actor:"Operator",reason:"Actual decision",...partial});
describe("actual candidate selection decision shape",()=>{
  it("does not infer a target or accept an unproven native ID",()=>{
    expect(selectedLineageResolution(split,choose("assign"))).toBeUndefined();
    expect(selectedLineageResolution(split,choose("assign",{target:"unknown"}))).toBeUndefined();
    expect(selectedLineageResolution(split,choose("assign",{target:"native-a"}))).toEqual({kind:"assign",targetId:"native-a"});
  });
  it("does not accept a missing native volume fraction or a wrong event mode",()=>{
    const missing={...split,candidates:[{...split.candidates[0],volumeFraction:null},split.candidates[1]]};
    expect(selectedLineageResolution(missing,choose("splitProportionally",{basis:"volume"}))).toBeUndefined();
    expect(selectedLineageResolution(split,choose("confirmMerge"))).toBeUndefined();
    expect(selectedLineageResolution(split,choose("splitProportionally",{basis:"volume"}))).toEqual({kind:"splitProportionally",basis:"volume"});
    expect(selectedLineageResolution({...split,kind:"merge"},choose("confirmMergeWithAssignment",{source:"explicit-native-source"}))).toEqual({kind:"confirmMergeWithAssignment",sourceId:"explicit-native-source"});
  });
});
