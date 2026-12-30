import { study } from "../study";

export const commands = {
  EgressAnalyze: study({ Width: 48, Depth: 36, Cols: 16, Rows: 12, Sprinklered: true }, async ({ optNum, optBool, host: { allMeshesNow, finishCreatedMesh, log } }, defaults) => {
    const bc = await import("../buildingCodePlugin");
    const report = bc.computeEgressDijkstra({
      width: optNum(["Width"], defaults.Width),
      depth: optNum(["Depth"], defaults.Depth),
      cols: Math.trunc(optNum(["Cols"], defaults.Cols)),
      rows: Math.trunc(optNum(["Rows"], defaults.Rows)),
      sprinklered: optBool(["Sprinklered"], defaults.Sprinklered),
      obstacles: allMeshesNow(),
    });
    finishCreatedMesh(report.heatmapMesh, "Egress Travel Heatmap");
    log(
      "result",
      `EgressAnalyze: maxTravelM ${report.maxTravelM.toFixed(1)} m (mean ${report.meanTravelM.toFixed(1)} m), ` +
        `ibcCompliant ${report.ibcCompliant} (max allowed ${report.maxAllowedM} m) — depthmapX heatmap added to the scene.`,
    );
    return true;
  }),
  DaylightDepth: study({ Width: 48, Depth: 36, Cols: 16, Rows: 12, FloorHeight: 4 }, async ({ optNum, host: { allMeshesNow, finishCreatedMesh, log } }, defaults) => {
    const bc = await import("../buildingCodePlugin");
    const report = bc.computeDaylightDepth({
      width: optNum(["Width"], defaults.Width),
      depth: optNum(["Depth"], defaults.Depth),
      cols: Math.trunc(optNum(["Cols"], defaults.Cols)),
      rows: Math.trunc(optNum(["Rows"], defaults.Rows)),
      floorHeight: optNum(["FloorHeight", "Floor"], defaults.FloorHeight),
      obstacles: allMeshesNow(),
    });
    finishCreatedMesh(report.heatmapMesh, "Daylight Depth Heatmap");
    log(
      "result",
      `DaylightDepth: meanDepthM ${report.meanDepthM.toFixed(1)} m, daylitRatio ${report.daylitRatio.toFixed(3)} ` +
        `(EN 17037 threshold ${report.daylitThresholdM.toFixed(1)} m) — Viridis heatmap added to the scene.`,
    );
    return true;
  }),
  TowerCorePlan: study({ Width: 48, Depth: 36, Floors: 24, FloorHeight: 4, LeaseBays: 8 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const bc = await import("../buildingCodePlugin");
    const result = bc.generateCoreFloorplan({
      width: optNum(["Width"], defaults.Width),
      depth: optNum(["Depth"], defaults.Depth),
      floors: Math.trunc(optNum(["Floors"], defaults.Floors)),
      floorHeight: optNum(["FloorHeight", "Floor"], defaults.FloorHeight),
      leaseBays: Math.trunc(optNum(["LeaseBays", "Lease"], defaults.LeaseBays)),
    });
    finishCreatedMesh(result.mesh, "Tower Core Floorplan");
    finishCreatedMesh(result.heatmapMesh, "Tower Core Egress Heatmap");
    for (const curve of result.corridorCurves) finishCreatedCurve(curve, curve.name || "Egress Corridor");
    log(
      "result",
      `TowerCorePlan: coreEfficiency ${result.coreEfficiency.toFixed(3)}, maxEgressM ${result.maxEgressM.toFixed(1)} m, ` +
        `daylitRatio ${result.daylitRatio.toFixed(3)}, ibcCompliant ${result.ibcCompliant} — floorplan, egress heatmap and corridor loop added to the scene.`,
    );
    return true;
  }),
  ParkingLayout: study({ Width: 72, Depth: 54, StallWidth: 2.5, StallDepth: 5.2, AisleWidth: 6 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const bc = await import("../buildingCodePlugin");
    const parking = bc.generateParkingLayout({
      width: optNum(["Width"], defaults.Width),
      depth: optNum(["Depth"], defaults.Depth),
      stallW: optNum(["StallWidth", "StallW"], defaults.StallWidth),
      stallD: optNum(["StallDepth", "StallD"], defaults.StallDepth),
      aisleW: optNum(["AisleWidth", "AisleW"], defaults.AisleWidth),
    });
    finishCreatedMesh(parking.mesh, "Parking Garage Layout");
    for (const curve of parking.aisleCurves) finishCreatedCurve(curve, curve.name || "Drive Aisle");
    log(
      "result",
      `ParkingLayout: stallCount ${parking.stallCount}, adaStallCount ${parking.adaStallCount}, ` +
        `areaPerStallM2 ${parking.areaPerStallM2.toFixed(1)} — parking layout and drive aisle curves added to the scene.`,
    );
    return true;
  }),
};
