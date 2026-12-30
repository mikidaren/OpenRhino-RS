import { study } from "../study";

export const commands = {
  AdaptiveShading: study({ Width: 24, Height: 18, Cols: 16, Rows: 12, SunAlt: 42, SunAz: 180, TargetLux: 450 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.computeAdaptiveShadingSolar({
      facadeW: optNum(["Width"], defaults.Width),
      facadeH: optNum(["Height"], defaults.Height),
      cols: Math.trunc(optNum(["Cols"], defaults.Cols)),
      rows: Math.trunc(optNum(["Rows"], defaults.Rows)),
      sunAltDeg: optNum(["SunAlt"], defaults.SunAlt),
      sunAzDeg: optNum(["SunAz"], defaults.SunAz),
      targetLux: optNum(["TargetLux"], defaults.TargetLux),
    });
    finishCreatedMesh(r.heatmapMesh, "Adaptive Shading Lux Heatmap");
    log(
      "result",
      `AdaptiveShading: unshadedShgcKw ${r.unshadedShgcKw.toFixed(2)}, shadedShgcKw ${r.shadedShgcKw.toFixed(2)}, ` +
        `coolingSavingsPct ${r.coolingSavingsPct.toFixed(1)}%, daylightAutonomyPct ${r.daylightAutonomyPct.toFixed(1)}% ` +
        `(target ${optNum(["TargetLux"], defaults.TargetLux)} lux) — lux heatmap added to the scene.`,
    );
    return true;
  }),
  RoboticToolpath: study({ Span: 8, Bays: 10, Depth: 2.4, KerfMm: 3, FeedRate: 1200 }, async ({ optNum, host: { finishCreatedCurve, log } }, defaults) => {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.computeRoboticTimberToolpath({
      spanM: optNum(["Span"], defaults.Span),
      bayCount: Math.trunc(optNum(["Bays"], defaults.Bays)),
      beamDepth: optNum(["Depth"], defaults.Depth),
      kerfMm: optNum(["KerfMm", "Kerf"], defaults.KerfMm),
      feedRateMmS: optNum(["FeedRate"], defaults.FeedRate),
    });
    for (const curve of r.toolpaths) finishCreatedCurve(curve, curve.name || "Robot Toolpath");
    log(
      "result",
      `RoboticToolpath: totalCutLengthM ${r.totalCutLengthM.toFixed(2)}, jointCount ${r.jointCount}, ` +
        `cycleTimeMin ${r.cycleTimeMin.toFixed(1)}, wasteRatioPct ${r.wasteRatioPct.toFixed(1)} — toolpath curves added to the scene.`,
    );
    return true;
  }),
  KineticOrigamiFacade: study({ Width: 24, Height: 18, Cols: 14, Rows: 10, SunAlt: 42, SunAz: 180 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.generateKineticOrigamiFacade({
      facadeW: optNum(["Width"], defaults.Width),
      facadeH: optNum(["Height"], defaults.Height),
      cols: Math.trunc(optNum(["Cols"], defaults.Cols)),
      rows: Math.trunc(optNum(["Rows"], defaults.Rows)),
      sunAltDeg: optNum(["SunAlt"], defaults.SunAlt),
      sunAzDeg: optNum(["SunAz"], defaults.SunAz),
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
  }),
  RoboticTimberPavilion: study({ SpanX: 16, SpanY: 16, Rise: 5.5, Rings: 6, Sectors: 16 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const afr = await import("../adaptiveFacadeRoboticsPlugin");
    const r = afr.generateRoboticTimberPavilion({
      spanX: optNum(["SpanX"], defaults.SpanX),
      spanY: optNum(["SpanY"], defaults.SpanY),
      rise: optNum(["Rise"], defaults.Rise),
      rings: Math.trunc(optNum(["Rings"], defaults.Rings)),
      sectors: Math.trunc(optNum(["Sectors"], defaults.Sectors)),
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
  }),
};
