import {it,expect} from "vitest";
import {PointerOwner} from "./pointerOwner";

it.each(["selecting","orbiting","picking","dragging"] as const)("protects %s from competing listeners and foreign pointers",mode=>{
  const owner=new PointerOwner();
  const route=mode==="dragging"?"gumball":"canvas";
  const other=route==="canvas"?"gumball":"canvas";
  expect(owner.begin(mode,4)).toBe(true);
  expect(owner.begin("selecting",9)).toBe(false);
  expect(owner.owns(route,9)).toBe(false);
  expect(owner.end(route,9)).toBe(false);
  expect(owner.end(other,4)).toBe(false);
  expect(owner.mode).toBe(mode);
  expect(owner.end(route,4)).toBe(true);
  expect(owner.mode).toBe("idle");
  expect(owner.end(route,4)).toBe(false);
});
it("consumes cancellation once, independent of the late window release",()=>{
  const owner=new PointerOwner();
  owner.begin("dragging",1);
  expect(owner.cancel("canvas")).toBe(false);
  expect(owner.cancel("gumball")).toBe(true);
  expect(owner.cancel("gumball")).toBe(false);
  expect(owner.begin("orbiting",1)).toBe(true);
  expect(owner.end("gumball",1)).toBe(false);
  expect(owner.end("canvas",1)).toBe(true);
});
