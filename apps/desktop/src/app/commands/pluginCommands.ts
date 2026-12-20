/* Q-24B: Rhino 9 Plug-in Manager + MIT UNA / UCL Space Syntax official
   plug-in commands (PlugInManager, CommercialCluster, UnaAnalyze,
   CommercialFloorplan, SpaceSyntaxVGA). Extracted from App.tsx so the
   entry chunk stays small: every engine is loaded through a dynamic
   import and lives in a lazy chunk shared with the blueprint evaluators. */
import type { ArchObjectProps, CommandLogEntry, CurveData, TriMeshData } from "../../types/blueprint";
import type { DocSnapshot } from "../types";
import { clone, findOptString, uid } from "../sceneHelpers";
import { defaultArchProps } from "../../rhino/arch";

export interface PluginCommandContext {
  allMeshesNow: () => TriMeshData[];
  finishCreatedMesh: (mesh: TriMeshData, label: string, color?: [number, number, number]) => void;
  finishCreatedCurve: (curve: CurveData, label: string) => void;
  log: (kind: CommandLogEntry["kind"], text: string) => void;
  openPluginManager: () => void;
  setEnabledPluginCount: (count: number) => void;
  commit: (patch: Partial<DocSnapshot>) => boolean;
  uniqueMeshName: (base: string) => string;
  uniqueCurveName: (base: string) => string;
  attachAndSyncNewBlockObjects: (
    freshMeshes: TriMeshData[],
    freshCurves: CurveData[],
  ) => { extraMeshes: TriMeshData[]; extraCurves: CurveData[]; patch: Pick<DocSnapshot, "blocks" | "blockInstances"> };
  activeLayerRef: { current: string };
  archPropsMapRef: { current: Record<string, ArchObjectProps> };
  sceneMeshesRef: { readonly current: TriMeshData[] };
  sceneCurvesRef: { readonly current: CurveData[] };
  lastCreatedIdsRef: { current: string[] };
  lastCurveRef: { current: CurveData | null };
}

export async function executePluginCommand(
  ctx: PluginCommandContext,
  rawName: string,
  rawArgs = "",
  options?: Record<string, string>,
): Promise<boolean> {
  const {
    allMeshesNow,
    finishCreatedMesh,
    finishCreatedCurve,
    log,
    openPluginManager,
    setEnabledPluginCount,
    commit,
    uniqueMeshName,
    uniqueCurveName,
    attachAndSyncNewBlockObjects,
    activeLayerRef,
    archPropsMapRef,
    sceneMeshesRef,
    sceneCurvesRef,
    lastCreatedIdsRef,
    lastCurveRef,
  } = ctx;
  const cmd = rawName.trim().toLowerCase().replace(/^_+/, "").replace(/^!/, "");
  const isManager = cmd === "pluginmanager" || cmd === "plugins" || cmd === "插件管理器";
  const isCluster = cmd === "commercialcluster";
  const isUna = cmd === "unaanalyze";
  const isOptimize = cmd === "optimizecluster";
  const isFloorplan = cmd === "commercialfloorplan";
  const isVga = cmd === "spacesyntaxvga";
  const isSolarRadiation = cmd === "solarradiation";
  const isWindCanyon = cmd === "windcanyon";
  const isSolarCourtyard = cmd === "solarcourtyard";
  const isEgressAnalyze = cmd === "egressanalyze";
  const isDaylightDepth = cmd === "daylightdepth";
  const isTowerCorePlan = cmd === "towercoreplan";
  const isParkingLayout = cmd === "parkinglayout";
  const isTrussFea = cmd === "trussfea";
  const isFunicularVault = cmd === "funicularvault";
  const isTimberGridshell = cmd === "timbergridshell";
  const isTopoOptCantilever = cmd === "topooptcantilever";
  const isEmbodiedCarbon = cmd === "embodiedcarbon";
  const isSabineRt60 = cmd === "sabinert60";
  const isAuditoriumRaytrace = cmd === "auditoriumraytrace";
  const isConcertHall = cmd === "concerthall";
  const isAcousticCanopy = cmd === "acousticcanopy";
  const isWalkshedIsochrone = cmd === "walkshedisochrone";
  const isLandUseEntropy = cmd === "landuseentropy";
  const isTodMasterplan = cmd === "todmasterplan";
  const isTransitCorridor = cmd === "transitcorridor";
  const isAdaptiveShading = cmd === "adaptiveshading";
  const isRoboticToolpath = cmd === "robotictoolpath";
  const isKineticOrigamiFacade = cmd === "kineticorigamifacade";
  const isRoboticTimberPavilion = cmd === "robotictimberpavilion";
  const isSocialForceCrowd = cmd === "socialforcecrowd";
  const isFruinLosAudit = cmd === "fruinlosaudit";
  const isTransitConcourse = cmd === "transitconcourse";
  const isStadiumVomitory = cmd === "stadiumvomitory";
  if (!isManager && !isCluster && !isUna && !isOptimize && !isFloorplan && !isVga && !isSolarRadiation && !isWindCanyon && !isSolarCourtyard && !isEgressAnalyze && !isDaylightDepth && !isTowerCorePlan && !isParkingLayout && !isTrussFea && !isFunicularVault && !isTimberGridshell && !isTopoOptCantilever && !isEmbodiedCarbon && !isSabineRt60 && !isAuditoriumRaytrace && !isConcertHall && !isAcousticCanopy && !isWalkshedIsochrone && !isLandUseEntropy && !isTodMasterplan && !isTransitCorridor && !isAdaptiveShading && !isRoboticToolpath && !isKineticOrigamiFacade && !isRoboticTimberPavilion && !isSocialForceCrowd && !isFruinLosAudit && !isTransitConcourse && !isStadiumVomitory) return false;
  const parsedOpts: Record<string, string> = { ...(options ?? {}) };
  for (const match of rawArgs.matchAll(/([A-Za-z_][\w]*)=([^\s;]+)/g)) {
    const key = match[1] as string;
    if (!(key in parsedOpts)) parsedOpts[key] = (match[2] as string).replace(/^"|"$/g, "");
  }
  const optNum = (aliases: string[], fallback: number): number => {
    const text = findOptString(parsedOpts, aliases);
    const value = text !== undefined ? Number.parseFloat(text) : Number.NaN;
    return Number.isFinite(value) ? value : fallback;
  };
  const optBool = (aliases: string[], fallback: boolean): boolean => {
    const text = findOptString(parsedOpts, aliases)?.trim().toLowerCase();
    if (text === undefined || text === "") return fallback;
    return text !== "false" && text !== "0" && text !== "no";
  };
  const sdk = await import("../../plugins/sdk");
  const registry = sdk.pluginRegistry;
  const registerOfficials = async (): Promise<void> => {
    const { ensureOfficialPlugins } = await import("../../plugins/officialPlugins");
    const { failedIds } = await ensureOfficialPlugins(registry);
    if (failedIds.length > 0) {
      log("error", `Failed to register official plugins: ${failedIds.join(", ")}`);
    }
  };
  if (isManager) {
    await registerOfficials();
    setEnabledPluginCount(registry.enabledIds().length);
    openPluginManager();
    log(
      "result",
      `PlugInManager: ${registry.enabledIds().length} plug-in(s) enabled (${registry.enabledIds().join(", ") || "none"}) — toggles are hot and persisted.`,
    );
    return true;
  }
  if (isCluster || isUna || isOptimize) {
    await registerOfficials();
    if (!registry.isEnabled("mit-una")) {
      log("error", "MIT Urban Network Analysis plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
      return true;
    }
    const mit = await import("../../plugins/mitUnaPlugin");
    const width = optNum(["Width"], 240);
    const depth = optNum(["Depth"], 200);
    const nx = Math.trunc(optNum(["Nx", "NX"], 9));
    const ny = Math.trunc(optNum(["Ny", "NY"], 8));
    if (isUna) {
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
    }
    if (isOptimize) {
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
    }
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
  }
  if (isEgressAnalyze || isDaylightDepth || isTowerCorePlan || isParkingLayout) {
    await registerOfficials();
    if (!registry.isEnabled("building-code-egress")) {
      log("error", "Building Code & Fire Egress plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
      return true;
    }
    const bc = await import("../../plugins/buildingCodePlugin");
    if (isEgressAnalyze) {
      const report = bc.computeEgressDijkstra({
        width: optNum(["Width"], 48),
        depth: optNum(["Depth"], 36),
        cols: Math.trunc(optNum(["Cols"], 16)),
        rows: Math.trunc(optNum(["Rows"], 12)),
        sprinklered: optBool(["Sprinklered"], true),
        obstacles: allMeshesNow(),
      });
      finishCreatedMesh(report.heatmapMesh, "Egress Travel Heatmap");
      log(
        "result",
        `EgressAnalyze: maxTravelM ${report.maxTravelM.toFixed(1)} m (mean ${report.meanTravelM.toFixed(1)} m), ` +
          `ibcCompliant ${report.ibcCompliant} (max allowed ${report.maxAllowedM} m) — depthmapX heatmap added to the scene.`,
      );
      return true;
    }
    if (isDaylightDepth) {
      const report = bc.computeDaylightDepth({
        width: optNum(["Width"], 48),
        depth: optNum(["Depth"], 36),
        cols: Math.trunc(optNum(["Cols"], 16)),
        rows: Math.trunc(optNum(["Rows"], 12)),
        floorHeight: optNum(["FloorHeight", "Floor"], 4),
        obstacles: allMeshesNow(),
      });
      finishCreatedMesh(report.heatmapMesh, "Daylight Depth Heatmap");
      log(
        "result",
        `DaylightDepth: meanDepthM ${report.meanDepthM.toFixed(1)} m, daylitRatio ${report.daylitRatio.toFixed(3)} ` +
          `(EN 17037 threshold ${report.daylitThresholdM.toFixed(1)} m) — Viridis heatmap added to the scene.`,
      );
      return true;
    }
    if (isTowerCorePlan) {
      const result = bc.generateCoreFloorplan({
        width: optNum(["Width"], 48),
        depth: optNum(["Depth"], 36),
        floors: Math.trunc(optNum(["Floors"], 24)),
        floorHeight: optNum(["FloorHeight", "Floor"], 4),
        leaseBays: Math.trunc(optNum(["LeaseBays", "Lease"], 8)),
      });
      finishCreatedMesh(result.mesh, "Tower Core Floorplan");
      finishCreatedMesh(result.heatmapMesh, "Tower Core Egress Heatmap");
      for (const curve of result.corridorCurves) finishCreatedCurve(curve, curve.name || "Egress Corridor");
      log(
        "result",
        `TowerCorePlan: coreEfficiency ${result.coreEfficiency.toFixed(3)}, maxEgressM ${result.maxEgressM.toFixed(1)} m, ` +
          `daylitRatio ${result.daylitRatio.toFixed(3)}, ibcCompliant ${result.ibcCompliant} — floorplan, egress heatmap and corridor loop added to the scene.`,
      );
      return true;
    }
    const parking = bc.generateParkingLayout({
      width: optNum(["Width"], 72),
      depth: optNum(["Depth"], 54),
      stallW: optNum(["StallWidth", "StallW"], 2.5),
      stallD: optNum(["StallDepth", "StallD"], 5.2),
      aisleW: optNum(["AisleWidth", "AisleW"], 6),
    });
    finishCreatedMesh(parking.mesh, "Parking Garage Layout");
    for (const curve of parking.aisleCurves) finishCreatedCurve(curve, curve.name || "Drive Aisle");
    log(
      "result",
      `ParkingLayout: stallCount ${parking.stallCount}, adaStallCount ${parking.adaStallCount}, ` +
        `areaPerStallM2 ${parking.areaPerStallM2.toFixed(1)} — parking layout and drive aisle curves added to the scene.`,
    );
    return true;
  }
  if (isTrussFea || isFunicularVault || isTimberGridshell || isTopoOptCantilever || isEmbodiedCarbon) {
    await registerOfficials();
    if (!registry.isEnabled("structural-karamba")) {
      log("error", "Structural Topology & Timber Shells plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
      return true;
    }
    const sk = await import("../../plugins/structuralKarambaPlugin");
    if (isTrussFea) {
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
    }
    if (isFunicularVault) {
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
    }
    if (isTimberGridshell) {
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
    }
    if (isTopoOptCantilever) {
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
    }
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
  }
  if (isAdaptiveShading || isRoboticToolpath || isKineticOrigamiFacade || isRoboticTimberPavilion) {
    await registerOfficials();
    if (!registry.isEnabled("adaptive-facade-robotics")) {
      log("error", "Adaptive Facade & Robotics plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
      return true;
    }
    const afr = await import("../../plugins/adaptiveFacadeRoboticsPlugin");
    if (isAdaptiveShading) {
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
    }
    if (isRoboticToolpath) {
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
    }
    if (isKineticOrigamiFacade) {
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
    }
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
  }
  if (isSocialForceCrowd || isFruinLosAudit || isTransitConcourse || isStadiumVomitory) {
    await registerOfficials();
    if (!registry.isEnabled("crowd-pedsim")) {
      log("error", "Crowd & Pedestrian Simulation plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
      return true;
    }
    const cps = await import("../../plugins/crowdPedsimPlugin");
    if (isSocialForceCrowd) {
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
    }
    if (isFruinLosAudit) {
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
    }
    if (isTransitConcourse) {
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
    }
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
  }
  if (isSabineRt60 || isAuditoriumRaytrace || isConcertHall || isAcousticCanopy) {
    await registerOfficials();
    if (!registry.isEnabled("acoustics-odeon")) {
      log("error", "Concert Hall Acoustics plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
      return true;
    }
    const ao = await import("../../plugins/acousticsOdeonPlugin");
    if (isSabineRt60) {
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
    }
    if (isAuditoriumRaytrace) {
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
    }
    if (isConcertHall) {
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
    }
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
  }
  if (isWalkshedIsochrone || isLandUseEntropy || isTodMasterplan || isTransitCorridor) {
    await registerOfficials();
    if (!registry.isEnabled("urban-15min-city")) {
      log("error", "15-Minute City & TOD Morphology plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
      return true;
    }
    const u15 = await import("../../plugins/urban15MinCityPlugin");
    if (isWalkshedIsochrone) {
      const r = u15.computeIsochroneWalkshed({
        width: optNum(["Width"], 600),
        depth: optNum(["Depth"], 480),
        cols: Math.trunc(optNum(["Cols"], 16)),
        rows: Math.trunc(optNum(["Rows"], 12)),
        walkSpeedMps: optNum(["WalkSpeed"], 1.35),
        transitStops: Math.trunc(optNum(["TransitStops"], 2)),
      });
      finishCreatedMesh(r.heatmapMesh, "15-Min Walkshed Heatmap");
      for (const curve of r.contourCurves) finishCreatedCurve(curve, curve.name || "Walkshed Isochrone");
      log(
        "result",
        `WalkshedIsochrone: meanWalkMin ${r.meanWalkMin.toFixed(1)}, pctWithin5Min ${r.pctWithin5Min.toFixed(1)}%, ` +
          `pctWithin10Min ${r.pctWithin10Min.toFixed(1)}%, pctWithin15Min ${r.pctWithin15Min.toFixed(1)}% ` +
          `(walkTimeMin cells ${r.walkTimeMin.length}) — Viridis walkshed heatmap and 5/10/15-min contours added to the scene.`,
      );
      return true;
    }
    if (isLandUseEntropy) {
      const r = u15.computeLandUseEntropy({
        residentialGfa: optNum(["Residential"], 45000),
        commercialGfa: optNum(["Commercial"], 18000),
        officeGfa: optNum(["Office"], 24000),
        civicGfa: optNum(["Civic"], 9000),
        parkAreaM2: optNum(["Park"], 16000),
        siteAreaM2: optNum(["SiteArea"], 120000),
      });
      log(
        "result",
        `LandUseEntropy: shannonEntropy ${r.shannonEntropy.toFixed(3)}, jobsHousingRatio ${r.jobsHousingRatio.toFixed(2)}, ` +
          `netFar ${r.netFar.toFixed(2)}, greenPerCapitaM2 ${r.greenPerCapitaM2.toFixed(1)}, city15Score ${r.city15Score.toFixed(1)}/100.`,
      );
      return true;
    }
    if (isTodMasterplan) {
      const r = u15.generateTodDistrictMasterplan({
        siteW: optNum(["SiteW"], 360),
        siteD: optNum(["SiteD"], 280),
        targetFar: optNum(["TargetFar", "Far"], 3.2),
        gridCols: Math.trunc(optNum(["GridCols"], 6)),
        gridRows: Math.trunc(optNum(["GridRows"], 4)),
        parkRatio: optNum(["ParkRatio"], 0.22),
      });
      finishCreatedMesh(r.mesh, "TOD District Masterplan");
      finishCreatedMesh(r.heatmapMesh, "TOD Walkshed Heatmap");
      for (const curve of r.greenwayCurves) finishCreatedCurve(curve, curve.name || "Greenway");
      log(
        "result",
        `TodMasterplan: achievedFar ${r.achievedFar.toFixed(2)}, city15Score ${r.city15Score.toFixed(1)}/100, ` +
          `pctWithin10Min ${r.pctWithin10Min.toFixed(1)}%, totalGfaM2 ${r.totalGfaM2.toFixed(0)} ` +
          `— masterplan, walkshed heatmap and greenways added to the scene.`,
      );
      return true;
    }
    const r = u15.generateTransitCorridorBlocks({
      corridorLength: optNum(["Length"], 320),
      corridorWidth: optNum(["Width"], 140),
      stationSpacing: optNum(["StationSpacing"], 160),
      maxFloors: Math.trunc(optNum(["MaxFloors"], 18)),
      streetWidth: optNum(["StreetWidth"], 24),
    });
    finishCreatedMesh(r.mesh, "Transit Corridor Blocks");
    finishCreatedMesh(r.heatmapMesh, "Station Catchment Heatmap");
    for (const curve of r.corridorCurves) finishCreatedCurve(curve, curve.name || "Transit Corridor");
    log(
      "result",
      `TransitCorridor: stationCount ${r.stationCount}, meanWalkMin ${r.meanWalkMin.toFixed(1)}, totalGfaM2 ${r.totalGfaM2.toFixed(0)} ` +
        `— corridor, Turbo catchment heatmap and station curves added to the scene.`,
    );
    return true;
  }
  if (isSolarRadiation || isWindCanyon || isSolarCourtyard) {
    await registerOfficials();
    const { runMicroclimateCommand } = await import("../../plugins/microclimateCommands");
    const result = runMicroclimateCommand(cmd, registry.isEnabled("urban-microclimate"), optNum, allMeshesNow());
    if (!result) return false;
    if (result.disabled) {
      log("error", `${result.message} Enable the urban-microclimate plug-in in the Plug-in Manager (PlugInManager).`);
      return true;
    }
    const label = isSolarRadiation ? "SolarRadiation" : isWindCanyon ? "WindCanyon" : "SolarCourtyard";
    const preparedMeshes = result.meshes.map((mesh) => {
      mesh.id = uid("mesh");
      mesh.layer = activeLayerRef.current;
      mesh.name = uniqueMeshName(mesh.name || label);
      return mesh;
    });
    const preparedCurves = result.curves.map((curve) => {
      const stored = clone(curve);
      stored.id = uid("crv");
      stored.name = uniqueCurveName(stored.name || label);
      stored.layer = activeLayerRef.current;
      stored.color = stored.color || [61, 211, 245];
      return stored;
    });
    const synced = attachAndSyncNewBlockObjects(preparedMeshes, preparedCurves);
    const archPropsMap = { ...archPropsMapRef.current };
    for (const mesh of [...preparedMeshes, ...synced.extraMeshes]) {
      archPropsMap[mesh.id] = defaultArchProps(mesh);
    }
    if (!commit({
      ...synced.patch,
      sceneMeshes: [...sceneMeshesRef.current, ...preparedMeshes, ...synced.extraMeshes],
      sceneCurves: [...sceneCurvesRef.current, ...preparedCurves, ...synced.extraCurves],
      selectedMeshIds: preparedMeshes.map((mesh) => mesh.id),
      selectedCurveIds: preparedCurves.map((curve) => curve.id as string),
      archPropsMap,
    })) return true;
    if (preparedMeshes.length > 0) lastCreatedIdsRef.current = preparedMeshes.map((mesh) => mesh.id);
    const lastCurve = preparedCurves[preparedCurves.length - 1];
    if (lastCurve) lastCurveRef.current = lastCurve;
    log("result", result.message);
    return true;
  }
  if (!isFloorplan && !isVga) return false;
  await registerOfficials();
  if (!registry.isEnabled("ucl-space-syntax")) {
    log("error", "UCL Space Syntax plug-in is disabled — enable it in the Plug-in Manager (PlugInManager).");
    return true;
  }
  const ucl = await import("../../plugins/uclSpaceSyntaxPlugin");
  const width = optNum(["Width"], 120);
  const depth = optNum(["Depth"], 80);
  const floorplanOptions = {
    width,
    depth,
    anchorCount: Math.trunc(optNum(["Anchors", "AnchorCount"], 4)),
    atriumRatio: optNum(["AtriumRatio", "Atrium"], 0.18),
    shopCount: Math.trunc(optNum(["Shops", "ShopCount"], 24)),
  };
  if (isVga) {
    const plan = ucl.generateCommercialFloorplan(floorplanOptions);
    finishCreatedMesh(ucl.commercialFloorplanHeatmapMesh(plan), "SpaceSyntax VGA Heatmap");
    log(
      "result",
      `SpaceSyntaxVGA: mean integration ${plan.vgaMeanIntegration.toFixed(2)}, intelligibility R^2 ${plan.vgaIntelligibilityR2.toFixed(3)} ` +
        `over ${plan.vgaReport.freeCellCount} free cells — integration heatmap added to the scene.`,
    );
    return true;
  }
  const result = ucl.generateCommercialFloorplan(floorplanOptions);
  finishCreatedMesh(result.mesh, "Commercial Floorplan");
  log(
    "result",
    `CommercialFloorplan: ${result.shopCount} shops (${result.actualAnchorCount} anchors), atrium ratio ${result.actualAtriumRatio.toFixed(2)}, ` +
      `VGA mean integration ${result.vgaMeanIntegration.toFixed(2)}.`,
  );
  return true;
}
