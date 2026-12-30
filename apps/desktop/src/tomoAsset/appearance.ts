import * as T from "three";
import { finishSide, finishBytes } from "../materials/placement";

// Images are immutable within an asset definition. Cache decoded RGBA even
// when instances use different texture transforms or sampler settings.
const pixels = new WeakMap<T.Source, ImageData>();
let canvas: HTMLCanvasElement | undefined;
function readMap(map: T.Texture) {
  if (!map || !map.source) return;
  let data = pixels.get(map.source);
  if (!data) {
    try {
      canvas ??= document.createElement("canvas");
    } catch {
      return;
    }
    if (!canvas) return;
    canvas.width = canvas.height = finishSide;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) return;
    try {
      context.drawImage(map.image, 0, 0, finishSide, finishSide);
      data = context.getImageData(0, 0, finishSide, finishSide);
    } catch {
      data = new ImageData(finishSide, finishSide);
    }
    pixels.set(map.source, data);
  }
  return data;
}

function materialOf(material: unknown): T.MeshStandardMaterial | undefined {
  if (Array.isArray(material)) material = material.find((m) => m && typeof m === "object") ?? material[0];
  if (!material || typeof material !== "object") return;
  return material as T.MeshStandardMaterial;
}

export function textureCoordinates(mesh: T.Mesh, material: T.MeshStandardMaterial) {
  const m = materialOf(material);
  if (!m || !mesh?.geometry?.attributes) return;
  const map = m.map;
  if (!map) return;
  const channel = Number.isFinite(map.channel) ? map.channel : 0;
  const attrName = channel ? "uv" + channel : "uv";
  const uv = mesh.geometry.attributes[attrName];
  if (!uv) return;
  try {
    if (map.matrixAutoUpdate) map.updateMatrix();
  } catch {
    // keep going with the existing matrix
  }
  if (!map.matrix) return { map, uv, matrix: new T.Matrix3() };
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
    if (!map || !map.source) return -1;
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
      const rgba = new Uint8Array(sources.length * finishBytes);
      sources.forEach((source, i) => {
        const data = pixels.get(source);
        if (data?.data) rgba.set(data.data, i * finishBytes);
      });
      this.rgba = rgba;
      this.previous = sources;
    }
    return this.rgba;
  }
}

export function vertexTint(mesh: T.Mesh, m: T.MeshStandardMaterial) {
  const material = materialOf(m);
  if (!material || !mesh?.geometry?.attributes) return;
  const colors = material.vertexColors && mesh.geometry.attributes.color;
  if (!colors) return;
  const result = new T.Color();
  const safeColor = (value: unknown, fallback: T.Color) => {
    if (value instanceof T.Color) {
      return [value.r, value.g, value.b].every(Number.isFinite) ? value.clone() : fallback.clone();
    }
    try {
      const c = new T.Color(value as any);
      return [c.r, c.g, c.b].every(Number.isFinite) ? c : fallback.clone();
    } catch {
      return fallback.clone();
    }
  };
  return (index: number, base: T.Color) => {
    const fallback = new T.Color(1, 1, 1);
    const safeBase = safeColor(base, fallback);
    if (!Number.isInteger(index) || index < 0 || index >= (colors.count ?? 0)) {
      return safeBase;
    }
    let color: T.Color;
    try {
      color = result.fromBufferAttribute(colors, index).clone();
    } catch {
      return safeBase;
    }
    if (![color.r, color.g, color.b].every(Number.isFinite)) {
      return safeBase;
    }
    return color.multiply(safeBase);
  };
}