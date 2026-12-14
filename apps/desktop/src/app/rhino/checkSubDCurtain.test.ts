import {it,expect} from "vitest";
import {createSubDPlaneCage,subdCageToMesh,type SubDCage} from "../../core/geometry/subd";
import {subDCurtain} from "./subdCurtain";
import {checkSubDCurtain} from "./checkSubDCurtain";
import {resolveCommandInput} from "../../rhino/commands";

const input=(id:string,cage:SubDCage)=>({mesh:subdCageToMesh(cage,id),cage});
const roof=createSubDPlaneCage(32,18,16,2,[0,0,8]);
const picks=Array.from({length:16},(_,i)=>({meshId:"roof",controlComponent:{kind:"edge" as const,vertices:[i,i+1] as [number,number]}}));
const build=(source:SubDCage)=>input("wall",subDCurtain("BaseZ=0.08m",picks,source).cage);
const source=input("roof",roof), wall=build(roof);
it("checks the old head by station in either selection order without changing either owner",()=>{
  expect(resolveCommandInput("CheckSubDCurtain")?.spec.category).toBe("SubD");
  expect(checkSubDCurtain([wall,source],false)).toMatchObject({max:0,count:64,panels:[]});
  const moved=structuredClone(roof);
  for(const i of [14,15]) moved.vertices[i][2]+=0.45;
  const current=input("roof",moved), before=structuredClone([wall,current]);
  const result=checkSubDCurtain([current,wall],false);
  expect(result).toEqual(checkSubDCurtain([wall,current],true));
  expect(result.max).toBeCloseTo(0.4359375,12);
  expect(result.panels).toEqual(Array.from({length:15},(_,i)=>i+1));
  expect(checkSubDCurtain([current,build(moved)],false).max).toBe(0);
  expect([wall,current]).toEqual(before);
});
it("does not guess changed XY, duplicate projected paths, stale displays or non-panel targets",()=>{
  const altered=structuredClone(roof); altered.vertices[8][0]+=0.01;
  const twin=structuredClone(roof);
  twin.faces.push(...roof.faces.map(f=>f.map(i=>i+roof.vertices.length)));
  twin.vertices.push(...roof.vertices.map(([x,y,z]):[number,number,number]=>[x,y,z+2]));
  const stale=structuredClone(wall); stale.mesh.positions[0][2]+=0.2;
  for(const pair of [[input("roof",altered),wall],[input("roof",twin),wall],[source,stale],
    [source,source],[source],[wall,wall],[source,wall,wall],[source,input("other",roof)]])
    expect(()=>checkSubDCurtain(pair,false)).toThrow();
});
