import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { collectExactCurveHits, perspectiveLineThresholdAtDepth } from "./exactCurvePickV2";

function makeLine(a: [number, number, number], b: [number, number, number]) {
  const geo = new THREE.BufferGeometry().setFromPoints([
    new THREE.Vector3(...a),
    new THREE.Vector3(...b),
  ]);
  const wire = new THREE.Line(geo, new THREE.LineBasicMaterial());
  wire.updateMatrixWorld(true);
  return { id: "line-1", wire };
}

describe("exactCurvePickV2 orthographic screen-pixel picking", () => {
  it("computes screen-pixel world radius for OrthographicCamera at zoomed-out and zoomed-in scales", () => {
    const orthoOut = new THREE.OrthographicCamera(-50, 50, 50, -50, 0.1, 1000);
    orthoOut.position.set(0, 0, 100);
    orthoOut.lookAt(0, 0, 0);
    orthoOut.updateMatrixWorld(true);
    orthoOut.updateProjectionMatrix();

    // 100m view height across 500px pane => 0.2 m/px; 10px aperture => 2.0m radius.
    const threshold = perspectiveLineThresholdAtDepth(orthoOut, 100, 0.05, { px: 10, paneHeight: 500 });
    expect(threshold).toBeCloseTo(2.0, 6);

    const line = makeLine([0, 0, 0], [10, 0, 0]);
    const ray = new THREE.Raycaster();
    // Click 1.5m (7.5px) off the line — tiny world fallback (0.05m) would miss, pixel aperture hits!
    const ndcX = 5 / 50;
    const ndcY = 1.5 / 50;
    ray.setFromCamera(new THREE.Vector2(ndcX, ndcY), orthoOut);

    const hits = collectExactCurveHits([line], ray, orthoOut, 0.05, { px: 10, paneHeight: 500 });
    expect(hits).toHaveLength(1);
    expect(hits[0].offsetRatio).toBeCloseTo(0.75, 4);

    // Click 2.5m (12.5px) off the line — outside 10px aperture.
    ray.setFromCamera(new THREE.Vector2(ndcX, 2.5 / 50), orthoOut);
    expect(collectExactCurveHits([line], ray, orthoOut, 0.05, { px: 10, paneHeight: 500 })).toHaveLength(0);

    // Zoomed in (zoom=10 => 10m view height => 0.2m radius for 10px): 0.15m hits, 0.3m misses.
    orthoOut.zoom = 10;
    orthoOut.updateProjectionMatrix();
    ray.setFromCamera(new THREE.Vector2((5 / 50) * 10, (0.15 / 50) * 10), orthoOut);
    expect(collectExactCurveHits([line], ray, orthoOut, 0.05, { px: 10, paneHeight: 500 })).toHaveLength(1);
    ray.setFromCamera(new THREE.Vector2((5 / 50) * 10, (0.3 / 50) * 10), orthoOut);
    expect(collectExactCurveHits([line], ray, orthoOut, 0.05, { px: 10, paneHeight: 500 })).toHaveLength(0);
  });
});
