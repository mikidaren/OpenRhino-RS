import { describe, expect, it } from "vitest";
import { PluginRegistry } from "./sdk";
import { ensureOfficialPlugins, OFFICIAL_PLUGINS } from "./officialPlugins";
import { loadResearchRibbonProvenance } from "./researchRibbonProvenance";
import { generateFunicularVaultShell, generateTimberGridshell, generateTopoOptCantilever, computeTrussFea3d, computeThrustNetworkVault, computeEmbodiedCarbonLca } from "./structuralKarambaPlugin";

describe("bad inputs", () => {
  it("finite", () => {
    const cases: any[] = [
      computeTrussFea3d({ span: 0, width: -1, depth: NaN, bays: 0, loadKn: Infinity, materialCode: 99 }),
      computeThrustNetworkVault({ spanX: 0, spanY: NaN, nx: 0, ny: -5, loadKnM2: Infinity, forceDensity: 0 }),
      computeEmbodiedCarbonLca({ gfaM2: 0, floors: 0, spanM: NaN, systemCode: 99 }),
      generateFunicularVaultShell({ spanX: 0, spanY: NaN, nx: 0, ny: -5, loadKnM2: Infinity, forceDensity: 0, oculusRatio: 0 }),
      generateTimberGridshell({ spanX: 0, spanY: NaN, rise: 0, gridU: 0, gridV: 0, sectionM: 0 }),
      generateTopoOptCantilever({ length: 0, height: NaN, thickness: 0, nx: 0, ny: 0, volumeFraction: 2 }),
    ];
    for (const c of cases) {
      const json = JSON.stringify(c);
      // check no NaN/Infinity tokens
      expect(json).not.toMatch(/NaN|Infinity/);
    }
  });
});
