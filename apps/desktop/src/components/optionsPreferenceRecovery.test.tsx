import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";
import { DEFAULT_RHINO_OPTIONS, loadRhinoOptions, saveRhinoOptions } from "../rhino/arch";
import RhinoOptionsModal from "./RhinoOptionsModal";

vi.mock("../rhino/interactionPreference", () => ({ useViewportInteractionProfile: () => "rhino" }));
vi.mock("../rhino/wallCutPreference", () => ({ useWallCutPreference: () => false }));

afterEach(() => vi.unstubAllGlobals());

function useStorage(initial: unknown) {
  const entries = new Map([["tomo3d.rhinoOptions.v1", JSON.stringify(initial)]]);
  vi.stubGlobal("window", {
    localStorage: {
      getItem: (key: string) => entries.get(key) ?? null,
      setItem: (key: string, value: string) => entries.set(key, value),
    },
    navigator: { language: "en-US" },
  });
}

it("opens Options after a saved view preference replaces a section with null", () => {
  useStorage({ displayPrecision: 3, displayOverrides: null });
  const options = loadRhinoOptions();
  expect(options.displayPrecision).toBe(3);
  expect(() => renderToStaticMarkup(
    <RhinoOptionsModal open initialSection="display" options={options}
      onChange={() => {}} onResetDefaults={() => {}} onClose={() => {}} />,
  )).not.toThrow();
  expect(options.displayOverrides).toEqual(DEFAULT_RHINO_OPTIONS.displayOverrides);
});

it("retains valid settings and aliases when invalid fields are restored", () => {
  useStorage({
    units: "cm",
    grid: { count: 75, majorEvery: "ten" },
    appearance: { theme: "rhino-light", language: null },
    render: { sketchUpTimeOffsetMinutes: 90, sketchUpSunForShading: false, envStyle: "night" },
    modelingAids: [],
    customAliases: { ZE: "ZoomExtents", invalid: { command: "Move" } },
  });
  const options = loadRhinoOptions();
  expect(options.units).toBe("cm");
  expect(options.grid).toMatchObject({ count: 75, majorEvery: DEFAULT_RHINO_OPTIONS.grid.majorEvery });
  expect(options.appearance).toMatchObject({ theme: "rhino-light", language: "en" });
  expect(options.render).toMatchObject({ sketchUpTimeOffsetMinutes: 90, sketchUpSunForShading: false, envStyle: "sky" });
  expect(options.modelingAids).toEqual(DEFAULT_RHINO_OPTIONS.modelingAids);
  expect(options.customAliases).toEqual({ ZE: "ZoomExtents" });
  saveRhinoOptions(options);
  expect(loadRhinoOptions()).toEqual(options);
});
