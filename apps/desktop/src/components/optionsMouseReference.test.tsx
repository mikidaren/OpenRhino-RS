import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";
import RhinoOptionsModal from "./RhinoOptionsModal";
import {
  setSuperLineFaceSplitEnabled, superLineFaceSplitPreference, useSuperLineFaceSplitPreference,
} from "../rhino/superLineFaceSplitPreference";

it("renders the default-off SuperLine snapshot on the server even with a local opt-in", () => {
  vi.stubGlobal("localStorage", { setItem: vi.fn() });
  const FaceSplitState = () => <span>{useSuperLineFaceSplitPreference().enabled ? "on" : "off"}</span>;
  try {
    expect(setSuperLineFaceSplitEnabled(true)).toBe(true);
    expect(superLineFaceSplitPreference().enabled).toBe(true);
    expect(renderToStaticMarkup(<FaceSplitState />)).toBe("<span>off</span>");
  } finally {
    setSuperLineFaceSplitEnabled(false);
    vi.unstubAllGlobals();
  }
});

const state = vi.hoisted(() => ({ profile: "rhino" }));
vi.mock("../rhino/interactionPreference", () => ({ useViewportInteractionProfile: () => state.profile }));
vi.mock("../rhino/wallCutPreference", () => ({ useWallCutPreference: () => false }));

function keyboard(profile: string, language: "zh-CN" | "en") {
  state.profile = profile;
  const options = {...DEFAULT_RHINO_OPTIONS, appearance:{...DEFAULT_RHINO_OPTIONS.appearance, language}};
  return renderToStaticMarkup(<RhinoOptionsModal open initialSection="keyboard" options={options}
    onChange={() => {}} onResetDefaults={() => {}} onClose={() => {}} />);
}

it("describes click versus drag using the active profile rather than a held middle button", () => {
  const rhino = keyboard("rhino","en");
  expect(rhino).toContain("MMB click");
  expect(rhino).toContain("MMB drag");
  expect(rhino).not.toContain("toolbar (hold)");
  expect(rhino).not.toContain("Gumball on/off");
  const sketch = keyboard("sketchup","zh-CN");
  expect(sketch).toContain("Shift+中键拖动");
  expect(sketch).toContain("M / Q / S");
  expect(sketch).not.toMatch(/长按|中键单击|Gumball 开关/);
});
