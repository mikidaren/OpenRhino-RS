import { study } from "../study";

export const commands = {
  SabineRT60: study({ Volume: 18000, SurfaceArea: 3200, Absorption: 0.18, Audience: 1200, HallType: 0 }, async ({ report, optNum, host: { log } }, defaults) => {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.computeSabineEyringRt60({
      volumeM3: optNum(["Volume"], defaults.Volume),
      surfaceAreaM2: optNum(["SurfaceArea", "Area"], defaults.SurfaceArea),
      meanAbsorption: optNum(["Absorption"], defaults.Absorption),
      audienceCount: Math.trunc(optNum(["Audience"], defaults.Audience)),
      hallTypeCode: Math.trunc(optNum(["HallType"], defaults.HallType)),
    });
    report?.({ rows: ao.OCTAVE_BANDS_HZ.map((frequencyHz, i) => ({
      frequencyHz, bandRt60S: out.bandRt60S[i], sabineS: out.rt60SabineS, eyringS: out.rt60EyringS,
    })) });
    log(
      "result",
      `SabineRT60: rt60SabineS ${out.rt60SabineS.toFixed(2)}, rt60EyringS ${out.rt60EyringS.toFixed(2)}, ` +
        `optimalDeviationS ${out.optimalDeviationS.toFixed(2)}, iso3382Compliant ${out.iso3382Compliant} ` +
        `(bands ${out.bandRt60S.map((rt) => rt.toFixed(2)).join(", ")} s).`,
    );
    return true;
  }),
  AuditoriumRaytrace: study({ Length: 32, Width: 20, Height: 12, Cols: 16, Rows: 12, CanopyTilt: 18 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.computeAuditoriumRaytrace({
      length: optNum(["Length"], defaults.Length),
      width: optNum(["Width"], defaults.Width),
      height: optNum(["Height"], defaults.Height),
      cols: Math.trunc(optNum(["Cols"], defaults.Cols)),
      rows: Math.trunc(optNum(["Rows"], defaults.Rows)),
      canopyTiltDeg: optNum(["CanopyTilt"], defaults.CanopyTilt),
    });
    finishCreatedMesh(out.heatmapMesh, "Auditorium Raytrace Heatmap");
    for (const curve of out.rayCurves) finishCreatedCurve(curve, curve.name || "Acoustic Ray");
    log(
      "result",
      `AuditoriumRaytrace: meanC80Db ${out.meanC80Db.toFixed(1)}, meanSti ${out.meanSti.toFixed(3)}, ` +
        `earlyEnergyRatio ${out.earlyEnergyRatio.toFixed(3)} — raytrace heatmap and rays added to the scene.`,
    );
    return true;
  }),
  ConcertHall: study({ Length: 32, Width: 20, Height: 12, RakeDeg: 12, CanopyPanels: 9, CanopyTilt: 18 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.generateConcertHallShell({
      length: optNum(["Length"], defaults.Length),
      width: optNum(["Width"], defaults.Width),
      height: optNum(["Height"], defaults.Height),
      rakeDeg: optNum(["RakeDeg", "Rake"], defaults.RakeDeg),
      canopyPanels: Math.trunc(optNum(["CanopyPanels"], defaults.CanopyPanels)),
      canopyTiltDeg: optNum(["CanopyTilt"], defaults.CanopyTilt),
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
  }),
  AcousticCanopy: study({ SpanX: 18, SpanY: 14, MountHeight: 9, PanelRows: 4, PanelCols: 6, FocusY: 2 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const ao = await import("../acousticsOdeonPlugin");
    const out = ao.generateAcousticCanopyArray({
      spanX: optNum(["SpanX", "Span"], defaults.SpanX),
      spanY: optNum(["SpanY"], defaults.SpanY),
      mountHeight: optNum(["MountHeight"], defaults.MountHeight),
      panelRows: Math.trunc(optNum(["PanelRows"], defaults.PanelRows)),
      panelCols: Math.trunc(optNum(["PanelCols"], defaults.PanelCols)),
      targetFocusY: optNum(["FocusY"], defaults.FocusY),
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
  }),
};
