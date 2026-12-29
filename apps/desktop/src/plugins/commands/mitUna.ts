import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async UnaAnalyze({ optNum, host: { finishCreatedMesh, log } }) {
    const mit = await import("../mitUnaPlugin");
    const width = optNum(["Width"], 240);
    const depth = optNum(["Depth"], 200);
    const nx = Math.trunc(optNum(["Nx", "NX"], 9));
    const ny = Math.trunc(optNum(["Ny", "NY"], 8));
    const network = mit.unaGridNetwork(nx, ny, { width, depth });
    const summary = mit.analyzeUnaNetwork(network, {
      radius: optNum(["Radius"], Math.hypot(width, depth)),
      beta: optNum(["Beta"], 2),
    });
    finishCreatedMesh(
      mit.unaHeatmapMesh(network, summary.gravity, { nx, ny, name: "UNA Gravity Heatmap" }),
      "UNA Gravity Heatmap",
    );
    log(
      "result",
      `UnaAnalyze: mean reach ${summary.meanReach.toFixed(1)}, mean gravity ${summary.meanGravity.toFixed(3)}, ` +
        `mean betweenness ${summary.meanBetweenness.toFixed(3)} — gravity heatmap added to the scene.`,
    );
    return true;
  },
  async OptimizeCluster({ optNum, host: { finishCreatedMesh, log } }) {
    const mit = await import("../mitUnaPlugin");
    const width = optNum(["Width"], 240);
    const depth = optNum(["Depth"], 200);
    /* Q-25B: Pareto sweep over street-spacing configurations; the
       balanced knee candidate's cluster + heatmap enter the scene. */
    const pareto = mit.optimizeCommercialClusterPareto(
      width,
      depth,
      optNum(["Far", "TargetFar", "TargetFAR"], 2.5),
      Math.trunc(optNum(["Candidates", "NumCandidates"], 8)),
      Math.trunc(optNum(["Seed"], 42)),
    );
    const recommended = pareto.candidates[pareto.recommendedIndex];
    finishCreatedMesh(pareto.bestCluster.mesh, "Optimized Commercial Cluster");
    finishCreatedMesh(pareto.bestCluster.heatmapMesh, "Optimized Cluster Heatmap");
    log(
      "result",
      `OptimizeCluster: ${pareto.candidates.length} candidates, ${pareto.paretoIndices.length} on the Pareto frontier; ` +
        `recommended #${pareto.recommendedIndex} (mean gravity ${recommended?.meanGravity.toFixed(3) ?? "—"}, ` +
        `FAR accuracy ${recommended?.farAccuracy.toFixed(3) ?? "—"}, daylight SVF ${recommended?.meanDaylightSvf.toFixed(3) ?? "—"}) — ` +
        `achieved FAR ${pareto.bestCluster.achievedFar.toFixed(2)}.`,
    );
    return true;
  },
  async CommercialCluster({ optNum, host: { finishCreatedMesh, log } }) {
    const mit = await import("../mitUnaPlugin");
    const width = optNum(["Width"], 240);
    const depth = optNum(["Depth"], 200);
    const nx = Math.trunc(optNum(["Nx", "NX"], 9));
    const ny = Math.trunc(optNum(["Ny", "NY"], 8));
    const result = mit.generateCommercialCluster({
      width,
      depth,
      nx,
      ny,
      anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], 4)),
      targetFar: optNum(["Far", "TargetFar", "TargetFAR"], 2.5),
      beta: optNum(["Beta"], 1),
    });
    finishCreatedMesh(result.mesh, "Commercial Cluster");
    finishCreatedMesh(result.heatmapMesh, "Commercial Cluster Heatmap");
    log(
      "result",
      `CommercialCluster: ${result.anchorCount} anchor hub(s), ${result.plazaCount} plaza(s), ${result.buildings.length} buildings — ` +
        `achieved FAR ${result.achievedFar.toFixed(2)} (target ${result.targetFar.toFixed(2)}).`,
    );
    return true;
  },
};
