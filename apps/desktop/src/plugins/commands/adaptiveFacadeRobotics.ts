import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async AdaptiveShading({ optNum, host: { finishCreatedMesh, log } }) {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.computeAdaptiveShadingSolar({
      facadeW: optNum(["Width"], 24),
      facadeH: optNum(["Height"], 18),
      cols: Math.trunc(optNum(["Cols"], 16)),
      rows: Math.trunc(optNum(["Rows"], 12)),
      sunAltDeg: optNum(["SunAlt"], 42),
      sunAzDeg: optNum(["SunAz"], 180),
      targetLux: optNum(["TargetLux"], 450),
    });
    finishCreatedMesh(r.heatmapMesh, "Adaptive Shading Lux Heatmap");
    log(
      "result",
      `AdaptiveShading: unshadedShgcKw ${r.unshadedShgcKw.toFixed(2)}, shadedShgcKw ${r.shadedShgcKw.toFixed(2)}, ` +
        `coolingSavingsPct ${r.coolingSavingsPct.toFixed(1)}%, daylightAutonomyPct ${r.daylightAutonomyPct.toFixed(1)}% ` +
        `(target ${optNum(["TargetLux"], 450)} lux) — lux heatmap added to the scene.`,
    );
    return true;
  },
  async RoboticToolpath({ optNum, host: { finishCreatedCurve, log } }) {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.computeRoboticTimberToolpath({
      spanM: optNum(["Span"], 8),
      bayCount: Math.trunc(optNum(["Bays"], 10)),
      beamDepth: optNum(["Depth"], 2.4),
      kerfMm: optNum(["KerfMm", "Kerf"], 3),
      feedRateMmS: optNum(["FeedRate"], 1200),
    });
    for (const curve of r.toolpaths) finishCreatedCurve(curve, curve.name || "Robot Toolpath");
    log(
      "result",
      `RoboticToolpath: totalCutLengthM ${r.totalCutLengthM.toFixed(2)}, jointCount ${r.jointCount}, ` +
        `cycleTimeMin ${r.cycleTimeMin.toFixed(1)}, wasteRatioPct ${r.wasteRatioPct.toFixed(1)} — toolpath curves added to the scene.`,
    );
    return true;
  },
  async KineticOrigamiFacade({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.generateKineticOrigamiFacade({
      facadeW: optNum(["Width"], 24),
      facadeH: optNum(["Height"], 18),
      cols: Math.trunc(optNum(["Cols"], 14)),
      rows: Math.trunc(optNum(["Rows"], 10)),
      sunAltDeg: optNum(["SunAlt"], 42),
      sunAzDeg: optNum(["SunAz"], 180),
    });
    finishCreatedMesh(r.mesh, "Kinetic Origami Facade");
    finishCreatedMesh(r.heatmapMesh, "Kinetic Facade Shading Heatmap");
    for (const ray of r.sunRays) finishCreatedCurve(ray, ray.name || "Sun Ray");
    log(
      "result",
      `KineticOrigamiFacade: panelCount ${r.panelCount}, coolingSavingsPct ${r.coolingSavingsPct.toFixed(1)}%, ` +
        `meanApertureRatio ${r.meanApertureRatio.toFixed(3)} — facade, shading heatmap and sun rays added to the scene.`,
    );
    return true;
  },
  async RoboticTimberPavilion({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.generateRoboticTimberPavilion({
      spanX: optNum(["SpanX"], 16),
      spanY: optNum(["SpanY"], 16),
      rise: optNum(["Rise"], 5.5),
      rings: Math.trunc(optNum(["Rings"], 6)),
      sectors: Math.trunc(optNum(["Sectors"], 16)),
    });
    finishCreatedMesh(r.mesh, "Robotic Timber Pavilion");
    finishCreatedMesh(r.heatmapMesh, "Timber Pavilion Utilization Heatmap");
    for (const curve of r.toolpaths) finishCreatedCurve(curve, curve.name || "Timber Toolpath");
    log(
      "result",
      `RoboticTimberPavilion: cassetteCount ${r.cassetteCount}, totalCutLengthM ${r.totalCutLengthM.toFixed(2)}, ` +
        `timberVolumeM3 ${r.timberVolumeM3.toFixed(2)} — pavilion, utilization heatmap and toolpaths added to the scene.`,
    );
    return true;
  },
};
