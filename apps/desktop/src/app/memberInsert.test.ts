import { expect,it } from "vitest";
import { stageSeparateInsert } from "./memberInsert";
import { stageBlockMoves } from "./blockMove";
import { deserializeOpenRhinoProject,serializeOpenRhinoProjectStrict } from "../core/projectIO";
import { transformMeshLocal } from "../core/geometry/localOps";
import type { TriMeshData } from "../types/blueprint";
import { DEFAULT_RHINO_OPTIONS, defaultArchProps } from "../rhino/arch";

type Pt=[number,number,number];
const local:TriMeshData={id:"a",name:"frame",layer:"Default",color:[12,27,35],
  opacity:.8,metalness:.7,roughness:.4,positions:[[2,3,4],[3,3,4],[2,4,4]],indices:[0,1,2],edges:[],normals:[[0,0,1],[0,0,1],[0,0,1]]};
const second:TriMeshData={...transformMeshLocal(local,{translate:[0,4,0]}),id:"b",name:"pane",
  color:[128,176,204],opacity:.42,metalness:.12,roughness:.08};
const def={name:"Window",basePoint:[2,3,4] as Pt,meshes:[local,second],curves:[]};
const owner={id:"new",blockName:def.name,objectIds:["frame","pane"],insertion:[12,3,4] as Pt,scale:2,angleDeg:90};
const world=def.meshes.map(m=>transformMeshLocal(m,{pivot:def.basePoint,translate:[10,0,0],scale:[2,2,2],rotateDeg:[0,0,90]}));
it("round trips new slots alongside a legacy merged owner without changing placement, overrides or units",()=>{
  const merged={...local,id:"merged",positions:[...local.positions,...second.positions],
    indices:[0,1,2,3,4,5],normals:[...local.normals,...second.normals],opacity:.23};
  const old={...owner,id:"old",objectIds:["merged"],insertion:def.basePoint,scale:1,angleDeg:0};
  const draft=stageSeparateInsert(def,world,owner,new Set(["merged","old"]),"Default");
  if(!draft.ok) throw Error(draft.error);
  const override={...defaultArchProps(merged),mark:"W12",level:"L3",customOpacity:.23};
  const json=serializeOpenRhinoProjectStrict({meshes:[merged,...draft.meshes],
    blockInstances:[old,draft.owner],blocks:[def],
    archPropsMap:{merged:override},options:{...DEFAULT_RHINO_OPTIONS,units:"mm"}});
  const read=deserializeOpenRhinoProject(json);
  if(!read.ok) throw Error(read.error);
  const p=read.project;
  expect(p.options?.units).toBe("mm");
  expect(p.blockInstances?.map(i=>i.objectIds)).toEqual([["merged"],["frame","pane"]]);
  expect(p.archPropsMap?.merged).toEqual(override);
  expect(p.archPropsMap?.pane).toBeUndefined();
  expect(p.meshes[1]!.positions[0]).toEqual([12,3,4]);
  expect(p.meshes[2]!.positions).toEqual(world[1]!.positions);
  expect(p.meshes[2]!.positions[0]![0]).toBeCloseTo(4,12);
  expect(p.meshes[2]!.opacity).toBe(.42);
  expect(p.blocks![0]!.meshes[1]).toEqual(second);

  const scene={meshes:p.meshes,blocks:p.blocks!,blockInstances:p.blockInstances!};
  for(const ids of [["merged"],["frame","pane"]]) {
    const moved=stageBlockMoves(scene,ids,[1,2,3],new Set());
    expect(moved.ok).toBe(true);
  }
});

it("refuses mixed, single, conflicting and stale slots rather than merging silently",()=>{
  expect(stageSeparateInsert({...def,meshes:[local]},world,owner,new Set(),"Default").ok).toBe(false);
  expect(stageSeparateInsert({...def,curves:[{kind:"Line",closed:false,points:[]}]},world,owner,new Set(),"Default").ok).toBe(false);
  expect(stageSeparateInsert(def,world,owner,new Set(["pane"]),"Default").ok).toBe(false);
  expect(stageSeparateInsert(def,[...world].reverse(),owner,new Set(),"Default").ok).toBe(false);
  expect(stageSeparateInsert(def,world,{...owner,angleDeg:0},new Set(),"Default").ok).toBe(false);
});
