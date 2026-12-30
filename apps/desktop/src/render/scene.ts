import { families } from "./instances";
import { displaySegments } from "./linework";
import { projectionAxis, projection, tileStride, triangleWriter, type PlacedFinish } from "../materials/placement";
import { AssetLayers, textureCoordinates, vertexTint, wrapMode } from "../tomoAsset/appearance";
import * as T from "three";
import { KernelReadDisplay } from "../viewport/kernelReadDisplay";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { TriMeshData } from "../types/blueprint";

export type Hit = { bodyId: string; face: string };
export type SurfaceHit = Hit & { point: [number, number]; axis: number };
// Future entourage providers supply projected display meshes only. Their ids
// never enter the kernel face map or authorize document edits.
export interface AssetSource {
  visibleMeshes(): readonly TriMeshData[];
}
export interface Source {
  sceneVisibility?: import("../scenes/model").Visibility;
  assets?: AssetSource;
  furniture?: T.Mesh[];
  view?: KernelReadProjectionV2;
  meshes: TriMeshData[];
  hidden: string[];
}
export class Surfaces {
  private projection?: KernelReadProjectionV2;
  segments() {
    return this.projection ? displaySegments(this.projection, this.display) : new Float32Array();
  }
  readonly display = new KernelReadDisplay();
  labels:Uint32Array=new Uint32Array();
  readonly bounds = new T.Box3();
  readonly shadowBounds: T.Box3[] = [];
  readonly ids = new Map<T.Object3D, { bodyId: string; triangleFaceIds: readonly string[] }>();
  readonly ordinary: T.Mesh<T.BufferGeometry, T.MeshStandardMaterial>[] = [];
  private furniture: T.Mesh[] = [];
  private assetLayers = new AssetLayers();
  clear() {
    this.projection = undefined;
    this.furniture = [];
    for (const mesh of this.ordinary) {
      mesh.geometry.dispose();
      mesh.material.dispose();
    }
    this.ordinary.length = 0;
    this.ids.clear();
    this.labels=new Uint32Array();
    this.bounds.makeEmpty();
    this.shadowBounds.length = 0;
  }
  build(source?: Partial<Source> | null, classify?: (mesh: T.Mesh) => number) {
    this.clear();
    const safeSource = source && typeof source === "object" ? source : {};
    const sceneVisibility = safeSource.sceneVisibility;
    const view = safeSource.view;
    const meshes = Array.isArray(safeSource.meshes) ? safeSource.meshes : [];
    const hidden = Array.isArray(safeSource.hidden) ? safeSource.hidden : [];
    const assets = safeSource.assets;
    const furniture = Array.isArray(safeSource.furniture) ? safeSource.furniture : undefined;
    this.projection = view;
    this.display.setMode("rendered");
    try { this.display.sync(undefined, view, sceneVisibility); } catch { /* ignore */ }
    try { this.display.group.updateMatrixWorld(true); } catch { /* ignore */ }
    const surfaces: T.Mesh[] = [];
    const caches = Array.isArray(view?.caches) ? view.caches : [];
    for (const cache of caches) {
      if (!cache || typeof cache.bodyId !== "string") continue;
      let surface: T.Mesh | undefined;
      try { surface = this.display.renderSurface(cache.bodyId); } catch { surface = undefined; }
      if (surface && view && typeof this.display.isExactVisibleV2 === "function" && this.display.isExactVisibleV2(view, cache.bodyId)) {
        this.ids.set(surface, cache);
        surfaces.push(surface);
      }
    }
    let assetMeshes: TriMeshData[] = [];
    try { if (assets && typeof assets.visibleMeshes === "function") assetMeshes = [...assets.visibleMeshes()]; } catch { assetMeshes = []; }
    const allMeshes = assets ? [...meshes, ...assetMeshes] : meshes;
    for (const m of allMeshes) {
      if (!m || typeof m !== "object") continue;
      if (hidden.includes(m.id)) continue;
      if (!Array.isArray(m.indices) || m.indices.length === 0) continue;
      if (!Array.isArray(m.positions) || m.positions.length === 0) continue;
      const geometry = new T.BufferGeometry();
      try { geometry.setAttribute("position", new T.Float32BufferAttribute(m.positions.flat(), 3)); } catch { geometry.dispose(); continue; }
      try { geometry.setIndex(m.indices); } catch { geometry.dispose(); continue; }
      if (Array.isArray(m.normals) && m.normals.length === m.positions.length) {
        try { geometry.setAttribute("normal", new T.Float32BufferAttribute(m.normals.flat(), 3)); } catch { geometry.computeVertexNormals(); }
      } else geometry.computeVertexNormals();
      const colorArray = Array.isArray(m.color) && m.color.length >= 3 ? m.color : [255, 255, 255];
      const mesh = new T.Mesh(
        geometry,
        new T.MeshStandardMaterial({
          color: new T.Color()
            .fromArray(colorArray)
            .multiplyScalar(1 / 255)
            .convertSRGBToLinear(),
          metalness: Number.isFinite(m.metalness) ? m.metalness : 0,
          roughness: Number.isFinite(m.roughness) ? m.roughness : 0.55,
          opacity: Number.isFinite(m.opacity) ? m.opacity : 1,
          side: T.DoubleSide,
        }),
      );
      this.ordinary.push(mesh);
      surfaces.push(mesh);
    }
    this.furniture = furniture ?? [];
    let familiesResult: { ordinary: T.Mesh[]; groups: Map<T.Mesh, { matrixWorld: T.Matrix4 }[]> };
    try { familiesResult = families(this.furniture, classify); } catch (error) {
      if (classify) throw error;
      familiesResult = { ordinary: [], groups: new Map() };
    }
    const ordinary = familiesResult.ordinary ?? [];
    const instances = familiesResult.groups ?? new Map();
    let native: { meshes: T.Mesh[]; instanced: { mesh: T.Mesh; matrices: T.Matrix4[] }[] } = { meshes: [], instanced: [] };
    try { native = this.display.renderNativeSurfaces() as typeof native; } catch { native = { meshes: [], instanced: [] }; }
    const nativeMeshes = Array.isArray(native?.meshes) ? native.meshes : [];
    for (const mesh of nativeMeshes) if (mesh) surfaces.push(mesh);
    const nativeInstanced = Array.isArray(native?.instanced) ? native.instanced : [];
    for (const entry of nativeInstanced) {
      if (!entry || !entry.mesh) continue;
      const matrices = Array.isArray(entry.matrices) ? entry.matrices : [];
      try { instances.set(entry.mesh, matrices.map((m) => ({ matrixWorld: m } as T.Mesh))); } catch { /* ignore */ }
    }
    const placements: number[] = [];
    for (const mesh of ordinary) surfaces.push(mesh);
    for (const mesh of instances.keys()) surfaces.push(mesh);
    const parts = surfaces.flatMap((mesh) => {
      const g = mesh.geometry;
      const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
      const groups =
        Array.isArray(mesh.material) && g.groups.length
          ? g.groups
          : [{ start: 0, count: g.index?.count ?? g.attributes.position.count, materialIndex: 0 }];
      return groups.map((group) => ({
        mesh,
        group,
        m: (materials[Math.min(Math.max(0, group.materialIndex ?? 0), Math.max(0, materials.length - 1))] ?? materials[0]) as T.MeshStandardMaterial,
      }));
    });
    const data = new Float32Array(parts.reduce((n, p) => n + p.group.count * 12, 0));
    const tiles = new Float32Array((data.length / 36) * tileStride);
    const emission = parts.some(({ m }) => m.emissive && m.emissiveIntensity > 0 && Math.max(m.emissive.r, m.emissive.g, m.emissive.b) > 0)
      ? new Float32Array(data.length / 12)
      : new Float32Array();
    const writeTile = triangleWriter();
    this.assetLayers.begin();
    this.labels=new Uint32Array(data.length/36);
    const palette=new Map<string,number>();
    let offset = 0,
      solid = 0;
    const point = new T.Vector3(),
      normal = new T.Vector3();
    let masked = false;
    const coord = new T.Vector2();
    for (const transparent of [false, true]) {
      for (const { mesh, group, m } of parts) {
        const cutoff = m.userData.tile?.masked ? 0.5 : m.alphaTest;
        if ((cutoff === 0 && m.opacity < 0.999) !== transparent) continue;
        const tile = m.userData.tile as PlacedFinish | undefined;
        const uv = tile && projection(tile);
        const tint = m.color ? m.color.clone() : new T.Color();
        const asset = mesh?.userData?.tomoAsset;
        const sample = asset ? vertexTint(mesh, m) : undefined;
        const texture = asset && !tile ? textureCoordinates(mesh, m) : undefined;
        const layer = texture ? -(this.assetLayers.add(texture.map) + 1) : 0;
        if (tile) {
          const mean = new T.Color(tile.color);
          if (mean.r) tint.r /= mean.r;
          if (mean.g) tint.g /= mean.g;
          if (mean.b) tint.b /= mean.b;
        }
        const { index, attributes } = mesh.geometry;
        // Native material objects are already shared per authored binding.
        // Asset overrides are cloned, so key equivalent finishes by appearance.
        const ud = m.userData ?? {};
        const key = ud.authoredFinish ? String(m.uuid ?? "") : [m.color?.getHex?.() ?? 0, m.metalness ?? 0, m.roughness ?? 0, m.opacity ?? 1, cutoff, tile?.id, m.map?.uuid, m.emissive?.getHex?.() ?? 0, m.emissiveIntensity ?? 0].join("/");
        if (!palette.has(key)) palette.set(key, ((palette.size+1)*0x9e3779)&0xffffff);
        this.labels.fill(classify ? classify(mesh) : palette.get(key)!,offset/36,offset/36+group.count/3);
        if (emission.length && m.emissive) {
          const radiance = m.emissive.clone().multiplyScalar(m.emissiveIntensity);
          const start = offset / 12;
          for (let i = 0; i < group.count; i += 3) radiance.toArray(emission, start + i);
        }
        const copies = instances.get(mesh);
        const world = copies ? new T.Matrix4() : mesh.matrixWorld;
        const matrix = new T.Matrix3().getNormalMatrix(world);
        if (copies) {
          placements.push(offset / 12, group.count, copies.length, Number(!!mesh.userData.motionProxy));
          for (const copy of copies) placements.push(...copy.matrixWorld.elements);
        }
        const part = new T.Box3();
        for (let i = group.start; i < group.start + group.count; i++) {
          const j = index ? index.getX(i) : i;
          point.fromBufferAttribute(attributes.position, j).applyMatrix4(world);
          normal.fromBufferAttribute(attributes.normal, j).applyNormalMatrix(matrix);
          part.expandByPoint(point);
          point.toArray(data, offset);
          normal.toArray(data, offset + 3);
          (sample?.(j, tint) ?? tint).toArray(data, offset + 6);
          if (uv && offset % 36 === 24) writeTile(data, offset - 24, tiles, tile.slot, uv);
          if (texture) {
            const vertex = (offset % 36) / 12;
            const row = Math.floor(offset / 36) * tileStride;
            coord.set(texture.uv.getX(j), texture.uv.getY(j)).applyMatrix3(texture.matrix);
            tiles[row] = layer;
            tiles[row + 1 + 2 * vertex] = coord.x;
            tiles[row + 2 + 2 * vertex] = texture.map.flipY ? 1 - coord.y : coord.y;
            if (vertex === 0) {
              tiles[row + 7] = wrapMode(texture.map.wrapS);
              tiles[row + 8] = wrapMode(texture.map.wrapT);
            }
          }
          if (cutoff > 0) {
            masked = true;
            const row = Math.floor(offset / 36) * tileStride;
            const vertex = (offset / 12) % 3;
            const color = attributes.color;
            tiles[row + 9] = cutoff;
            tiles[row + 10 + vertex] = m.opacity * (m.vertexColors && color?.itemSize === 4 ? color.getW(j) : 1);
          }
          data[offset + 9] = cutoff > 0 ? 1 : m.opacity;
          data[offset + 10] = m.metalness ?? 0;
          data[offset + 11] = m.roughness ?? 0.6;
          offset += 12;
        }
        if (!part.isEmpty()) {
          for (const copy of copies ?? [null]) {
            const box = copy ? part.clone().applyMatrix4(copy.matrixWorld) : part;
            this.shadowBounds.push(box);
            this.bounds.union(box);
          }
        }
      }
      if (!transparent) solid = offset / 12;
    }
    return { data, placements: new Float32Array(placements), solid, tiles, emission, masked, assetMaps: this.assetLayers.finish() };
  }
  private intersection(ray: T.Raycaster) {
    return ray.intersectObjects([...this.ids.keys(), ...this.ordinary, ...this.furniture], false)[0];
  }
  lightMount(ray: T.Raycaster) {
    const hit = this.intersection(ray);
    if (!hit?.face) return;
    const normal = hit.face.normal.clone().applyNormalMatrix(new T.Matrix3().getNormalMatrix(hit.object.matrixWorld));
    if (normal.dot(ray.ray.direction) > 0) normal.negate();
    return { point: hit.point, normal };
  }
  pick(ray: T.Raycaster): SurfaceHit | { asset: string; zone: number } | undefined {
    const hit = this.intersection(ray);
    if (hit?.object.userData.tomoAsset)
      return { asset: hit.object.userData.tomoAsset as string, zone: hit.object.userData.zone as number };
    const row = this.ids.get(hit?.object);
    if (row && hit.faceIndex != null && hit.face) {
      const axis = projectionAxis(hit.face.normal.clone().applyNormalMatrix(new T.Matrix3().getNormalMatrix(hit.object.matrixWorld)));
      const { x, y, z } = hit.point;
      return { bodyId: row.bodyId, face: row.triangleFaceIds[hit.faceIndex], axis,
        point: [axis === 0 ? y : x, axis === 2 ? y : z] };
    }
  }
  dispose() {
    this.clear();
    this.display.dispose();
    this.assetLayers.begin();
    this.assetLayers.finish();
  }
}
