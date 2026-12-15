import { expect, it } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../../core/geometry/subd";
import { canMeasureVolume } from "../../core/meshVolumeGate";
import { trimMesh, trimPlane } from "./trimMesh";

const box={...subdCageToMesh({...createSubDBoxCage(2,2,2),smooth:false},"source"),layer:"Envelope"};
it("requires explicit axis, point and kept side",()=>{
  for(const args of ["","Axis=X","Axis=X Point=0,0,0","Axis=X Point=0,0,0 Keep=bad","Axis=W Point=0,0,0 Keep=Positive"])
    expect(()=>trimPlane(args,"m")).toThrow();
  expect(trimPlane("Keep = Negative Point=250, 0, 0 Axis=X","mm")).toEqual({plane:{axis:0,value:.25},side:1});
});
it("changes only the intended side and preserves its identity without closing the shell",()=>{
  for(const [direction,positive] of [["Positive",true],["Negative",false]] as const){
    const clipped=trimMesh(box,trimPlane("Axis=X Point=0.25,0,0 Keep="+direction,"m"));
    expect(clipped).toMatchObject({id:box.id,name:box.name,layer:"Envelope"});
    const xs=clipped.positions.map(p=>p[0]);
    expect(positive ? Math.min(...xs) : Math.max(...xs)).toBe(.25);
    expect(canMeasureVolume(clipped,4)).toBe(false);
  }
  expect(()=>trimMesh(box,trimPlane("Axis=X Point=50,0,0 Keep=Positive","m"))).toThrow();
});
