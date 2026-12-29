import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async SocialForceCrowd({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.computeSocialForceCrowd({
      hallW: optNum(["HallW", "Width"], 42),
      hallD: optNum(["HallD", "Depth"], 30),
      agentCount: Math.trunc(optNum(["Agents", "AgentCount"], 600)),
      exitWidth: optNum(["ExitWidth"], 3.2),
      steps: Math.trunc(optNum(["Steps"], 480)),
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
  },
  async FruinLosAudit({ optNum, host: { log } }) {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.computeFruinLosAudit({
      occupants: Math.trunc(optNum(["Occupants"], 2400)),
      corridorWidthM: optNum(["CorridorWidth", "CorridorWidthM"], 4.2),
      exitCount: Math.trunc(optNum(["ExitCount", "Exits"], 6)),
      exitWidthM: optNum(["ExitWidth", "ExitWidthM"], 1.8),
      concourseAreaM2: optNum(["ConcourseArea", "ConcourseAreaM2"], 3600),
    });
    log(
      "result",
      `FruinLosAudit: densityPM2 ${r.densityPM2.toFixed(2)}, specificFlowPMMin ${r.specificFlowPMMin.toFixed(1)}, ` +
        `clearanceTimeMin ${r.clearanceTimeMin.toFixed(1)}, Fruin LOS ${r.fruinLosCode}, NFPA 130 compliant ${r.nfpa130Compliant}.`,
    );
    return true;
  },
  async TransitConcourse({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.generateTransitConcourseHub({
      length: optNum(["Length"], 120),
      width: optNum(["Width"], 48),
      height: optNum(["Height"], 9),
      gateCount: Math.trunc(optNum(["Gates", "GateCount"], 12)),
      agentCount: Math.trunc(optNum(["Agents", "AgentCount"], 900)),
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
  },
  async StadiumVomitory({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const cps = await import("../crowdPedsimPlugin");
    const r = cps.generateStadiumVomitoryBowl({
      outerRadius: optNum(["OuterRadius"], 90),
      innerRadius: optNum(["InnerRadius"], 42),
      tiers: Math.trunc(optNum(["Tiers"], 3)),
      vomitories: Math.trunc(optNum(["Vomitories"], 16)),
      occupants: Math.trunc(optNum(["Occupants"], 6000)),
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
  },
};
