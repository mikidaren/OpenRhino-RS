import {describe,expect,it} from "vitest";
import {isSubObjectPick,selectionMode,sketchUpSelectModifier} from "./selectionGesture";

describe("viewport selection gestures",()=>{
  const key=(shiftKey=false,ctrlKey=false)=>({shiftKey,ctrlKey});
  it("keeps existing Rhino add/remove and separately routes Ctrl+Shift to components",()=>{
    expect(selectionMode(key())).toBe("replace");
    expect(selectionMode(key(true))).toBe("add");
    expect(selectionMode(key(false,true))).toBe("remove");
    expect(isSubObjectPick(key(true,true),"rhino",false)).toBe(true);
    expect(isSubObjectPick(key(true,false),"rhino",false)).toBe(false);
  });
  it("keeps SketchUp Shift toggle, additive platform key and combo subtract, without inadvertently selecting a face",()=>{
    expect(selectionMode(key(),true,"sketchup")).toBe("replace");
    expect(selectionMode(key(true),true,"sketchup")).toBe("toggle");
    expect(selectionMode(key(false,true),true,"sketchup")).toBe("add");
    expect(selectionMode(key(true,true),true,"sketchup")).toBe("remove");
    expect(isSubObjectPick(key(true,true),"sketchup",false)).toBe(false);
    expect(isSubObjectPick(key(true,true),"sketchup",true)).toBe(true);
  });
  it("does not clear selection on modified misses and uses Option only on macOS",()=>{
    expect(selectionMode(key(),false,"sketchup")).toBe("replace");
    expect(selectionMode(key(true),false,"sketchup")).toBeNull();
    expect(selectionMode(key(false,true),false,"sketchup")).toBeNull();
    expect(selectionMode(key(true,true),false,"sketchup")).toBeNull();
    const ctrl={ctrlKey:true,altKey:false}, option={ctrlKey:false,altKey:true};
    expect(sketchUpSelectModifier(ctrl,false)).toBe(true);
    expect(sketchUpSelectModifier(option,false)).toBe(false);
    expect(sketchUpSelectModifier(option,true)).toBe(true);
    expect(sketchUpSelectModifier(ctrl,true)).toBe(false);
  });
});
