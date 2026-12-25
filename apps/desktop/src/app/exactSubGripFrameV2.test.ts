import {expect,it} from "vitest";
import {exactSubGripFrameV2} from "./exactSubGripFrameV2";
import type {KernelRenderCacheV2,KernelDisplayPickV2} from "./kernelReadProjectionV2";

const geometry:KernelRenderCacheV2={bodyId:"b",placement:{origin:{x:4,y:7,z:23},x_axis:{x:0,y:1,z:0},y_axis:{x:0,y:0,z:1},normal:{x:1,y:0,z:0}},
  positions:[[0,0,0],[5,0,0],[5,2,0],[0,2,0],[5,0,9]],normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1],[0,1,0]],
  indices:[0,1,2,0,2,3,1,4,2],triangleFaceIds:["top","top","wall"],
  edges:[[0,0,0],[5,0,0]],edgeSegmentIds:["rim"]};
const p=(kind:"edge"|"face",id:string):KernelDisplayPickV2=>({documentId:"doc",revision:1,bodyId:"b",kind,id});
it("seats the selected face, not the asymmetric whole body's bounds, in rotated world coordinates",()=>{
  expect(exactSubGripFrameV2(geometry,p("face","top"))).toEqual({center:[4,9.5,24],normal:[1,0,0],tangent:[0,1,0]});
  expect(exactSubGripFrameV2(geometry,p("edge","rim"))).toEqual({center:[4,9.5,23],normal:[1,0,0],tangent:[0,1,0]});
});
it("does not manufacture a normal for missing, bent or degenerate faces",()=>{
  expect(exactSubGripFrameV2(geometry,p("face","not-a-face"))).toBeUndefined();
  expect(exactSubGripFrameV2({...geometry,triangleFaceIds:["top","top","top"]},p("face","top"))).toBeUndefined();
  expect(exactSubGripFrameV2({...geometry,indices:[0,0,0],triangleFaceIds:["top"]},p("face","top"))).toBeUndefined();
});
