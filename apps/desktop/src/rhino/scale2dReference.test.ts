import { expect, it } from "vitest";
import {applyInteractivePoint as pick, applyInteractiveTextInput as typeAtStep, startInteractiveSession as start} from "./interactive";

it("Scale2D Copy never treats a zero XY reference as a request for a duplicate in place", () => {
  const base = pick(start("Scale2D",{Copy:"Yes"},["m"]), [1,2,3],"Default",[]).session!;
  const retry = pick(base,[1,2,3],"Default",[]).session!;
  const ref = pick(retry,[1,4,3],"Default",[]);
  expect(ref.transformAction).toBeUndefined();
  expect(pick(ref.session!,[5,2,3],"Default",[]).transformAction).toMatchObject({kind:"scale2d",scaleFactor:2,copy:true,targetIds:["m"]});
});

it("keeps reference picks and Copy when an unsupported named value is entered", () => {
  const base = pick(start("Scale2D",{Copy:"Yes"},["m"]), [1,2,3],"Default",[]).session!;
  const ref = pick(base,[3,2,3],"Default",[]).session!;
  for (const raw of ["ScaleX=5", "ScaleY=7", "Center=5,5,5", "Copy=maybe"]) {
    const options = typeAtStep(ref,raw,[0,0,0],"Default",[]);
    expect(options.session).toStrictEqual(ref);
    expect(options.status).toBe("continue");
    expect(options.transformAction).toBeUndefined();
    expect(options.logMessage).toMatch(/only Copy|use Copy=Yes/);
  }
  const finish=pick(ref,[5,2,3],"Default",[]);
  expect(finish.transformAction).toMatchObject({kind:"scale2d",scaleFactor:2,copy:true,targetIds:["m"]});
});

it("still honors a live valid Copy change without discarding the reference", () => {
  const base = pick(start("Scale2D",{Copy:"Yes"},["m"]), [1,2,3],"Default",[]).session!;
  const ref = pick(base,[3,2,3],"Default",[]).session!;
  const updated = typeAtStep(ref,"Copy=off",[0,0,0],"Default",[]).session!;
  expect(updated.pickedPoints).toEqual(ref.pickedPoints);
  expect(pick(updated,[5,2,3],"Default",[]).transformAction).toMatchObject({scaleFactor:2,copy:false});
});
