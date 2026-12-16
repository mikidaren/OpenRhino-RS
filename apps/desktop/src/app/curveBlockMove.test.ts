import { describe, expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import type { Tomo3DBlockDef,Tomo3DBlockInstance } from "../core/projectIO";
import { stageCurveBlockMoves } from "./curveBlockMove";

const line=(id:string,xy:number[][]):CurveData=>({id,kind:"Line",closed:false,points:xy.map(([x,y])=>({x,y,z:0}))});
const def:Tomo3DBlockDef={name:"rail",basePoint:[1,1,0],curves:[line("a",[[1,1],[3,1]]),line("b",[[3,1],[3,2]])],meshes:[]};
const one:Tomo3DBlockInstance={id:"left",instanceId:"left",objectIds:["wa","wb"],memberIds:["wa","wb"],blockName:def.name,insertion:[5,9,0],scale:2,angleDeg:90};
const scene=()=>({blocks:[def],blockInstances:[one,{...one,id:"right",instanceId:"right",insertion:[20,9,0] as [number,number,number],objectIds:["ra","rb"],memberIds:["ra","rb"]}],meshes:[],
 curves:[line("wa",[[5,9],[5,13]]),line("wb",[[5,13],[3,13]]),line("ra",[[20,9],[20,13]]),line("rb",[[20,13],[18,13]]),line("loose",[[0,0],[1,0]])]});
describe("atomic translations of complete curve-only block instances",()=>{
 it("validates nonzero pivots, rotated and scaled geometry and preserves definitions and other owners",()=>{
  const s=scene();const before=JSON.stringify(s);
  const r=stageCurveBlockMoves(s,["wb","wa"],[2,3,4],new Set());
  expect(r.ok).toBe(true);if(!r.ok)return;
  expect(r.instances[0]).toEqual({...one,insertion:[7,12,4]});
  expect(r.instances[1]).toBe(s.blockInstances[1]);
  expect(r.moved.get("wa")?.points).toEqual([{x:7,y:12,z:4},{x:7,y:16,z:4}]);
  expect(r.moved.get("wb")?.points).toEqual([{x:7,y:16,z:4},{x:5,y:16,z:4}]);
  expect(JSON.stringify(s)).toBe(before);
 });
 it("does not stage loose curves or modify owners",()=>{
  const s=scene();const r=stageCurveBlockMoves(s,["loose"],[1,0,0],new Set());
  expect(r.ok).toBe(true);if(!r.ok)return;
  expect(r.moved.size).toBe(0);expect(r.instances).toBe(s.blockInstances);
 });
 it("does not move partial, locked, or geometry-drifted instances",()=>{
  const s=scene(), dst:[number,number,number]=[1,0,0];
  expect(stageCurveBlockMoves(s,["wa"],dst,new Set()).ok).toBe(false);
  expect(stageCurveBlockMoves(s,["wa","wb"],dst,new Set(["wb"])).ok).toBe(false);
  s.curves[1].points[0].x+=.01;
  expect(stageCurveBlockMoves(s,["wa","wb"],dst,new Set()).ok).toBe(false);
 });
 it("rejects duplicate membership, transformed overflow, and duplicate definition names",()=>{
  const s=scene();
  s.blockInstances[1]={...s.blockInstances[1],memberIds:["wa","rb"]};
  expect(stageCurveBlockMoves(s,["wa","wb"],[1,0,0],new Set()).ok).toBe(false);
  expect(stageCurveBlockMoves(scene(),["wa","wb"],[Infinity,0,0],new Set()).ok).toBe(false);
  const dup=scene();dup.blocks=[def,def];
  expect(stageCurveBlockMoves(dup,["wa","wb"],[1,0,0],new Set()).ok).toBe(false);
 });
});

