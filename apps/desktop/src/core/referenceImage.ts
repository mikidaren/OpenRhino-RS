import {sanitizeDwgFloorBinding,type DwgFloorBinding} from "./floorReferenceBinding";
import { MAX_REFERENCE_ORIGIN_M, MAX_REFERENCE_SIZE_M, MIN_REFERENCE_SIZE_M } from "./referenceImageLimits";
export { MAX_REFERENCE_ORIGIN_M, MAX_REFERENCE_SIZE_M, MIN_REFERENCE_SIZE_M } from "./referenceImageLimits";

/** Document-owned local PNG/JPEG underlays, independent of model geometry. */
export type ReferenceImagePlane = "top" | "front" | "right";
export type ReferenceImageMime = "image/png" | "image/jpeg";

export interface ReferenceImage {
  id: string;
  name: string;
  dataUrl: string;
  mimeType: ReferenceImageMime;
  pixelWidth: number;
  pixelHeight: number;
  /** Center of the image plane in world coordinates. */
  origin: { x: number; y: number; z: number };
  /** Full sheet extents along the plane's horizontal and vertical axes. */
  width: number;
  height: number;
  plane: ReferenceImagePlane;
  opacity: number;
  visible: boolean;
  flipHorizontal?: boolean;
  rotationRad?:number;
  dwgFloorBinding?:DwgFloorBinding;
}

export const MAX_REFERENCE_IMAGES = 32;
export const MAX_REFERENCE_IMAGE_BYTES = 8 * 1024 * 1024;
export const MAX_REFERENCE_TOTAL_BYTES = 24 * 1024 * 1024;
const MAX_SIDE = 8192;
const MAX_PIXELS = 24_000_000;
const MAX_DATA_CHARS = 4 * Math.ceil(MAX_REFERENCE_IMAGE_BYTES / 3);
export const REFERENCE_IMAGE_LIMITS = {
  maxCount: MAX_REFERENCE_IMAGES,
  maxBytes: MAX_REFERENCE_IMAGE_BYTES,
  maxTotalBytes: MAX_REFERENCE_TOTAL_BYTES,
  maxSide: MAX_SIDE,
  maxPixels: MAX_PIXELS,
} as const;

type ImageInfo = { mimeType: ReferenceImageMime; width: number; height: number };
const PNG_MAGIC = [137, 80, 78, 71, 13, 10, 26, 10];
const SOF = new Set([0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf]);
const mimeOf = (v: unknown): v is ReferenceImageMime => v === "image/png" || v === "image/jpeg";
const planeOf = (v: unknown): v is ReferenceImagePlane => v === "top" || v === "front" || v === "right";
const record = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
const bounded = (v: unknown, min: number, max: number): v is number => (
  typeof v === "number" && Number.isFinite(v) && v >= min && v <= max
);

function supportedDimensions(width: number, height: number): boolean {
  return Number.isInteger(width) && Number.isInteger(height)
    && width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE
    && width * height <= MAX_PIXELS;
}

/** Checks magic and reads raster dimensions before the browser allocates a decoded image. */
export function inspectReferenceImageBytes(bytes: Uint8Array): ImageInfo | null {
  if (bytes.length < 16 || bytes.length > MAX_REFERENCE_IMAGE_BYTES) return null;
  const d = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (PNG_MAGIC.every((b, i) => bytes[i] === b)) {
    if (bytes.length < 45 || d.getUint32(8) !== 13 || d.getUint32(12) !== 0x49484452) return null;
    const width = d.getUint32(16), height = d.getUint32(20);
    if (!supportedDimensions(width, height)) return null;
    // A structurally valid raster must have image data and end at a complete IEND.
    let data = false;
    for (let i = 8; i + 12 <= bytes.length;) {
      const len = d.getUint32(i), kind = d.getUint32(i + 4), end = i + 12 + len;
      if (end > bytes.length) return null;
      if (kind === 0x49444154 && len > 0) data = true;
      if (kind === 0x49454e44) return len === 0 && end === bytes.length && data
        ? { mimeType: "image/png", width, height } : null;
      i = end;
    }
    return null;
  }
  if (bytes[0] !== 0xff || bytes[1] !== 0xd8) return null;

  // SOF precedes the first scan and defines unrotated dimensions (including progressive JPEG).
  let info: ImageInfo | null = null;
  for (let i = 2; i < bytes.length;) {
    if (bytes[i] !== 0xff) return null;
    while (bytes[i] === 0xff) i++;
    const marker = bytes[i++];
    if (marker === undefined || marker === 0 || marker === 0xd9 || i + 2 > bytes.length) return null;
    const length = d.getUint16(i);
    if (length < 2 || i + length > bytes.length) return null;
    if (SOF.has(marker)) {
      if (length < 8) return null;
      const height = d.getUint16(i + 3), width = d.getUint16(i + 5);
      if (!supportedDimensions(width, height)) return null;
      info = { mimeType: "image/jpeg", width, height };
    }
    if (marker === 0xda) {
      // Require scan data and an EOI marker. Some legitimate encoders pad after EOI.
      for (let j = i + length; j + 1 < bytes.length; j++) {
        if (bytes[j] === 0xff && bytes[j + 1] === 0xd9) return info;
      }
      return null;
    }
    i += length;
  }
  return null;
}

function decodeDataUrl(dataUrl: string): { info: ImageInfo; bytes: number } | null {
  const comma = dataUrl.indexOf(",");
  if (comma < 0 || comma > 22) return null;
  const header = dataUrl.slice(0, comma);
  const mimeType = header === "data:image/png;base64" ? "image/png"
    : header === "data:image/jpeg;base64" ? "image/jpeg" : null;
  const length = dataUrl.length - comma - 1;
  if (!mimeType || length < 4 || length > MAX_DATA_CHARS || length % 4 !== 0) return null;
  const payload = dataUrl.slice(comma + 1);
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(payload) || /\s/.test(payload)) return null;
  try {
    const binary = atob(payload);
    const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
    const info = inspectReferenceImageBytes(bytes);
    return info && info.mimeType === mimeType ? { info, bytes: bytes.length } : null;
  } catch {
    return null;
  }
}

function sameSize(info: ImageInfo, width: number, height: number): boolean {
  return (info.width === width && info.height === height)
    // JPEG EXIF orientation can swap axes in the browser decoder.
    || (info.mimeType === "image/jpeg" && info.width === height && info.height === width);
}

/** Old projects omit this field. Invalid, remote, oversized or duplicate entries are discarded. */
export function sanitizeReferenceImages(value: unknown): ReferenceImage[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const refs: ReferenceImage[] = [];
  const seen = new Set<string>();
  let total = 0;
  for (const entry of value.slice(0, MAX_REFERENCE_IMAGES)) {
    if (!record(entry)) continue;
    const { id, name, dataUrl, mimeType, pixelWidth, pixelHeight, origin, width, height, plane, opacity, visible } = entry;
    if (typeof id !== "string" || !id.trim() || id.length > 128 || seen.has(id)
      || typeof name !== "string" || typeof dataUrl !== "string" || !mimeOf(mimeType)
      || !planeOf(plane) || !record(origin)
      || !bounded(origin.x, -MAX_REFERENCE_ORIGIN_M, MAX_REFERENCE_ORIGIN_M) || !bounded(origin.y, -MAX_REFERENCE_ORIGIN_M, MAX_REFERENCE_ORIGIN_M) || !bounded(origin.z, -MAX_REFERENCE_ORIGIN_M, MAX_REFERENCE_ORIGIN_M)
      || !bounded(width, MIN_REFERENCE_SIZE_M, MAX_REFERENCE_SIZE_M) || !bounded(height, MIN_REFERENCE_SIZE_M, MAX_REFERENCE_SIZE_M)
      || !bounded(opacity, 0, 1) || typeof visible !== "boolean"
      || !bounded(pixelWidth, 1, MAX_SIDE) || !bounded(pixelHeight, 1, MAX_SIDE)) continue;
    const parsed = decodeDataUrl(dataUrl);
    if (!parsed || parsed.info.mimeType !== mimeType || !sameSize(parsed.info, pixelWidth, pixelHeight)
      || total + parsed.bytes > MAX_REFERENCE_TOTAL_BYTES) continue;
    const floorBinding=sanitizeDwgFloorBinding(entry.dwgFloorBinding);
    if(entry.dwgFloorBinding!==undefined&&!floorBinding)continue;
    if(entry.rotationRad!==undefined&&(!bounded(entry.rotationRad,-2*Math.PI,2*Math.PI)||plane!=="top"))continue;
    total += parsed.bytes;
    seen.add(id);
    refs.push({
      id, name: name.slice(0, 180) || "Reference image", dataUrl, mimeType, pixelWidth, pixelHeight,
      origin: { x: origin.x, y: origin.y, z: origin.z }, width, height, plane, opacity, visible,
      ...(entry.flipHorizontal === true ? { flipHorizontal: true } : {}),
      ...(typeof entry.rotationRad==="number"?{rotationRad:entry.rotationRad}:{}),
      ...(floorBinding?{dwgFloorBinding:floorBinding}:{}),
    });
  }
  return refs;
}

function bytesToDataUrl(bytes: Uint8Array, mimeType: ReferenceImageMime): string {
  const chunks: string[] = [];
  for (let i = 0; i < bytes.length; i += 16_384) {
    chunks.push(String.fromCharCode(...bytes.subarray(i, i + 16_384)));
  }
  return "data:" + mimeType + ";base64," + btoa(chunks.join(""));
}

export async function loadReferenceImageFile(
  file: File,
  plane: ReferenceImagePlane = "top",
): Promise<ReferenceImage> {
  if (!planeOf(plane)) throw new Error("Choose Top, Front or Right for the reference image.");
  if (file.size > MAX_REFERENCE_IMAGE_BYTES) throw new Error("Reference image is larger than 8 MiB.");
  const bytes = new Uint8Array(await file.arrayBuffer());
  const info = inspectReferenceImageBytes(bytes);
  if (!info || (file.type && file.type !== "application/octet-stream" && file.type !== info.mimeType)) {
    throw new Error("Choose a valid PNG or JPEG image (up to 8192 px per side and 24 megapixels).");
  }
  const dataUrl = bytesToDataUrl(bytes, info.mimeType);
  const decoder = new Image();
  decoder.src = dataUrl;
  try {
    await decoder.decode();
  } catch {
    throw new Error("The reference image could not be decoded.");
  }
  const pixelWidth = decoder.naturalWidth, pixelHeight = decoder.naturalHeight;
  if (!supportedDimensions(pixelWidth, pixelHeight) || !sameSize(info, pixelWidth, pixelHeight)) {
    throw new Error("The decoded image dimensions do not match the file.");
  }
  const width = 30;
  return {
    id: typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID() : "reference-" + Date.now() + "-" + Math.random().toString(36).slice(2),
    name: file.name.slice(0, 180) || "Reference image",
    dataUrl, mimeType: info.mimeType, pixelWidth, pixelHeight, origin: { x: 0, y: 0, z: 0 },
    width, height: width * pixelHeight / pixelWidth, opacity: 1, visible: true, plane,
  };
}

export function firstVisibleReference(images: readonly ReferenceImage[]) {
  return images.find(ref => ref.visible && ref.opacity > 0);
}
