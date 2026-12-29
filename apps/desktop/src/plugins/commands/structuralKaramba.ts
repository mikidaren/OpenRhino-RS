import type { PluginCommandHandler } from "../sdk";

export const commands: Record<string, PluginCommandHandler> = {
  async TrussFEA({ optNum, host: { finishCreatedMesh, log } }) {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.computeTrussFea3d({
      span: optNum(["Span"], 24),
      width: optNum(["Width"], 4),
      depth: optNum(["Depth"], 2.4),
      bays: Math.trunc(optNum(["Bays"], 8)),
      loadKn: optNum(["LoadKn", "Load"], 120),
      materialCode: Math.trunc(optNum(["MaterialCode", "Material"], 0)),
    });
    finishCreatedMesh(out.heatmapMesh, "Truss FEA Utilization Heatmap");
    log(
      "result",
      `TrussFEA: maxDeflectionMm ${out.maxDeflectionMm.toFixed(2)}, maxUtilization ${out.maxUtilization.toFixed(3)}, ` +
        `totalMassKg ${out.totalMassKg.toFixed(0)} — utilization heatmap added to the scene.`,
    );
    return true;
  },
  async FunicularVault({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.generateFunicularVaultShell({
      spanX: optNum(["SpanX", "Span"], 28),
      spanY: optNum(["SpanY"], 24),
      nx: Math.trunc(optNum(["Nx", "NX"], 14)),
      ny: Math.trunc(optNum(["Ny", "NY"], 12)),
      loadKnM2: optNum(["LoadKnM2", "Load"], 6.5),
      forceDensity: optNum(["ForceDensity"], 16),
      oculusRatio: optNum(["OculusRatio", "Oculus"], 0.18),
    });
    finishCreatedMesh(out.mesh, "Funicular Vault Shell");
    finishCreatedMesh(out.heatmapMesh, "Funicular Vault Thrust Heatmap");
    for (const curve of out.ribCurves) finishCreatedCurve(curve, curve.name || "Thrust Rib");
    log(
      "result",
      `FunicularVault: crownHeightM ${out.crownHeightM.toFixed(2)}, horizontalThrustKn ${out.horizontalThrustKn.toFixed(1)}, ` +
        `embodiedCarbonKg ${out.embodiedCarbonKg.toFixed(0)} — shell, thrust heatmap and ribs added to the scene.`,
    );
    return true;
  },
  async TimberGridshell({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }) {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.generateTimberGridshell({
      spanX: optNum(["SpanX", "Span"], 32),
      spanY: optNum(["SpanY"], 22),
      rise: optNum(["Rise"], 6.5),
      gridU: Math.trunc(optNum(["GridU"], 10)),
      gridV: Math.trunc(optNum(["GridV"], 8)),
      sectionM: optNum(["SectionM", "Section"], 0.24),
    });
    finishCreatedMesh(out.mesh, "Timber Gridshell");
    finishCreatedMesh(out.heatmapMesh, "Timber Gridshell Utilization Heatmap");
    for (const curve of out.lamellaCurves) finishCreatedCurve(curve, curve.name || "Timber Lamella");
    log(
      "result",
      `TimberGridshell: maxDeflectionMm ${out.maxDeflectionMm.toFixed(2)}, timberVolumeM3 ${out.timberVolumeM3.toFixed(2)}, ` +
        `embodiedCarbonKg ${out.embodiedCarbonKg.toFixed(0)} — gridshell, utilization heatmap and lamellas added to the scene.`,
    );
    return true;
  },
  async TopoOptCantilever({ optNum, host: { finishCreatedMesh, log } }) {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.generateTopoOptCantilever({
      length: optNum(["Length"], 18),
      height: optNum(["Height"], 6),
      thickness: optNum(["Thickness"], 1.2),
      nx: Math.trunc(optNum(["Nx", "NX"], 18)),
      ny: Math.trunc(optNum(["Ny", "NY"], 6)),
      volumeFraction: optNum(["VolumeFraction", "Volume"], 0.45),
    });
    finishCreatedMesh(out.mesh, "Topo-Opt Cantilever");
    finishCreatedMesh(out.heatmapMesh, "Topo-Opt Density Heatmap");
    log(
      "result",
      `TopoOptCantilever: complianceRatio ${out.complianceRatio.toFixed(3)}, achievedVolumeFraction ${out.achievedVolumeFraction.toFixed(3)}, ` +
        `massReductionPct ${out.massReductionPct.toFixed(1)}% — cantilever and density heatmap added to the scene.`,
    );
    return true;
  },
  async EmbodiedCarbon({ optNum, host: { log } }) {
    const sk = await import("../structuralKarambaPlugin");
    const lca = sk.computeEmbodiedCarbonLca({
      gfaM2: optNum(["GfaM2", "GFA"], 4800),
      floors: Math.trunc(optNum(["Floors"], 6)),
      spanM: optNum(["SpanM", "Span"], 9),
      systemCode: Math.trunc(optNum(["SystemCode", "System"], 0)),
    });
    log(
      "result",
      `EmbodiedCarbon: carbonIntensityKgM2 ${lca.carbonIntensityKgM2.toFixed(1)}, totalCo2eTonnes ${lca.totalCo2eTonnes.toFixed(1)}, ` +
        `timberVsRcSavingsPct ${lca.timberVsRcSavingsPct.toFixed(1)}%, riba2030Compliant ${lca.riba2030Compliant ? "yes" : "no"}.`,
    );
    return true;
  },
};
