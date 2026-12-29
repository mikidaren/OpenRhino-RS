import { finishSide } from "./placement";
import { projection, type PlacedFinish } from "./placement";
import * as T from "three";
import { activeTextures, textures, type FinishTexture } from "./textures";

import { bindDetail, shadeDetail, releaseDetail } from "./surfaceDetail";
// Project in model metres. No edits to indexed geometry or kernel face order.
const cache = new Map<string, T.Texture>();
// Three reuses the compiled program when the same material is repainted.
const bindings = new WeakMap<T.MeshStandardMaterial, {
  tomoMap: { value: T.Texture };
  tomoMean: { value: T.Color };
  tomoUV: { value: T.Matrix3 };
}>();
export function mapSurface(mat: T.MeshStandardMaterial, t: PlacedFinish) {
  mat.userData.tile = t;
  if (typeof document === "undefined") return;
  bindDetail(mat, t);
  let map = cache.get(t.id);
  if (!map) {
    map = new T.TextureLoader().load(t.url);
    map.colorSpace = T.SRGBColorSpace;
    map.wrapS = map.wrapT = T.RepeatWrapping;
    map.anisotropy = 4;
    cache.set(t.id, map);
  }
  const bound = bindings.get(mat);
  if (bound) {
    bound.tomoMap.value = map;
    bound.tomoMean.value.set(t.color);
    bound.tomoUV.value.copy(projection(t));
    return;
  }
  const uniforms = {
    tomoMap: { value: map },
    tomoMean: { value: new T.Color(t.color) },
    tomoUV: { value: projection(t) },
  };
  bindings.set(mat, uniforms);
  mat.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, uniforms);
    shader.vertexShader =
      "varying vec3 tomoWorld;\n" +
      shader.vertexShader.replace(
        "#include <project_vertex>",
        "#include <project_vertex>\n vec4 tomoPoint=vec4(transformed,1.);\n#ifdef USE_INSTANCING\n tomoPoint=instanceMatrix*tomoPoint;\n#endif\n tomoWorld=(modelMatrix*tomoPoint).xyz;",
      );
    shader.fragmentShader =
      "varying vec3 tomoWorld;uniform sampler2D tomoMap; uniform vec3 tomoMean; uniform mat3 tomoUV;\n" +
      shader.fragmentShader.replace(
        "#include <map_fragment>",
        `
 vec3 axis=abs(cross(dFdx(tomoWorld),dFdy(tomoWorld)));
 vec2 plane=axis.z>=max(axis.x,axis.y)?tomoWorld.xy:(axis.y>axis.x?tomoWorld.xz:tomoWorld.yz);
 vec4 finishSample=texture2D(tomoMap,(tomoUV*vec3(plane,1.)).xy);
 if (tomoPbr && finishSample.a<0.5) discard;
 diffuseColor.rgb*=finishSample.rgb/tomoMean;
 `,
      );
    shadeDetail(shader, mat);
  };
  mat.customProgramCacheKey = () => "tomo-world-finish";
}

const side = finishSide;
let builtin: Promise<Uint8Array> | undefined;
let atlas: Promise<Uint8Array> | undefined;
let revision = "";

export function clearLocalMaps() {
  for (const tile of activeTextures()) {
    if (tile.detail) releaseDetail(tile.detail);
    cache.get(tile.id)?.dispose();
    cache.delete(tile.id);
  }
  atlas = undefined;
}

export function finishAtlas() {
  builtin ??= packFinishes(textures);
  const extra = activeTextures();
  if (!extra.length) return builtin;
  const key = extra.map((t) => t.id).join("/");
  if (!atlas || key !== revision) {
    revision = key;
    atlas = Promise.all([builtin, packFinishes(extra)]).then(([base, local]) => {
      const data = new Uint8Array(base.length + local.length);
      data.set(base);
      data.set(local, base.length);
      return data;
    });
  }
  return atlas;
}

// Store consecutive layers, not a 2D mosaic. A sample can never blend
// with a neighbouring material, and only one tile-sized canvas is needed.
export async function packFinishes(entries: readonly Pick<FinishTexture, "url">[]) {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = side;
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  const layerBytes = 4 * side * side;
  const pixels = new Uint8Array(entries.length * layerBytes);
  await Promise.all(
    entries.map(async ({ url }, slot) => {
      if (!url) return;
      const img = new Image();
      img.src = url;
      try {
        await img.decode();
      } catch {
        return;
      }
      ctx.clearRect(0, 0, side, side);
      ctx.drawImage(img, 0, 0, side, side);
      pixels.set(ctx.getImageData(0, 0, side, side).data, slot * layerBytes);
    }),
  );
  return pixels;
}
