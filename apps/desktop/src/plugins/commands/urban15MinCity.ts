import { study } from "../study";

export const commands = {
  WalkshedIsochrone: study({ Width: 600, Depth: 480, Cols: 16, Rows: 12, WalkSpeed: 1.35, TransitStops: 2 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.computeIsochroneWalkshed({
      width: optNum(["Width"], defaults.Width),
      depth: optNum(["Depth"], defaults.Depth),
      cols: Math.trunc(optNum(["Cols"], defaults.Cols)),
      rows: Math.trunc(optNum(["Rows"], defaults.Rows)),
      walkSpeedMps: optNum(["WalkSpeed"], defaults.WalkSpeed),
      transitStops: Math.trunc(optNum(["TransitStops"], defaults.TransitStops)),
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
  }),
  LandUseEntropy: study({ Residential: 45000, Commercial: 18000, Office: 24000, Civic: 9000, Park: 16000, SiteArea: 120000 }, async ({ optNum, host: { log } }, defaults) => {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.computeLandUseEntropy({
      residentialGfa: optNum(["Residential"], defaults.Residential),
      commercialGfa: optNum(["Commercial"], defaults.Commercial),
      officeGfa: optNum(["Office"], defaults.Office),
      civicGfa: optNum(["Civic"], defaults.Civic),
      parkAreaM2: optNum(["Park"], defaults.Park),
      siteAreaM2: optNum(["SiteArea"], defaults.SiteArea),
    });
    log(
      "result",
      `LandUseEntropy: shannonEntropy ${r.shannonEntropy.toFixed(3)}, jobsHousingRatio ${r.jobsHousingRatio.toFixed(2)}, ` +
        `netFar ${r.netFar.toFixed(2)}, greenPerCapitaM2 ${r.greenPerCapitaM2.toFixed(1)}, city15Score ${r.city15Score.toFixed(1)}/100.`,
    );
    return true;
  }),
  TodMasterplan: study({ SiteW: 360, SiteD: 280, TargetFar: 3.2, GridCols: 6, GridRows: 4, ParkRatio: 0.22 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.generateTodDistrictMasterplan({
      siteW: optNum(["SiteW"], defaults.SiteW),
      siteD: optNum(["SiteD"], defaults.SiteD),
      targetFar: optNum(["TargetFar", "Far"], defaults.TargetFar),
      gridCols: Math.trunc(optNum(["GridCols"], defaults.GridCols)),
      gridRows: Math.trunc(optNum(["GridRows"], defaults.GridRows)),
      parkRatio: optNum(["ParkRatio"], defaults.ParkRatio),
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
  }),
  TransitCorridor: study({ Length: 320, Width: 140, StationSpacing: 160, MaxFloors: 18, StreetWidth: 24 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const u15 = await import("../urban15MinCityPlugin");
    const r = u15.generateTransitCorridorBlocks({
      corridorLength: optNum(["Length"], defaults.Length),
      corridorWidth: optNum(["Width"], defaults.Width),
      stationSpacing: optNum(["StationSpacing"], defaults.StationSpacing),
      maxFloors: Math.trunc(optNum(["MaxFloors"], defaults.MaxFloors)),
      streetWidth: optNum(["StreetWidth"], defaults.StreetWidth),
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
  }),
};
