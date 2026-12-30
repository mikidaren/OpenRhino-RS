import { study } from "../study";

export const commands = {
  SocialForceCrowd: study({ HallW: 42, HallD: 30, Agents: 600, ExitWidth: 3.2, Steps: 480 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.computeSocialForceCrowd({
      hallW: optNum(["HallW", "Width"], defaults.HallW),
      hallD: optNum(["HallD", "Depth"], defaults.HallD),
      agentCount: Math.trunc(optNum(["Agents", "AgentCount"], defaults.Agents)),
      exitWidth: optNum(["ExitWidth"], defaults.ExitWidth),
      steps: Math.trunc(optNum(["Steps"], defaults.Steps)),
    });
    finishCreatedMesh(r.heatmapMesh, "Social Force Crowd Density Heatmap");
    for (const curve of r.trajectories) finishCreatedCurve(curve, curve.name || "Agent Trajectory");
    log(
      "result",
      `SocialForceCrowd: peakDensityPM2 ${r.peakDensityPM2.toFixed(2)}, meanSpeedMps ${r.meanSpeedMps.toFixed(2)}, ` +
        `evacuationTimeS ${r.evacuationTimeS.toFixed(1)}, Fruin LOS ${r.fruinLosGrade} ` +
        `— density heatmap and agent trajectories added to the scene.`,
    );
    return true;
  }),
  FruinLosAudit: study({ Occupants: 2400, CorridorWidth: 4.2, ExitCount: 6, ExitWidth: 1.8, ConcourseArea: 3600 }, async ({ optNum, host: { log } }, defaults) => {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.computeFruinLosAudit({
      occupants: Math.trunc(optNum(["Occupants"], defaults.Occupants)),
      corridorWidthM: optNum(["CorridorWidth", "CorridorWidthM"], defaults.CorridorWidth),
      exitCount: Math.trunc(optNum(["ExitCount", "Exits"], defaults.ExitCount)),
      exitWidthM: optNum(["ExitWidth", "ExitWidthM"], defaults.ExitWidth),
      concourseAreaM2: optNum(["ConcourseArea", "ConcourseAreaM2"], defaults.ConcourseArea),
    });
    log(
      "result",
      `FruinLosAudit: densityPM2 ${r.densityPM2.toFixed(2)}, specificFlowPMMin ${r.specificFlowPMMin.toFixed(1)}, ` +
        `clearanceTimeMin ${r.clearanceTimeMin.toFixed(1)}, Fruin LOS ${r.fruinLosCode}, NFPA 130 compliant ${r.nfpa130Compliant}.`,
    );
    return true;
  }),
  TransitConcourse: study({ Length: 120, Width: 48, Height: 9, Gates: 12, Agents: 900 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.generateTransitConcourseHub({
      length: optNum(["Length"], defaults.Length),
      width: optNum(["Width"], defaults.Width),
      height: optNum(["Height"], defaults.Height),
      gateCount: Math.trunc(optNum(["Gates", "GateCount"], defaults.Gates)),
      agentCount: Math.trunc(optNum(["Agents", "AgentCount"], defaults.Agents)),
    });
    finishCreatedMesh(r.mesh, "Transit Concourse Hub");
    finishCreatedMesh(r.heatmapMesh, "Transit Concourse Density Heatmap");
    for (const curve of r.trajectories) finishCreatedCurve(curve, curve.name || "Passenger Trajectory");
    log(
      "result",
      `TransitConcourse: peakDensityPM2 ${r.peakDensityPM2.toFixed(2)}, evacuationTimeS ${r.evacuationTimeS.toFixed(1)}, ` +
        `Fruin LOS ${r.fruinLosGrade} — concourse, heatmap and trajectories added to the scene.`,
    );
    return true;
  }),
  StadiumVomitory: study({ OuterRadius: 90, InnerRadius: 42, Tiers: 3, Vomitories: 16, Occupants: 6000 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.generateStadiumVomitoryBowl({
      outerRadius: optNum(["OuterRadius"], defaults.OuterRadius),
      innerRadius: optNum(["InnerRadius"], defaults.InnerRadius),
      tiers: Math.trunc(optNum(["Tiers"], defaults.Tiers)),
      vomitories: Math.trunc(optNum(["Vomitories"], defaults.Vomitories)),
      occupants: Math.trunc(optNum(["Occupants"], defaults.Occupants)),
    });
    finishCreatedMesh(r.mesh, "Stadium Vomitory Bowl");
    finishCreatedMesh(r.heatmapMesh, "Stadium Egress Heatmap");
    for (const curve of r.flowPaths) finishCreatedCurve(curve, curve.name || "Egress Flow Path");
    log(
      "result",
      `StadiumVomitory: seatCount ${r.seatCount}, peakDensityPM2 ${r.peakDensityPM2.toFixed(2)}, ` +
        `clearanceTimeMin ${r.clearanceTimeMin.toFixed(1)} — bowl, egress heatmap and flow paths added to the scene.`,
    );
    return true;
  }),
};
