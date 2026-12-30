import { study } from "../study";

export const commands = {
  UnaAnalyze: study({ Width: 240, Depth: 200, Nx: 9, Ny: 8, Radius: null, Beta: 2 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const mit = await import("../mitUnaPlugin");
    const width = optNum(["Width"], defaults.Width);
    const depth = optNum(["Depth"], defaults.Depth);
    const nx = Math.trunc(optNum(["Nx", "NX"], defaults.Nx));
    const ny = Math.trunc(optNum(["Ny", "NY"], defaults.Ny));
    const network = mit.unaGridNetwork(nx, ny, { width, depth });
    const summary = mit.analyzeUnaNetwork(network, {
      radius: optNum(["Radius"], Math.hypot(width, depth)),
      beta: optNum(["Beta"], defaults.Beta),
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
  }),
  OptimizeCluster: study({ Width: 240, Depth: 200, Far: 2.5, Candidates: 8, Seed: 42 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const mit = await import("../mitUnaPlugin");
    const width = optNum(["Width"], defaults.Width);
    const depth = optNum(["Depth"], defaults.Depth);
    /* Q-25B: Pareto sweep over street-spacing configurations; the
       balanced knee candidate's cluster + heatmap enter the scene. */
    const pareto = mit.optimizeCommercialClusterPareto(
      width,
      depth,
      optNum(["Far", "TargetFar", "TargetFAR"], defaults.Far),
      Math.trunc(optNum(["Candidates", "NumCandidates"], defaults.Candidates)),
      Math.trunc(optNum(["Seed"], defaults.Seed)),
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
  }),
  CommercialCluster: study({ Width: 240, Depth: 200, Nx: 9, Ny: 8, Anchors: 4, Far: 2.5, Beta: 1 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const mit = await import("../mitUnaPlugin");
    const width = optNum(["Width"], defaults.Width);
    const depth = optNum(["Depth"], defaults.Depth);
    const nx = Math.trunc(optNum(["Nx", "NX"], defaults.Nx));
    const ny = Math.trunc(optNum(["Ny", "NY"], defaults.Ny));
    const result = mit.generateCommercialCluster({
      width,
      depth,
      nx,
      ny,
      anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], defaults.Anchors)),
      targetFar: optNum(["Far", "TargetFar", "TargetFAR"], defaults.Far),
      beta: optNum(["Beta"], defaults.Beta),
    });
    finishCreatedMesh(result.mesh, "Commercial Cluster");
    finishCreatedMesh(result.heatmapMesh, "Commercial Cluster Heatmap");
    log(
      "result",
      `CommercialCluster: ${result.anchorCount} anchor hub(s), ${result.plazaCount} plaza(s), ${result.buildings.length} buildings — ` +
        `achieved FAR ${result.achievedFar.toFixed(2)} (target ${result.targetFar.toFixed(2)}).`,
    );
    return true;
  }),
};
