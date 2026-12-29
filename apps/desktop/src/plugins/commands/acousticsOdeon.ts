import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async SabineRT60({ optNum, host: { log } }) {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.computeSabineEyringRt60({
      volumeM3: optNum(["Volume"], 18000),
      surfaceAreaM2: optNum(["SurfaceArea", "Area"], 3200),
      meanAbsorption: optNum(["Absorption"], 0.18),
      audienceCount: Math.trunc(optNum(["Audience"], 1200)),
      hallTypeCode: Math.trunc(optNum(["HallType"], 0)),
    });
    log(
      "result",
      `SabineRT60: rt60SabineS ${out.rt60SabineS.toFixed(2)}, rt60EyringS ${out.rt60EyringS.toFixed(2)}, ` +
        `optimalDeviationS ${out.optimalDeviationS.toFixed(2)}, iso3382Compliant ${out.iso3382Compliant} ` +
        `(bands ${out.bandRt60S.map((rt) => rt.toFixed(2)).join(", ")} s).`,
    );
    return true;
  },
  async AuditoriumRaytrace({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.computeAuditoriumRaytrace({
      length: optNum(["Length"], 32),
      width: optNum(["Width"], 20),
      height: optNum(["Height"], 12),
      cols: Math.trunc(optNum(["Cols"], 16)),
      rows: Math.trunc(optNum(["Rows"], 12)),
      canopyTiltDeg: optNum(["CanopyTilt"], 18),
    });
    finishCreatedMesh(out.heatmapMesh, "Auditorium Raytrace Heatmap");
    for (const curve of out.rayCurves) finishCreatedCurve(curve, curve.name || "Acoustic Ray");
    log(
      "result",
      `AuditoriumRaytrace: meanC80Db ${out.meanC80Db.toFixed(1)}, meanSti ${out.meanSti.toFixed(3)}, ` +
        `earlyEnergyRatio ${out.earlyEnergyRatio.toFixed(3)} — raytrace heatmap and rays added to the scene.`,
    );
    return true;
  },
  async ConcertHall({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.generateConcertHallShell({
      length: optNum(["Length"], 32),
      width: optNum(["Width"], 20),
      height: optNum(["Height"], 12),
      rakeDeg: optNum(["RakeDeg", "Rake"], 12),
      canopyPanels: Math.trunc(optNum(["CanopyPanels"], 9)),
      canopyTiltDeg: optNum(["CanopyTilt"], 18),
    });
    finishCreatedMesh(out.mesh, "Concert Hall Shell");
    finishCreatedMesh(out.heatmapMesh, "Concert Hall Acoustics Heatmap");
    for (const curve of out.rayCurves) finishCreatedCurve(curve, curve.name || "Acoustic Ray");
    log(
      "result",
      `ConcertHall: seatCount ${out.seatCount}, rt60EyringS ${out.rt60EyringS.toFixed(2)}, ` +
        `meanC80Db ${out.meanC80Db.toFixed(1)}, meanSti ${out.meanSti.toFixed(3)} — shell, heatmap and rays added to the scene.`,
    );
    return true;
  },
  async AcousticCanopy({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.generateAcousticCanopyArray({
      spanX: optNum(["SpanX", "Span"], 18),
      spanY: optNum(["SpanY"], 14),
      mountHeight: optNum(["MountHeight"], 9),
      panelRows: Math.trunc(optNum(["PanelRows"], 4)),
      panelCols: Math.trunc(optNum(["PanelCols"], 6)),
      targetFocusY: optNum(["FocusY"], 2),
    });
    finishCreatedMesh(out.mesh, "Acoustic Canopy Array");
    finishCreatedMesh(out.heatmapMesh, "Acoustic Canopy Gain Heatmap");
    for (const curve of out.rayCurves) finishCreatedCurve(curve, curve.name || "Reflected Ray");
    log(
      "result",
      `AcousticCanopy: coverageUniformity ${out.coverageUniformity.toFixed(3)}, meanGainDb ${out.meanGainDb.toFixed(1)} ` +
        `— canopy, gain heatmap and rays added to the scene.`,
    );
    return true;
  },
};
