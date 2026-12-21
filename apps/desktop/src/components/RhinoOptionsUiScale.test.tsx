import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import { GRAPHICS_QUALITY_STORAGE_KEY } from "../viewport/graphicsQuality";
import RhinoOptionsModal from "./RhinoOptionsModal";

vi.mock("../rhino/interactionPreference", () => ({useViewportInteractionProfile: () => "rhino"}));
vi.mock("../rhino/wallCutPreference", () => ({useWallCutPreference: () => false,setWallCutEnabled: () => {}}));
afterEach(()=>vi.unstubAllGlobals());

const render = (uiScale?: number) => {
  if (uiScale !== undefined) vi.stubGlobal("window", {
    localStorage:{getItem:(key:string)=>key===GRAPHICS_QUALITY_STORAGE_KEY?JSON.stringify({uiScale}):null},
  });
  return renderToStaticMarkup(<RhinoOptionsModal open initialSection="appearance" options={DEFAULT_RHINO_OPTIONS}
    onChange={()=>{}} onResetDefaults={()=>{}} onClose={()=>{}}/>);
};

function scaleButtons(markup: string) {
  return [...markup.matchAll(/<button[^>]*aria-pressed="(true|false)"[^>]*>(\d+%(?: \(default\))?)<\/button>/g)]
    .map(m=>({label:m[2],selected:m[1]==="true"}));
}

it("renders the four Rhino presets in the real Options appearance pane, defaulting to 135%", ()=>{
  expect(scaleButtons(render())).toEqual([
    {label:"100%",selected:false},{label:"120%",selected:false},
    {label:"135% (default)",selected:true},{label:"150%",selected:false},
  ]);
});
it("renders a migrated legacy setting and a reopened explicit preference as the pressed option", ()=>{
  expect(scaleButtons(render(1.25)).find(button=>button.selected)?.label).toBe("120%");
  expect(scaleButtons(render(1.5)).find(button=>button.selected)?.label).toBe("150%");
});
