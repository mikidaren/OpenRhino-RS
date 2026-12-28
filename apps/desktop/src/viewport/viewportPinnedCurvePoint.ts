import * as THREE from "three";
import type { PointerFlowHost } from "./viewportPointerPorts";

export function withPinnedCurvePoint(host: PointerFlowHost): PointerFlowHost {
  const { exactBinding, kernelDisplayRef, lockedCurveRef, sessionRef, panesRef, modelRayAt,
    containerSize, paneRectForPreset, recordsRef, pickCurvesRef } = host;
  return {
    ...host,
    computeInteractivePoint(...args) {
      const pinned = sessionRef.current?.exactCurveConstruction?.curveTarget;
      if (!pinned) return host.computeInteractivePoint(...args);
      const [x, y, preset] = args;
      const binding = exactBinding.current, display = kernelDisplayRef.current;
      const pane = panesRef.current.get(preset), ray = modelRayAt(x, y, preset);
      if (!binding?.curve || !display || !pane || !ray ||
          binding.view.documentId !== pinned.documentId || binding.view.revision !== pinned.revision ||
          lockedCurveRef.current.includes(pinned.entityId)) return null;
      const { w, h } = containerSize();
      const height = paneRectForPreset(preset, w, h).height;
      if (height <= 0) return null;
      const { camera, target } = pane;
      const worldPerPixel = camera instanceof THREE.OrthographicCamera
        ? (camera.top - camera.bottom) / camera.zoom / height
        : 2 * camera.position.distanceTo(target) * Math.tan(camera.fov * Math.PI / 360) / camera.zoom / height;
      const hit = display.pickExactCurveV2(binding.view, binding.curve.readLease, ray, camera,
        [...recordsRef.current.map(r => r.object), ...pickCurvesRef.current], true, 8 * worldPerPixel,
        { px: 8, paneHeight: height });
      if (!hit?.point || hit.pick?.entityId !== pinned.entityId) return null;
      const { x: px, y: py, z: pz } = hit.point;
      return { point: [px, py, pz], snap: null };
    },
  };
}
