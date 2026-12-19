import {expect,it} from "vitest";
import {preloadSketchRectangleProjectCodec,readySketchRectangleProjectCodec} from "./sketchRectangleProjectCodec";

it("loads the genuine project codec only after explicit preparation and provides one synchronous receipt",async()=>{
  expect(readySketchRectangleProjectCodec()).toBeUndefined();
  const pending=preloadSketchRectangleProjectCodec();
  expect(preloadSketchRectangleProjectCodec()).toBe(pending);
  expect(readySketchRectangleProjectCodec()).toBeUndefined();
  const codec=await pending;
  expect(readySketchRectangleProjectCodec()).toBe(codec);
  const {rectangleProjectFixture}=await import("./sketchRectangleProjectFixture");
  const expected=rectangleProjectFixture(-2);
  const decoded=codec.deserializeSketchRectangleProject(expected.text);
  expect(decoded).toMatchObject({ok:true,project:{name:"Authoring lift"},owners:expected.owners});
});
