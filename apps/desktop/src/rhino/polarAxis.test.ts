import { expect, it } from "vitest";
import { WORLD_FRONT_CPLANE, WORLD_RIGHT_CPLANE } from "../viewport/cplane";
import { affinePointTransform } from "../core/geometry/localOps";
import { parsePolarAxis, polarCenter } from "./polarAxis";
import { polarTransforms } from "./polarCopies";
import { applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, finishInteractiveSession, startInteractiveSession } from "./interactive";
import type { CurveData } from "../types/blueprint";

it("keeps world Z default and rejects unsupported orientation and axis syntax",()=>{
  expect(parsePolarAxis({},WORLD_FRONT_CPLANE).normal).toBeUndefined();
  const invalid:Record<string,string>[]=[{Axis:"arbitrary"},{Rotate:"No"},{Orientation:"No"},{UseLastAxis:"Yes"}];
  for (const options of invalid) {
    expect(parsePolarAxis(options,WORLD_FRONT_CPLANE).error).toBeTruthy();
  }
  expect(polarCenter("1000mm,0m,-25cm")).toEqual([1,0,-.25]);
  expect(polarCenter("1,,2")).toBeNull();
});

it("uses one CPlane normal for both preview and commit around a non-origin center",()=>{
  const line:CurveData={id:"a",kind:"Line",closed:false,points:[{x:8,y:5,z:0},{x:7,y:5,z:0}]};
  for (const plane of [WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE]) {
    const options={Count:"4",Axis:"CPlane"};
    const start=startInteractiveSession("ArrayPolar",options,["a"]);
    start.polarNormal=parsePolarAxis(options,plane).normal;
    const session=applyInteractivePoint(start,[1,0,0],"Default",[]).session!;
    const ghost=computeInteractivePreview(session,[0,0,0],[],[line]).curves[0].points[0];
    const action=finishInteractiveSession(session,"Default").transformAction!;
    const matrix=polarTransforms(action.pivot!,4,360,undefined,action.polarNormal)[0];
    const committed=affinePointTransform(matrix)([8,5,0]);
    expect(committed).toEqual([ghost.x,ghost.y,ghost.z]);
    const expected=plane===WORLD_FRONT_CPLANE?[1,5,7]:[8,0,5];
    committed.forEach((v,i)=>expect(v).toBeCloseTo(expected[i],10));
    const refused=applyInteractiveTextInput(session,"Rotate=No",[0,0,0],"Default",[]);
    expect(refused.logMessage).toMatch(/unsupported/i);
    expect(refused.status).toBe("continue");
  }
});
