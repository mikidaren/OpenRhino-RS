import * as T from "three";
import { textures, type FinishTexture } from "./textures";

// Only the built-in catalog has companion maps. A local image with the same
// filename is a different material. One cached linear sampler per source.
const maps = new Map<string, T.Texture>();
export function detailUrl(tile: FinishTexture) {
  const source = textures.find((t) => t.id === tile.id);
  return source && import.meta.env.BASE_URL + "finishes/detail/" + source.asset + ".webp";
}

type Detail = {
  tomoDetail: { value: T.Texture | null };
  tomoDetailGain: { value: T.Vector3 };
};
const bindings = new WeakMap<T.MeshStandardMaterial, Detail>();

export function bindDetail(mat: T.MeshStandardMaterial, tile: FinishTexture) {
  const url = detailUrl(tile);
  let detail = bindings.get(mat);
  if (!detail) {
    detail = { tomoDetail: { value: null }, tomoDetailGain: { value: new T.Vector3() } };
    bindings.set(mat, detail);
  }
  if (!url) {
    detail.tomoDetailGain.value.set(0, 0, 0);
    detail.tomoDetail.value = null;
    return;
  }
  let map = maps.get(url);
  if (!map) {
    map = new T.TextureLoader().load(url);
    map.wrapS = map.wrapT = T.RepeatWrapping;
    map.anisotropy = 4;
    maps.set(url, map);
  }
  detail.tomoDetail.value = map;
  detail.tomoDetailGain.value.set(1, 1, tile.roughness);
}

export function setSurfaceResponse(
  mat: T.MeshStandardMaterial,
  normalStrength: number,
  roughnessVariation: number,
) {
  const gain = bindings.get(mat)!.tomoDetailGain.value;
  gain.x = normalStrength;
  gain.y = roughnessVariation;
}

type Shader = Parameters<T.MeshStandardMaterial["onBeforeCompile"]>[0];
export function shadeDetail(shader: Shader, mat: T.MeshStandardMaterial) {
  const uniforms = bindings.get(mat)!;
  Object.assign(shader.uniforms, uniforms);
  const uv = shader.uniforms.tomoUV ? "(tomoUV*vec3(plane,1.)).xy" : "plane/tomoSize";
  shader.fragmentShader =
    "uniform sampler2D tomoDetail; uniform vec3 tomoDetailGain;\n" +
    shader.fragmentShader
      .replace(
        "#include <roughnessmap_fragment>",
        `
#include <roughnessmap_fragment>
vec2 detailUV=${uv};
vec3 detailTexel=vec3(0.5,0.5,tomoDetailGain.z);
if (tomoDetailGain.x>0. || tomoDetailGain.y>0.) detailTexel=texture2D(tomoDetail,detailUV).rgb;
roughnessFactor=clamp(roughnessFactor+tomoDetailGain.y*(detailTexel.b-tomoDetailGain.z),0.,1.);
`,
      )
      .replace(
        "#include <normal_fragment_maps>",
        `
#include <normal_fragment_maps>
// Solve the UV Jacobian per face. Independent axis lengths keep the normal
// strength stable on rectangular tiles, including mirrored projections.
vec3 dxView=dFdx(-vViewPosition), dyView=dFdy(-vViewPosition);
vec2 dxUV=dFdx(detailUV), dyUV=dFdy(detailUV);
float orientation=sign(dxUV.x*dyUV.y-dxUV.y*dyUV.x);
if (tomoDetailGain.x>0. && orientation!=0.) {
vec3 alongU=orientation*normalize(dxView*dyUV.y-dyView*dxUV.y);
vec3 alongV=orientation*normalize(dyView*dxUV.x-dxView*dyUV.x);
vec2 slope=detailTexel.rg*2.-1.;
float rise=sqrt(max(0.,1.-dot(slope,slope)));
normal=normalize(normal*rise+(alongU*slope.x+alongV*slope.y)*tomoDetailGain.x);
}
`,
      );
}
