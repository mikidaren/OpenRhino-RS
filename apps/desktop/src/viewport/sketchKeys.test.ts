import { expect, it } from "vitest";
import { sketchKey } from "./sketchKeys";

it("only starts interactive drawing and transform tools from idle, never a default PushPull", () => {
  for (const [key, name] of [["l", "Line"], ["R", "Rectangle"], ["c", "Circle"], ["m", "Move"], ["Q", "Rotate"], ["s", "Scale"]]) {
    expect(sketchKey({key}, "idle")).toBe(name);
    expect(sketchKey({key}, "busy")).toBeNull();
    expect(sketchKey({key}, "drawing")).toBeNull();
    expect(sketchKey({key, repeat: true}, "idle")).toBe("consume");
  }
  expect(sketchKey({key:"p"}, "idle")).toBeNull();
});

it("Space cannot repeat a command or clear a selection", () => {
  expect(sketchKey({key:" "}, "idle")).toBe("consume");
  expect(sketchKey({key:" "}, "drawing")).toBe("cancelDrawing");
  expect(sketchKey({key:" "}, "busy")).toBe("consume");
  expect(sketchKey({key:" ", repeat:true}, "drawing")).toBe("consume");
});

it("does not claim modified, handled or IME input", () => {
  for (const extra of [{ctrlKey:true}, {metaKey:true}, {altKey:true}, {shiftKey:true},
    {defaultPrevented:true}, {isComposing:true}, {keyCode:229}, {key:"Process", code:"KeyL"}])
    expect(sketchKey({key:"l", ...extra}, "idle")).toBeNull();
});
