import { expect, it } from "vitest";
import { explicitTwist } from "./explicitTwist";

it("keeps a mathematical minus in actual Rhino chip values", () => {
  expect(explicitTwist("", { Angle:"−45°", Center:"−3,4,5" }))
    .toEqual(explicitTwist("Angle=-45deg Center=-3,4,5 Axis=0,0,1", {}));
  expect(explicitTwist("", { Angle:"4.5e−1", Center:"−1,2,3" }))
    .toEqual({ angle:0.45, pivot:[-1,2,3] });
});

it.each(["", "–45", "\uFEFF-45", "45rad", "−−4", "4–5", "1e309"])(
  "refuses a malformed chip in its entirety: %s", (Angle) => {
    expect(explicitTwist("", { Angle, Center:"0,0,0" })).toBeNull();
  },
);

it.each(["Angle=bad", "Angle=45 Axis=1,0,0", "Angle=45 Axis=0,0,0",
  "Angle=45 Copy=Yes", "Angle=45 Layer=Other", "Angle=45 Twist=90", "Angle=45 Center=240mm,0,0"])(
  "refuses unsupported explicit arguments: %s", (raw) => {
    expect(explicitTwist(raw, {})).toBeNull();
  },
);
