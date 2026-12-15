import { expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession } from "./interactive";
import { cplaneFromPoints, cplanePointToWorld, WORLD_FRONT_CPLANE } from "../viewport/cplane";

const L="Default";
const first=(session:ReturnType<typeof startInteractiveSession>, point:[number,number,number])=>
  applyInteractivePoint(session,point,L,[]).session!;

it("draws the vertical rectangle preview exactly where the command will commit",()=>{
  const s=first(startInteractiveSession("Rectangle",{},[],null,undefined,WORLD_FRONT_CPLANE),[1,0,2]);
  const p:[number,number,number]=[5,0,5];
  const committed=applyInteractivePoint(s,p,L,[]);
  expect(committed.status).toBe("commit");
  const curve=committed.newCurves![0];
  expect(curve.points).toEqual([{x:1,y:0,z:2},{x:5,y:0,z:2},{x:5,y:0,z:5},{x:1,y:0,z:5}]);
  expect(computeInteractivePreview(s,p,[],[]).curves[0]).toEqual(curve);
});

it("uses local Width Depth through explicit world center on a translated tilted plane",()=>{
  const frame=cplaneFromPoints([1,2,4],[2,2,4],[1,3,5])!;
  const start=startInteractiveSession("Rectangle",{Center:"Yes"},[],null,undefined,frame);
  const p=cplanePointToWorld(frame,1,2);
  const center=applyInteractiveTextInput(start,p.join(","),[0,0,0],L,[]).session!;
  expect(center.pickedPoints[0]).toEqual(p);
  const result=applyInteractiveTextInput(center,"2 3",p,L,[]);
  expect(result.status).toBe("commit");
  expect(result.logMessage).toBe("Rectangle: W 4.0 × D 6.0");
  const corners=result.newCurves![0].points;
  for (const {y,z} of corners) expect(z-y).toBeCloseTo(2,10);
  expect(Math.min(...corners.map(q=>q.x))).toBeCloseTo(0);
});

it("does not silently project a typed world point outside the rectangle plane",()=>{
  const s=first(startInteractiveSession("Rectangle",{},[],null,undefined,WORLD_FRONT_CPLANE),[1,2,3]);
  for (const raw of ["5,4,6", "@4,2,3"]) {
    const result=applyInteractiveTextInput(s,raw,[0,0,0],L,[]);
    expect(result.status).toBe("continue");
    expect(result.newCurves).toBeUndefined();
    expect(result.session?.pickedPoints).toEqual(s.pickedPoints);
    expect(result.logMessage).toMatch(/world point on the rectangle plane/);
  }
  expect(applyInteractiveTextInput(s,"5,2,6",[0,0,0],L,[]).status).toBe("commit");
});
