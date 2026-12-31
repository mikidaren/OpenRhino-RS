import { Ray,Vector3 } from "three";
import { expect,it } from "vitest";
import { createRhinoDirectionLock, createRhinoElevatorLock, resolveRhinoDirectionSample, rhinoOsnapSuspended } from "./rhinoPointModifiers";
import { WORLD_TOP_CPLANE } from "./cplane";
import type { InteractiveSessionState } from "../types/blueprint";

const session = {commandName:"Line",pickedPoints:[[8,3,2]],pickConstraint:{kind:"cplane"},options:{},stepIndex:1} as InteractiveSessionState;
const scope = {session, pane:"perspective" as const, plane:WORLD_TOP_CPLANE, revision:3, layout:"single" as const};

it("projects an off-axis point onto the actual 3D forward ray",()=>{
  const tool=createRhinoDirectionLock();
  expect(tool.toggle(scope,[9,5,5])).toBe(true);
  const lock=tool.active(scope)!;
  expect(lock.project([9,5,5])).toEqual([9,5,5]);
  expect(lock.project([12,1,2])).toEqual([8,3,2]);
  const end=lock.project([9,9,8])!;
  expect(end[0]-8).toBeCloseTo((end[1]-3)/2);
  expect(end[0]-8).toBeCloseTo((end[2]-2)/3);
  expect(tool.toggle(scope,[9,6,5])).toBe(true);
  expect(tool.active(scope)).toBeUndefined();
});

it("refuses a zero/nonfinite point, wrong phase or absent base and revokes changed pane/revision/session",()=>{
  const tool=createRhinoDirectionLock();
  expect(tool.toggle(scope,[8,3,2])).toBe(false);
  expect(tool.toggle(scope,[NaN,3,2])).toBe(false);
  expect(tool.toggle({...scope,session:{...scope.session,pickedPoints:[]}},[9,3,2])).toBe(false);
  expect(tool.toggle({...scope,session:{...scope.session,options:{__selecting:"Yes"}}},[9,3,2])).toBe(false);
  expect(tool.toggle({...scope,session:{...scope.session,pickConstraint:{kind:"height",basePoint:[8,3,2]}}},[9,3,2])).toBe(false);
  for(const changed of [{...scope,pane:"top" as const},{...scope,revision:4},{...scope,layout:"4view" as const},{...scope,session:{...session}}]){
    expect(tool.toggle(scope,[9,3,2])).toBe(true);
    expect(tool.active(changed)).toBeUndefined();
    expect(tool.active(scope)).toBeUndefined();
  }
});

it("temporarily suspends object snap only in Rhino, keeping the saved config independent",()=>{
  expect(rhinoOsnapSuspended("rhino",true)).toBe(true);
  expect(rhinoOsnapSuspended("rhino",false)).toBe(false);
  expect(rhinoOsnapSuspended("sketchup",true)).toBe(false);
});

it("resolves the latest world point from the physical cursor after camera/aids change, without reviving a stale step",()=>{
  const sample={scope,clientX:23,clientY:34,shift:false};
  let world:[number,number,number]=[9,3,2];
  let requests=0;
  const resolve=({clientX,clientY}:Parameters<typeof resolveRhinoDirectionSample>[0])=>{
    expect([clientX,clientY]).toEqual([23,34]);
    requests++;return world;
  };
  expect(resolveRhinoDirectionSample(sample,scope,resolve)).toEqual([9,3,2]);
  world=[9,5,5];
  const current=resolveRhinoDirectionSample(sample,{...scope},resolve)!;
  const lock=createRhinoDirectionLock();
  expect(lock.toggle(scope,current)).toBe(true);
  expect(lock.active(scope)?.project([9,5,5])).toEqual([9,5,5]);
  expect(resolveRhinoDirectionSample(sample,{...scope,session:{...scope.session}},resolve)).toBeUndefined();
  expect(resolveRhinoDirectionSample(sample,{...scope,layout:"4view"},resolve)).toBeUndefined();
  expect(requests).toBe(2);
});

it("momentary elevator resolves from the fixed point in side views and refuses end-on free motion",()=>{
  const lock=createRhinoElevatorLock(),front={...scope,pane:"front" as const};
  expect(lock.begin(front,[8,3,2])).toBe(false);
  expect(lock.begin(front,[8,3,2],true)).toBe(true);
  const ray=new Ray(new Vector3(11,-10,5),new Vector3(0,1,0));
  expect(lock.active(front)?.resolve(ray,0)).toEqual([8,3,5]);
  expect(lock.active(front)?.resolve(ray,0,[50,20,7])).toEqual([8,3,7]);
  const top={...scope,pane:"top" as const};
  expect(lock.begin(top,[8,3,2],true)).toBe(true);
  expect(lock.active(top)?.resolve(new Ray(new Vector3(8,3,10),new Vector3(0,0,-1)),0)).toBeUndefined();
  lock.clear();expect(lock.active(top)).toBeUndefined();
});
