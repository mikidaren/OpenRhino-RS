import {expect, it} from "vitest";
import {isFaceCopyGrip} from "./faceCopyGrip";

it("recognizes only the Rhino sub-face normal MOVE arrow", () => {
  expect(isFaceCopyGrip("move", 2, "face", false)).toBe(true);
  expect(isFaceCopyGrip("extrude", 2, "face", false)).toBe(false);
  expect(isFaceCopyGrip("move", 1, "face", false)).toBe(false);
  expect(isFaceCopyGrip("move", 2, "edge", false)).toBe(false);
  expect(isFaceCopyGrip("move", 2, "face", true)).toBe(false);
});
