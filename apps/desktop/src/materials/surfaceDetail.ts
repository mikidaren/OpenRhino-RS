import { finishGain } from "./detailSettings";
import * as T from "three";
import { textures, type FinishTexture } from "./textures";

// Companion maps use linear sampling and are bound by source identity.
const maps = new Map<string, T.Texture>();
export function releaseDetail(url: string) {
  maps.get(url)?.dispose();
  maps.delete(url);
}
export function detailUrl(tile: FinishTexture) {
  if (tile.detail) return tile.detail;
  const source = textures.find((t) => t.id === tile.id);
  return source && import.meta.env.BASE_URL + "finishes/detail/" + source.asset + ".webp";
}

type Detail = {
  tomoPbr: { value: boolean };
  tomoDetail: { value: T.Texture | null };
  tomoDetailGain: { value: T.Vector3 };
};
const bindings = new WeakMap<T.MeshStandardMaterial, Detail>();

export function bindDetail(mat: T.MeshStandardMaterial, tile: FinishTexture) {
  const url = detailUrl(tile);
  let detail = bindings.get(mat);
  if (!detail) {
    detail = { tomoPbr: { value: false }, tomoDetail: { value: null }, tomoDetailGain: { value: new T.Vector3() } };
    bindings.set(mat, detail);
  }
  detail.tomoPbr.value = !!tile.detail;
  if (!url) {
    detail.tomoDetailGain.value = new T.Vector3();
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
  detail.tomoDetailGain.value = finishGain(tile);
}

type Shader = Parameters<T.MeshStandardMaterial["onBeforeCompile"]>[0];
export function shadeDetail(shader: Shader, mat: T.MeshStandardMaterial) {
  const uniforms = bindings.get(mat)!;
  Object.assign(shader.uniforms, uniforms);
  const uv = shader.uniforms.tomoUV ? "(tomoUV*vec3(plane,1.)).xy" : "plane/tomoSize";
  shader.fragmentShader =
    "uniform bool tomoPbr; uniform sampler2D tomoDetail; uniform vec3 tomoDetailGain;\n" +
    shader.fragmentShader
      .replace(
        "#include <roughnessmap_fragment>",
        `
#include <roughnessmap_fragment>
vec2 detailUV=${uv};
vec4 detailTexel=vec4(0.5,0.5,tomoDetailGain.z,1.);
if (tomoDetailGain.x>0. || tomoDetailGain.y>0.) detailTexel=texture2D(tomoDetail,detailUV);
roughnessFactor=clamp(roughnessFactor+tomoDetailGain.y*(detailTexel.b-tomoDetailGain.z),0.,1.);
`,
      )
      .replace(
        "#include <metalnessmap_fragment>",
        "#include <metalnessmap_fragment>\nif (tomoPbr) metalnessFactor=clamp((detailTexel.a*255.-128.)/127.,0.,1.);",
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
