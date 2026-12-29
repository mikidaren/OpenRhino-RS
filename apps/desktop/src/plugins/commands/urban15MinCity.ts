import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async WalkshedIsochrone({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.computeIsochroneWalkshed({
      width: optNum(["Width"], 600),
      depth: optNum(["Depth"], 480),
      cols: Math.trunc(optNum(["Cols"], 16)),
      rows: Math.trunc(optNum(["Rows"], 12)),
      walkSpeedMps: optNum(["WalkSpeed"], 1.35),
      transitStops: Math.trunc(optNum(["TransitStops"], 2)),
    });
    finishCreatedMesh(r.heatmapMesh, "15-Min Walkshed Heatmap");
    for (const curve of r.contourCurves) finishCreatedCurve(curve, curve.name || "Walkshed Isochrone");
    log(
      "result",
      `WalkshedIsochrone: meanWalkMin ${r.meanWalkMin.toFixed(1)}, pctWithin5Min ${r.pctWithin5Min.toFixed(1)}%, ` +
        `pctWithin10Min ${r.pctWithin10Min.toFixed(1)}%, pctWithin15Min ${r.pctWithin15Min.toFixed(1)}% ` +
        `(walkTimeMin cells ${r.walkTimeMin.length}) — Viridis walkshed heatmap and 5/10/15-min contours added to the scene.`,
    );
    return true;
  },
  async LandUseEntropy({ optNum, host: { log } }) {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.computeLandUseEntropy({
      residentialGfa: optNum(["Residential"], 45000),
      commercialGfa: optNum(["Commercial"], 18000),
      officeGfa: optNum(["Office"], 24000),
      civicGfa: optNum(["Civic"], 9000),
      parkAreaM2: optNum(["Park"], 16000),
      siteAreaM2: optNum(["SiteArea"], 120000),
    });
    log(
      "result",
      `LandUseEntropy: shannonEntropy ${r.shannonEntropy.toFixed(3)}, jobsHousingRatio ${r.jobsHousingRatio.toFixed(2)}, ` +
        `netFar ${r.netFar.toFixed(2)}, greenPerCapitaM2 ${r.greenPerCapitaM2.toFixed(1)}, city15Score ${r.city15Score.toFixed(1)}/100.`,
    );
    return true;
  },
  async TodMasterplan({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.generateTodDistrictMasterplan({
      siteW: optNum(["SiteW"], 360),
      siteD: optNum(["SiteD"], 280),
      targetFar: optNum(["TargetFar", "Far"], 3.2),
      gridCols: Math.trunc(optNum(["GridCols"], 6)),
      gridRows: Math.trunc(optNum(["GridRows"], 4)),
      parkRatio: optNum(["ParkRatio"], 0.22),
    });
    finishCreatedMesh(r.mesh, "TOD District Masterplan");
    finishCreatedMesh(r.heatmapMesh, "TOD Walkshed Heatmap");
    for (const curve of r.greenwayCurves) finishCreatedCurve(curve, curve.name || "Greenway");
    log(
      "result",
      `TodMasterplan: achievedFar ${r.achievedFar.toFixed(2)}, city15Score ${r.city15Score.toFixed(1)}/100, ` +
        `pctWithin10Min ${r.pctWithin10Min.toFixed(1)}%, totalGfaM2 ${r.totalGfaM2.toFixed(0)} ` +
        `— masterplan, walkshed heatmap and greenways added to the scene.`,
    );
    return true;
  },
  async TransitCorridor({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.generateTransitCorridorBlocks({
      corridorLength: optNum(["Length"], 320),
      corridorWidth: optNum(["Width"], 140),
      stationSpacing: optNum(["StationSpacing"], 160),
      maxFloors: Math.trunc(optNum(["MaxFloors"], 18)),
      streetWidth: optNum(["StreetWidth"], 24),
    });
    finishCreatedMesh(r.mesh, "Transit Corridor Blocks");
    finishCreatedMesh(r.heatmapMesh, "Station Catchment Heatmap");
    for (const curve of r.corridorCurves) finishCreatedCurve(curve, curve.name || "Transit Corridor");
    log(
      "result",
      `TransitCorridor: stationCount ${r.stationCount}, meanWalkMin ${r.meanWalkMin.toFixed(1)}, totalGfaM2 ${r.totalGfaM2.toFixed(0)} ` +
        `— corridor, Turbo catchment heatmap and station curves added to the scene.`,
    );
    return true;
  },
};
