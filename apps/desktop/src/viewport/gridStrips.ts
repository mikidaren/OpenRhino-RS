import * as THREE from "three";

/** The local grid is XZ, exactly like GridHelper. GL lines interpolate
 * depth along their length only. A sample near the edge of a line can
 * therefore pass the depth test against a slab in front of the grid.
 * Expand each segment to a one-pixel strip on its own plane instead. */
export function gridStrips(size: number, divisions: number, color: number) {
  const positions: number[] = [], sides: number[] = [], indices: number[] = [];
  const half = size / 2;
  function segment(alongX: boolean, cross: number) {
    const i = positions.length / 3;
    for (const end of [-half, half]) {
      for (const sign of [-1, 1]) {
        positions.push(alongX ? end : cross, 0, alongX ? cross : end);
        sides.push(alongX ? sign : 0, alongX ? 0 : sign);
      }
    }
    indices.push(i, i+1, i+2, i+2, i+1, i+3);
  }
  for (let i = 0; i <= divisions; i++) {
    const cross = i * (size / divisions) - half;
    segment(true, cross);
    segment(false, cross);
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
  geometry.setAttribute("stripSide", new THREE.Float32BufferAttribute(sides, 2));
  geometry.setIndex(indices);
  const material = new THREE.MeshBasicMaterial({
    color, transparent: true, depthWrite: false, depthFunc: THREE.LessDepth,
    side: THREE.DoubleSide, forceSinglePass: true, toneMapped: false,
  });
  const mesh = new THREE.Mesh(geometry, material);
  material.customProgramCacheKey = () => "tomo-grid-strips-v1";
  mesh.frustumCulled = false;
  const viewport = new THREE.Vector4(), inverse = new THREE.Matrix4();
  const params = { value: new THREE.Vector4() };
  mesh.onBeforeRender = (renderer, _scene, camera) => {
    // Actual device pixels for this pane, including DPR and dynamic resolution.
    renderer.getCurrentViewport(viewport);
    // Local Y=0 is row Y of inverse MVP dotted with clip position.
    // Solve for the depth change per offset; edge-on has no unique solution.
    const e = inverse.copy(camera.projectionMatrix).multiply(camera.matrixWorldInverse)
      .multiply(mesh.matrixWorld).invert().elements;
    const k = Math.abs(e[9]) > 1e-6 ? -1 / e[9] : 0;
    params.value.set(Math.max(1, viewport.z), Math.max(1, viewport.w), e[1]*k, e[5]*k);
  };
  material.onBeforeCompile = shader => {
    shader.uniforms.gridViewportSlope = params;
    shader.vertexShader = `uniform vec4 gridViewportSlope;
attribute vec2 stripSide;
float gridEntry(vec4 a, vec4 b, vec3 padding) {
  vec3 lo = a.www * padding + a.xyz;
  vec3 hi = a.www * padding - a.xyz;
  vec3 delta = b.xyz - a.xyz;
  vec3 dw = (b.w - a.w) * padding;
  vec3 t = max(max(-lo, vec3(0.)) / max(dw + delta, vec3(1e-10)),
               max(-hi, vec3(0.)) / max(dw - delta, vec3(1e-10)));
  return max(max(t.x, t.y), t.z);
}
` + shader.vertexShader.replace("#include <project_vertex>", `
#include <project_vertex>
// Trim to the six clip planes (one extra pixel on each screen edge)
// before expanding: a long strip can cross the eye or span many panes.
vec2 pixels = gridViewportSlope.xy;
vec3 padding = vec3(1. + 2. / pixels, 1.);
vec3 axis = vec3(stripSide.x, 0., stripSide.y);
vec4 tangent = projectionMatrix * modelViewMatrix * vec4(axis, 0.);
// Each grid segment runs from -half to +half along its local axis.
vec4 other = gl_Position - 2. * dot(position, axis) * tangent;
float enter = gridEntry(gl_Position, other, padding);
if (enter + gridEntry(other, gl_Position, padding) >= 1.) {
  gl_Position = vec4(2., 2., 2., 1.);
} else {
  gl_Position = mix(gl_Position, other, enter);
  vec2 d = (tangent.xy * gl_Position.w - gl_Position.xy * tangent.w) * pixels;
  vec2 offset = vec2(-d.y, d.x) / max(length(d), 1e-10) / pixels * gl_Position.w;
  gl_Position.xyz += vec3(offset, dot(offset, gridViewportSlope.zw));
}
`);
  };
  return mesh;
}
