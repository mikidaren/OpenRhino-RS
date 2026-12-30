import { retainedReferenceBounds, type DxfLineReference } from "./retainedDxfLineGraph";

type Placement = DxfLineReference["placements"][number];
type Frame = Placement["affine"];
type Point = [number, number, number];
type Stroke = DxfLineReference["definitions"][number]["strokes"][number];
export type LeafBatch = { layer: number; strokes: Stroke[]; segmentCount: number; maxX: number; maxY: number };
type DrawBatch = { leaf: LeafBatch; layer: number; instances: number };
const MAX_BYTES = 32 * 1024 * 1024, MAX_VISITS = 1_000_000, MAX_BATCHES = 4_096;
const MAX_GPU_TERM = 8_192;

function compose([a, b, c, d, x, y, s, z]: Frame, [A, B, C, D, X, Y, S, Z]: Frame): Frame {
  return [a * A + c * B, b * A + d * B, a * C + c * D, b * C + d * D, a * X + c * Y + x, b * X + d * Y + y, s * S, s * Z + z];
}

function isValidRef(ref: unknown): ref is DxfLineReference {
  return !!ref && typeof ref === "object" && Array.isArray((ref as DxfLineReference).layers) && Array.isArray((ref as DxfLineReference).definitions) && Array.isArray((ref as DxfLineReference).placements);
}

export function inspectRetainedDxfLinePreview(ref: DxfLineReference) {
  if (!isValidRef(ref)) throw Error("Invalid retained DXF reference");
  const bounds = retainedReferenceBounds(ref);
  const origin: Point = bounds ? (bounds.min.map((lo, i) => lo / 2 + bounds.max[i] / 2) as Point) : [0, 0, 0];
  const visible = (id: number) => Number.isSafeInteger(id) && id >= 0 && id < ref.layers.length && !!ref.layers[id] && !ref.layers[id].hidden && !ref.layers[id].frozen;
  const selected = ref.includeLayers ? new Set(ref.includeLayers) : null;
  const layer0 = ref.layers.findIndex((l) => !!l && l.name === "0");
  const resolve = (layer: number, owner: number) => (layer === layer0 ? owner : (Number.isSafeInteger(layer) ? layer : owner));
  let physicalPositionBytes = 0;
  const leaves = ref.definitions.map((def) => {
    const perLayer = new Map<number, LeafBatch>();
    if (!def || !Array.isArray(def.strokes)) return [...perLayer.values()];
    for (const stroke of def.strokes) {
      if (!stroke || !Array.isArray(stroke.xy)) continue;
      let leaf = perLayer.get(stroke.layer);
      if (!leaf) {
        leaf = { layer: stroke.layer, strokes: [], segmentCount: 0, maxX: 0, maxY: 0 };
        perLayer.set(stroke.layer, leaf);
      }
      leaf.strokes.push(stroke);
      const count = stroke.xy.length / 2 - (stroke.closed ? 0 : 1);
      leaf.segmentCount += count;
      physicalPositionBytes += count * 24;
      if (physicalPositionBytes > MAX_BYTES) throw Error("Retained preview unique position storage limit");
      for (let i = 0; i < stroke.xy.length; i += 2) {
        leaf.maxX = Math.max(leaf.maxX, Math.abs(stroke.xy[i]));
        leaf.maxY = Math.max(leaf.maxY, Math.abs(stroke.xy[i + 1]));
      }
    }
    return [...perLayer.values()];
  });
  const batches = new Map<string, DrawBatch>();
  const walk = (callback: (def: number, leaf: LeafBatch, layer: number, frame: Frame) => void) => {
    let visits = 0;
    const visiting = new Set<string>();
    function place(p: Placement, owner: number, frame: Frame) {
      if (++visits > MAX_VISITS) throw Error("Retained preview occurrence work limit");
      if (!p || typeof p !== "object") return;
      const id = p.definition;
      if (!Number.isSafeInteger(id) || id < 0 || id >= ref.definitions.length) return;
      if (!Number.isSafeInteger(owner) || owner < 0 || owner >= ref.layers.length) return;
      if (!visible(owner)) return;
      const pathKey = id + ":" + owner;
      if (visiting.has(pathKey)) return;
      visiting.add(pathKey);
      try {
        const def = ref.definitions[id];
        if (!def) return;
        const leafList = leaves[id];
        if (Array.isArray(leafList)) {
          for (const leaf of leafList) {
            const layer = resolve(leaf.layer, owner);
            if (visible(layer) && (!selected || selected.has(layer))) callback(id, leaf, layer, frame);
          }
        }
        const children = Array.isArray(def.children) ? def.children : [];
        for (const child of children) {
          if (!child || typeof child !== "object") continue;
          if (!Array.isArray(child.affine) || child.affine.length !== 8 || !child.affine.every(Number.isFinite)) continue;
          const childOwner = resolve(Number.isSafeInteger(child.layer) ? child.layer : owner, owner);
          if (!Number.isSafeInteger(childOwner)) continue;
          place(child, childOwner, compose(frame, child.affine as Frame));
        }
      } finally {
        visiting.delete(pathKey);
      }
    }
    for (const root of ref.placements) place(root, Number.isSafeInteger(root?.layer) ? root.layer : 0, (Array.isArray(root?.affine) && root.affine.length === 8 ? root.affine : [1, 0, 0, 1, 0, 0, 1, 0]) as Frame);
  };
  const key = (definition: number, source: number, effective: number) => definition + ":" + source + ":" + effective;
  let instanceCount = 0, positionBytes = 0, instanceBytes = 0, uniqueSegments = 0;
  walk((def, leaf, layer, [a, b, c, d, x, y, , z]) => {
    const local = [Math.abs(a) * leaf.maxX + Math.abs(c) * leaf.maxY + Math.abs(x - origin[0]),
      Math.abs(b) * leaf.maxX + Math.abs(d) * leaf.maxY + Math.abs(y - origin[1]), Math.abs(z - origin[2])];
    const scalars = [a, b, c, d, leaf.maxX, leaf.maxY];
    if (local.some((n) => !Number.isFinite(n) || n > MAX_GPU_TERM) || scalars.some((n) => !Number.isFinite(Math.fround(n)))) {
      throw Error("Retained preview requires spatial rebasing");
    }
    const label = key(def, leaf.layer, layer);
    let batch = batches.get(label);
    if (!batch) {
      if (batches.size === MAX_BATCHES) throw Error("Retained preview draw-batch limit");
      batch = { leaf, layer, instances: 0 };
      batches.set(label, batch);
    }
    batch.instances++;
    instanceCount++;
    instanceBytes += 7 * Float32Array.BYTES_PER_ELEMENT;
    if (instanceBytes > MAX_BYTES) throw Error("Retained preview instance storage limit");
  });
  for (const leaf of new Set([...batches.values()].map((batch) => batch.leaf))) {
    uniqueSegments += leaf.segmentCount;
    positionBytes += leaf.segmentCount * 24;
  }
  if (positionBytes + instanceBytes > MAX_BYTES) throw Error("Retained preview buffer storage limit");

  return { origin, batches, walk, key, metrics: { drawBatches: batches.size, instanceCount, uniqueSegments, positionBytes, instanceBytes } };
}

export function measureRetainedDxfLinePreview(ref: DxfLineReference) {
  if (!isValidRef(ref)) throw Error("Invalid retained DXF reference");
  return inspectRetainedDxfLinePreview(ref).metrics;
}