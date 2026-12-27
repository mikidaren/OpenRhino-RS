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

it("migrates legacy saved options without precision guard fields to safe defaults", () => {
  useStorage({ units: "m", modelingAids: { gridSnapStep: 1, orthoAngleDeg: 45 } });
  const options = loadRhinoOptions();
  expect(options.modelingAids.precisionGuard).toBe(true);
  expect(options.modelingAids.precisionGuardAngleDeg).toBe(2);
});

it("round-trips explicit precision guard settings through save and load", () => {
  useStorage({});
  const saved = {
    ...loadRhinoOptions(),
    modelingAids: { ...DEFAULT_RHINO_OPTIONS.modelingAids, precisionGuard: false, precisionGuardAngleDeg: 1.5 },
  };
  saveRhinoOptions(saved);
  const loaded = loadRhinoOptions();
  expect(loaded.modelingAids.precisionGuard).toBe(false);
  expect(loaded.modelingAids.precisionGuardAngleDeg).toBe(1.5);
});

it("clamps out-of-range precision guard angles to [0.25, 5]", () => {
  useStorage({ modelingAids: { precisionGuardAngleDeg: 99 } });
  expect(loadRhinoOptions().modelingAids.precisionGuardAngleDeg).toBe(5);
  useStorage({ modelingAids: { precisionGuardAngleDeg: -5 } });
  expect(loadRhinoOptions().modelingAids.precisionGuardAngleDeg).toBe(0.25);
});

it("renders the Precision Guard toggle in the modeling section in English and Chinese", () => {
  const en = renderToStaticMarkup(
    <RhinoOptionsModal open initialSection="modeling" options={DEFAULT_RHINO_OPTIONS}
      onChange={() => {}} onResetDefaults={() => {}} onClose={() => {}} />,
  );
  expect(en).toContain("Precision snap &amp; axis guard");
  const zhOptions = { ...DEFAULT_RHINO_OPTIONS, appearance: { ...DEFAULT_RHINO_OPTIONS.appearance, language: "zh-CN" as const } };
  const zh = renderToStaticMarkup(
    <RhinoOptionsModal open initialSection="modeling" options={zhOptions}
      onChange={() => {}} onResetDefaults={() => {}} onClose={() => {}} />,
  );
  expect(zh).toContain("建模精度保护（防微偏）");
});
