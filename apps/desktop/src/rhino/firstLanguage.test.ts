import {afterEach, expect, it, vi} from "vitest";
import {DEFAULT_RHINO_OPTIONS, loadRhinoOptions} from "./arch";

afterEach(()=>vi.unstubAllGlobals());

function initial(locale:string, saved:string|null=null) {
  vi.stubGlobal("window", {
    navigator: {language:locale},
    localStorage: {getItem:()=>saved},
  });
  return loadRhinoOptions().appearance.language;
}

it("uses Simplified Chinese on a new profile without mutating shared defaults",()=>{
  for(const locale of ["zh","zh-CN","zh-SG","zh-Hans","zh-Hans-CN"]) expect(initial(locale)).toBe("zh-CN");
  for(const locale of ["en-US","ja","zh-Hant","zh-TW","zh-HK"]) expect(initial(locale)).toBe("en");
  expect(DEFAULT_RHINO_OPTIONS.appearance.language).toBe("en");
});
it("keeps saved preferences and legacy fallback regardless of locale",()=>{
  expect(initial("zh-CN",'{"appearance":{"language":"en"}}')).toBe("en");
  expect(initial("en-US",'{"appearance":{"language":"zh-CN"}}')).toBe("zh-CN");
  expect(initial("zh-CN","{}")).toBe("en");
});
