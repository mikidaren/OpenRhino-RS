import * as THREE from "three";
import type { CameraPreset, InteractiveSessionState, ModelingAids, RhinoOptionsState, SnapHit } from "../types/blueprint";
import type { CPlaneState } from "./cplane";
import { cplaneZAxis } from "./cplane";
import { disposeObject } from "./constants";
import { formatMeasurement, type MeasurementUnit } from "../core/measurement";
import { commandDrawingFrame } from "./osnap";
import { resolvePrecisionGuard } from "./precisionGuard";
import {
  MAX_SMART_POINTS, SMART_TRACK_CYAN_HEX, SMART_TRACK_DWELL_MS, SMART_TRACK_WHITE_HEX,
  SmartPointDwellTracker, registerSmartPoint, resolveSmartTrackPoint, smartPointKeyFor,
  smartTrackGuideSegmentPositions, smartTrackHudLabel,
  type SmartPoint, type SmartTrackSnapResult,
} from "./smartTrack";

type Point = [number, number, number];
type PointSnap = { point: Point; snap: SnapHit | null; gridAdjusted?: true };
type HoverWitness = PointSnap & { aids: ModelingAids; session: InteractiveSessionState | null };

interface ViewportSmartTrackHost {
  enabled(): boolean;
  session(): InteractiveSessionState | null;
  aids(): ModelingAids;
  lastHover(): HoverWitness | null;
  activePane(): CameraPreset;
  pane(preset: CameraPreset): { camera: { position: THREE.Vector3 } } | undefined;
  overlay(): THREE.Group | null;
  showHud(hud: { label: string } | null): void;
  now(): number;
  schedule(work: () => void, delay: number): number;
  cancelScheduled(timer: number): void;
}

/** Owns temporary snap guidance only. The caller retains the authoritative pick and camera/scene lifetimes. */
export function createViewportSmartTrack(host: ViewportSmartTrackHost) {
  const tracker = new SmartPointDwellTracker(SMART_TRACK_DWELL_MS);
  let points: SmartPoint[] = [];
  let timer: number | null = null;
  let winner: SmartTrackSnapResult | null = null;

  function currentHover() {
    const session = host.session();
    if (!host.enabled() || !session) return;
    const last = host.lastHover();
    if (last?.aids === host.aids() && last.session === session) return last;
  }

  function clearSmartTrackTimer() {
    if (timer === null) return;
    host.cancelScheduled(timer);
    timer = null;
  }

  function removeGuides(group: THREE.Group) {
    while (group.children.length > 0) {
      const child = group.children[0];
      group.remove(child);
      disposeObject(child);
    }
  }

  function clearCandidate() {
    tracker.clearCandidate();
    clearSmartTrackTimer();
  }

  function hideHud() {
    host.showHud(null);
  }

  function clearTracking(preset: CameraPreset) {
    winner = null;
    hideHud();
    clearCandidate();
    renderSmartTrackOverlay(null, preset);
  }

  function clearPoints() {
    clearSmartTrackTimer();
    tracker.reset();
    points = [];
    winner = null;
    const group = host.overlay();
    if (group) removeGuides(group);
    hideHud();
  }

  function resetGrid(gridEnabled: boolean, preset: CameraPreset) {
    clearSmartTrackTimer();
    tracker.reset();
    if (gridEnabled || !points.some(point => point.kind === "grid")) return;
    points = points.filter(point => point.kind !== "grid");
    winner = null;
    hideHud();
    renderSmartTrackOverlay(null, preset);
  }

  function registerHovered(): string | null {
    const last = currentHover();
    if (!last) return null;
    const prevIds = new Set(points.map(p => p.id));
    const prevLen = points.length;
    registerSmartPointLocal(last.snap?.point ?? last.point,
      last.snap ? smartPointKindForSnap(last.snap.kind) : last.gridAdjusted ? "grid" : "point");
    renderSmartTrackOverlay(winner, host.activePane());
    if (points.length === prevLen && points.every(p => prevIds.has(p.id))) return null;
    const added = points.find(p => !prevIds.has(p.id));
    return added?.id ?? null;
  }

  function removePoint(id: string, preset?: CameraPreset): boolean {
    const next = points.filter(sp => sp.id !== id);
    if (next.length === points.length) return false;
    points = next;
    if (winner?.anchorIds.includes(id)) {
      winner = null;
      hideHud();
    }
    renderSmartTrackOverlay(winner, preset ?? host.activePane());
    return true;
  }

  function noteCandidate(snap: SnapHit): void {
    if (host.enabled()) noteSmartTrackCandidate(snap);
  }

  function formatSignedDelta(delta: number, units: MeasurementUnit = "m"): string {
    if (!Number.isFinite(delta) || Math.abs(delta) < 1e-6) return formatMeasurement(0, 1, units);
    return `${delta > 0 ? "+" : "-"}${formatMeasurement(Math.abs(delta), 1, units)}`;
  }

  function alignElevation(
    base: Point,
    axis: Point,
    candidate: Point,
    preset: CameraPreset,
    language: "en" | "zh-CN",
    units: MeasurementUnit = "m",
  ): { point: Point; anchor: Point; delta: number } | null {
    if (!host.enabled() || !points.length) return null;
    const tCur = (candidate[0] - base[0]) * axis[0] + (candidate[1] - base[1]) * axis[1] + (candidate[2] - base[2]) * axis[2];
    const tol = smartTrackToleranceFor(preset, candidate);
    let best: { sp: SmartPoint; t: number; err: number } | null = null;
    for (const sp of points) {
      const distToBase = Math.hypot(sp.point[0] - base[0], sp.point[1] - base[1], sp.point[2] - base[2]);
      if (distToBase <= 1e-6) continue;
      const tSp = (sp.point[0] - base[0]) * axis[0] + (sp.point[1] - base[1]) * axis[1] + (sp.point[2] - base[2]) * axis[2];
      const err = Math.abs(tCur - tSp);
      if (err <= tol && (!best || err < best.err)) {
        best = { sp, t: tSp, err };
      }
    }
    if (!best) return null;
    const snapped: Point = [
      base[0] + axis[0] * best.t,
      base[1] + axis[1] * best.t,
      base[2] + axis[2] * best.t,
    ];
    const dirRaw = [snapped[0] - best.sp.point[0], snapped[1] - best.sp.point[1], snapped[2] - best.sp.point[2]];
    const dirLen = Math.hypot(dirRaw[0]!, dirRaw[1]!, dirRaw[2]!);
    const direction: Point = dirLen > 1e-9
      ? [dirRaw[0]! / dirLen, dirRaw[1]! / dirLen, dirRaw[2]! / dirLen]
      : [1, 0, 0];
    const signed = formatSignedDelta(best.t, units);
    const label = language === "zh-CN"
      ? `电梯 · 智能追踪高程 (ΔZ ${signed})`
      : `Elevator · SmartTrack Z (ΔZ ${signed})`;
    const guideObj = {
      id: `elevator-st-${best.sp.id}`,
      kind: "extension" as const,
      anchorId: best.sp.id,
      anchor: best.sp.point,
      direction,
      angleDeg: 0,
      start: best.sp.point,
      end: snapped,
      label,
    };
    const synthetic: SmartTrackSnapResult = {
      snapped: true,
      point: snapped,
      snappedPoint: snapped,
      cursor: candidate,
      kind: "extension",
      snapKind: "extension",
      guides: [guideObj],
      activeGuides: [guideObj],
      guide: guideObj,
      anchorId: best.sp.id,
      anchorIds: [best.sp.id],
      distance: best.err,
      snapDistance: best.err,
      angleDeg: 0,
      badge: label,
      badgeLabel: label,
      label,
    };
    winner = synthetic;
    host.showHud({ label });
    renderSmartTrackOverlay(synthetic, preset);
    return { point: snapped, anchor: best.sp.point, delta: best.t };
  }

  function showElevatorHud(
    delta: number,
    preset: CameraPreset,
    language: "en" | "zh-CN",
    units: MeasurementUnit = "m",
    snapKind?: SnapHit["kind"],
  ): void {
    winner = null;
    renderSmartTrackOverlay(null, preset);
    const signed = formatSignedDelta(delta, units);
    const label = snapKind
      ? language === "zh-CN"
        ? `电梯高程 · ${snapKind} (ΔZ ${signed})`
        : `Elevator · ${snapKind} (ΔZ ${signed})`
      : language === "zh-CN"
        ? `电梯模式 · ΔZ ${signed}（点选或输入高度）`
        : `Elevator · ΔZ ${signed} (click or type height)`;
    host.showHud({ label });
  }

  function smartPointKindForSnap(kind: SnapHit["kind"]): SmartPoint["kind"] {
    switch (kind) {
      case "End":
        return "end";
      case "Mid":
        return "mid";
      case "Cen":
        return "center";
      case "Quad":
        return "quad";
      case "Near":
        return "near";
      case "Grid":
        return "grid";
      default:
        return "point";
    }
  }

  function showVisualLineHud(distance:number,kind:"extension"|"hover",language:"en"|"zh-CN",units:MeasurementUnit="m"){
    const label=language==="zh-CN"
      ? (kind==="extension"?"延长线":"推断参考线")
      : (kind==="extension"?"Extension":"Inferred line");
    host.showHud({label:`${label} · ${formatMeasurement(distance,1,units)}`});
  }

  function registerSmartPointLocal(
    point: [number, number, number],
    kind?: SmartPoint["kind"],
  ): void {
    const sp: SmartPoint = {
      id: `st-${smartPointKeyFor(point)}-${kind ?? "point"}`,
      point: [point[0], point[1], point[2]],
      kind,
    };
    points = registerSmartPoint(points, sp, MAX_SMART_POINTS);
  }

  /* Hovered OSnap candidate: register after ~350ms of continuous dwell.
     The timer re-checks the cached hover pick so a stationary cursor
     registers even when no further pointermove events arrive. */
  function noteSmartTrackCandidate(snap: SnapHit) {
    const kind = smartPointKindForSnap(snap.kind);
    const candidate: SmartPoint = {
      id: `st-${smartPointKeyFor(snap.point)}-${kind}`,
      point: [snap.point[0], snap.point[1], snap.point[2]],
      kind,
    };
    const now = host.now();
    const registered = tracker.consider(candidate, now);
    if (registered) {
      clearSmartTrackTimer();
      registerSmartPointLocal([registered.point[0], registered.point[1], registered.point[2]], registered.kind);
      renderSmartTrackOverlay(winner, host.activePane());
      return;
    }
    clearSmartTrackTimer();
    const since = tracker.pendingSince;
    if (since === null) return;
    const delay = Math.max(0, SMART_TRACK_DWELL_MS - (now - since)) + 1;
    timer = host.schedule(() => {
      timer = null;
      const last = currentHover();
      if (!last?.snap) return;
      const lastKind = smartPointKindForSnap(last.snap.kind);
      const reg = tracker.consider(
        {
          id: `st-${smartPointKeyFor(last.snap.point)}-${lastKind}`,
          point: [last.snap.point[0], last.snap.point[1], last.snap.point[2]],
          kind: lastKind,
        },
        host.now(),
      );
      if (reg) {
        registerSmartPointLocal([reg.point[0], reg.point[1], reg.point[2]], reg.kind);
        renderSmartTrackOverlay(winner, host.activePane());
      }
    }, delay);
  }

  function renderSmartTrackOverlay(win: SmartTrackSnapResult | null, preset: CameraPreset) {
    const group = host.overlay();
    if (!group) return;
    if (!host.enabled() || (!points.length && !win?.snapped)) return removeGuides(group);
    // Each active anchor owns two unit meshes. Retain them as the pointer
    // moves, including when the camera changes scale or direction.
    for (const child of [...group.children]) {
      if (child instanceof THREE.Mesh && Number(child.name.slice(child.name.lastIndexOf("_")+1)) < points.length) continue;
      group.remove(child);
      disposeObject(child);
    }
    const pane = host.pane(preset);
    const camPos = pane?.camera.position ?? null;
    /* Glowing white/cyan ring markers at the active SmartPoints. */
    points.forEach((sp, idx) => {
      const center = new THREE.Vector3(sp.point[0], sp.point[1], sp.point[2]);
      const dist = camPos ? camPos.distanceTo(center) : 100;
      const radius = THREE.MathUtils.clamp(dist * 0.02, 0.15, 2.5);
      const ring = group.getObjectByName(`smarttrack_ring_${idx}`) ?? new THREE.Mesh(
        new THREE.RingGeometry(0.72, 1, 40),
        new THREE.MeshBasicMaterial({
          color: idx % 2 === 0 ? SMART_TRACK_CYAN_HEX : SMART_TRACK_WHITE_HEX,
          transparent: true,
          opacity: 0.95,
          depthTest: false,
          side: THREE.DoubleSide,
        }),
      );
      ring.name = `smarttrack_ring_${idx}`;
      ring.position.copy(center);
      if (camPos) ring.lookAt(camPos);
      ring.renderOrder = 999;
      ring.scale.setScalar(radius);
      if (!ring.parent) group.add(ring);
      const dot = group.getObjectByName(`smarttrack_dot_${idx}`) ?? new THREE.Mesh(
        new THREE.SphereGeometry(0.2, 14, 10),
        new THREE.MeshBasicMaterial({ color: SMART_TRACK_WHITE_HEX, transparent: true, opacity: 0.98, depthTest: false }),
      );
      dot.name = `smarttrack_dot_${idx}`;
      dot.position.copy(center);
      dot.renderOrder = 999;
      dot.scale.setScalar(radius);
      if (!dot.parent) group.add(dot);
    });
    /* Crisp dashed guide rays for the winning snap (cyan + white). */
    const guides = win?.snapped ? win.guides : [];
    guides.forEach((guide, gi) => {
      const positions = smartTrackGuideSegmentPositions([guide]);
      if (positions.length < 6) return;
      const geo = new THREE.BufferGeometry();
      geo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(positions), 3));
      const sampleDist = camPos ? camPos.distanceTo(new THREE.Vector3(guide.start[0], guide.start[1], guide.start[2])) : 100;
      const dash = THREE.MathUtils.clamp(sampleDist * 0.03, 0.25, 2);
      const line = new THREE.LineSegments(
        geo,
        new THREE.LineDashedMaterial({
          color: gi === 0 ? SMART_TRACK_CYAN_HEX : SMART_TRACK_WHITE_HEX,
          dashSize: dash,
          gapSize: dash * 0.62,
          transparent: true,
          opacity: 0.95,
          depthTest: false,
        }),
      );
      line.name = `smarttrack_guide_${gi}`;
      line.renderOrder = 999;
      line.computeLineDistances();
      group.add(line);
    });
  }

  function smartTrackToleranceFor(preset: CameraPreset, point: [number, number, number]): number {
    const pane = host.pane(preset);
    if (!pane) return 1;
    const dist = pane.camera.position.distanceTo(new THREE.Vector3(point[0], point[1], point[2]));
    return THREE.MathUtils.clamp(dist * 0.012, 0.25, 2.5);
  }


  function guide(core: PointSnap, preset: CameraPreset, cp: CPlaneState, fallbackPlane: CPlaneState,
    language: "en" | "zh-CN", options?: RhinoOptionsState,accepts?: (point:Point)=>boolean): PointSnap | null {
    const session = host.session();
    if (!host.enabled() || !session) {
      winner = null;
      hideHud();
      return null;
    }
    if (session.commandName === "Box" && (session.pickConstraint.kind === "height" || session.pickConstraint.kind === "surface-distance")) {
      winner = null;
      hideHud();
      renderSmartTrackOverlay(null, preset);
      return null;
    }
    const guard = resolvePrecisionGuard(options);
    const strongSnap = core.snap && core.snap.kind !== "Grid" && !(guard.enabled && core.snap.kind === "Near") ? core.snap : null;
    if (strongSnap) noteSmartTrackCandidate(strongSnap);
    else clearCandidate();
    const drawingFrame = commandDrawingFrame(preset, session, cp);
    const lockPlane = !!drawingFrame ||
      (host.aids().planar && session.pickedPoints.length > 0 && session.pickConstraint.kind === "cplane") ||
      (session.commandName === "Box" && session.pickedPoints.length === 1 && session.pickConstraint.kind === "cplane");
    const activePlane = drawingFrame ?? fallbackPlane;
    const normal = cplaneZAxis(activePlane);
    const resolved = resolveSmartTrackPoint({
      cursor: core.point,
      osnapPoint: strongSnap?.point ?? null,
      smartPoints: points,
      enabled: true,
      language,
      // Pencil angles come from an acquired edge, not every prior dwell point.
      polarStepDeg: session.exactPencilReset ? 0 : undefined,
      snapTolerance: smartTrackToleranceFor(preset, core.point),
      planeNormal: [normal[0], normal[1], normal[2]],
      planeXAxis: [activePlane.xAxis[0], activePlane.xAxis[1], activePlane.xAxis[2]],
      planeYAxis: [activePlane.yAxis[0], activePlane.yAxis[1], activePlane.yAxis[2]],
      precisionGuard: guard.enabled,
      precisionGuardAngleDeg: guard.angleDeg,
    });
    // An earlier, off-plane guide cannot move a free point out of the current drawing plane.
    if (resolved.smartTrack && lockPlane &&
        Math.abs(resolved.point.reduce((d, value, i) => d + normal[i]! * (value - core.point[i]!), 0)) > 1e-8) {
      winner = null;
      hideHud();
      renderSmartTrackOverlay(null, preset);
      return null;
    }
    winner = resolved.smartTrack && accepts && !accepts(resolved.point) ? null : resolved.smartTrack;
    if (!winner) {
      hideHud();
      renderSmartTrackOverlay(null, preset);
      return null;
    }
    host.showHud({ label: smartTrackHudLabel(winner) });
    renderSmartTrackOverlay(winner, preset);
    const track = winner;
    // A second Ctrl pick can inherit a temporary reference from a grid point.
    const gridGuideMoved = track.snapDistance > 1e-9 &&
      points.some(sp => sp.kind === "grid" && track.anchorIds.includes(sp.id));
    return { point: resolved.point, snap: core.snap,
      gridAdjusted: core.gridAdjusted || (gridGuideMoved ? true : undefined) };
  }

  return { guide, registerHovered, removePoint, noteCandidate, alignElevation, showElevatorHud, showVisualLineHud, clearCandidate, clearTracking, clearPoints, resetGrid, hideHud };
}
