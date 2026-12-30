import { study } from "../study";

export const commands = {
  TrussFEA: study({ Span: 24, Width: 4, Depth: 2.4, Bays: 8, LoadKn: 120, MaterialCode: 0 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.computeTrussFea3d({
      span: optNum(["Span"], defaults.Span),
      width: optNum(["Width"], defaults.Width),
      depth: optNum(["Depth"], defaults.Depth),
      bays: Math.trunc(optNum(["Bays"], defaults.Bays)),
      loadKn: optNum(["LoadKn", "Load"], defaults.LoadKn),
      materialCode: Math.trunc(optNum(["MaterialCode", "Material"], defaults.MaterialCode)),
    });
    finishCreatedMesh(out.heatmapMesh, "Truss FEA Utilization Heatmap");
    log(
      "result",
      `TrussFEA: maxDeflectionMm ${out.maxDeflectionMm.toFixed(2)}, maxUtilization ${out.maxUtilization.toFixed(3)}, ` +
        `totalMassKg ${out.totalMassKg.toFixed(0)} — utilization heatmap added to the scene.`,
    );
    return true;
  }),
  FunicularVault: study({ SpanX: 28, SpanY: 24, Nx: 14, Ny: 12, LoadKnM2: 6.5, ForceDensity: 16, OculusRatio: 0.18 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.generateFunicularVaultShell({
      spanX: optNum(["SpanX", "Span"], defaults.SpanX),
      spanY: optNum(["SpanY"], defaults.SpanY),
      nx: Math.trunc(optNum(["Nx", "NX"], defaults.Nx)),
      ny: Math.trunc(optNum(["Ny", "NY"], defaults.Ny)),
      loadKnM2: optNum(["LoadKnM2", "Load"], defaults.LoadKnM2),
      forceDensity: optNum(["ForceDensity"], defaults.ForceDensity),
      oculusRatio: optNum(["OculusRatio", "Oculus"], defaults.OculusRatio),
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
  }),
  TimberGridshell: study({ SpanX: 32, SpanY: 22, Rise: 6.5, GridU: 10, GridV: 8, SectionM: 0.24 }, async ({ optNum, host: { finishCreatedMesh, finishCreatedCurve, log } }, defaults) => {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.generateTimberGridshell({
      spanX: optNum(["SpanX", "Span"], defaults.SpanX),
      spanY: optNum(["SpanY"], defaults.SpanY),
      rise: optNum(["Rise"], defaults.Rise),
      gridU: Math.trunc(optNum(["GridU"], defaults.GridU)),
      gridV: Math.trunc(optNum(["GridV"], defaults.GridV)),
      sectionM: optNum(["SectionM", "Section"], defaults.SectionM),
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
  }),
  TopoOptCantilever: study({ Length: 18, Height: 6, Thickness: 1.2, Nx: 18, Ny: 6, VolumeFraction: 0.45 }, async ({ optNum, host: { finishCreatedMesh, log } }, defaults) => {
    const sk = await import("../structuralKarambaPlugin");
    const out = sk.generateTopoOptCantilever({
      length: optNum(["Length"], defaults.Length),
      height: optNum(["Height"], defaults.Height),
      thickness: optNum(["Thickness"], defaults.Thickness),
      nx: Math.trunc(optNum(["Nx", "NX"], defaults.Nx)),
      ny: Math.trunc(optNum(["Ny", "NY"], defaults.Ny)),
      volumeFraction: optNum(["VolumeFraction", "Volume"], defaults.VolumeFraction),
    });
    finishCreatedMesh(out.mesh, "Topo-Opt Cantilever");
    finishCreatedMesh(out.heatmapMesh, "Topo-Opt Density Heatmap");
    log(
      "result",
      `TopoOptCantilever: complianceRatio ${out.complianceRatio.toFixed(3)}, achievedVolumeFraction ${out.achievedVolumeFraction.toFixed(3)}, ` +
        `massReductionPct ${out.massReductionPct.toFixed(1)}% — cantilever and density heatmap added to the scene.`,
    );
    return true;
  }),
  EmbodiedCarbon: study({ GfaM2: 4800, Floors: 6, SpanM: 9, SystemCode: 0 }, async ({ optNum, host: { log } }, defaults) => {
    const sk = await import("../structuralKarambaPlugin");
    const lca = sk.computeEmbodiedCarbonLca({
      gfaM2: optNum(["GfaM2", "GFA"], defaults.GfaM2),
      floors: Math.trunc(optNum(["Floors"], defaults.Floors)),
      spanM: optNum(["SpanM", "Span"], defaults.SpanM),
      systemCode: Math.trunc(optNum(["SystemCode", "System"], defaults.SystemCode)),
    });
    log(
      "result",
      `EmbodiedCarbon: carbonIntensityKgM2 ${lca.carbonIntensityKgM2.toFixed(1)}, totalCo2eTonnes ${lca.totalCo2eTonnes.toFixed(1)}, ` +
        `timberVsRcSavingsPct ${lca.timberVsRcSavingsPct.toFixed(1)}%, riba2030Compliant ${lca.riba2030Compliant ? "yes" : "no"}.`,
    );
    return true;
  }),
};
