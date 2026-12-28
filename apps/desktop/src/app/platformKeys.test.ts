import { describe, expect, it, vi } from "vitest";
import { isPlatformFunctionKey, resolveRhinoPlatformShortcut } from "./platformKeys";
import { runRhinoPlatformShortcut } from "./rhinoPlatformShortcutActions";

const press = (code:string, keys = {}) => ({
  code,key:code,ctrlKey:false,altKey:false,metaKey:false,shiftKey:false,...keys,
});

describe("Rhino platform shortcuts", () => {
  it("admits exactly the browser-safe F keys", () => {
    expect(Array.from({length:12},(_,index)=>resolveRhinoPlatformShortcut(press("F"+(index+1)),false))).toEqual([
      undefined,"CommandHistory","Properties",undefined,undefined,"CameraToggle","ToggleGrid",
      "Ortho","Snap","PointsOn",undefined,undefined,
    ]);
  });

  it("adds the native window chords without consuming browser-window shortcuts on web", () => {
    const chords = ["F1","F2","F3","F4","KeyT","KeyW","KeyN","Tab"].map(code=>press(code,{ctrlKey:true}));
    expect(chords.map(e=>resolveRhinoPlatformShortcut(e,false))).toEqual(Array(8).fill(undefined));
    expect(chords.map(e=>resolveRhinoPlatformShortcut(e,true))).toEqual([
      "MaxTop","MaxFront","MaxRight","MaxPerspective","Trim","ZoomWindow","New","NextViewport",
    ]);
    expect(resolveRhinoPlatformShortcut(press("Tab",{ctrlKey:true,shiftKey:true}),true)).toBe("PreviousViewport");
    expect(resolveRhinoPlatformShortcut(press("F1"),true)).toBe("Help");
    expect(resolveRhinoPlatformShortcut(press("F11"),true)).toBe("PointsOff");
    expect(resolveRhinoPlatformShortcut(press("F12"),true)).toBeUndefined();
  });

  it("retains system modifiers and the physical function-key classifier", () => {
    for(const keys of [{altKey:true},{metaKey:true},{shiftKey:true},{ctrlKey:true,altKey:true}]) {
      expect(resolveRhinoPlatformShortcut(press("F7",keys),true)).toBeUndefined();
    }
    expect(resolveRhinoPlatformShortcut(press("",{key:"w",ctrlKey:true}),true)).toBe("ZoomWindow");
    expect(isPlatformFunctionKey({key:"Unidentified",code:"F11"})).toBe(true);
    expect(isPlatformFunctionKey({key:"F",code:"KeyF"})).toBe(false);
  });

  it("routes F9 separately and delegates native Trim to the command dispatcher", () => {
    const p={history:vi.fn(),properties:vi.fn(),toggleAid:vi.fn(),execute:vi.fn(),camera:vi.fn(),pointsSelection:()=>"none" as const,hidePoints:vi.fn(),notice:vi.fn(),zh:false};
    runRhinoPlatformShortcut("ToggleGrid",p);
    runRhinoPlatformShortcut("Ortho",p);
    runRhinoPlatformShortcut("Snap",p);
    expect(p.toggleAid.mock.calls).toEqual([["showGrid"],["ortho"],["gridSnap"]]);
    runRhinoPlatformShortcut("Trim",p);
    expect(p.execute.mock.calls).toEqual([["Trim"]]);
    expect(p.notice).not.toHaveBeenCalled();
  });

  it("uses actual app ports for history/properties, native camera and established command ownership", () => {
    const p={history:vi.fn(),properties:vi.fn(),toggleAid:vi.fn(),execute:vi.fn(),camera:vi.fn(()=>true),pointsSelection:()=>"eligible" as const,hidePoints:vi.fn(),notice:vi.fn(),zh:false};
    for(const key of ["CommandHistory","Properties","NextViewport","ZoomWindow","MaxTop","New","PointsOn","PointsOff"] as const) {
      expect(runRhinoPlatformShortcut(key,p)).toBe(true);
    }
    expect(p.history).toHaveBeenCalledOnce();
    expect(p.properties).toHaveBeenCalledOnce();
    expect(p.camera.mock.calls).toEqual([["nextPane"],["zoomWindow"],["maximizeTop"]]);
    expect(p.execute.mock.calls).toEqual([["New"],["PointsOn"],["PointsOff"]]);
    expect(p.hidePoints).not.toHaveBeenCalled();
  });
  it.each(["exact","none"] as const)("routes native and postselection requests through the command dispatcher (%s)", (capability) => {
    const p={history:vi.fn(),properties:vi.fn(),toggleAid:vi.fn(),execute:vi.fn(),camera:vi.fn(),
      pointsSelection:()=>capability,hidePoints:vi.fn(),notice:vi.fn(),zh:false};
    expect(runRhinoPlatformShortcut("PointsOn",p)).toBe(true);
    expect(p.execute).toHaveBeenCalledWith("PointsOn");
    expect(p.hidePoints).not.toHaveBeenCalled();
    expect(p.notice).not.toHaveBeenCalled();
  });
});

it.each(Array.from({ length: 12 }, (_, i) => "F"+(i+1)))("reserves %s from either key field", code => {
  expect(isPlatformFunctionKey({ key: code, code: "" })).toBe(true);
  expect(isPlatformFunctionKey({ key: "Unidentified", code })).toBe(true);

});
it.each([["f","KeyF"],["F","KeyF"],["F13","F13"],["z","KeyZ"],[",","Comma"],["Enter","Enter"]])(
  "leaves ordinary input %s unchanged", (key,code) => {
  expect(isPlatformFunctionKey({key,code})).toBe(false);
});
