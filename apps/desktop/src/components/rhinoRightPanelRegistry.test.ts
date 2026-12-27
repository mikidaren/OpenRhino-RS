import { describe, expect, it } from "vitest";
import { DEFAULT_RHINO_RIGHT_PANELS, RHINO_RAIL_PREFERENCES, RHINO_RIGHT_PANELS, TOMO_RIGHT_EXTENSIONS } from "./rhinoRightPanelRegistry";

describe("Rhino 9 right rail registry", () => {
  it("includes the 31 native panels in PRD order", () => {
    expect(RHINO_RIGHT_PANELS.map(entry => entry[0])).toEqual([
      "DraftAngle", "Zebra", "EdgeAnalysis", "EdgeContinuity", "Mark", "Materials", "Lights", "GroundPlane",
      "PointDeviation", "BoxEdit", "Direction", "Worksession", "Notes", "Thickness", "Environments",
      "EnvironmentMap", "Calculator", "Tutorials", "MacroEditor", "Libraries", "Snapshots", "CurvatureAnalysis",
      "CurvatureGraph", "SoftTransform", "Properties", "Help", "Sun", "Textures", "Notifications", "Layers",
      "LayerStateManager",
    ]);
  });
  it("keeps extensions opt-in and wires all seven real panels by default", () => {
    expect(TOMO_RIGHT_EXTENSIONS.map(entry => entry[0])).toEqual(["TomoAI", "BlueprintParameters", "QuantityTakeoff", "PluginExtensions", "TomoAsset", "KineticTimeline"]);
    expect(DEFAULT_RHINO_RIGHT_PANELS).toEqual([
      "Properties", "Layers", "Materials", "Sun", "LayerStateManager", "BlueprintParameters", "TomoAI", "Help",
    ]);
    expect(DEFAULT_RHINO_RIGHT_PANELS).not.toContain("TomoAsset");
    expect(DEFAULT_RHINO_RIGHT_PANELS).not.toContain("KineticTimeline");
  });
  it("bumps the rail preference key so stale 3-panel caches are ignored", () => {
    expect(RHINO_RAIL_PREFERENCES).toBe("tomo3d.rhino9.panelRail.v2");
  });
});
