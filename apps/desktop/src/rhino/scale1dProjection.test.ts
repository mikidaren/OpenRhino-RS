import * as THREE from "three";
import { computeInteractivePoint, type ComputeInteractivePointContext } from "../viewport/osnap";
import {expect,it} from "vitest";
import {applyInteractiveTextInput,applyInteractivePoint,computeInteractivePreview,startInteractiveSession} from "./interactive";

function reference() {
  const s=startInteractiveSession("Scale1D",{Copy:"Yes"},["roof"]);
  const base=applyInteractivePoint(s,[0,0,0],"Default",[]).session!;
  return applyInteractivePoint(base,[0,0,3],"Default",[]).session!;
}

it("a near-perpendicular viewport ray rounds to flat, not a tiny negative reflection",()=>{
  const s=reference();
  const camera=new THREE.OrthographicCamera(-5,5,5,-5,.01,100);
  camera.position.set(0,-10,0);
  camera.up.set(0,0,1);
  camera.lookAt(0,0,0);
  camera.updateMatrixWorld();
  const ctx:ComputeInteractivePointContext={
    session:s,panes:new Map([["front",{camera,target:new THREE.Vector3()}]]),
    aids:{gridSnap:false,planar:false} as ComputeInteractivePointContext["aids"],
    options:undefined,layout:"single",canvasWrapEl:null,
    ndcForClient:(_x,y)=>new THREE.Vector2(.2,y),findOsnapHit:()=>null,
  };
  const pick=(y:number)=>computeInteractivePoint(0,y,"front",false,ctx)!.point;
  for(const y of [-1e-14,1e-14]) {
    const p=pick(y);
    expect(applyInteractivePoint(s,p,"Default",[]).transformAction).toMatchObject({scaleFactor:0,copy:true});
    expect(computeInteractivePreview(s,p,[]).markers.slice(-1)[0]?.[2]).toBe(0);
  }
  expect(pick(-1e-9)[2]).toBeLessThan(0);
});

it("preserves an intentionally tiny axial movement and explicit signed factor",()=>{
  const s=reference();
  expect(applyInteractivePoint(s,[0,0,-6e-14],"Default",[]).transformAction?.scaleFactor).toBe(-6e-14/3);
  expect(applyInteractiveTextInput(s,"2,0,-0.00000000000006",[0,0,0],"Default",[]).transformAction?.scaleFactor).toBe(-6e-14/3);
  expect(applyInteractiveTextInput(s,"-0.00000000000006m",[0,0,0],"Default",[]).transformAction?.scaleFactor).toBe(-6e-14/3);
  s.options.__scaleFactor="-2e-14";
  expect(applyInteractivePoint(s,[2,0,0],"Default",[]).transformAction?.scaleFactor).toBe(-2e-14);
});
