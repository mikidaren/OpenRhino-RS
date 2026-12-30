import { study } from "../study";

export const commands = {
  SpaceSyntaxVGA: study({ Width: 120, Depth: 80, Anchors: 4, AtriumRatio: 0.18, Shops: 24 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const ucl = await import("../uclSpaceSyntaxPlugin");
    const width = optNum(["Width"], defaults.Width);
    const depth = optNum(["Depth"], defaults.Depth);
    const floorplanOptions = {
      width,
      depth,
      anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], defaults.Anchors)),
      atriumRatio: optNum(["AtriumRatio", "Atrium"], defaults.AtriumRatio),
      shopCount: Math.trunc(optNum(["Shops", "ShopCount"], defaults.Shops)),
    };
    const plan = ucl.generateCommercialFloorplan(floorplanOptions);
    finishCreatedMesh(ucl.commercialFloorplanHeatmapMesh(plan), "SpaceSyntax VGA Heatmap");
    log(
      "result",
      `SpaceSyntaxVGA: mean integration ${plan.vgaMeanIntegration.toFixed(2)}, intelligibility R^2 ${plan.vgaIntelligibilityR2.toFixed(3)} ` +
        `over ${plan.vgaReport.freeCellCount} free cells — integration heatmap added to the scene.`,
    );
    return true;
  }),
  CommercialFloorplan: study({ Width: 120, Depth: 80, Anchors: 4, AtriumRatio: 0.18, Shops: 24 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const ucl = await import("../uclSpaceSyntaxPlugin");
    const width = optNum(["Width"], defaults.Width);
    const depth = optNum(["Depth"], defaults.Depth);
    const floorplanOptions = {
      width,
      depth,
      anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], defaults.Anchors)),
      atriumRatio: optNum(["AtriumRatio", "Atrium"], defaults.AtriumRatio),
      shopCount: Math.trunc(optNum(["Shops", "ShopCount"], defaults.Shops)),
    };
    const result = ucl.generateCommercialFloorplan(floorplanOptions);
    finishCreatedMesh(result.mesh, "Commercial Floorplan");
    log(
      "result",
      `CommercialFloorplan: ${result.shopCount} shops (${result.actualAnchorCount} anchors), atrium ratio ${result.actualAtriumRatio.toFixed(2)}, ` +
        `VGA mean integration ${result.vgaMeanIntegration.toFixed(2)}.`,
    );
    return true;
  }),
};
