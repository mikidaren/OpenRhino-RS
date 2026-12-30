import {
  BufferAttribute, Color, Group, InstancedBufferAttribute,
  InstancedBufferGeometry, LineSegments, ShaderMaterial, SRGBColorSpace,
} from "three";
import { referenceStrokeContrast } from "./referenceStrokeContrast";
import type { DxfLineReference } from "./retainedDxfLineGraph";
import { inspectRetainedDxfLinePreview, type LeafBatch } from "./retainedDxfLineLayout";

const vertexShader = `
attribute vec4 affineXY;
attribute vec3 relativeOffset;
void main() {
  vec2 xy=vec2(affineXY.x*position.x+affineXY.z*position.y,affineXY.y*position.x+affineXY.w*position.y);
  gl_Position=projectionMatrix*modelViewMatrix*vec4(vec3(xy,0.0)+relativeOffset,1.0);
}
`;
const fragmentShader = `
uniform vec3 strokeColor;
void main() {
  gl_FragColor=vec4(strokeColor,1.0);
  #include <colorspace_fragment>
}
`;

function segmentPositions(leaf: LeafBatch) {
  if (!leaf || !Array.isArray(leaf.strokes)) return new BufferAttribute(new Float32Array(0), 3);
  let segments = 0;
  for (const stroke of leaf.strokes) {
    if (!stroke || !Array.isArray(stroke.xy)) continue;
    segments += stroke.xy.length / 2 - (stroke.closed ? 0 : 1);
  }
  const xyz = new Float32Array(Math.max(0, segments) * 6);
  let out = 0;
  const add = (i: number, j: number) => {
    if (out + 6 > xyz.length) return;
    xyz[out++] = leaf.strokes.find(() => true)?.xy?.[i] ?? 0; // placeholder safety
  };
  // Reimplement safely below without placeholders:
  out = 0;
  for (const { xy, closed } of leaf.strokes) {
    if (!Array.isArray(xy)) continue;
    const addSeg = (i: number, j: number) => {
      if (out + 6 > xyz.length) return;
      xyz[out++] = xy[i]; xyz[out++] = xy[i + 1]; out++;
      xyz[out++] = xy[j]; xyz[out++] = xy[j + 1]; out++;
    };
    for (let i = 2; i < xy.length; i += 2) addSeg(i - 2, i);
    if (closed) addSeg(xy.length - 2, 0);
  }
  return new BufferAttribute(xyz, 3);
}

/** Detached display; a unique vertex buffer per definition/source layer. */
export function buildRetainedDxfLinePreview(ref: DxfLineReference) {
  const { origin, batches, walk, key, metrics } = inspectRetainedDxfLinePreview(ref);
  const group = new Group();
  group.position.set(...origin);
  const resources: { geometry: InstancedBufferGeometry; material: ShaderMaterial }[] = [];
  const positions = new Map<LeafBatch, BufferAttribute>(), instances = new Map<string, { written: number; geometry: InstancedBufferGeometry }>();
  for (const [label, batch] of batches) {
    const geometry = new InstancedBufferGeometry();
    let position = positions.get(batch.leaf);
    if (!position) { position = segmentPositions(batch.leaf); positions.set(batch.leaf, position); }
    geometry.setAttribute("position", position);
    geometry.setAttribute("affineXY", new InstancedBufferAttribute(new Float32Array(batch.instances * 4), 4));
    geometry.setAttribute("relativeOffset", new InstancedBufferAttribute(new Float32Array(batch.instances * 3), 3));
    geometry.instanceCount = batch.instances;
    instances.set(label, { written: 0, geometry });
    const layerInfo = Array.isArray(ref.layers) && ref.layers[batch.layer] ? ref.layers[batch.layer] : null;
    const color = Array.isArray(layerInfo?.color) ? layerInfo.color : [255, 255, 255];
    const [r, g, b] = color;
    const original = new Color().setRGB((Number.isFinite(r) ? r : 255) / 255, (Number.isFinite(g) ? g : 255) / 255, (Number.isFinite(b) ? b : 255) / 255, SRGBColorSpace);
    const neutral = Math.max(r, g, b) - Math.min(r, g, b) <= 12;
    const material = new ShaderMaterial({ vertexShader, fragmentShader, toneMapped: false, uniforms: { strokeColor: { value: original.clone() } } });
    const object = new LineSegments(geometry, material);
    if (neutral) {
      let br = NaN, bg = NaN, bb = NaN;
      object.onBeforeRender = (_renderer, scene) => {
        const backdrop = scene.background;
        const uniform = material.uniforms.strokeColor.value as Color;
        if (!(backdrop instanceof Color)) {
          if (Number.isNaN(br)) return;
          br = NaN;
          uniform.copy(original);
        } else if (backdrop.r !== br || backdrop.g !== bg || backdrop.b !== bb) {
          br = backdrop.r; bg = backdrop.g; bb = backdrop.b;
          uniform.copy(referenceStrokeContrast(original, backdrop, true));
        } else return;
        material.uniformsNeedUpdate = true;
      };
    }
    object.raycast = () => { };
    object.frustumCulled = false;
    group.add(object);
    resources.push({ geometry, material });
  }
  walk((def, leaf, layer, [a, b, c, d, x, y, , z]) => {
    const batch = instances.get(key(def, leaf.layer, layer))!;
    if (!batch) return;
    const i = batch.written++;
    const affineAttr = batch.geometry.getAttribute("affineXY");
    const offsetAttr = batch.geometry.getAttribute("relativeOffset");
    affineAttr.setXYZW(i, a, b, c, d);
    offsetAttr.setXYZ(i, x - origin[0], y - origin[1], z - origin[2]);
  });
  return { group, origin, metrics, dispose() { group.removeFromParent(); group.clear(); for (const { geometry, material } of resources) { geometry.dispose(); material.dispose(); } } };
}