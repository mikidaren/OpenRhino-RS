import { digest } from "../tomoAsset/digest";
import { readTexture, textureId, previewTexture } from "./localTexture";
import type { LibraryTexture } from "./textureLibrary";

export const channels = ["color", "normal", "roughness", "metallic", "opacity", "ao"] as const;
export type Channel = typeof channels[number];
export type Assignment = Partial<Record<Channel, File>>;
const patterns: Record<Channel, RegExp> = {
  color: /base.?colou?r|albedo|diff(?:use)?|colou?r|^d$/,
  normal: /nor(?:m(?:al)?)?(?:gl|dx|opengl|directx)?$|^n$/,
  roughness: /rough(?:ness)?|^r$/,
  metallic: /metal(?:lic|ness)?|^m$/,
  opacity: /opacity|alpha|cutout|^opac$/,
  ao: /ambient.?occlusion|^ao$/,
};
export const directX = (file?: File) => /directx|dx/i.test(file?.name ?? "");
export function assignPbr(files: File[]) {
  const maps: Assignment = {};
  if (!Array.isArray(files)) return maps;
  for (const file of files) {
    const tokens = file.name.toLowerCase().replace(/ambient[ _-]occlusion/, "ambientocclusion").replace(/\.[^.]+$/, "").split(/[_. -]+/);
    for (const channel of channels) {
      if (!tokens.some(token => patterns[channel].test(token))) continue;
      if (!maps[channel] || (channel === "normal" && directX(maps.normal) && !directX(file))) maps[channel] = file;
    }
    if (tokens.includes("orm") || tokens.includes("arm")) {
      for (const key of ["ao", "roughness", "metallic"] as const) maps[key] ??= file;
    }
  }
  return maps;
}

// Linear XY normal and roughness in RGB. Reserve alpha 128..255 for metal
// so PNG canvas decoding retains normal data even for fully dielectric tiles.
export function composePbr(color: Uint8ClampedArray, maps: Partial<Record<Channel, Uint8ClampedArray>>, dx: boolean) {
  const detail = new Uint8ClampedArray(color.length);
  let masked = false;
  for (let i = 0; i < color.length; i += 4) {
    const ao = ((maps.ao?.[i] ?? 255) / 255) ** (1 / 2.2);
    for (let c = 0; c < 3; c++) color[i + c] *= ao;
    color[i + 3] *= (maps.opacity?.[i] ?? 255) / 255;
    masked ||= color[i + 3] < 128;
    detail[i] = maps.normal?.[i] ?? 128;
    detail[i + 1] = maps.normal ? (dx ? 255 - maps.normal[i + 1] : maps.normal[i + 1]) : 128;
    detail[i + 2] = maps.roughness?.[i] ?? 166;
    detail[i + 3] = 128 + (maps.metallic?.[i] ?? 0) * 127 / 255;
  }
  return { detail, masked };
}

export async function makePbr(files: Assignment, width: number, height: number, dx: boolean) {
  if (!files?.color) throw new Error("Base color map required");
  if (!Number.isFinite(width) || width <= 0 || !Number.isFinite(height) || height <= 0) throw new Error("Invalid PBR size");
  const base = files.color;
  const image = await createImageBitmap(base);
  const canvas = document.createElement("canvas");
  const scale = Math.min(1, 2048 / Math.max(image.width, image.height));
  canvas.width = Math.max(1, Math.round(image.width * scale));
  canvas.height = Math.max(1, Math.round(image.height * scale));
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  function pixels(img: ImageBitmap) {
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    img.close();
    return ctx.getImageData(0, 0, canvas.width, canvas.height);
  }
  const color = pixels(image);
  const data: Partial<Record<Channel, Uint8ClampedArray>> = {};
  const skipped: string[] = [];
  for (const key of channels) {
    const file = files[key];
    if (key === "color" || !file) continue;
    try {
      const bytes = pixels(await createImageBitmap(file)).data;
      const channel = /(?:^|[_. -])(?:orm|arm)(?:[_. -]|$)/i.test(file.name)
        ? key === "metallic" ? 2 : key === "roughness" ? 1 : 0 : 0;
      if (channel) for (let i = 0; i < bytes.length; i += 4) bytes[i] = bytes[i + channel];
      data[key] = bytes;
    } catch { skipped.push(file.name); }
  }
  const { detail, masked } = composePbr(color.data, data, dx);
  async function encode(name: string, pixels: ImageData) {
    ctx.putImageData(pixels, 0, 0);
    const blob = await new Promise<Blob>((ok, fail) => canvas.toBlob(b => b ? ok(b) : fail(Error(name))));
    return readTexture(name, blob);
  }
  const source = await encode(base.name, color);
  const packed = ctx.createImageData(canvas.width, canvas.height);
  packed.data.set(detail);
  const companion = await encode(base.name + ".detail.png", packed);
  const recipe = JSON.stringify([source.hash, companion.hash, width, height]);
  const id = textureId(await digest(new TextEncoder().encode(recipe).buffer));
  const tile: LibraryTexture = {
    ...source, ...await previewTexture(source), id,
    pbr: { detail: companion, width, height, masked },
  };
  return { tile, skipped };
}
