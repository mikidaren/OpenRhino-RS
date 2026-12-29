import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async SpaceSyntaxVGA({ optNum, host: { finishCreatedMesh, log } }) {
    const ucl = await import("../uclSpaceSyntaxPlugin");
    const width = optNum(["Width"], 120);
    const depth = optNum(["Depth"], 80);
    const floorplanOptions = {
      width,
      depth,
      anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], 4)),
      atriumRatio: optNum(["AtriumRatio", "Atrium"], 0.18),
      shopCount: Math.trunc(optNum(["Shops", "ShopCount"], 24)),
    };
    const plan = ucl.generateCommercialFloorplan(floorplanOptions);
    finishCreatedMesh(ucl.commercialFloorplanHeatmapMesh(plan), "SpaceSyntax VGA Heatmap");
    log(
      "result",
      `SpaceSyntaxVGA: mean integration ${plan.vgaMeanIntegration.toFixed(2)}, intelligibility R^2 ${plan.vgaIntelligibilityR2.toFixed(3)} ` +
        `over ${plan.vgaReport.freeCellCount} free cells — integration heatmap added to the scene.`,
    );
    return true;
  },
  async CommercialFloorplan({ optNum, host: { finishCreatedMesh, log } }) {
    const ucl = await import("../uclSpaceSyntaxPlugin");
    const width = optNum(["Width"], 120);
    const depth = optNum(["Depth"], 80);
    const floorplanOptions = {
      width,
      depth,
      anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], 4)),
      atriumRatio: optNum(["AtriumRatio", "Atrium"], 0.18),
      shopCount: Math.trunc(optNum(["Shops", "ShopCount"], 24)),
    };
    const result = ucl.generateCommercialFloorplan(floorplanOptions);
    finishCreatedMesh(result.mesh, "Commercial Floorplan");
    log(
      "result",
      `CommercialFloorplan: ${result.shopCount} shops (${result.actualAnchorCount} anchors), atrium ratio ${result.actualAtriumRatio.toFixed(2)}, ` +
        `VGA mean integration ${result.vgaMeanIntegration.toFixed(2)}.`,
    );
    return true;
  },
};
