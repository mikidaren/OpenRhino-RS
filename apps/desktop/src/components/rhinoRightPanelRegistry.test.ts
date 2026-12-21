import { describe, expect, it } from "vitest";
import { DEFAULT_RHINO_RIGHT_PANELS, RHINO_RIGHT_PANELS, TOMO_RIGHT_EXTENSIONS } from "./rhinoRightPanelRegistry";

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
  it("keeps extensions opt-in and separate from exactly three default panels", () => {
    expect(TOMO_RIGHT_EXTENSIONS.map(entry => entry[0])).toEqual(["BlueprintParameters", "QuantityTakeoff", "PluginExtensions"]);
    expect(DEFAULT_RHINO_RIGHT_PANELS).toEqual(["Properties", "Layers", "Help"]);
  });
});
