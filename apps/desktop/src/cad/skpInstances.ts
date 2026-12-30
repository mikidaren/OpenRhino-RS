import type { buildInstancedScene, parseSkp } from "openskp";

type Scene = ReturnType<typeof buildInstancedScene>;
type Node = Scene["sceneHierarchy"];
export type Primitive = Scene["meshResources"][number]["primitives"][number];
export type Run = NonNullable<Scene["curveResources"]>[number]["curves"][number];
type Triple = [number, number, number];

/** Indices address the final filtered arrays, not shared resource or layer IDs.
 * Path is import-local and identifies a placement, never a linked definition. */
export interface SkpOwner {
  path: string;
  name: string;
  meshIndices: number[];
  curveIndices: number[];
}

/** OpenSKP matrices are parent-relative, column-major Y-up metres. Compose
 * before rotating to TOMO Z-up; positionMm is rounded metadata, not a transform. */
export function skpPlacement(local: readonly number[], parent?: readonly number[]) {
  if (local.length !== 16 || !local.every(Number.isFinite) ||
      local[3] !== 0 || local[7] !== 0 || local[11] !== 0 || local[15] !== 1) {
    throw Error("Invalid SketchUp affine placement.");
  }
  if (parent) {
    if (parent.length !== 16 || !parent.every(Number.isFinite) ||
        parent[3] !== 0 || parent[7] !== 0 || parent[11] !== 0 || parent[15] !== 1) {
      throw Error("Invalid SketchUp affine placement.");
    }
  }
  const world = [...local];
  if (parent) {
    for (let j = 0; j < 16; j += 4) {
      for (let i = 0; i < 3; i++) {
        world[j+i] = parent[i]*local[j] + parent[i+4]*local[j+1] +
          parent[i+8]*local[j+2] + parent[i+12]*local[j+3];
      }
    }
  }
  const [a,b,c,, d,e,f,, g,h,i,, tx,ty,tz] = world;
  // Cofactor columns for the inverse transpose; normalization cancels |det|.
  const u = [e*i-f*h, f*g-d*i, d*h-e*g];
  const v = [h*c-i*b, i*a-g*c, g*b-h*a];
  const w = [b*f-c*e, c*d-a*f, a*e-b*d];
  const det = a*u[0] + b*u[1] + c*u[2];
  const scale = Math.hypot(a,b,c) * Math.hypot(d,e,f) * Math.hypot(g,h,i);
  if (!world.every(Number.isFinite) || !Number.isFinite(det) || Math.abs(det) <= 1e-12 * scale) {
    throw Error("Singular or non-finite SketchUp placement.");
  }
  return {
    world,
    mirrored: det < 0,
    point(x: number, y: number, z: number): Triple {
      return [a*x+d*y+g*z+tx, -(c*x+f*y+i*z+tz), b*x+e*y+h*z+ty];
    },
    normal(x: number, y: number, z: number): Triple | null {
      const nx = u[0]*x + v[0]*y + w[0]*z;
      const ny = u[1]*x + v[1]*y + w[1]*z;
      const nz = u[2]*x + v[2]*y + w[2]*z;
      const length = Math.hypot(nx, ny, nz);
      if (!length || !Number.isFinite(length)) return null;
      const k = Math.sign(det) / length;
      return [nx*k, -nz*k, ny*k];
    },
  };
}
export type Placement = ReturnType<typeof skpPlacement>;

/** Emit into the same precision/budget gates as the ungrouped reader. A failed
 * member stays out of the receipt; a partial component is not auto-grouped. */
export function emitSkpInstances(
  scene: Scene,
  model: ReturnType<typeof parseSkp>,
  skip: (name: string, reason: string, priority?: boolean) => void,
  masked: (layer: string) => boolean,
  emitMesh: (mesh: Primitive, name: string, layer: string, placement: Placement) => number | undefined,
  emitCurve: (curve: Run, name: string, layer: string, placement: Placement) => number | undefined,
): SkpOwner[] {
  // LocalPrimitive carries material, not source face IDs. If hidden and visible
  // face tags are baked together, guessing from colour would leak hidden faces.
  const tags = new Map<number | string, { uniform?: string; hidden: boolean; visible: boolean }>();
  for (const { definitionId: id } of scene.meshResources) {
    if (tags.has(id)) continue;
    const def = id === "ROOT" ? model.root : typeof id === "number" ? model.definitions.get(id) : undefined;
    if (!def) continue;
    let uniform: string | undefined, hidden = false, visible = false;
    for (const face of def.faces) {
      if (face.hidden) continue;
      const layer = face.layer || "Layer0";
      if (masked(layer)) hidden = true;
      else visible = true;
      uniform = uniform === undefined || uniform === layer ? layer : "";
    }
    tags.set(id, { uniform, hidden, visible });
  }
  const meshes = new Map(scene.meshResources.map(r => [r.id, r]));
  const curves = new Map(scene.curveResources?.map(r => [r.id, r.curves]));
  const owners: SkpOwner[] = [];
  // Bound expansion work after decoding, including empty and rejected records.
  // Stop before publishing any ownership for an interrupted branch.
  let remaining = 250_000;
  const exhausted = Symbol("SKP scene expansion limit");
  function charge() {
    if (--remaining < 0) throw exhausted;
  }
  function visit(node: Node, parent?: Placement, owner?: SkpOwner, depth = 0, ancestors?: Set<Node>): boolean {
    charge();
    if (!node || typeof node !== "object") return true;
    const path = ancestors ?? new Set<Node>();
    if (path.has(node)) {
      skip(node.name || "component", "SketchUp component cycle detected.");
      return false;
    }
    if (depth > 256) {
      skip(node.name, "SketchUp component nesting limit exceeded.");
      return false;
    }
    if (node.hidden || (parent && (masked(node.layer) || (node.ownLayer && masked(node.ownLayer))))) return true;
    let placement: Placement;
    try {
      placement = skpPlacement(node.matrix, parent?.world);
    } catch (e) {
      skip(node.name, e instanceof Error ? e.message : "Invalid SketchUp placement.");
      return false;
    }
    let complete = true;
    if (node.meshResourceId !== undefined) {
      const resource = meshes.get(node.meshResourceId);
      const tag = resource && tags.get(resource.definitionId);
      if (!resource || !tag || (tag.hidden && tag.visible)) {
        skip(node.name, tag
          ? "Mesh skipped: hidden and visible face tags cannot be separated."
          : "Missing SketchUp mesh or source definition.");
        complete = false;
      } else if (!tag.hidden) {
        const layer = node.layer === "Layer0" && tag.uniform ? tag.uniform : node.layer;
        for (const part of resource.primitives) {
          charge();
          if (part.unpaintedBack || masked(layer)) continue;
          const slot = emitMesh(part, node.name, layer, placement);
          if (slot === undefined) complete = false;
          else owner?.meshIndices.push(slot);
        }
      }
    }
    if (node.curveResourceId !== undefined) {
      const runs = curves.get(node.curveResourceId);
      if (!runs) {
        skip(node.name, "Missing SketchUp edge resource.");
        complete = false;
      }
      for (const run of runs ?? []) {
        charge();
        if (masked(run.layer)) continue;
        const slot = emitCurve(run, node.name, run.layer, placement);
        if (slot === undefined) complete = false;
        else owner?.curveIndices.push(slot);
      }
    }
    const childAncestors = new Set(path);
    childAncestors.add(node);
    node.children.forEach((child, index) => {
      // Allocate BEFORE filtering. Same-name siblings and identical transforms
      // must never collapse. Descendants belong to the containing top-level pick.
      const top = owner ?? {
        path: "root/" + index, name: child.name || child.definitionName || "Component",
        meshIndices: [], curveIndices: [],
      };
      if (!visit(child, placement, top, depth + 1, childAncestors)) complete = false;
      else if (!owner && top.meshIndices.length + top.curveIndices.length > 1) owners.push(top);
    });
    return complete;
  }
  try {
    visit(scene.sceneHierarchy);
  } catch (error) {
    if (error !== exhausted) throw error;
    skip("SketchUp", "Expansion limit reached; remaining geometry was not imported.", true);
  }
  return owners;
}
