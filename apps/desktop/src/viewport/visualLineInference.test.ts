import { afterEach,expect,it,vi } from "vitest";
import { Ray,Vector3 } from "three";
import { createVisualLineInference } from "./visualLineInference";
import { registerPencilReference,straightEndpointDirections } from "./exactPencilReferenceV2";
import type { SnapSegment } from "./osnap";
import { WORLD_TOP_CPLANE } from "./cplane";
import type { InteractiveSessionState } from "../types/blueprint";

type Pt=[number,number,number];
const session={commandName:"Line",pickedPoints:[[8,3,2]],pickConstraint:{kind:"cplane"},options:{},stepIndex:1} as InteractiveSessionState;
const scope={session,pane:"perspective" as const,plane:WORLD_TOP_CPLANE,revision:1,layout:"single" as const};
const ray=(p:Pt)=>new Ray(new Vector3(p[0],p[1],p[2]+10),new Vector3(0,0,-1));
function host(){
  vi.useFakeTimers();const acquired=vi.fn();
  const control=createVisualLineInference({scope:()=>scope,schedule:setTimeout,cancel:clearTimeout,acquired});
  return {control,acquired};
}
afterEach(()=>vi.useRealTimers());

it("Shift latches the certified sloping straight endpoint and releases to free picking",()=>{
  const {control}=host(),segments:SnapSegment[]=[];
  registerPencilReference(segments,"actual-line",[8,3,2],[9,5,5]);
  const donors=()=>straightEndpointDirections(segments,[8,3,2]);
  const p=control.resolve(scope,true,ray([10,7,8]),donors)!;
  expect(p.line.kind).toBe("extension");
  expect(p.point![2]).toBeCloseTo(8);
  const reverse=control.resolve(scope,true,ray([7,1,-1]),donors)!;
  expect(reverse.point![0]).toBeCloseTo(7);expect(reverse.point![2]).toBeCloseTo(-1);
  expect(control.resolve(scope,false,ray([10,7,8]),donors)).toBeUndefined();
});

it("only acquires a stable real reference after a full second and projects both directions",()=>{
  const {control,acquired}=host();
  control.observe(scope,{kind:"End",point:[9,5,5]});
  vi.advanceTimersByTime(999);expect(acquired).not.toHaveBeenCalled();
  control.observe(scope,{kind:"End",point:[9,5,5]});
  vi.advanceTimersByTime(1);expect(acquired).toHaveBeenCalledTimes(1);
  for(const p of [[11,9,11],[7,1,-1]] as Pt[]){
    const hit=control.resolve(scope,false,ray(p),()=>[])!;
    expect(hit.line.kind).toBe("hover");expect(hit.point![2]).toBeCloseTo(p[2]);
  }
  const held=control.resolve(scope,true,ray([10,3,2]),()=>[[9,3,2]])!;
  expect(held.line.kind).toBe("extension");
  expect(control.resolve(scope,false,ray([11,9,11]),()=>[])?.line.kind).toBe("hover");
  expect(control.resolve({...scope,session:{...session,stepIndex:2}},false,ray([11,9,11]),()=>[])).toBeUndefined();
});

it("does not acquire grid/zero-length or short interrupted hover",()=>{
  const {control,acquired}=host();
  control.observe(scope,{kind:"Grid",point:[9,5,5]});vi.advanceTimersByTime(1500);
  control.observe(scope,{kind:"End",point:[8,3,2]});vi.advanceTimersByTime(1500);
  control.observe(scope,{kind:"End",point:[9,5,5]});vi.advanceTimersByTime(900);
  control.observe(scope,null);vi.advanceTimersByTime(200);
  expect(acquired).not.toHaveBeenCalled();
});
