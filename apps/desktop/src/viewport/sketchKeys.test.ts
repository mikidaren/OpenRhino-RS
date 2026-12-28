import { expect, it } from "vitest";
import { canSketchPullReplace, sketchKey } from "./sketchKeys";

it("starts or switches ordinary viewport tools, never acting as the Push/Pull picker", () => {
  for (const [key, name] of [["l", "Line"], ["R", "Rectangle"], ["c", "Circle"], ["a", "Arc"], ["m", "Move"], ["Q", "Rotate"], ["s", "Scale"], ["f", "Offset"], ["t", "Distance"], ["e", "Delete"], ["g", "Group"]]) {
    expect(sketchKey({key}, "idle")).toBe(name);
    expect(sketchKey({key}, "busy")).toBeNull();
    expect(sketchKey({key}, "drawing")).toBe(name);
    expect(sketchKey({key, repeat: true}, "drawing")).toBe("consume");
    expect(sketchKey({key, repeat: true}, "idle")).toBe("consume");
  }
  expect(sketchKey({key:"p"}, "idle")).toBeNull();
  expect(sketchKey({key:"b"}, "idle")).toBe("materials");
  expect(sketchKey({key:"B"}, "drawing")).toBe("materials");
  expect(sketchKey({key:"b"}, "busy")).toBeNull();
  expect(sketchKey({key:"b", repeat:true}, "idle")).toBe("consume");
  expect(sketchKey({key:"Z", shiftKey:true}, "idle")).toBe("ZoomExtents");
  expect(sketchKey({key:"Z", shiftKey:true}, "drawing")).toBe("ZoomExtents");
  expect(sketchKey({key:"Z", shiftKey:true}, "busy")).toBeNull();
  expect(sketchKey({key:"Z", shiftKey:true, repeat:true}, "idle")).toBe("consume");
  expect(sketchKey({key:"l", shiftKey:true}, "idle")).toBeNull();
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

it("hands Push/Pull only an unanchored SketchUp Pencil", () => {
  const ready={commandName:"Line",sketchPencil:true,pickedPoints:[]};
  expect(canSketchPullReplace(ready)).toBe(true);
  expect(canSketchPullReplace({...ready,pickedPoints:[[0,0,0]]})).toBe(false);
  expect(canSketchPullReplace({...ready,sketchPencil:false})).toBe(false);
  expect(canSketchPullReplace({...ready,commandName:"Rectangle"})).toBe(false);
});

it("maps K to toggleXRay when idle or drawing, consumes repeat, and ignores busy", () => {
  expect(sketchKey({ key: "k" }, "idle")).toBe("toggleXRay");
  expect(sketchKey({ key: "K" }, "drawing")).toBe("toggleXRay");
  expect(sketchKey({ key: "k", repeat: true }, "idle")).toBe("consume");
  expect(sketchKey({ key: "k", repeat: true }, "drawing")).toBe("consume");
  expect(sketchKey({ key: "k" }, "busy")).toBeNull();
});
