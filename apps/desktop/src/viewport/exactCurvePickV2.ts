import * as THREE from "three";

export interface ExactCurvePickAperture {
  px: number;
  paneHeight: number;
}

export interface ExactCurveHitCandidate<T extends { wire: THREE.Line }> {
  resident: T;
  point: THREE.Vector3;
  distance: number;
  offsetRatio: number;
  tangent: THREE.Vector3;
}

function isValidAperture(aperture?: ExactCurvePickAperture): aperture is ExactCurvePickAperture {
  return !!aperture &&
    Number.isFinite(aperture.px) && aperture.px > 0 &&
    Number.isFinite(aperture.paneHeight) && aperture.paneHeight > 0;
}

function withinClipZ(camera: THREE.Camera, point: THREE.Vector3): boolean {
  const z = point.clone().project(camera).z;
  return Number.isFinite(z) && z >= -1 && z <= 1;
}

function clipSegmentToCameraZ(
  cA: THREE.Vector3,
  cB: THREE.Vector3,
  wA: THREE.Vector3,
  wB: THREE.Vector3,
  zNear: number,
  zFar: number,
): boolean {
  // Camera looks down -Z, so visible camera-space depths satisfy zFar <= z <= zNear.
  const clipNear = -zNear;
  const clipFar = -zFar;
  let t0 = 0;
  let t1 = 1;
  const dz = cB.z - cA.z;

  const clip = (p: number, q: number): boolean => {
    if (p === 0) return q >= 0;
    const r = q / p;
    if (p < 0) {
      if (r > t1) return false;
      if (r > t0) t0 = r;
    } else {
      if (r < t0) return false;
      if (r < t1) t1 = r;
    }
    return true;
  };

  // c.z <= clipNear  =>  c.z - clipNear <= 0  =>  dz * t <= clipNear - cA.z
  // c.z >= clipFar   => -c.z + clipFar <= 0   => -dz * t <= cA.z - clipFar
  if (!clip(dz, clipNear - cA.z)) return false;
  if (!clip(-dz, cA.z - clipFar)) return false;
  if (t0 > t1) return false;

  if (t0 === 0 && t1 === 1) return true;
  const origCA = cA.clone();
  const origCB = cB.clone();
  const origWA = wA.clone();
  const origWB = wB.clone();
  cA.lerpVectors(origCA, origCB, t0);
  cB.lerpVectors(origCA, origCB, t1);
  wA.lerpVectors(origWA, origWB, t0);
  wB.lerpVectors(origWA, origWB, t1);
  return true;
}

function clipNdc2D(
  ax: number,
  ay: number,
  bx: number,
  by: number,
): [number, number] | null {
  let u0 = 0;
  let u1 = 1;
  const dx = bx - ax;
  const dy = by - ay;
  const test = (p: number, q: number): boolean => {
    if (p === 0) return q >= 0;
    const r = q / p;
    if (p < 0) {
      if (r > u1) return false;
      if (r > u0) u0 = r;
    } else {
      if (r < u0) return false;
      if (r < u1) u1 = r;
    }
    return true;
  };
  if (!test(-dx, ax + 1)) return null;
  if (!test(dx, 1 - ax)) return null;
  if (!test(-dy, ay + 1)) return null;
  if (!test(dy, 1 - ay)) return null;
  return u0 <= u1 ? [u0, u1] : null;
}

function iterateSegments(wire: THREE.Line, visit: (a: number, b: number) => void): void {
  const geometry = wire.geometry;
  const position = geometry.getAttribute("position");
  if (!position) return;
  const drawRange = geometry.drawRange;
  const step = (wire as THREE.LineSegments).isLineSegments ? 2 : 1;
  const isLoop = !!(wire as THREE.LineLoop).isLineLoop;
  const index = geometry.index;

  if (index) {
    const start = Math.max(0, drawRange.start);
    const end = Math.min(index.count, drawRange.start + drawRange.count);
    for (let i = start, l = end - 1; i < l; i += step) {
      visit(index.getX(i), index.getX(i + 1));
    }
    if (isLoop && end > start) {
      visit(index.getX(end - 1), index.getX(start));
    }
  } else {
    const start = Math.max(0, drawRange.start);
    const end = Math.min(position.count, drawRange.start + drawRange.count);
    for (let i = start, l = end - 1; i < l; i += step) {
      visit(i, i + 1);
    }
    if (isLoop && end > start) {
      visit(end - 1, start);
    }
  }
}

export function perspectiveLineThresholdAtDepth(
  camera: THREE.Camera,
  depth: number,
  fallbackRadius: number,
  aperture?: ExactCurvePickAperture,
): number {
  if (camera instanceof THREE.PerspectiveCamera && isValidAperture(aperture) && Number.isFinite(depth) && depth > 0) {
    const tanHalfFovOverZoom = Math.tan(THREE.MathUtils.degToRad(camera.fov * 0.5)) / Math.max(1e-6, camera.zoom);
    return depth * 2 * tanHalfFovOverZoom * (aperture.px / aperture.paneHeight);
  }
  if (camera instanceof THREE.OrthographicCamera && isValidAperture(aperture)) {
    const viewHeight = Math.abs(camera.top - camera.bottom) / Math.max(1e-6, camera.zoom);
    if (Number.isFinite(viewHeight) && viewHeight > 0) {
      return viewHeight * (aperture.px / aperture.paneHeight);
    }
  }
  return fallbackRadius;
}

export function collectExactCurveHits<T extends { wire: THREE.Line }>(
  candidates: readonly T[],
  ray: THREE.Raycaster,
  camera: THREE.Camera,
  radius: number,
  aperture?: ExactCurvePickAperture,
): ExactCurveHitCandidate<T>[] {
  const results: ExactCurveHitCandidate<T>[] = [];
  if (!candidates.length) return results;

  const sphere = new THREE.Sphere();
  const sphereCenterCam = new THREE.Vector3();
  const wA = new THREE.Vector3();
  const wB = new THREE.Vector3();
  const origWA = new THREE.Vector3();
  const origWB = new THREE.Vector3();
  const cA = new THREE.Vector3();
  const cB = new THREE.Vector3();
  const pA = new THREE.Vector3();
  const pB = new THREE.Vector3();
  const onRay = new THREE.Vector3();
  const onSeg = new THREE.Vector3();
  const tangentTmp = new THREE.Vector3();

  if (camera instanceof THREE.PerspectiveCamera && isValidAperture(aperture)) {
    const probeT = (camera.near + Math.min(camera.far, camera.near + 10)) * 0.5;
    const cursorNdc = ray.ray.at(probeT, pA).project(camera);
    const halfH = aperture.paneHeight / 2;
    const aspect = Number.isFinite(camera.aspect) && camera.aspect > 0 ? camera.aspect : 1;
    const halfW = halfH * aspect;
    const cursorPxX = cursorNdc.x * halfW;
    const cursorPxY = cursorNdc.y * halfH;
    const tanHalfFovOverZoom = Math.tan(THREE.MathUtils.degToRad(camera.fov * 0.5)) / Math.max(1e-6, camera.zoom);
    const pxRatio = aperture.px / aperture.paneHeight;

    for (const resident of candidates) {
      const wire = resident.wire;
      const geometry = wire.geometry;
      const pos = geometry.getAttribute("position");
      if (!pos) continue;
      wire.updateWorldMatrix(true, false);
      if (geometry.boundingSphere === null || !Number.isFinite(geometry.boundingSphere.radius)) {
        geometry.computeBoundingSphere();
      }
      sphere.copy(geometry.boundingSphere!).applyMatrix4(wire.matrixWorld);
      sphereCenterCam.copy(sphere.center).applyMatrix4(camera.matrixWorldInverse);
      if (-sphereCenterCam.z + sphere.radius < camera.near || -sphereCenterCam.z - sphere.radius > camera.far) {
        continue;
      }
      const farDepth = Math.max(camera.near, -sphereCenterCam.z + sphere.radius);
      sphere.radius += farDepth * 2 * tanHalfFovOverZoom * pxRatio;
      if (!ray.ray.intersectsSphere(sphere)) continue;

      let best: ExactCurveHitCandidate<T> | undefined;
      iterateSegments(wire, (a, b) => {
        wA.fromBufferAttribute(pos, a).applyMatrix4(wire.matrixWorld);
        wB.fromBufferAttribute(pos, b).applyMatrix4(wire.matrixWorld);
        origWA.copy(wA);
        origWB.copy(wB);
        cA.copy(wA).applyMatrix4(camera.matrixWorldInverse);
        cB.copy(wB).applyMatrix4(camera.matrixWorldInverse);
        if (!clipSegmentToCameraZ(cA, cB, wA, wB, camera.near, camera.far)) return;
        const wa = -cA.z;
        const wb = -cB.z;
        if (!(wa > 0) || !(wb > 0)) return;
        pA.copy(cA).applyMatrix4(camera.projectionMatrix);
        pB.copy(cB).applyMatrix4(camera.projectionMatrix);
        const clipped = clipNdc2D(pA.x, pA.y, pB.x, pB.y);
        if (!clipped) return;
        const [u0, u1] = clipped;
        const p0x = pA.x * halfW;
        const p0y = pA.y * halfH;
        const p1x = pB.x * halfW;
        const p1y = pB.y * halfH;
        const segX = p1x - p0x;
        const segY = p1y - p0y;
        const segLenSq = segX * segX + segY * segY;
        let u: number;
        if (segLenSq > 0) {
          u = ((cursorPxX - p0x) * segX + (cursorPxY - p0y) * segY) / segLenSq;
          if (u < u0) u = u0;
          else if (u > u1) u = u1;
        } else {
          u = u0;
        }
        const closestPxX = p0x + segX * u;
        const closestPxY = p0y + segY * u;
        const screenDistPx = Math.hypot(cursorPxX - closestPxX, cursorPxY - closestPxY);
        if (screenDistPx > aperture.px) return;

        const denom = (1 - u) * wb + u * wa;
        const t = denom > 0 ? (u * wa) / denom : u;
        onSeg.lerpVectors(wA, wB, t);
        const distance = onRay.subVectors(onSeg, ray.ray.origin).dot(ray.ray.direction);
        if (distance < ray.near || distance > ray.far) return;
        if (!withinClipZ(camera, onSeg)) return;

        const offsetRatio = screenDistPx / aperture.px;
        if (!best || offsetRatio < best.offsetRatio - 1e-9 ||
            (Math.abs(offsetRatio - best.offsetRatio) <= 1e-9 && distance < best.distance)) {
          tangentTmp.subVectors(origWB, origWA);
          const len = tangentTmp.length();
          if (len > 0) tangentTmp.divideScalar(len);
          else tangentTmp.set(0, 0, 0);
          best = {
            resident,
            point: onSeg.clone(),
            distance,
            offsetRatio,
            tangent: tangentTmp.clone(),
          };
        }
      });
      if (best) results.push(best);
    }
    return results;
  }

  const effectiveRadius = camera instanceof THREE.OrthographicCamera && isValidAperture(aperture)
    ? perspectiveLineThresholdAtDepth(camera, 1, radius, aperture)
    : radius;
  if (!Number.isFinite(effectiveRadius) || effectiveRadius <= 0) return results;
  const radiusSq = effectiveRadius * effectiveRadius;
  for (const resident of candidates) {
    const wire = resident.wire;
    const geometry = wire.geometry;
    const pos = geometry.getAttribute("position");
    if (!pos) continue;
    wire.updateWorldMatrix(true, false);
    if (geometry.boundingSphere === null || !Number.isFinite(geometry.boundingSphere.radius)) {
      geometry.computeBoundingSphere();
    }
    sphere.copy(geometry.boundingSphere!).applyMatrix4(wire.matrixWorld);
    sphere.radius += effectiveRadius;
    if (!ray.ray.intersectsSphere(sphere)) continue;

    let best: ExactCurveHitCandidate<T> | undefined;
    iterateSegments(wire, (a, b) => {
      wA.fromBufferAttribute(pos, a).applyMatrix4(wire.matrixWorld);
      wB.fromBufferAttribute(pos, b).applyMatrix4(wire.matrixWorld);
      const distSq = ray.ray.distanceSqToSegment(wA, wB, onRay, onSeg);
      if (distSq > radiusSq) return;
      const distance = ray.ray.origin.distanceTo(onRay);
      if (distance < ray.near || distance > ray.far) return;
      if (!withinClipZ(camera, onSeg)) return;

      const offsetRatio = Math.sqrt(distSq) / effectiveRadius;
      if (!best || offsetRatio < best.offsetRatio - 1e-9 ||
          (Math.abs(offsetRatio - best.offsetRatio) <= 1e-9 && distance < best.distance)) {
        tangentTmp.subVectors(wB, wA);
        const len = tangentTmp.length();
        if (len > 0) tangentTmp.divideScalar(len);
        else tangentTmp.set(0, 0, 0);
        best = {
          resident,
          point: onSeg.clone(),
          distance,
          offsetRatio,
          tangent: tangentTmp.clone(),
        };
      }
    });
    if (best) results.push(best);
  }
  return results;
}
