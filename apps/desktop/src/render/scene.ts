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
  build({ sceneVisibility, view, meshes, hidden, assets, furniture }: Source) {
    this.clear();
    this.projection = view;
    this.display.setMode("rendered");
    this.display.sync(undefined, view, sceneVisibility);
    this.display.group.updateMatrixWorld(true);
    const surfaces: T.Mesh[] = [];
    for (const cache of view?.caches ?? []) {
      const surface = this.display.renderSurface(cache.bodyId);
      if (surface && view && this.display.isExactVisibleV2(view, cache.bodyId)) {
        this.ids.set(surface, cache);
        surfaces.push(surface);
      }
    }
    for (const m of assets ? [...meshes, ...assets.visibleMeshes()] : meshes) {
      if (hidden.includes(m.id) || !m.indices.length) continue;
      const geometry = new T.BufferGeometry();
      geometry.setAttribute("position", new T.Float32BufferAttribute(m.positions.flat(), 3));
      geometry.setIndex(m.indices);
      if (m.normals.length === m.positions.length)
        geometry.setAttribute("normal", new T.Float32BufferAttribute(m.normals.flat(), 3));
      else geometry.computeVertexNormals();
      const mesh = new T.Mesh(
        geometry,
        new T.MeshStandardMaterial({
          color: new T.Color()
            .fromArray(m.color)
            .multiplyScalar(1 / 255)
            .convertSRGBToLinear(),
          metalness: m.metalness ?? 0,
          roughness: m.roughness ?? 0.55,
          opacity: m.opacity ?? 1,
          side: T.DoubleSide,
        }),
      );
      this.ordinary.push(mesh);
      surfaces.push(mesh);
    }
    this.furniture = furniture ?? [];
    const { ordinary, groups: instances } = families(this.furniture);
    const native = this.display.renderNativeSurfaces();
    for (const mesh of native.meshes) surfaces.push(mesh);
    for (const entry of native.instanced) {
      surfaces.push(entry.mesh);
      instances.set(entry.mesh, entry.matrices.map((m) => ({ matrixWorld: m } as T.Mesh)));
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
        m: materials[group.materialIndex ?? 0] as T.MeshStandardMaterial,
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
        const tint = m.color.clone();
        const asset = mesh.userData.tomoAsset;
        const sample = asset ? vertexTint(mesh, m) : undefined;
        const texture = asset && !tile ? textureCoordinates(mesh, m) : undefined;
        const layer = texture ? -(this.assetLayers.add(texture.map) + 1) : 0;
        if (tile) {
          const mean = new T.Color(tile.color);
          tint.r /= mean.r;
          tint.g /= mean.g;
          tint.b /= mean.b;
        }
        const { index, attributes } = mesh.geometry;
        // Native material objects are already shared per authored binding.
        // Asset overrides are cloned, so key equivalent finishes by appearance.
        const key=m.userData.authoredFinish?m.uuid:[m.color.getHex(),m.metalness,m.roughness,m.opacity,cutoff,tile?.id,m.map?.uuid,m.emissive?.getHex(),m.emissiveIntensity].join("/");
        if (!palette.has(key)) palette.set(key, ((palette.size+1)*0x9e3779)&0xffffff);
        this.labels.fill(palette.get(key)!,offset/36,offset/36+group.count/3);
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
