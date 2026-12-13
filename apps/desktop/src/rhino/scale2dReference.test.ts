import { expect, it } from "vitest";
import {applyInteractivePoint as pick, startInteractiveSession as start} from "./interactive";

it("Scale2D Copy never treats a zero XY reference as a request for a duplicate in place", () => {
  const base = pick(start("Scale2D",{Copy:"Yes"},["m"]), [1,2,3],"Default",[]).session!;
  const retry = pick(base,[1,2,3],"Default",[]).session!;
  const ref = pick(retry,[1,4,3],"Default",[]);
  expect(ref.transformAction).toBeUndefined();
  expect(pick(ref.session!,[5,2,3],"Default",[]).transformAction).toMatchObject({kind:"scale2d",scaleFactor:2,copy:true,targetIds:["m"]});
});
