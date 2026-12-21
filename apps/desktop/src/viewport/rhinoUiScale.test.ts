import { afterEach, expect, it, vi } from "vitest";
import { GRAPHICS_QUALITY_STORAGE_KEY, QUALITY_PRESETS, computeAutoUiScale, loadGraphicsQuality, resolveEffectiveUiScale, saveGraphicsQuality } from "./graphicsQuality";

const load = (stored: unknown) => {
  const values = new Map<string,string>();
  if (stored !== undefined) values.set(GRAPHICS_QUALITY_STORAGE_KEY, JSON.stringify(stored));
  vi.stubGlobal("window", {localStorage:{getItem:(k:string)=>values.get(k)??null,setItem:(k:string,v:string)=>values.set(k,v)}});
  return loadGraphicsQuality();
};
afterEach(()=>vi.unstubAllGlobals());

it.each([[900,1],[1920,1.5],[3440,2.5]])("keeps the Rhino default a single 135%% at %s viewport px and DPR %s", (width,dpr) => {
  expect(resolveEffectiveUiScale(load(undefined),width,dpr)).toBe(1.35);
});
it.each([[0,1.35],[1.15,1.2],[1.25,1.2],[1.4,1.35],[1.35,1.35],["1.5",1.35],[null,1.35]])(
  "migrates saved Rhino UI scale %s to %s without touching render resolution", (uiScale,expected) => {
    const model=load({uiScale,renderScale:.75});
    expect(model.renderScale).toBe(.75);
    expect(resolveEffectiveUiScale(model,3500,3)).toBe(expected);
  },
);
it.each([1,1.2,1.35,1.5])("persists and reopens the explicit scale %s independently of DPR", chosen => {
  load(undefined);
  saveGraphicsQuality({...QUALITY_PRESETS.high,uiScale:chosen});
  expect(resolveEffectiveUiScale(loadGraphicsQuality(),720,3)).toBe(chosen);
});
it("does not rescale legacy SketchUp chrome as part of the Rhino defaults", () => {
  expect(resolveEffectiveUiScale(load({uiScale:0}),2560,2,"sketchup")).toBe(computeAutoUiScale(2560,2));
  expect(resolveEffectiveUiScale(load({uiScale:1.25}),2560,2,"sketchup")).toBe(1.25);
});
