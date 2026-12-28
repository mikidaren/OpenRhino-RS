import * as THREE from "three";
import {expect,it,vi} from "vitest";
import {mountExactControlGripsV2} from "./exactControlGripsV2";

it("draws the actual authored pole/edit/cage world positions with separate symbols and real control-net links",()=>{
  const parent=new THREE.Group(),view={documentId:"d",revision:2,caches:[],unavailable:[],undoDepth:0,redoDepth:0};
  const overlay=mountExactControlGripsV2(parent,{view,selected:["p"],current:()=>true,select:vi.fn(),begin:vi.fn(),grips:[
    {key:"p",entityId:"c",position:[2,3,4],kind:"pole",links:["q"]},
    {key:"q",entityId:"c",position:[4,3,4],kind:"pole",links:["p"]},
    {key:"e",entityId:"c",position:[2.25,3,4.5],kind:"edit"},
    {key:"g",entityId:"cage",position:[1,0,6],kind:"cage"},
  ]});
  const group=parent.getObjectByName("exact-native-control-grips")!;
  expect(group.children).toHaveLength(4);
  const positions=(name:string)=>Array.from((group.getObjectByName(name) as THREE.Points).geometry.attributes.position.array);
  expect(positions("native-control-pole")).toEqual([2,3,4,4,3,4]);
  expect(positions("native-control-edit")).toEqual([2.25,3,4.5]);
  expect(positions("native-control-cage")).toEqual([1,0,6]);
  const lines=group.children.find(o=>o instanceof THREE.LineSegments) as THREE.LineSegments;
  expect(lines.geometry.attributes.position.count).toBe(2);
  overlay.dispose();expect(parent.children).toHaveLength(0);
});
