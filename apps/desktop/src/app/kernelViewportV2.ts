import { BufferAttribute, BufferGeometry, Group, LineSegments, Mesh, type Material } from "three";
import type {CameraPreset} from "../types/blueprint";
import type { ExactPointPickV2 } from "../viewport/exactPointResidentsV2";
import type { ExactCurvePickV2 } from "../viewport/kernelReadDisplay";
import type { ExactEditAuthorityV2, ExactEditEntityV2, ExactEditSelectionV2 } from "./exactEditV2";
import { kernelDisplayPickV2, type KernelDisplayPickV2, type KernelReadLeaseV2,
  type KernelReadProjectionV2, type KernelRenderCacheV2 } from "./kernelReadProjectionV2";

function pack(rows: KernelRenderCacheV2["positions"]): BufferAttribute | undefined {
  const data = new Float32Array(3 * rows.length);
  let i = 0;
  for (const row of rows) for (const n of row) {
    data[i] = n;
    if (!Number.isFinite(data[i++])) return;
  }
  return new BufferAttribute(data, 3);
}

/** Renderer allocations only. Relative tessellation and rigid placement
 * remain separate; the world origin is never packed into Float32 vertices. */
export function buildKernelViewportResidentV2(
  cache: KernelRenderCacheV2, surfaceMaterial: Material, wireMaterial: Material,
) {
  const points = pack(cache.positions), normals = pack(cache.normals), segments = pack(cache.edges);
  if (!points || !normals || !segments) return;
  const faces = new BufferGeometry().setAttribute("position", points).setAttribute("normal", normals);
  faces.setIndex([...cache.indices]); // The Three ray faceIndex is the Rust triangle ordinal.
  const edges = new BufferGeometry().setAttribute("position", segments); // Nonindexed pairs preserve segment order.
  const surface = new Mesh(faces, surfaceMaterial), wire = new LineSegments(edges, wireMaterial);
  surface.castShadow = true;
  surface.receiveShadow = true;
  const root = new Group();
  const {origin, x_axis: x, y_axis: y, normal: z} = cache.placement;
  root.matrixAutoUpdate = false;
  root.matrix.set(x.x, y.x, z.x, origin.x, x.y, y.y, z.y, origin.y, x.z, y.z, z.z, origin.z, 0, 0, 0, 1);
  root.add(surface, wire);
  root.updateMatrixWorld(true);
  return {cache, root, surface, wire, dispose() {
    root.removeFromParent();
    root.clear();
    faces.dispose();
    edges.dispose();
  }};
}

/** Bind a committed projection only. The viewport still arbitrates visible,
 * unoccluded hits. The owner controller supplies the live lease, not a render closure's snapshot. */
export function bindKernelViewportV2(
  view: KernelReadProjectionV2, currentLease: () => KernelReadLeaseV2 | undefined,
) {
  const minted = new WeakSet<KernelDisplayPickV2>();
  const bodyOnly = new WeakMap<KernelDisplayPickV2,()=>boolean>();
  const pointerFaces = new WeakMap<KernelDisplayPickV2, {face:string;pane?:CameraPreset}>();
  const committedCaches = new Set(view.caches);
  const pointProofs=new WeakMap<ExactPointPickV2,()=>boolean>();
  const curveProofs = new WeakMap<ExactCurvePickV2,()=>boolean>();
  const active = () => {
    const current = currentLease();
    return current?.documentId === view.documentId && current.revision === view.revision ? current : undefined;
  };
  let entities: Map<string, ExactEditEntityV2> | undefined;
  return {
    view,
    resolve(cache: KernelRenderCacheV2, kind:KernelDisplayPickV2["kind"], index: number): KernelDisplayPickV2 | undefined {
      const current = active();
      if (!current) return;
      const pick = kernelDisplayPickV2(view, cache, kind, index, current);
      if (pick) minted.add(pick);
      return pick;
    },
    /** The body handle carries a real display ordinal for compatibility, but
     * is deliberately not minted into the face-edit capability set. */
    resolveBody(cache: KernelRenderCacheV2,validate:()=>boolean=()=>true,face?:KernelDisplayPickV2,pane?:CameraPreset): KernelDisplayPickV2 | undefined {
      const lease = active(), id = cache.triangleFaceIds[0];
      if (!lease || !committedCaches.has(cache) || !cache.bodyId.trim() || !id || !validate()) return;
      const pick = Object.freeze({...lease,kind:"face" as const,bodyId:cache.bodyId,id});
      bodyOnly.set(pick,validate);
      if(face?.kind==="face"&&face.bodyId===cache.bodyId&&minted.has(face))pointerFaces.set(pick,{face:face.id,pane});
      return pick;
    },
    projectionTarget(pick:KernelDisplayPickV2): {face:string;pane?:CameraPreset}|undefined {
      if(!active()||pick.kind!=="face")return;
      if(minted.has(pick))return {face:pick.id};
      if(bodyOnly.get(pick)?.())return pointerFaces.get(pick);
    },
    ownsBody(pick:KernelDisplayPickV2): boolean {
      return !!active() && bodyOnly.get(pick)?.()===true;
    },
    bodyEditSelection(pick:KernelDisplayPickV2): ExactEditSelectionV2 | undefined {
      if (!active() || (bodyOnly.get(pick)?.()!==true && !(pick.kind==="face" && minted.has(pick)))) return;
      return {documentId:pick.documentId,revision:pick.revision,targets:[{kind:"body",bodyId:pick.bodyId}]};
    },
    mintPointAuthority(pick:ExactPointPickV2,validate:()=>boolean) {
      if(!active()||pick.documentId!==view.documentId||pick.revision!==view.revision||!validate())return false;
      pointProofs.set(pick,validate);return true;
    },
    ownsPoint(pick:ExactPointPickV2) {return !!active()&&pointProofs.get(pick)?.()===true;},
    mintCurveAuthority(pick:ExactCurvePickV2, validate:()=>boolean): boolean {
      if (!active() || pick.documentId!==view.documentId || pick.revision!==view.revision || !validate()) return false;
      curveProofs.set(pick,validate);
      return true;
    },
    ownsCurve(pick:ExactCurvePickV2):boolean {
      return !!active() && curveProofs.get(pick)?.()===true;
    },
    faceEditSelection(picks: readonly KernelDisplayPickV2[]): ExactEditSelectionV2 | undefined {
      const [pick] = picks;
      if (!active() || picks.length !== 1 || pick?.kind !== "face" || !minted.has(pick)) return;
      return {documentId: pick.documentId, revision: pick.revision,
        targets: [{kind: "face", bodyId: pick.bodyId, faceId: pick.id}]};
    },
    editAuthority(): ExactEditAuthorityV2 | undefined {
      const current = active();
      if (!current) return;
      if (!entities) {
        entities = new Map<string, ExactEditEntityV2>();
        for (const row of view.unavailable) {
          entities.set(row.entityId, row.kind === "body" ? {kind: "body", faceIds: new Set()} : {kind: "curve"});
        }
        for (const cache of view.caches) {
          entities.set(cache.bodyId, {kind: "body", faceIds: new Set(cache.triangleFaceIds)});
        }
      }
      return {...current, entities};
    },
  };
}
