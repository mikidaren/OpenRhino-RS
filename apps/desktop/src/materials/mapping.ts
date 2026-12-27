import * as T from "three";
import { textures, type FinishTexture } from "./textures";

// Project in model metres. No edits to indexed geometry or kernel face order.
const cache = new Map<string, T.Texture>();
export function mapSurface(mat: T.MeshStandardMaterial, t: FinishTexture) {
  mat.userData.tile = t;
  if (typeof document === "undefined") return;
  let map = cache.get(t.id);
  if (!map) {
    map = new T.TextureLoader().load(t.url);
    map.colorSpace = T.SRGBColorSpace;
    map.wrapS = map.wrapT = T.RepeatWrapping;
    map.anisotropy = 4;
    cache.set(t.id, map);
  }
  mat.onBeforeCompile = (shader) => {
    shader.uniforms.tomoMap = { value: map };
    shader.uniforms.tomoMean = { value: new T.Color(t.color) };
    shader.uniforms.tomoSize = { value: t.metres };
    shader.vertexShader =
      "varying vec3 tomoWorld;\n" +
      shader.vertexShader.replace(
        "#include <project_vertex>",
        "#include <project_vertex>\n vec4 tomoPoint=vec4(transformed,1.);\n#ifdef USE_INSTANCING\n tomoPoint=instanceMatrix*tomoPoint;\n#endif\n tomoWorld=(modelMatrix*tomoPoint).xyz;",
      );
    shader.fragmentShader =
      "varying vec3 tomoWorld;uniform sampler2D tomoMap; uniform vec3 tomoMean; uniform float tomoSize;\n" +
      shader.fragmentShader.replace(
        "#include <map_fragment>",
        `
 vec3 axis=abs(cross(dFdx(tomoWorld),dFdy(tomoWorld)));
 vec2 plane=axis.z>=max(axis.x,axis.y)?tomoWorld.xy:(axis.y>axis.x?tomoWorld.xz:tomoWorld.yz);
 diffuseColor.rgb*=texture2D(tomoMap,plane/tomoSize).rgb/tomoMean;
 `,
      );
  };
  mat.customProgramCacheKey = () => "tomo-world-finish";
}

let atlas: Promise<Uint8Array> | undefined;
export function finishAtlas() {
  return (atlas ??= Promise.all(
    textures.map(async (t) => {
      const img = new Image();
      img.src = t.url;
      await img.decode();
      return img;
    }),
  ).then((images) => {
    const canvas = document.createElement("canvas");
    canvas.width = 2048;
    canvas.height = 1536;
    const ctx = canvas.getContext("2d")!;
    images.forEach((img, i) => ctx.drawImage(img, (i % 4) * 512, Math.floor(i / 4) * 512));
    return new Uint8Array(ctx.getImageData(0, 0, 2048, 1536).data.buffer);
  }));
}
