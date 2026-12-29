import { digest } from "../tomoAsset/digest";

export type TextureSource = {
  hash: string;
  name: string;
  file: Blob;
};

// The document stores a UUID. Keep the full SHA-256 as the image storage key.
export function textureId(hash: string) {
  if (typeof hash !== "string" || hash.length < 32) throw new Error("Invalid texture hash");
  const variant = ((parseInt(hash[16], 16) & 3) | 8).toString(16);
  return [
    hash.slice(0, 8),
    hash.slice(8, 12),
    "8" + hash.slice(13, 16),
    variant + hash.slice(17, 20),
    hash.slice(20, 32),
  ].join("-");
}

export async function readTexture(name: string, file: Blob): Promise<TextureSource> {
  const bytes = await file.arrayBuffer();
  if (bytes.byteLength < 12) throw new Error("Expected PNG, JPEG or WebP");
  const header = new DataView(bytes);
  const mime =
    header.getUint32(0) === 0x89504e47 && header.getUint32(4) === 0x0d0a1a0a
      ? "image/png"
      : header.getUint16(0) === 0xffd8
        ? "image/jpeg"
        : header.getUint32(0) === 0x52494646 && header.getUint32(8) === 0x57454250
          ? "image/webp"
          : undefined;
  if (!mime) throw new Error("Expected PNG, JPEG or WebP");
  return { hash: await digest(bytes), name, file: file.slice(0, file.size, mime) };
}

export async function previewTexture(source: TextureSource) {
  const image = await createImageBitmap(source.file);
  const { width, height } = image;
  const canvas = document.createElement("canvas");
  const scale = Math.min(1, 192 / Math.max(width, height));
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  const ctx = canvas.getContext("2d");
  if (!ctx) { image.close(); throw new Error("Canvas 2D unavailable"); }
  ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
  image.close();
  return { id: textureId(source.hash), width, height, thumb: canvas.toDataURL("image/png") };
}
