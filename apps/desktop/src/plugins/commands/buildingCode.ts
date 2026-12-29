import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async EgressAnalyze({ optNum, optBool, host: { allMeshesNow, finishCreatedMesh, log } }) {
    const bc = await import("../buildingCodePlugin");
    const report = bc.computeEgressDijkstra({
      width: optNum(["Width"], 48),
      depth: optNum(["Depth"], 36),
      cols: Math.trunc(optNum(["Cols"], 16)),
      rows: Math.trunc(optNum(["Rows"], 12)),
      sprinklered: optBool(["Sprinklered"], true),
      obstacles: allMeshesNow(),
    });
    finishCreatedMesh(report.heatmapMesh, "Egress Travel Heatmap");
    log(
      "result",
      `EgressAnalyze: maxTravelM ${report.maxTravelM.toFixed(1)} m (mean ${report.meanTravelM.toFixed(1)} m), ` +
        `ibcCompliant ${report.ibcCompliant} (max allowed ${report.maxAllowedM} m) — depthmapX heatmap added to the scene.`,
    );
    return true;
  },
  async DaylightDepth({ optNum, host: { allMeshesNow, finishCreatedMesh, log } }) {
    const bc = await import("../buildingCodePlugin");
    const report = bc.computeDaylightDepth({
      width: optNum(["Width"], 48),
      depth: optNum(["Depth"], 36),
      cols: Math.trunc(optNum(["Cols"], 16)),
      rows: Math.trunc(optNum(["Rows"], 12)),
      floorHeight: optNum(["FloorHeight", "Floor"], 4),
      obstacles: allMeshesNow(),
    });
    finishCreatedMesh(report.heatmapMesh, "Daylight Depth Heatmap");
    log(
      "result",
      `DaylightDepth: meanDepthM ${report.meanDepthM.toFixed(1)} m, daylitRatio ${report.daylitRatio.toFixed(3)} ` +
        `(EN 17037 threshold ${report.daylitThresholdM.toFixed(1)} m) — Viridis heatmap added to the scene.`,
    );
    return true;
  },
  async TowerCorePlan({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const bc = await import("../buildingCodePlugin");
    const result = bc.generateCoreFloorplan({
      width: optNum(["Width"], 48),
      depth: optNum(["Depth"], 36),
      floors: Math.trunc(optNum(["Floors"], 24)),
      floorHeight: optNum(["FloorHeight", "Floor"], 4),
      leaseBays: Math.trunc(optNum(["LeaseBays", "Lease"], 8)),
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
  },
  async ParkingLayout({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const bc = await import("../buildingCodePlugin");
    const parking = bc.generateParkingLayout({
      width: optNum(["Width"], 72),
      depth: optNum(["Depth"], 54),
      stallW: optNum(["StallWidth", "StallW"], 2.5),
      stallD: optNum(["StallDepth", "StallD"], 5.2),
      aisleW: optNum(["AisleWidth", "AisleW"], 6),
    });
    finishCreatedMesh(parking.mesh, "Parking Garage Layout");
    for (const curve of parking.aisleCurves) finishCreatedCurve(curve, curve.name || "Drive Aisle");
    log(
      "result",
      `ParkingLayout: stallCount ${parking.stallCount}, adaStallCount ${parking.adaStallCount}, ` +
        `areaPerStallM2 ${parking.areaPerStallM2.toFixed(1)} — parking layout and drive aisle curves added to the scene.`,
    );
    return true;
  },
};
