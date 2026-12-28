import * as T from "three";
import { finishSide, finishBytes } from "../materials/placement";

// Images are immutable within an asset definition. Cache decoded RGBA even
// when instances use different texture transforms or sampler settings.
const pixels = new WeakMap<T.Source, ImageData>();
let canvas: HTMLCanvasElement | undefined;
function readMap(map: T.Texture) {
  let data = pixels.get(map.source);
  if (!data) {
    canvas ??= document.createElement("canvas");
    canvas.width = canvas.height = finishSide;
    const context = canvas.getContext("2d", { willReadFrequently: true })!;
    context.drawImage(map.image, 0, 0, finishSide, finishSide);
    data = context.getImageData(0, 0, finishSide, finishSide);
    pixels.set(map.source, data);
  }
  return data;
}

export function textureCoordinates(mesh: T.Mesh, material: T.MeshStandardMaterial) {
  const map = material.map;
  if (!map) return;
  const uv = mesh.geometry.attributes[map.channel ? "uv" + map.channel : "uv"];
  if (!uv) return;
  if (map.matrixAutoUpdate) map.updateMatrix();
  return { map, uv, matrix: map.matrix };
}

export function wrapMode(wrap: T.Wrapping) {
  return wrap === T.ClampToEdgeWrapping ? 1 : wrap === T.MirroredRepeatWrapping ? 2 : 0;
}

export class AssetLayers {
  private current = new Map<T.Source, number>();
  private previous: T.Source[] = [];
  private rgba: Uint8Array = new Uint8Array();

  begin() {
    this.current.clear();
  }

  add(map: T.Texture) {
    let index = this.current.get(map.source);
    if (index === undefined) {
      readMap(map);
      index = this.current.size;
      this.current.set(map.source, index);
    }
    return index;
  }

  finish() {
    const sources = [...this.current.keys()];
    if (sources.length !== this.previous.length || sources.some((source, i) => source !== this.previous[i])) {
      this.rgba = new Uint8Array(sources.length * finishBytes);
      sources.forEach((source, i) => this.rgba.set(pixels.get(source)!.data, i * finishBytes));
      this.previous = sources;
    }
    return this.rgba;
  }
}

export function vertexTint(mesh: T.Mesh, m: T.MeshStandardMaterial) {
  const colors = m.vertexColors && mesh.geometry.attributes.color;
  if (!colors) return;
  const result = new T.Color();
  return (index: number, base: T.Color) => result.fromBufferAttribute(colors, index).multiply(base);
}
