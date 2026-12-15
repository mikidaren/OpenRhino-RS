import { expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, startInteractiveSession } from "./interactive";
import { interactiveAffine } from "./interactiveAffine";
import { transformMeshLocal } from "../core/geometry/localOps";
import type { TriMeshData } from "../types/blueprint";

function base(name:string) {
  return applyInteractivePoint(startInteractiveSession(name,{},["roof"]),[0,0,0],"Default",[]).session!;
}

it("preserves current defaults: Mirror/Move replace, continuous Copy appends",()=>{
  for (const name of ["Mirror","Move","Copy"]) {
    const action=applyInteractivePoint(base(name),[2,0,0],"Default",[]).transformAction!;
    const plan=interactiveAffine(action)!;
    expect(plan.copy).toBe(name==="Copy");
    if(name==="Mirror") expect(plan.affine.mirrorNormal?.[1]).toBe(1);
    else expect(plan.affine.translate).toEqual([2,0,0]);
  }
});

it("negative Scale2D reverses two axes, preserving winding on a sloped triangle",()=>{
  const action=applyInteractiveTextInput(base("Scale2D"),"-2",[0,0,0],"Default",[]).transformAction!;
  const mesh:TriMeshData={id:"roof",name:"Roof",layer:"Default",color:[1,2,3],positions:[[0,0,0],[1,0,0],[0,1,1]],
    edges:[],indices:[0,1,2],normals:[]};
  const plan=interactiveAffine(action)!;
  const scaled=transformMeshLocal(mesh,plan.affine);
  expect(scaled.positions[1]?.[0]).toBe(-2);
  expect(scaled.positions[2]?.[1]).toBe(-2);
  expect(scaled.positions[2]?.[2]).toBe(1);
  expect(scaled.indices).toEqual([0,1,2]);
  for(const n of scaled.normals) {
    expect(n[1]).toBeCloseTo(1/Math.sqrt(5),9);
    expect(n[2]).toBeCloseTo(2/Math.sqrt(5),9);
  }
  expect(scaled.normals.length).toBe(3);
});

it("only advertises finishing after a second point, independent of mouse profile", () => {
  for (const name of ["Polyline", "InterpCrv", "Copy"]) {
    const first = applyInteractivePoint(startInteractiveSession(name, {}, ["roof"]), [0,0,0], "Default", []);
    expect(first.logMessage ?? "").not.toMatch(/finish|RMB/);
    const second = applyInteractivePoint(first.session!, [1,0,0], "Default", []);
    expect(second.logMessage).toContain("Enter to finish");
    expect(second.logMessage).not.toContain("RMB");
  }
});
